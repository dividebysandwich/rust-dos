//! What Retained Mode's frames and viewports hold beside their guest
//! memory: colors, modes, visuals and where a viewport sees its camera,
//! and the arrays that list a frame's children, visuals and lights.
//!
//! It is kept here because the objects' size in guest memory can't grow:
//! a program saved by an older version has them as they were. An object
//! without an entry has the values of a new one.
//!
//! The evidence is in fixtures/probe-d3drm-scene, from Windows 98 SE.

use std::collections::BTreeMap;

use super::{
    BAD_VALUE, Cpu, D3DRMERR_BADVALUE, E_OUTOFMEMORY, builder, com, device, dll_index, frame,
    light, material, pick, render, viewport, visual,
};
use crate::savestate::{Since, Until};

pub(in crate::win32) const SAVED: u16 = 217;
/// Meshes, textures and what drawing them keeps are saved from here on.
pub(super) const VISUALS_SAVED: u16 = 218;
/// Textures made from a surface, materials, picks and the list of
/// devices are saved from here on.
pub(super) const SURFACES_SAVED: u16 = 219;
/// Fog, motion, sort and depth modes and lights' attenuation are saved
/// from here on.
pub(super) const FOG_SAVED: u16 = 242;
/// Mesh builders are saved from here on.
pub(super) const BUILDERS_SAVED: u16 = 243;
/// User visuals, textures read from files and what a Render keeps while it
/// calls the program's functions are saved from here on.
pub(super) const USERS_SAVED: u16 = 253;
/// The names that a program gave its objects, and the devices made on a
/// surface, are saved from here on.
pub(super) const NAMES_SAVED: u16 = 268;

type Matrix = [f32; 16];

/// A process's Retained Mode objects, by their address.
#[derive(Clone, Debug, Default)]
pub(in crate::win32) struct State {
    frames: BTreeMap<u32, Frame>,
    pub(super) views: BTreeMap<u32, View>,
    arrays: BTreeMap<u32, Array>,
    pub(super) objects: Since<VISUALS_SAVED, BTreeMap<u32, visual::Object>>,
    pub(super) meshes: Since<VISUALS_SAVED, BTreeMap<u32, visual::Mesh>>,
    pub(super) textures: Since<VISUALS_SAVED, BTreeMap<u32, visual::Texture>>,
    /// The meshes and textures without a reference left, which go before
    /// the program's call returns (`visual::settle`).
    pub(super) leaving: Since<VISUALS_SAVED, Vec<u32>>,
    /// The lights' colors as they were given, which a D3DCOLOR rounds.
    pub(super) light_colors: Since<VISUALS_SAVED, BTreeMap<u32, [f32; 3]>>,
    /// The lights' umbra and penumbra, once the program set one.
    pub(super) light_cones: Since<VISUALS_SAVED, BTreeMap<u32, [f32; 2]>>,
    /// The devices' render modes that aren't 0, by the wrapper's block.
    pub(super) render_modes: Since<VISUALS_SAVED, BTreeMap<u32, u32>>,
    pub(super) materials: Since<SURFACES_SAVED, BTreeMap<u32, material::Material>>,
    /// States saved before mesh builders have the devices with highlights
    /// here. Each group knows that itself now (`Group::shiny`).
    old_shone: Until<BUILDERS_SAVED, Since<SURFACES_SAVED, Vec<u32>>>,
    /// The devices' blocks, in the order they were made. One from a state
    /// saved before this isn't there, so GetDevices leaves it out.
    pub(super) devices: Since<SURFACES_SAVED, Vec<u32>>,
    /// Their buffer counts that aren't 1.
    pub(super) buffers: Since<SURFACES_SAVED, BTreeMap<u32, u32>>,
    pub(super) picked: Since<SURFACES_SAVED, BTreeMap<u32, pick::Picked>>,
    /// The lights' range and attenuation, once the program set one.
    pub(super) light_reach: Since<FOG_SAVED, BTreeMap<u32, [f32; 4]>>,
    /// `meshes` has the groups that draw one, under the same block.
    pub(super) builders: Since<BUILDERS_SAVED, BTreeMap<u32, builder::Builder>>,
    /// The faces that are objects.
    pub(super) faces: Since<USERS_SAVED, BTreeMap<u32, builder::face::Object>>,
    /// The user visuals: the program's function, and its argument.
    pub(super) users: Since<USERS_SAVED, BTreeMap<u32, (u32, u32)>>,
    /// The textures read from files: the block with the image, and the
    /// name.
    pub(super) loaded: Since<USERS_SAVED, BTreeMap<u32, (u32, Vec<u8>)>>,
    /// The renders that call one of the program's functions, by the number
    /// that their tasks have (`render::give_up`).
    pub(super) drawing: Since<USERS_SAVED, BTreeMap<u32, render::Drawing>>,
    /// The immediate mode viewports' ids (`viewport::immediate`), each with
    /// a reference.
    pub(super) immediate: Since<USERS_SAVED, BTreeMap<u32, u32>>,
    /// Where the meshes of each viewport are in the device's buffers.
    pub(super) drawn: Since<USERS_SAVED, BTreeMap<u32, render::Drawn>>,
    /// The names from SetName. One from a file is with its object.
    pub(super) names: Since<NAMES_SAVED, BTreeMap<u32, Vec<u8>>>,
    /// The devices made on a surface (`device::from_surface`), by their
    /// block, each with the depth buffer that goes with it, or 0.
    pub(super) on_surface: Since<NAMES_SAVED, BTreeMap<u32, u32>>,
}

#[derive(Clone, Debug)]
pub(super) struct Frame {
    pub(super) color: u32,
    pub(super) background: u32,
    pub(super) material_mode: u32,
    app_data: u32,
    /// The frames it draws, each as often as the program added it.
    visuals: Vec<u32>,
    /// The blocks of its texture and of the scene's background image, or
    /// 0.
    pub(super) textures: Since<VISUALS_SAVED, [u32; 2]>,
    /// Its place in the scene as a viewport sees it, which Windows keeps
    /// apart from its matrices (`frame::transform::camera`). None before
    /// the first time it is worked out.
    place: Option<Matrix>,
    /// SetSortMode's value, and SetZbufferMode's.
    pub(super) sort: Since<FOG_SAVED, u32>,
    pub(super) depth: Since<FOG_SAVED, u32>,
    pub(super) fog: Since<FOG_SAVED, Fog>,
    pub(super) motion: Since<FOG_SAVED, frame::place::Motion>,
}

/// A scene's fog, as its setters got it.
#[derive(Clone, Debug)]
pub(super) struct Fog {
    pub enable: u32,
    pub color: u32,
    mode: u32,
    /// The start, the end and the density.
    pub params: [f32; 3],
    /// D3DRMFOGMETHOD: in the vertices (1), a table (2) or either (4). The
    /// fog here is in the vertices whatever it says.
    pub method: u32,
}

impl Default for Fog {
    fn default() -> Self {
        Fog {
            enable: 0,
            color: 0xffff_ffff,
            mode: 0,
            params: [1.0, 100.0, 0.0],
            method: 1,
        }
    }
}

impl Default for Frame {
    fn default() -> Self {
        Frame {
            color: 0xffff_ffff,
            background: 0xff00_0000,
            material_mode: 0,
            app_data: 0,
            visuals: Vec::new(),
            textures: Since([0; 2]),
            place: None,
            sort: Since(0),
            depth: Since(0),
            fog: Since::default(),
            motion: Since::default(),
        }
    }
}

/// A viewport's D3DRMPROJECTIONTYPE and uniform scaling.
#[derive(Clone, Debug)]
pub(super) struct View {
    pub projection: u32,
    pub uniform: u32,
}

impl Default for View {
    fn default() -> Self {
        View {
            projection: 0,
            uniform: 1,
        }
    }
}

/// An IDirect3DRM*Array: its references and the objects it holds one of
/// each of.
#[derive(Clone, Debug, Default)]
struct Array {
    refs: u32,
    items: Vec<u32>,
}

crate::state_fields!(State {
    frames,
    views,
    arrays,
    objects,
    meshes,
    textures,
    leaving,
    light_colors,
    light_cones,
    render_modes,
    materials,
    old_shone,
    devices,
    buffers,
    picked,
    light_reach,
    builders,
    faces,
    users,
    loaded,
    drawing,
    immediate,
    drawn,
    names,
    on_surface
});
crate::state_fields!(Frame {
    color,
    background,
    material_mode,
    app_data,
    visuals,
    textures,
    place,
    sort,
    depth,
    fog,
    motion
});
crate::state_fields!(Fog {
    enable,
    color,
    mode,
    params,
    method
});
crate::state_fields!(View {
    projection,
    uniform
});
crate::state_fields!(Array { refs, items });

/// Run `f` with the running process's scenes. A Render does this several
/// times for each frame and visual of its scene, so it takes them where
/// they are: `with_process` moves the whole process out and back.
pub(super) fn state<T>(cpu: &mut Cpu, f: impl FnOnce(&mut State) -> T) -> T {
    let win32 = &mut cpu.bus.win32;
    f(&mut win32.processes[win32.running].d3drm)
}

pub(super) fn with<T>(cpu: &mut Cpu, base: u32, f: impl FnOnce(&mut Frame) -> T) -> T {
    state(cpu, |s| f(s.frames.entry(base).or_default()))
}

/// Every frame.
pub(super) fn frames(cpu: &mut Cpu) -> Vec<u32> {
    state(cpu, |s| s.frames.keys().copied().collect())
}

/// Whether the frame `base` is there still.
pub(super) fn has(cpu: &mut Cpu, base: u32) -> bool {
    state(cpu, |s| s.frames.contains_key(&base))
}

pub(super) fn set_place(cpu: &mut Cpu, base: u32, place: Matrix) {
    with(cpu, base, |f| f.place = Some(place));
}

pub(super) fn place(cpu: &mut Cpu, base: u32) -> Option<Matrix> {
    with(cpu, base, |f| f.place)
}

/// Whether a frame has no visuals.
pub(super) fn shows_nothing(cpu: &mut Cpu, base: u32) -> bool {
    with(cpu, base, |f| f.visuals.is_empty())
}

/// What a frame draws: frames, meshes and textures. One that the program
/// released too often is gone, though it is on the list still.
pub(super) fn visuals(cpu: &mut Cpu, base: u32) -> Vec<u32> {
    let all = with(cpu, base, |f| f.visuals.clone());
    let mut there = all.clone();
    there.retain(|&v| visual::object(cpu, v).is_some() || frame::object(cpu, v).is_some());
    // A missing page hides a frame that is there.
    if there.len() == all.len() || cpu.bus.guest_faulted() {
        return all;
    }
    with(cpu, base, |f| f.visuals.clone_from(&there));
    there
}

/// The frames among them.
pub(super) fn visual_frames(cpu: &mut Cpu, base: u32) -> Vec<u32> {
    let mut visuals = visuals(cpu, base);
    visuals.retain(|&at| frame::object(cpu, at).is_some());
    visuals
}

/// The meshes and textures a frame holds.
pub(super) fn held(cpu: &mut Cpu, base: u32) -> Vec<u32> {
    let mut held = with(cpu, base, |f| [&f.visuals[..], &f.textures[..]].concat());
    held.retain(|&at| visual::object(cpu, at).is_some());
    held
}

/// Forget a frame that goes, and give up what it held but for the frames
/// it drew, which the caller releases.
pub(super) fn drop_frame(cpu: &mut Cpu, base: u32) -> Vec<u32> {
    let gone = state(cpu, |s| s.frames.remove(&base)).unwrap_or_default();
    let mut visuals = gone.visuals;
    for texture in gone.textures.0 {
        visual::drop_ref(cpu, texture);
    }
    visuals.retain(|&at| {
        let is_frame = frame::object(cpu, at).is_some();
        if !is_frame {
            visual::drop_ref(cpu, at);
        }
        is_frame
    });
    visuals
}

/// The frame, mesh or texture that a call was given as a visual, or how
/// it fails without one (`frame::argument`).
fn visual_argument(cpu: &mut Cpu, at: u32) -> Result<u32, u32> {
    match visual::object(cpu, at) {
        Some(base) => Ok(base),
        None => frame::argument(cpu, at),
    }
}

/// A setter of one of a frame's values, given the call's arguments.
fn set(cpu: &mut Cpu, args: &[u32], f: impl FnOnce(&mut Frame)) -> Option<u32> {
    let Some((_, base)) = frame::object(cpu, args[0]) else {
        return Some(D3DRMERR_BADVALUE);
    };
    with(cpu, base, f);
    Some(0)
}

fn get(cpu: &mut Cpu, args: &[u32], f: impl FnOnce(&Frame) -> u32) -> Option<u32> {
    let Some((_, base)) = frame::object(cpu, args[0]) else {
        return Some(0);
    };
    Some(with(cpu, base, |frame| f(frame)))
}

/// The opaque color of three D3DVALUE arguments.
fn rgb(args: &[u32]) -> u32 {
    let [red, green, blue] = [1, 2, 3].map(|i| super::float(args[i]));
    super::color(red, green, blue, 1.0)
}

pub(super) fn set_color(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    set(cpu, args, |f| f.color = args[1])
}

pub(super) fn set_color_rgb(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    set(cpu, args, |f| f.color = rgb(args))
}

pub(super) fn color(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    get(cpu, args, |f| f.color)
}

pub(super) fn set_background(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    set(cpu, args, |f| f.background = args[1])
}

pub(super) fn set_background_rgb(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    set(cpu, args, |f| f.background = rgb(args))
}

/// The frame's own background. One under it doesn't take it over.
pub(super) fn background(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    get(cpu, args, |f| f.background)
}

/// SetMaterialMode takes any value.
pub(super) fn set_material_mode(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    set(cpu, args, |f| f.material_mode = args[1])
}

pub(super) fn material_mode(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    get(cpu, args, |f| f.material_mode)
}

/// SetSortMode takes any value (`render::sorted`).
pub(super) fn set_sort(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    set(cpu, args, |f| *f.sort = args[1])
}

pub(super) fn sort(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    get(cpu, args, |f| *f.sort)
}

/// SetZbufferMode takes any value (`render::tests_depth`).
pub(super) fn set_depth(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    set(cpu, args, |f| *f.depth = args[1])
}

pub(super) fn depth(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    get(cpu, args, |f| *f.depth)
}

/// SetSceneFogEnable keeps any value as it is.
pub(super) fn set_fog_enable(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    set(cpu, args, |f| f.fog.enable = args[1])
}

pub(super) fn fog_enable(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    get(cpu, args, |f| f.fog.enable)
}

pub(super) fn set_fog_color(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    set(cpu, args, |f| f.fog.color = args[1])
}

pub(super) fn fog_color(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    get(cpu, args, |f| f.fog.color)
}

/// SetSceneFogMode takes any value, and none changes what is drawn: the
/// fog is linear (`render::fog`).
pub(super) fn set_fog_mode(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    set(cpu, args, |f| f.fog.mode = args[1])
}

pub(super) fn fog_mode(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    get(cpu, args, |f| f.fog.mode)
}

/// SetSceneFogParams(start, end, density), in any order.
pub(super) fn set_fog_params(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let params = [1, 2, 3].map(|i| super::float(args[i]));
    set(cpu, args, |f| f.fog.params = params)
}

/// SetSceneFogMethod(method), of the third interface alone.
pub(super) fn set_fog_method(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    if !matches!(args[1], 1 | 2 | 4) {
        return Some(BAD_VALUE);
    }
    set(cpu, args, |f| f.fog.method = args[1])
}

pub(super) fn fog_method(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let Some((_, base)) = frame::object(cpu, args[0]) else {
        return Some(D3DRMERR_BADVALUE);
    };
    let method = with(cpu, base, |f| f.fog.method);
    if !com::write_out(cpu, args[1], method) {
        return Some(BAD_VALUE);
    }
    Some(0)
}

pub(super) fn fog_params(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let Some((_, base)) = frame::object(cpu, args[0]) else {
        return Some(D3DRMERR_BADVALUE);
    };
    if !args[1..].iter().all(|&at| cpu.bus.guest_probe(at, 4, true)) {
        return Some(BAD_VALUE);
    }
    let params = with(cpu, base, |f| f.fog.params);
    for (&at, value) in args[1..].iter().zip(params) {
        cpu.bus.guest_write_32(at, value.to_bits());
    }
    Some(0)
}

pub(super) fn set_app_data(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    set(cpu, args, |f| f.app_data = args[1])
}

pub(super) fn app_data(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    get(cpu, args, |f| f.app_data)
}

/// AddVisual(visual): a frame can be one too, which makes it no child, and
/// the same visual can be there more than once.
pub(super) fn add_visual(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let Some((view, base)) = frame::object(cpu, args[0]) else {
        return Some(D3DRMERR_BADVALUE);
    };
    let visual = match visual_argument(cpu, args[1]) {
        Ok(visual) => visual,
        // Frame3 reads a null pointer, which raises an access violation
        // in the program. A light gets the answer of one that isn't an
        // object.
        Err(_) if view == frame::FRAME3_VIEW && args[1] == 0 => {
            cpu.bus.guest_read_32(0);
            return Some(D3DRMERR_BADVALUE);
        }
        Err(_) if view == frame::FRAME3_VIEW => return Some(D3DRMERR_BADVALUE),
        Err(error) => return Some(error),
    };
    // A mesh or a texture is counted by the host.
    if !hold_all(cpu, &[visual]) {
        return None;
    }
    retain(cpu, visual);
    with(cpu, base, |f| f.visuals.push(visual));
    Some(0)
}

/// DeleteVisual(visual): the first of the visual's places goes.
pub(super) fn delete_visual(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let Some((_, base)) = frame::object(cpu, args[0]) else {
        return Some(D3DRMERR_BADVALUE);
    };
    let visual = match visual_argument(cpu, args[1]) {
        Ok(visual) => visual,
        Err(error) => return Some(error),
    };
    let place = visuals(cpu, base).iter().position(|&v| v == visual);
    let Some(place) = place else {
        return Some(super::NOT_FOUND);
    };
    if !frame::reach(cpu, &[visual]) {
        return None;
    }
    with(cpu, base, |f| f.visuals.remove(place));
    drop_item(cpu, visual);
    Some(0)
}

/// Frame3's GetVisuals(count, visuals). Without a buffer it gives how
/// many there are. With one, the program can't ask for more than that,
/// and gets their IUnknown interfaces.
pub(super) fn visuals3(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let Some((_, base)) = frame::object(cpu, args[0]) else {
        return Some(D3DRMERR_BADVALUE);
    };
    let [_, count, out] = args[..] else {
        return Some(D3DRMERR_BADVALUE);
    };
    if !cpu.bus.guest_probe(count, 4, true) {
        return Some(D3DRMERR_BADVALUE);
    }
    let visuals = visuals(cpu, base);
    if out == 0 {
        cpu.bus.guest_write_32(count, visuals.len() as u32);
        return Some(0);
    }
    let wanted = cpu.bus.guest_read_32(count) as usize;
    if wanted > visuals.len() {
        return Some(com::E_INVALIDARG);
    }
    if !cpu.bus.guest_probe(out, 4 * wanted, true) {
        return Some(D3DRMERR_BADVALUE);
    }
    if !hold_all(cpu, &visuals[..wanted]) {
        return None;
    }
    for (i, &visual) in visuals[..wanted].iter().enumerate() {
        retain(cpu, visual);
        let unknown = match visual::unknown(cpu, visual) {
            Some(unknown) => unknown,
            None => visual + frame::UNKNOWN_VIEW * com::HEADER,
        };
        cpu.bus.guest_write_32(out + 4 * i as u32, unknown);
    }
    Some(0)
}

/// The arrays' vtables.
pub(super) const FRAMES: usize = 21;
pub(super) const VISUALS: usize = 22;
pub(super) const LIGHTS: usize = 23;
const DEVICES: usize = 36;
const VIEWPORTS: usize = 37;
pub(super) const FACES: usize = 51;

/// Frame's GetChildren, GetVisuals and GetLights(array): an array of
/// what the frame has at the time.
pub(super) fn list<const KIND: usize>(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let Some((view, base)) = frame::object(cpu, args[0]) else {
        return Some(D3DRMERR_BADVALUE);
    };
    // Only Frame3 checks for a null output. The others write to it, which
    // raises an access violation in the program.
    if args[1] == 0 && view == frame::FRAME3_VIEW {
        return Some(com::E_INVALIDARG);
    }
    if !cpu.bus.guest_probe(args[1], 4, true) {
        return Some(BAD_VALUE);
    }
    let items = match KIND {
        FRAMES => frame::children(cpu, base),
        LIGHTS => light::lights_of(cpu, base),
        _ => visuals(cpu, base),
    };
    give_array(cpu, KIND, items, args[1])
}

/// GetDevices(array) of a root: the devices of all of them. It succeeds
/// without an output too.
pub(super) fn devices(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    if super::root(cpu, args[0]).is_none() {
        return Some(D3DRMERR_BADVALUE);
    }
    if args[1] == 0 {
        return Some(0);
    }
    if !cpu.bus.guest_probe(args[1], 4, true) {
        return Some(BAD_VALUE);
    }
    let items = state(cpu, |s| s.devices.to_vec());
    give_array(cpu, DEVICES, items, args[1])
}

/// GetViewports(array) of a device, the oldest first. It writes to a null
/// output, which raises an access violation in the program.
pub(super) fn viewports(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let Some(at) = device::base(cpu, args[0]) else {
        return Some(D3DRMERR_BADVALUE);
    };
    if !cpu.bus.guest_probe(args[1], 4, true) {
        return Some(BAD_VALUE);
    }
    let Some(items) = viewport::of_device(cpu, at) else {
        return Some(D3DRMERR_BADVALUE);
    };
    give_array(cpu, VIEWPORTS, items, args[1])
}

/// Make the array with that vtable and write it to `out`.
fn give_array(cpu: &mut Cpu, table: usize, items: Vec<u32>, out: u32) -> Option<u32> {
    let Some(array) = new_array(cpu, table, items)? else {
        return Some(E_OUTOFMEMORY);
    };
    com::write_out(cpu, out, array);
    Some(0)
}

/// An array with a reference of each of `items`. None if a page has to be
/// waited for, Some(None) without memory for it.
pub(super) fn new_array(cpu: &mut Cpu, table: usize, items: Vec<u32>) -> Option<Option<u32>> {
    if !hold_all(cpu, &items) {
        return None;
    }
    let Some(array) = array_block(cpu, table)? else {
        return Some(None);
    };
    for &item in &items {
        retain(cpu, item);
    }
    fill_array(cpu, array, items);
    Some(Some(array))
}

/// The block of a new array with that vtable, which `fill_array` makes one.
/// None if a page has to be waited for, Some(None) without memory for it.
pub(super) fn array_block(cpu: &mut Cpu, table: usize) -> Option<Option<u32>> {
    let Some(array) = com::new_interface(cpu, dll_index(), table, 0, 0) else {
        return Some(None);
    };
    if !cpu.bus.guest_probe(array, com::HEADER as usize, true) {
        com::free_interface(cpu, array);
        return None;
    }
    Some(Some(array))
}

/// Make the block an array of `items`, with the caller's reference of each.
pub(super) fn fill_array(cpu: &mut Cpu, array: u32, items: Vec<u32>) {
    state(cpu, |s| s.arrays.insert(array, Array { refs: 1, items }));
}

/// Bring in each of `items` before any is counted (`frame::hold`). False
/// if one has to be waited for.
fn hold_all(cpu: &mut Cpu, items: &[u32]) -> bool {
    for &item in items {
        if !device::hold(cpu, item) && !viewport::hold(cpu, item) {
            frame::hold(cpu, item);
        }
    }
    !cpu.bus.guest_faulted()
}

/// Bring in what the end of each of `items` touches, before any gives a
/// reference up.
pub(super) fn reach_all(cpu: &mut Cpu, items: &[u32]) -> bool {
    let mut frames = items.to_vec();
    for &item in items {
        if device::base(cpu, item).is_some() {
            device::reach(cpu, item);
        } else if viewport::block(cpu, item).is_some() {
            viewport::reach(cpu, item);
            frames.push(viewport::camera_of(cpu, item));
        } else if visual::face(cpu, item).is_some() {
            visual::reach(cpu, item);
        }
    }
    frame::reach(cpu, &frames) && !cpu.bus.guest_faulted()
}

fn retain(cpu: &mut Cpu, item: u32) {
    if frame::object(cpu, item).is_some() {
        frame::increment(cpu, item);
    } else if device::base(cpu, item).is_some() {
        device::add(cpu, &[item]);
    } else if viewport::block(cpu, item).is_some() {
        viewport::add(cpu, &[item]);
    } else if visual::retain(cpu, item) == 0 {
        light::add(cpu, &[item]);
    }
}

fn drop_item(cpu: &mut Cpu, item: u32) {
    if frame::object(cpu, item).is_some() {
        frame::release(cpu, &[item]);
    } else if visual::object(cpu, item).is_some() || visual::face(cpu, item).is_some() {
        visual::drop_ref(cpu, item);
    } else {
        light::release(cpu, &[item]);
    }
}

pub(super) fn array_add(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    Some(state(cpu, |s| {
        s.arrays.get_mut(&args[0]).map_or(0, |a| {
            a.refs += 1;
            a.refs
        })
    }))
}

pub(super) fn array_release(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let last = state(cpu, |s| {
        s.arrays
            .get(&args[0])
            .filter(|a| a.refs == 1)
            .map(|a| a.items.clone())
    });
    if let Some(items) = last
        && !(cpu.bus.guest_probe(args[0], com::HEADER as usize, true) && reach_all(cpu, &items))
    {
        return None;
    }
    let left = state(cpu, |s| {
        let a = s.arrays.get_mut(&args[0])?;
        a.refs -= 1;
        Some(a.refs)
    });
    if left == Some(0) {
        let gone = state(cpu, |s| s.arrays.remove(&args[0])).unwrap_or_default();
        com::free_interface(cpu, args[0]);
        let mut ports = Vec::new();
        for item in gone.items {
            if viewport::owner(cpu, item).is_some() {
                ports.push(item);
            } else {
                drop_item(cpu, item);
            }
        }
        return viewport::release_all(cpu, &ports);
    }
    Some(left.unwrap_or(0))
}

pub(super) fn array_size(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    Some(state(cpu, |s| {
        s.arrays.get(&args[0]).map_or(0, |a| a.items.len() as u32)
    }))
}

/// GetElement(index, out), with a reference for the caller. Past the
/// end the output is null.
pub(super) fn array_element(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let item = state(cpu, |s| {
        let array = s.arrays.get(&args[0])?;
        array.items.get(args[1] as usize).copied()
    });
    if !com::write_out(cpu, args[2], item.unwrap_or(0)) {
        return Some(BAD_VALUE);
    }
    match item {
        Some(item) => retain(cpu, item),
        None => return Some(BAD_VALUE),
    }
    Some(0)
}
