//! What a Retained Mode viewport draws on Windows 98 SE.
//!
//! The scene goes through the immediate mode device that the program made
//! the Retained Mode device from. The vertices are lit here, and Direct3D
//! gets their colors. See fixtures/probe-d3drm-render.

use super::material::Material;
use super::visual::{Group, Texture};
use super::{
    BAD_VALUE, Cpu, D3DRMERR_BADVALUE, builder, com, device, frame, light, scene, viewport, visual,
};
use crate::savestate::Since;
use crate::win32::ddraw;
use crate::win32::ddraw::d3d::device as d3d;
use crate::win32::ddraw::d3d::pipeline::{self, Vertex};
use crate::win32::ddraw::d3d::texture::palette_argb;
use crate::win32::ddraw::d3d::{clip_status, draw, hal, shadow, states};
use crate::win32::ddraw::palette;
use crate::win32::ddraw::surface::{self, Surface};
use crate::win32::task::{self, Next, Task};

type Matrix = [f32; 16];

/// The device and the part of its target that a viewport draws in.
#[derive(Clone, Debug, Default)]
pub(super) struct View {
    /// The immediate mode device's id.
    pub device: u32,
    pub quality: u32,
    /// Device2's SetRenderMode.
    pub mode: u32,
    pub area: [u32; 4],
    /// The camera's place in the scene.
    pub eye: [f32; 3],
    /// From the scene to the camera, and on to Direct3D's clip space.
    pub view: Matrix,
    pub projection: Matrix,
    /// The scene's fog, while it is drawn (`render`).
    pub fog: Option<Fog>,
}

crate::state_fields!(View {
    device,
    quality,
    mode,
    area,
    eye,
    view,
    projection,
    fog
});

impl View {
    /// The most of x and y in the viewport that GetDirect3DViewport gives:
    /// 1 for the longer side, and for the other its part of that
    /// (fixtures/probe-d3drm-user).
    pub fn most(&self) -> [f32; 2] {
        let [_, _, width, height] = self.area.map(|side| side as f32);
        let longer = width.max(height).max(1.0);
        [width / longer, height / longer]
    }

    /// The projection that a user visual's function finds on the device. It
    /// has one scale for x and y, since that viewport makes up for the
    /// target's shape.
    fn for_program(&self) -> Matrix {
        let [x, y] = self.most();
        let mut projection = self.projection;
        projection[0] *= x;
        projection[5] *= y;
        projection
    }
}

/// Fog between a start and an end along the camera's axis.
///
/// fixtures/probe-d3drm-places has it linear for every mode that
/// SetSceneFogMode takes, whatever the density, and not on the background.
/// Windows works it out for each vertex.
#[derive(Clone, Copy, Debug, Default)]
pub(super) struct Fog {
    color: u32,
    start: f32,
    end: f32,
}

crate::state_fields!(Fog { color, start, end });

impl Fog {
    /// The fog of the frame that Render got, if it is on. For a part of a
    /// scene, the scene's own doesn't count.
    fn of(cpu: &mut Cpu, top: u32) -> Option<Fog> {
        let fog = scene::with(cpu, top, |f| f.fog.0.clone());
        let [start, end, _] = fog.params;
        (fog.enable != 0).then_some(Fog {
            color: fog.color,
            start,
            end,
        })
    }

    /// How much of a vertex's color is left this far from the camera, as
    /// the alpha of its specular color, which Direct3D takes it from.
    fn alpha(&self, depth: f32) -> u32 {
        let left = pipeline::fog_factor(pipeline::FOG_LINEAR, self.start, self.end, 0.0, depth);
        ((255.0 * left) as u32) << 24
    }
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
    if let Some(held) = d3d::clear_held(cpu, view.device, flags) {
        return held;
    }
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
    set_state(cpu, view.device, d3d::RS_FOGENABLE, 0);
    // What a Clear of only one of the two leaves is the next Tick's.
    let both = CLEAR_TARGET | CLEAR_DEPTH;
    if flags & both == both && scene::state(cpu, |s| s.drawn.contains_key(&at)) {
        next_buffer(cpu, at);
    }
    Some(0)
}

/// Where the meshes of a viewport are in the device's buffers, for the next
/// Ticks. There is none before its first Tick.
#[derive(Clone, Debug, Default)]
pub(super) struct Drawn {
    /// For each buffer that was drawn in, by its number, the parts that
    /// `cells` gives.
    buffers: Vec<Vec<[i32; 4]>>,
    /// The buffer that is drawn in now, and the next one.
    now: u32,
    next: u32,
    /// What the next Tick clears besides, and whether that is all.
    also: Vec<[i32; 4]>,
    all: bool,
}

crate::state_fields!(Drawn {
    buffers,
    now,
    next,
    also,
    all
});

impl Drawn {
    /// Go on to the next of `count` buffers: what to clear there, or none
    /// for all of it. A new number of buffers starts with the first one,
    /// and each keeps what it had (ticks-win98se.txt in
    /// fixtures/probe-d3drm-user).
    fn go_on(&mut self, count: u32) -> Option<Vec<[i32; 4]>> {
        self.now = if self.next < count { self.next } else { 0 };
        self.next = self.now + 1;
        let all = std::mem::take(&mut self.all);
        let also = std::mem::take(&mut self.also);
        if count > MOST_BUFFERS {
            self.now = 0;
            self.buffers.clear();
        }
        let now = self.now as usize;
        let Some(old) = self.buffers.get_mut(now) else {
            self.buffers.resize(now + 1, Vec::new());
            return None;
        };
        let mut old = std::mem::take(old);
        old.extend(also);
        (!all).then_some(old)
    }
}

/// The next Tick clears all of the viewport `at`, since its place changed.
pub(super) fn clear_all(cpu: &mut Cpu, at: u32) {
    scene::state(cpu, |s| {
        if let Some(drawn) = s.drawn.get_mut(&at) {
            drawn.all = true;
        }
    });
}

/// The device of the viewport `at` has another number of buffers.
pub(super) fn new_buffers(cpu: &mut Cpu, at: u32) {
    clear_all(cpu, at);
    scene::state(cpu, |s| {
        if let Some(drawn) = s.drawn.get_mut(&at) {
            drawn.next = 0;
        }
    });
}

/// The most rectangles that are kept for one buffer. One around all of them
/// takes their place then.
const MOST_RECTS: usize = 64;
/// With more buffers than this, a Tick clears the whole viewport.
const MOST_BUFFERS: u32 = 8;

/// Count `rect` as drawn in the viewport `at`, for the next Tick.
pub(super) fn touch(cpu: &mut Cpu, at: u32, rect: [i32; 4]) {
    scene::state(cpu, |s| {
        let Some(drawn) = s.drawn.get_mut(&at) else {
            return;
        };
        if let Some(now) = drawn.buffers.get_mut(drawn.now as usize) {
            keep(now, cells(rect));
        }
    });
}

/// Count `rect`, up to its right and lower edges, as something that the
/// very next Tick has to clear, however many buffers there are.
pub(super) fn touch_next(cpu: &mut Cpu, at: u32, rect: [i32; 4]) {
    scene::state(cpu, |s| {
        if let Some(drawn) = s.drawn.get_mut(&at) {
            keep(&mut drawn.also, forced(rect));
        }
    });
}

/// The squares that Windows clears for a ForceUpdate of `rect`: without the
/// pixel more on the left and at the top that something drawn has (`cells`
/// and rest-win98se.txt in fixtures/probe-d3drm-user).
fn forced([left, top, right, bottom]: [i32; 4]) -> [i32; 4] {
    cells([left + 1, top + 1, right - 1, bottom - 1])
}

/// Add a rectangle that isn't in one of `all` already.
fn keep(all: &mut Vec<[i32; 4]>, new: [i32; 4]) {
    if all.iter().any(|&old| cut(new, old) == Some(new)) {
        return;
    }
    all.push(new);
    if all.len() > MOST_RECTS {
        let around = all.drain(..).reduce(|a, b| {
            [
                a[0].min(b[0]),
                a[1].min(b[1]),
                a[2].max(b[2]),
                a[3].max(b[3]),
            ]
        });
        all.extend(around);
    }
}

/// What to clear in the buffer that the viewport `at` draws in next. None
/// if all of it has to be cleared.
fn next_buffer(cpu: &mut Cpu, at: u32) -> Option<Vec<[i32; 4]>> {
    let device = viewport::device_of(cpu, at);
    scene::state(cpu, |s| {
        let buffers = s.buffers.get(&device).copied().unwrap_or(1);
        s.drawn.entry(at).or_default().go_on(buffers)
    })
}

/// The part that Windows clears for something drawn in `rect`: squares of
/// 32 pixels of the target. It takes one pixel more on the left and at the
/// top, and one square more on the right (ticks-win98se.txt in
/// fixtures/probe-d3drm-user).
fn cells([left, top, right, bottom]: [i32; 4]) -> [i32; 4] {
    let down = |v: i32| v.div_euclid(32) * 32;
    [
        down(left - 1),
        down(top - 1),
        down(right) + 64,
        down(bottom) + 32,
    ]
}

/// A light of the scene, at its place in it.
#[derive(Clone, Debug, Default)]
struct Lamp {
    kind: u32,
    color: [f32; 3],
    position: [f32; 3],
    direction: [f32; 3],
    cone: [f32; 2],
    /// What the constant, linear and quadratic attenuation divide by.
    fade: [f32; 3],
    range: Since<{ scene::NAMES_SAVED }, f32>,
    /// The z axis of its place, as long as the scales make it: immediate
    /// mode's light has it so (after-win98se.txt in
    /// fixtures/probe-d3drm-user).
    along: Since<{ scene::NAMES_SAVED }, [f32; 3]>,
    /// The color as the program gave it, for immediate mode.
    given: Since<{ scene::NAMES_SAVED }, [f32; 3]>,
}

crate::state_fields!(Lamp {
    kind,
    color,
    position,
    direction,
    cone,
    fade,
    range,
    along,
    given
});

impl Lamp {
    /// What is left of a point's or a spot's light at `own`, the way from
    /// a vertex to it as the frame's own axes measure it: the highlight's
    /// distance is one too (`highlight`). The range doesn't count, and
    /// attenuation never makes a light brighter (fades-win98se.txt).
    fn left(&self, own: [f32; 3]) -> f32 {
        let [constant, linear, quadratic] = self.fade;
        let square = dot(own, own);
        let by = constant + linear * square.sqrt() + quadratic * square;
        if by > 1.0 { 1.0 / by } else { 1.0 }
    }

    /// The words of its D3DLIGHT after the size, for immediate mode: the
    /// type, color, position, direction, range, falloff, attenuation, umbra
    /// and penumbra (lit-win98se.txt in fixtures/probe-d3drm-user).
    fn immediate(&self) -> [u32; 18] {
        let [r, g, b] = *self.given;
        let [x, y, z] = self.position;
        let [dx, dy, dz] = *self.along;
        let [constant, linear, quadratic] = self.fade;
        let [umbra, penumbra] = self.cone;
        let reach = [*self.range, 0.0, constant, linear, quadratic];
        // Any other type lights as a point does.
        let mut words = [match self.kind {
            kind @ ..=PARALLEL_POINT => kind,
            _ => 1,
        }; 18];
        let values = [r, g, b, 1.0, x, y, z, dx, dy, dz];
        let values = values.iter().chain(&reach).chain([&umbra, &penumbra]);
        for (word, value) in words[1..].iter_mut().zip(values) {
            *word = value.to_bits();
        }
        words
    }

    fn fades(&self) -> bool {
        !matches!(self.kind, AMBIENT | DIRECTIONAL | PARALLEL_POINT)
    }
}

/// A group of a mesh in the scene, with the color and the texture's
/// surface that count for it.
struct Shown {
    place: Matrix,
    color: u32,
    surface: u32,
    /// The mesh, or a texture, which is a visual itself.
    mesh: u32,
    group: usize,
    /// The group's material, which doesn't count under a frame's.
    material: Option<Material>,
    /// The color is the frame's, which it gives in place of the group's.
    from_frame: bool,
    /// Whether it is tested against the depth buffer (`tests_depth`).
    depth: bool,
}

// D3DRMLIGHTTYPE. Any other type lights as a point light (1) does.
const AMBIENT: u32 = 0;
const SPOT: u32 = 2;
const DIRECTIONAL: u32 = 3;
const PARALLEL_POINT: u32 = 4;

/// Render(frame): the frame and all under it. It clears nothing.
pub(super) fn render(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let Some(at) = viewport::block(cpu, args[0]) else {
        return Some(D3DRMERR_BADVALUE);
    };
    let top = match frame::argument(cpu, args[1]) {
        Ok(top) => top,
        Err(error) => return Some(error),
    };
    let Some(view) = viewport::view_of(cpu, at) else {
        return Some(BAD_VALUE);
    };
    if let Some(held) = d3d::held(cpu, view.device) {
        return held;
    }
    let scene = Scene::of(cpu, at, top)?;
    let (shown, user) = scene.next(cpu, (0, 0));
    if user.is_some() {
        scene.all(cpu);
    }
    // The call runs again after a missing page. Nothing is drawn yet.
    if cpu.bus.guest_faulted() {
        return None;
    }
    if user.is_some() {
        return start(cpu, false, vec![(at, top)]);
    }
    give_up(cpu, 0);
    let saved = begin(cpu, at, &scene);
    scene.draw(cpu, at, &shown);
    if let Some(saved) = saved {
        end(cpu, &scene.view, saved);
    }
    Some(0)
}

/// Tick(delta): every scene moves on, also one that no viewport shows, and
/// each viewport draws its own again, where something is or was
/// (rest-win98se.txt in fixtures/probe-d3drm-user).
pub(super) fn tick(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    if super::root(cpu, args[0]).is_none() {
        return Some(D3DRMERR_BADVALUE);
    }
    let mut views = Vec::new();
    for device in scene::state(cpu, |s| s.devices.to_vec()) {
        for at in viewport::of_device(cpu, device)? {
            let Some(view) = viewport::view_of(cpu, at) else {
                continue;
            };
            if let Some(held) = d3d::held(cpu, view.device) {
                return held;
            }
            let camera = viewport::camera_of(cpu, at);
            views.push((at, frame::top(cpu, camera)));
        }
    }
    // Nothing changes before every page is there, as the call runs again.
    for &(at, top) in &views {
        if let Some(scene) = Scene::of(cpu, at, top) {
            scene.all(cpu);
        }
    }
    let mut tops = scene::frames(cpu);
    // A viewport's camera that was released too often is in the list too.
    tops.retain(|&node| {
        frame::object(cpu, node) == Some((frame::FIRST, node)) && frame::above(cpu, node) == 0
    });
    let mut room = true;
    for &top in &tops {
        for (node, _) in tree::<false>(cpu, top) {
            room &= frame::prepare(cpu, node);
        }
    }
    task::reach(cpu, 0, CALLBACK_ARGUMENTS);
    hold(cpu, &views);
    if cpu.bus.guest_faulted() {
        return None;
    }
    if !room {
        return Some(com::E_OUTOFMEMORY);
    }
    for top in tops {
        frame::place::step(cpu, &[top, args[1]])?;
    }
    if views.is_empty() {
        return Some(0);
    }
    start(cpu, true, views)
}

/// What a user visual's function is called for: D3DRMUSERVISUAL_CANSEE,
/// and then D3DRMUSERVISUAL_RENDER.
const CAN_SEE: u32 = 0;
const RENDER: u32 = 1;
/// The visual, its argument, the reason, the device and the viewport.
const CALLBACK_ARGUMENTS: usize = 5;

/// The task's steps: the next viewport, and what the function said to each
/// reason.
const BEGIN: u16 = 0;
const ASKED: u16 = 1;
const DRAWN: u16 = 2;

/// The task's variables: its `Drawing`, the user visual it called, by the
/// place of its frame and its own place there, its block, function and
/// argument, whether it clears (Tick), which viewport it is at, and each
/// viewport with its device and the frame that it draws. The task holds
/// the viewports and the devices.
const V_DRAWING: usize = 0;
const V_NODE: usize = 1;
const V_AT: usize = 2;
const V_VISUAL: usize = 3;
const V_TARGET: usize = 4;
const V_CONTEXT: usize = 5;
const V_CLEARS: usize = 6;
const V_NEXT: usize = 7;
const V_VIEWS: usize = 8;

/// Bring in the viewports and their devices before `start` counts them.
fn hold(cpu: &mut Cpu, views: &[(u32, u32)]) {
    for &(at, _) in views {
        viewport::hold(cpu, at);
        let device = viewport::device_of(cpu, at);
        device::hold(cpu, device);
    }
}

fn start(cpu: &mut Cpu, clears: bool, views: Vec<(u32, u32)>) -> Option<u32> {
    task::reach(cpu, 0, CALLBACK_ARGUMENTS);
    hold(cpu, &views);
    if cpu.bus.guest_faulted() {
        return None;
    }
    let mut vars = vec![0; V_VIEWS];
    vars[V_CLEARS] = clears as u32;
    for (at, top) in views {
        let device = viewport::device_of(cpu, at);
        viewport::add(cpu, &[at]);
        device::add(cpu, &[device]);
        vars.extend([at, device, top]);
    }
    task::start(cpu, task::RETAINED_RENDER, vars, 0)
}

/// What a render keeps while the program's function runs.
#[derive(Clone, Debug, Default)]
pub(super) struct Drawing {
    scene: Scene,
    saved: Saved,
}

crate::state_fields!(Drawing { scene, saved });

/// The viewport that the task is at, its device and the frame it draws.
fn target(task: &Task) -> [u32; 3] {
    let from = V_VIEWS + 3 * task.var(V_NEXT) as usize;
    std::array::from_fn(|i| task.var(from + i))
}

/// The task: it draws a scene up to a user visual, calls the program's
/// function for that and goes on after it. Windows takes the frames and
/// their places as they were at the start, but goes through each frame's
/// visuals by their number: after a function that takes one away the next
/// one is left out (changes-win98se.txt in fixtures/probe-d3drm-user).
pub(in crate::win32) fn step(cpu: &mut Cpu, task: &mut Task, answer: u32) -> Next {
    if task.step == BEGIN {
        return begin_view(cpu, task);
    }
    let id = task.var(V_DRAWING);
    // Renders in the function that never came to their end.
    give_up(cpu, id);
    let Some(mut drawing) = scene::state(cpu, |s| s.drawing.remove(&id)) else {
        return next_view(task);
    };
    if let Some(d) = d3d::get(cpu, drawing.scene.view.device) {
        drawing.saved.current = std::mem::take(&mut d.current);
    }
    if task.step == ASKED && answer != 0 {
        lend_current(cpu, &mut drawing);
        scene::state(cpu, |s| s.drawing.insert(id, drawing));
        return call(task, RENDER, DRAWN);
    }
    visual::drop_ref(cpu, task.var(V_VISUAL));
    // An error ends the Render and leaves the device in its scene, but not
    // after a Tick (rest-win98se.txt).
    if task.step == DRAWN && (answer as i32) < 0 {
        drawing.saved.in_scene = task.var(V_CLEARS) == 0;
        end(cpu, &drawing.scene.view, drawing.saved);
        return next_view(task);
    }
    set_up(cpu, &drawing.scene.view);
    let next = (task.var(V_NODE) as usize, task.var(V_AT) as usize + 1);
    go_on(cpu, task, drawing, next)
}

/// Start with the first viewport that the task still has.
fn begin_view(cpu: &mut Cpu, task: &mut Task) -> Next {
    let [at, _, top] = target(task);
    let there = frame::object(cpu, top).is_some();
    let Some(scene) = there.then(|| Scene::of(cpu, at, top)).flatten() else {
        // The function for the viewport before took the frame away.
        cpu.bus.take_access_violation();
        return next_view(task);
    };
    if task.var(V_CLEARS) != 0 {
        scene.clear(cpu, at);
    }
    let id = give_up(cpu, 0);
    // A user visual's function finds the lights in this one.
    if scene::state(cpu, |s| !s.users.is_empty()) {
        viewport::make_immediate(cpu, at, &scene.view);
    }
    let Some(saved) = begin(cpu, at, &scene) else {
        return next_view(task);
    };
    task.set(V_DRAWING, id);
    go_on(cpu, task, Drawing { scene, saved }, (0, 0))
}

/// Draw from the visual at `from` up to the next user visual, and ask that
/// one's function.
fn go_on(cpu: &mut Cpu, task: &mut Task, mut drawing: Drawing, from: (usize, usize)) -> Next {
    let (shown, user) = drawing.scene.next(cpu, from);
    // `render` and `tick` raise the ones that were there at the start.
    cpu.bus.take_access_violation();
    let [at, ..] = target(task);
    drawing.scene.draw(cpu, at, &shown);
    let user = user.and_then(|(node, at, visual)| {
        let function = scene::state(cpu, |s| s.users.get(&visual).copied())?;
        Some((node, at, visual, function))
    });
    let Some((node, at, visual, (target, context))) = user else {
        end(cpu, &drawing.scene.view, drawing.saved);
        return next_view(task);
    };
    for (i, value) in [
        (V_NODE, node as u32),
        (V_AT, at as u32),
        (V_VISUAL, visual),
        (V_TARGET, target),
        (V_CONTEXT, context),
    ] {
        task.set(i, value);
    }
    visual::retain(cpu, visual);
    let view = &drawing.scene.view;
    if let Some(d) = d3d::get(cpu, view.device) {
        d.transforms[1] = drawing.scene.nodes[node].place;
        d.transforms[3] = view.for_program();
    }
    lend_current(cpu, &mut drawing);
    let id = task.var(V_DRAWING);
    scene::state(cpu, |s| s.drawing.insert(id, drawing));
    call(task, CAN_SEE, ASKED)
}

/// Call the function of the task's user visual for `reason`, and go on at
/// `step` after it.
fn call(task: &Task, reason: u32, step: u16) -> Next {
    let [at, device, _] = target(task);
    let args = [task.var(V_VISUAL), task.var(V_CONTEXT), reason, device, at];
    Next::call(task.var(V_TARGET), &args, step)
}

/// Go on with the task's next viewport, or end it.
fn next_view(task: &mut Task) -> Next {
    let next = task.var(V_NEXT) + 1;
    if V_VIEWS + 3 * (next as usize) < task.vars.len() {
        task.set(V_NEXT, next);
        return Next::call(0, &[], BEGIN);
    }
    let held = task.vars.split_off(V_VIEWS);
    // This task gives the devices and the viewports up, and ends the visuals
    // whose last reference went during their function.
    task.kind = task::VIEWPORT_DESTROY;
    let views = held.as_chunks::<3>().0;
    let devices = views.iter().map(|view| view[1]);
    task.vars = devices.chain(views.iter().map(|view| view[0])).collect();
    Next::call(0, &[], 0)
}

/// Give up the renders after number `above` whose tasks are gone, as after
/// an exception in the program's function, so that the program can begin a
/// scene again. The last one goes first, since each has the device as it
/// was before it. A number for the next one's `Drawing`.
fn give_up(cpu: &mut Cpu, above: u32) -> u32 {
    let ids = scene::state(cpu, |s| {
        let ids = s.drawing.range(above + 1..).rev();
        ids.map(|(&id, _)| id).collect::<Vec<_>>()
    });
    let mut free = above + 1;
    for id in ids {
        let runs = task::any_running(cpu, task::RETAINED_RENDER, |vars| {
            vars.get(V_DRAWING) == Some(&id)
        });
        if runs {
            free = free.max(id + 1);
        } else if let Some(gone) = scene::state(cpu, |s| s.drawing.remove(&id)) {
            let (_, viewport) = gone.saved.current;
            if viewport != 0 {
                ddraw::release(cpu, viewport);
            }
            if let Some(d) = d3d::get(cpu, gone.scene.view.device) {
                d.in_scene = gone.saved.in_scene;
            }
        }
    }
    free
}

/// Give the device the viewport that the program made current, while its
/// function runs: a render draws without one. What the function makes
/// current stays so (ticks-win98se.txt in fixtures/probe-d3drm-user).
fn lend_current(cpu: &mut Cpu, drawing: &mut Drawing) {
    name_texture(cpu, drawing.scene.view.device);
    if let Some(d) = d3d::get(cpu, drawing.scene.view.device) {
        d.current = std::mem::take(&mut drawing.saved.current);
    }
}

/// A frame in the scene, and what counts for all its visuals.
#[derive(Clone, Debug, Default)]
struct Node {
    frame: u32,
    place: Matrix,
    /// `material`.
    own: Option<(u32, u32)>,
    /// `tests_depth`.
    depth: bool,
}

crate::state_fields!(Node {
    frame,
    place,
    own,
    depth
});

/// What a viewport draws of a scene, in its order.
#[derive(Clone, Debug, Default)]
struct Scene {
    view: View,
    lamps: Vec<Lamp>,
    nodes: Vec<Node>,
}

crate::state_fields!(Scene { view, lamps, nodes });

impl Scene {
    /// D3DLIGHTSTATE_AMBIENT for the scene's ambient lights: their sum,
    /// with its brightness as the alpha. These weights and the rounding give
    /// each value in lit-win98se.txt (fixtures/probe-d3drm-user).
    fn ambient(&self) -> u32 {
        let mut sum = [0.0f32; 3];
        for lamp in self.lamps.iter().filter(|l| l.kind == AMBIENT) {
            for (sum, color) in sum.iter_mut().zip(*lamp.given) {
                *sum += color;
            }
        }
        let [r, g, b] = sum;
        let brightness = 0.3 * r + 0.59 * g + 0.11 * b;
        [brightness, r, g, b]
            .into_iter()
            .fold(0, |all, v| all << 8 | (256.0 * v).clamp(0.0, 255.0) as u32)
    }

    /// None if a page has to come in first.
    fn of(cpu: &mut Cpu, at: u32, top: u32) -> Option<Scene> {
        // Render brings every place in the scene up to date.
        let root = frame::top(cpu, top);
        let all = tree::<true>(cpu, root);
        for &(node, _) in &all {
            frame::transform::refresh(cpu, node);
        }
        let mut view = viewport::view_of(cpu, at)?;
        view.fog = Fog::of(cpu, top);
        // The lights of the whole scene count, also when only a part of it
        // is drawn, but not those of a frame that is there as a visual.
        let mut lamps = Vec::new();
        let lit = tree::<false>(cpu, root);
        let there = places(cpu, &lit, IDENTITY)?;
        for (&(node, _), place) in lit.iter().zip(&there) {
            for lamp in light::lights_of(cpu, node) {
                let (kind, [color, given]) = light::kind_and_colors(cpu, lamp);
                let cone = light::cone(cpu, lamp);
                let [range, fade @ ..] = light::reach_of(cpu, lamp);
                lamps.push(Lamp {
                    kind,
                    color,
                    position: [place[12], place[13], place[14]],
                    direction: normal([place[8], place[9], place[10]]),
                    cone,
                    fade,
                    range: Since(range),
                    along: Since([place[8], place[9], place[10]]),
                    given: Since(given),
                });
            }
        }
        let above = match frame::above(cpu, top) {
            0 => IDENTITY,
            parent => frame::transform::camera(cpu, parent).0,
        };
        let order = tree::<true>(cpu, top);
        let places = places(cpu, &order, above)?;
        // Only the function of a user visual can add to an empty frame.
        let users = scene::state(cpu, |s| !s.users.is_empty());
        let mut nodes = Vec::new();
        for i in sorted(cpu, &order, &places, &view.view) {
            let ((frame, above), place) = (order[i], places[i]);
            if !users && scene::shows_nothing(cpu, frame) {
                continue;
            }
            let own = material(cpu, &order, frame, above);
            let depth = tests_depth(cpu, &order, frame, above);
            nodes.push(Node {
                frame,
                place,
                own,
                depth,
            });
        }
        (!cpu.bus.guest_faulted()).then_some(Scene { view, lamps, nodes })
    }

    /// The meshes and textures from the visual at `from` (the place of its
    /// frame, and its own there) up to the next user visual, and that one
    /// with its place.
    fn next(
        &self,
        cpu: &mut Cpu,
        from: (usize, usize),
    ) -> (Vec<Shown>, Option<(usize, usize, u32)>) {
        let mut shown = Vec::new();
        let (first, mut at_first) = from;
        for (n, node) in self.nodes.iter().enumerate().skip(first) {
            let from = std::mem::take(&mut at_first);
            // The function can have given the frame up.
            if !scene::has(cpu, node.frame) {
                continue;
            }
            let visuals = scene::visuals(cpu, node.frame);
            for (i, &at) in visuals.iter().enumerate().skip(from) {
                let is_user = |s: &mut scene::State| s.users.contains_key(&at);
                if scene::state(cpu, is_user) {
                    return (shown, Some((n, i, at)));
                }
                self.add(cpu, node, at, &mut shown);
            }
        }
        (shown, None)
    }

    /// Everything but the user visuals.
    fn all(&self, cpu: &mut Cpu) -> Vec<Shown> {
        let mut all = Vec::new();
        let mut from = (0, 0);
        loop {
            let (shown, user) = self.next(cpu, from);
            all.extend(shown);
            let Some((node, at, _)) = user else {
                return all;
            };
            from = (node, at + 1);
        }
    }

    /// Add what the visual `at` of a frame draws.
    fn add(&self, cpu: &mut Cpu, node: &Node, at: u32, all: &mut Vec<Shown>) {
        let &Node {
            place, own, depth, ..
        } = node;
        if scene::state(cpu, |s| s.textures.contains_key(&at)) {
            let surface = texture_surface(cpu, &self.view, at);
            all.push(Shown {
                place,
                color: u32::MAX,
                surface,
                mesh: at,
                group: 0,
                material: None,
                from_frame: false,
                depth,
            });
            return;
        }
        builder::draw_as(cpu, at);
        let groups: Vec<(u32, u32, Option<Material>)> = scene::state(cpu, |s| {
            let groups = s.meshes.get(&at).map(|mesh| mesh.groups.iter());
            let groups = groups.into_iter().flatten();
            let of = |g: &Group| s.materials.get(&*g.material).cloned();
            groups.map(|g| (g.color, g.texture, of(g))).collect()
        });
        for (group, (color, texture, material)) in groups.into_iter().enumerate() {
            let material = material.filter(|_| own.is_none());
            let (color, texture) = own.unwrap_or((color, texture));
            let surface = texture_surface(cpu, &self.view, texture);
            all.push(Shown {
                place,
                color,
                surface,
                mesh: at,
                group,
                material,
                from_frame: own.is_some(),
                depth,
            });
        }
    }

    fn draw(&self, cpu: &mut Cpu, at: u32, shown: &[Shown]) {
        let view = &self.view;
        if shown.is_empty() {
            return;
        }
        if scene::state(cpu, |s| s.drawn.contains_key(&at)) {
            self.note(cpu, at, shown);
        }
        for (state, value) in STATES {
            set_state(cpu, view.device, state, value);
        }
        let clip = leaves_out(cpu, view).then(|| pipeline::multiply(&view.view, &view.projection));
        let seen = seen(cpu, clip.as_ref(), shown);
        for (shown, seen) in shown.iter().zip(seen) {
            if let Some(texture) = scene::state(cpu, |s| s.textures.get(&shown.mesh).cloned()) {
                draw_decal(cpu, view, shown, &texture);
                continue;
            }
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
            if draw_group(cpu, view, seen, &self.lamps, shown, &group) {
                let lit = group.quality & LIGHT_ON != 0;
                if shown.from_frame {
                    group.show_as_frame(lit);
                } else {
                    group.make_ready(lit);
                    *group.shiny |= shown.material.is_some();
                }
            }
            swap(cpu, &mut group);
        }
        // Also after a frame that is drawn without it.
        set_state(cpu, view.device, d3d::RS_ZENABLE, 1);
    }

    /// Keep where the meshes are for the next Tick, which clears there.
    fn note(&self, cpu: &mut Cpu, at: u32, shown: &[Shown]) {
        let clip = pipeline::multiply(&self.view.view, &self.view.projection);
        let whole = self.whole();
        let culls = leaves_out(cpu, &self.view);
        for shown in shown {
            let part = scene::state(cpu, |s| {
                if let Some(texture) = s.textures.get(&shown.mesh) {
                    if shown.surface == 0 {
                        return None;
                    }
                    let ([left, top], [width, height], depth) = decal(&self.view, shown, texture);
                    let corners = [[left, top, depth], [left + width, top - height, depth]];
                    let ends = corners.map(|[x, y, z]| {
                        let [x, y, z] = [x, y, z].map(f32::to_bits);
                        [x, y, z, 0, 0, 0, 0, 0, 0]
                    });
                    if culls && Bounds::of(&ends).hidden(&self.view.projection, &IDENTITY) {
                        return None;
                    }
                    return on_screen(&corners, &self.view.projection, &IDENTITY, whole);
                }
                let mesh = s.meshes.get_mut(&shown.mesh)?;
                let group = mesh.groups.get_mut(shown.group)?;
                if culls && group.bounds().hidden(&clip, &shown.place) {
                    return None;
                }
                let at = |v: &visual::Vertex| [v[0], v[1], v[2]].map(f32::from_bits);
                let corners: Vec<[f32; 3]> = group.vertices.iter().map(at).collect();
                on_screen(&corners, &clip, &shown.place, whole)
            });
            if let Some(part) = part {
                touch(cpu, at, part);
            }
        }
    }

    /// The viewport's part of the target.
    fn whole(&self) -> [i32; 4] {
        let [x, y, w, h] = self.view.area.map(|v| v as i32);
        [x, y, x + w, y + h]
    }

    /// Clear for a Tick where the meshes were that this buffer still shows
    /// (fixtures/probe-d3drm-user, ticks-win98se.txt). Windows doesn't clear
    /// where a user visual drew.
    fn clear(&self, cpu: &mut Cpu, at: u32) {
        let whole = self.whole();
        let rects: Vec<[i32; 4]> = match next_buffer(cpu, at) {
            Some(old) => old.into_iter().filter_map(|r| cut(r, whole)).collect(),
            None => vec![whole],
        };
        let camera = viewport::camera_of(cpu, at);
        let root = frame::top(cpu, camera);
        let color = scene::with(cpu, root, |f| f.background);
        let fill = hal::Fill {
            target: Some(0xff00_0000 | color),
            depth: Some(1.0),
            stencil: None,
        };
        if !rects.is_empty() {
            d3d::lend(cpu, self.view.device, |cpu, d| {
                hal::clear(cpu, d, &rects, fill);
            });
        }
    }
}

/// The part of a rectangle in `whole`.
fn cut(rect: [i32; 4], whole: [i32; 4]) -> Option<[i32; 4]> {
    let part = [
        rect[0].max(whole[0]),
        rect[1].max(whole[1]),
        rect[2].min(whole[2]),
        rect[3].min(whole[3]),
    ];
    (part[0] < part[2] && part[1] < part[3]).then_some(part)
}

/// A frame and all it shows: with `VISUALS`, the frames among its visuals,
/// then the frames under it, and what those show. Each has the index of
/// the one above. A frame can be there more than once, but not under
/// itself.
pub(super) fn tree<const VISUALS: bool>(cpu: &mut Cpu, top: u32) -> Vec<(u32, Option<usize>)> {
    let mut order = vec![(top, None)];
    let mut i = 0;
    while i < order.len() && order.len() < 1 << 16 {
        let node = order[i].0;
        let shown = if VISUALS {
            scene::visual_frames(cpu, node)
        } else {
            Vec::new()
        };
        for child in shown {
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
        for child in frame::children(cpu, node) {
            order.push((child, Some(i)));
        }
        i += 1;
    }
    order
}

/// The place in the scene of each frame of a `tree`, the first of which is
/// under `above`. A frame among another's visuals moves with that one.
pub(super) fn places(
    cpu: &mut Cpu,
    order: &[(u32, Option<usize>)],
    above: Matrix,
) -> Option<Vec<Matrix>> {
    let mut places: Vec<Matrix> = Vec::with_capacity(order.len());
    for &(node, up) in order {
        let above = up.map_or(above, |i| places[i]);
        places.push(frame::transform::under(cpu, node, &above)?);
    }
    Some(places)
}

/// The places in a `tree` of the frames right under each one.
pub(super) fn below(order: &[(u32, Option<usize>)]) -> Vec<Vec<usize>> {
    let mut under = vec![Vec::new(); order.len()];
    for (i, &(_, up)) in order.iter().enumerate() {
        if let Some(up) = up {
            under[up].push(i);
        }
    }
    under
}

/// The order in which the frames of a `tree` draw their visuals: each
/// before the frames that it shows, and all of those before the next one
/// beside it. The frames under one and among its visuals go by the depth of
/// their origins along the camera's axis if its SetSortMode says so: the
/// near ones first (2 and any value past 3) or the far ones (3). Otherwise
/// they keep their order (1), or go by the mode of the frame above (0).
/// Meshes of one frame aren't sorted.
fn sorted(
    cpu: &mut Cpu,
    order: &[(u32, Option<usize>)],
    places: &[Matrix],
    view: &Matrix,
) -> Vec<usize> {
    let mut under = below(order);
    let depth = |i: &usize| {
        let p = &places[*i];
        frame::transform::moved([p[12], p[13], p[14]], view)[2]
    };
    let mut drawn = Vec::with_capacity(order.len());
    let mut pending = vec![(0, 1)];
    while let Some((i, above)) = pending.pop() {
        drawn.push(i);
        let mode = match scene::with(cpu, order[i].0, |f| *f.sort) {
            0 => above,
            mode => mode,
        };
        let mut next = std::mem::take(&mut under[i]);
        match mode {
            1 => {}
            3 => next.sort_by(|a, b| depth(b).total_cmp(&depth(a))),
            _ => next.sort_by(|a, b| depth(a).total_cmp(&depth(b))),
        }
        pending.extend(next.into_iter().rev().map(|i| (i, mode)));
    }
    drawn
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

/// Whether what a frame draws is tested against the depth buffer, as its
/// SetZbufferMode says: yes (1 and any value past 2), no (2), or as for the
/// frame above it (0), which is yes for the one that Render got.
fn tests_depth(
    cpu: &mut Cpu,
    order: &[(u32, Option<usize>)],
    mut node: u32,
    mut above: Option<usize>,
) -> bool {
    loop {
        match (scene::with(cpu, node, |f| *f.depth), above) {
            (0, Some(i)) => (node, above) = order[i],
            (mode, _) => return mode != 2,
        }
    }
}

/// What a render changes on the device and puts back.
#[derive(Clone, Debug, Default)]
pub(super) struct Saved {
    /// The program's own fog mode for vertices, which a scene's fog doesn't
    /// use.
    fog_mode: u32,
    transforms: [Matrix; 3],
    viewport: d3d::Viewport7,
    current: (u32, u32),
    in_scene: bool,
}

crate::state_fields!(Saved {
    fog_mode,
    transforms,
    viewport,
    current,
    in_scene
});

/// The states that a mesh sets besides those of its group (`prepare`), also
/// one that is out of the view. The cull mode and the texture's blend are
/// the program's: a mesh never sets them, with or without a texture
/// (states-win98se.txt and rest-win98se.txt in fixtures/probe-d3drm-user).
const STATES: [(u32, u32); 2] = [(d3d::RS_ZWRITEENABLE, 1), (d3d::RS_ZFUNC, 4)];
const RS_ALPHABLEND: u32 = 27;
const RS_COLORKEY: u32 = 41;

/// D3DRENDERSTATE_FOGCOLOR.
const RS_FOGCOLOR: u32 = 34;

fn set_state(cpu: &mut Cpu, device: u32, state: u32, value: u32) {
    states::set(cpu, device, states::render_change(state, value));
}

fn begin(cpu: &mut Cpu, at: u32, scene: &Scene) -> Option<Saved> {
    let view = &scene.view;
    let d = d3d::get(cpu, view.device)?;
    let saved = Saved {
        fog_mode: d.state(d3d::RS_FOGVERTEXMODE),
        transforms: [d.transforms[1], d.transforms[2], d.transforms[3]],
        viewport: d.viewport,
        current: d.current,
        in_scene: d.in_scene,
    };
    set_state(cpu, view.device, d3d::RS_FOGENABLE, 0);
    // D3DRMTEXTUREQUALITY as D3DTEXTUREFILTER. No mesh sets it: a function
    // can change it for those after it (rest-win98se.txt in
    // fixtures/probe-d3drm-user). That a render starts with it is assumed.
    let filter = view.quality.min(5) + 1;
    set_state(cpu, view.device, d3d::RS_TEXTUREMAG, filter);
    set_state(cpu, view.device, d3d::RS_TEXTUREMIN, filter);
    if matches!(filter, 4 | 6) {
        // MIPLINEAR and LINEARMIPLINEAR filter magnified texels too.
        let linear = states::stage_change(0, d3d::TSS_MAGFILTER, 2);
        states::set(cpu, view.device, linear);
    }
    // Only this mode sets the factors. In the others see-through groups go
    // by those the device has: the program's, those of an earlier mode, or
    // a new device's, which draw them solid (modes-win98se.txt in
    // fixtures/probe-d3drm-builder).
    if view.mode & BLENDEDTRANSPARENCY != 0 {
        set_state(cpu, view.device, d3d::RS_SRCBLEND, 5);
        set_state(cpu, view.device, d3d::RS_DESTBLEND, 6);
    }
    if let Some(fog) = view.fog {
        set_state(cpu, view.device, d3d::RS_FOGENABLE, 1);
        set_state(cpu, view.device, RS_FOGCOLOR, fog.color);
        // The fog is in the vertices. A table that the program chose stays,
        // though, and then the fog goes by its own numbers.
        set_state(cpu, view.device, d3d::RS_FOGVERTEXMODE, pipeline::FOG_NONE);
    }
    // The lights that the program's functions draw with. The light state of
    // the material stays (lit-win98se.txt in fixtures/probe-d3drm-user).
    set_state(cpu, view.device, d3d::RS_AMBIENT, scene.ambient());
    set_up(cpu, view);
    let lights = scene.lamps.iter().filter(|l| l.kind != AMBIENT);
    viewport::renew(cpu, at, view, lights.map(Lamp::immediate));
    Some(saved)
}

/// Give the device the viewport and the matrices that a render draws with:
/// at its start, and after each of the program's functions. What such a
/// function leaves of the fog and the other states counts for the rest of
/// the render, but for those that each mesh sets.
fn set_up(cpu: &mut Cpu, view: &View) {
    let Some(d) = d3d::get(cpu, view.device) else {
        return;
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
    // Without a Direct3D viewport the one above counts. `Saved` has it.
    d.current = (0, 0);
    d.transforms[2] = view.view;
    d.transforms[3] = view.projection;
    d.in_scene = true;
}

/// The last mesh's texture, or none, stays on the device, for the program's
/// functions and after the render (changes-win98se.txt and user-win98se.txt
/// in fixtures/probe-d3drm-user). Give the device's state its handle.
fn name_texture(cpu: &mut Cpu, device: u32) {
    let Some(iface) = d3d::get(cpu, device).map(|d| d.textures[0]) else {
        return;
    };
    let surface = ddraw::this(cpu, iface).map(|(_, id)| id);
    if let Some(d) = d3d::get(cpu, device) {
        let kind = d3d::HANDLE_TEXTURE;
        let handle = surface.map_or(0, |id| d.handle_of(kind, id));
        d.set_state(d3d::RS_TEXTUREHANDLE, handle);
    }
}

fn end(cpu: &mut Cpu, view: &View, saved: Saved) {
    if view.fog.is_some() {
        set_state(cpu, view.device, d3d::RS_FOGVERTEXMODE, saved.fog_mode);
    }
    name_texture(cpu, view.device);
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

/// How much of a group is in the view.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Seen {
    /// Nothing of the box around its whole mesh. It changes no states then,
    /// whatever its quality is, and its vertices aren't made ready
    /// (fixtures/probe-d3drm-builder, keeps-win98se.txt, "outside" and
    /// "readied", and flags-win98se.txt, "both sides"
    /// and "leaning"). That it is a box and no other shape is assumed.
    NoMesh,
    /// Nothing of it, but of its mesh's box. Windows treats it as one in the
    /// view.
    NoGroup,
    Some,
}

/// How much of each group is in the view. `clip` is the way from the scene
/// to the clip space, or none if everything counts as in it.
fn seen(cpu: &mut Cpu, clip: Option<&Matrix>, shown: &[Shown]) -> Vec<Seen> {
    let Some(clip) = clip else {
        return vec![Seen::Some; shown.len()];
    };
    scene::state(cpu, |s| {
        let mut all = Vec::with_capacity(shown.len());
        // A mesh's groups follow each other, from its first one on.
        while let Some(first) = shown.get(all.len()) {
            let rest = &shown[all.len() + 1..];
            let more = rest.iter().take_while(|shown| shown.group != 0).count();
            let Some(mesh) = s.meshes.get_mut(&first.mesh) else {
                all.resize(all.len() + more + 1, Seen::Some);
                continue;
            };
            let place = &first.place;
            let around = mesh.groups.iter_mut().map(Group::bounds);
            let around = around.reduce(|all, one| all.with(&one));
            if around.is_some_and(|around| around.hidden(clip, place)) {
                all.resize(all.len() + more + 1, Seen::NoMesh);
                continue;
            }
            if more == 0 {
                all.push(Seen::Some);
                continue;
            }
            all.extend((0..=more).map(|group| {
                let around = mesh.groups.get_mut(group).map(Group::bounds);
                match around.is_some_and(|around| around.hidden(clip, place)) {
                    true => Seen::NoGroup,
                    false => Seen::Some,
                }
            }));
        }
        all
    })
}

/// Light a group and draw it if it is in the view. True if it counts as
/// drawn.
fn draw_group(
    cpu: &mut Cpu,
    view: &View,
    seen: Seen,
    lamps: &[Lamp],
    shown: &Shown,
    group: &Group,
) -> bool {
    let Shown {
        place,
        color,
        surface,
        ..
    } = shown;
    let color = *color;
    let lit = group.quality & LIGHT_ON != 0;
    let base = [16, 8, 0].map(|shift| (color >> shift & 0xff) as f32);
    let material = shown.material.as_ref().filter(|_| lit);
    let order = triangles(group);
    if order.is_empty() {
        return false;
    }
    let look = Look {
        surface: *surface,
        blends: *surface != 0 || color >> 24 != 0xff,
        mapping: group.mapping,
        quality: group.quality,
        shiny: Some(shown.material.is_some() || !shown.from_frame && *group.shiny),
        specular: material.is_some() || view.fog.is_some() || !shown.from_frame && group.odd(lit),
        depth: shown.depth,
    };
    // The ToadForce draws the points and lines of a vertex half a pixel
    // outside the view.
    let solid = !matches!(group.quality & FILL, 0 | 0x40);
    if seen == Seen::NoMesh || seen == Seen::NoGroup && solid {
        // One in a mesh that is in the view counts for GetTrianglesDrawn.
        let there = seen == Seen::NoGroup;
        count(cpu, view, group.vertices.len(), order.len() / 3, there);
        if seen == Seen::NoGroup {
            prepare(cpu, view, &look);
        }
        return seen == Seen::NoGroup;
    }
    let under = material.and_then(Material::ambient);
    let under = under.map_or(base, |color| color.map(|c| 255.0 * c));
    let glow = material.map_or([0.0; 3], |m| m.emissive.map(glow));
    let origin = [place[12], place[13], place[14]];
    let to_eye = normal(sub(view.eye, origin));
    // As every group is that was lit from the first on.
    let usual = lit && (shown.from_frame || group.takes_light());
    // Without light nothing asks for them.
    let lamps = if lit { lamps } else { &[] };
    let lamps: Vec<Beam> = lamps.iter().map(|l| Beam::of(l, origin, to_eye)).collect();
    let axes = axes(place);
    let specular = look.specular;
    let vertices: Vec<Vertex> = group
        .vertices
        .iter()
        .map(|v| {
            // With a frame's color nothing of an earlier drawing counts.
            let ([own, own_specular], facing) = if usual {
                ([0; 2], Group::normal(v))
            } else if shown.from_frame {
                ([color, 0], Group::normal(v))
            } else {
                (group.unlit_colors(v), group.lit_normal(v))
            };
            let v = v.map(f32::from_bits);
            let at = frame::transform::moved([v[0], v[1], v[2]], place);
            let normal_there = turned(facing, &axes);
            let light = if lit {
                shine(&lamps, at, normal_there, place)
            } else {
                [[0.0; 3]; 2]
            };
            let gloss = material.map(|m| highlight(&lamps, at, normal_there, place, m));
            let mut tex = [[0.0; 4]; 8];
            tex[0] = [v[6], v[7], 0.0, 1.0];
            let [ambient, light] = light;
            let sum: [f32; 3] =
                std::array::from_fn(|i| under[i] * ambient[i] + base[i] * light[i] + glow[i]);
            let whole = sum.map(f32::round);
            // Without light the alpha is the vertex's too, though the
            // group's decides whether it is blended.
            let diffuse = if lit {
                let [r, g, b] = whole.map(channel);
                color & 0xff00_0000 | r << 16 | g << 8 | b
            } else {
                own
            };
            // The two are rounded as one, and added after the texture.
            let gloss = gloss.map(|gloss| {
                let [r, g, b]: [u32; 3] = std::array::from_fn(|i| {
                    let all = (sum[i] + 255.0 * gloss[i]).round();
                    (all - whole[i]).clamp(0.0, 255.0) as u32
                });
                r << 16 | g << 8 | b
            });
            let clear = view.fog.map(|fog| {
                let [_, _, depth] = frame::transform::moved(at, &view.view);
                fog.alpha(depth)
            });
            let gloss = gloss.unwrap_or(if lit { 0 } else { own_specular & 0xff_ffff });
            let specular = specular.then(|| gloss | clear.unwrap_or(0xff00_0000));
            Vertex {
                position: [at[0], at[1], at[2], 1.0],
                diffuse: Some(diffuse),
                specular,
                tex,
                ..Vertex::default()
            }
        })
        .collect();
    send(cpu, view, &vertices, &order, look);
    true
}

/// The part of `whole` on the target that these corners go around, and all
/// of it if one of them has no place there. None without corners.
fn on_screen(
    corners: &[[f32; 3]],
    clip: &Matrix,
    place: &Matrix,
    whole: [i32; 4],
) -> Option<[i32; 4]> {
    let [left, top, right, bottom] = whole.map(|v| v as f32);
    let mut part: Option<[f32; 4]> = None;
    for &at in corners {
        let [px, py, pz] = frame::transform::moved(at, place);
        let [x, y, _, w] = pipeline::transform([px, py, pz, 1.0], clip);
        let x = left + (x / w + 1.0) / 2.0 * (right - left);
        let y = top + (1.0 - y / w) / 2.0 * (bottom - top);
        // Windows clears only a part of a mesh with a corner behind the
        // camera, which this doesn't work out.
        if w <= 1e-6 || !x.is_finite() || !y.is_finite() {
            return Some(whole);
        }
        let [l, t, r, b] = part.unwrap_or([x, y, x, y]);
        part = Some([l.min(x), t.min(y), r.max(x), b.max(y)]);
    }
    // An edge right on a pixel has that pixel, whatever the rounding made
    // of it on the way ("depth" in rest-win98se.txt).
    const NEAR: f32 = 1.0 / 128.0;
    part.map(|[l, t, r, b]| {
        [
            (l - NEAR).clamp(left, right).ceil() as i32,
            (t - NEAR).clamp(top, bottom).ceil() as i32,
            (r + NEAR).clamp(left, right).floor() as i32,
            (b + NEAR).clamp(top, bottom).floor() as i32,
        ]
    })
}

/// The box around vertices.
#[derive(Clone, Copy, Debug)]
pub(super) struct Bounds {
    least: [f32; 3],
    most: [f32; 3],
    /// All coordinates are numbers. The box says nothing otherwise.
    finite: bool,
}

impl Bounds {
    pub fn of(vertices: &[[u32; 9]]) -> Self {
        let mut all = Self {
            least: [f32::INFINITY; 3],
            most: [f32::NEG_INFINITY; 3],
            finite: true,
        };
        for v in vertices {
            let at = [v[0], v[1], v[2]].map(f32::from_bits);
            for (i, c) in at.into_iter().enumerate() {
                all.finite &= c.is_finite();
                all.least[i] = all.least[i].min(c);
                all.most[i] = all.most[i].max(c);
            }
        }
        all
    }

    /// The box around both.
    fn with(&self, other: &Self) -> Self {
        Self {
            least: std::array::from_fn(|i| self.least[i].min(other.least[i])),
            most: std::array::from_fn(|i| self.most[i].max(other.most[i])),
            finite: self.finite && other.finite,
        }
    }

    /// Whether every one of the vertices is outside the same plane of the
    /// view, so that Direct3D would draw none of their triangles. The corners
    /// of the box decide, taken through `clip` as the device takes the
    /// vertices. One counts as outside only by more than what rounding can
    /// move it, which grows with the terms that its coordinates are the sums
    /// of.
    fn hidden(&self, clip: &Matrix, place: &Matrix) -> bool {
        if !self.finite {
            return false;
        }
        let Self { least, most, .. } = self;
        let sizes = clip.map(f32::abs);
        let mut outside = [true; 6];
        for corner in 0..8 {
            let at = std::array::from_fn(|i| match corner >> i & 1 {
                0 => least[i],
                _ => most[i],
            });
            let [px, py, pz] = frame::transform::moved(at, place);
            let [x, y, z, w] = pipeline::transform([px, py, pz, 1.0], clip);
            let terms = pipeline::transform([px.abs(), py.abs(), pz.abs(), 1.0], &sizes);
            let slack = |c: usize| 1e-5 * (terms[c] + terms[3]);
            let inside = [
                (w + x, slack(0)),
                (w - x, slack(0)),
                (w + y, slack(1)),
                (w - y, slack(1)),
                (z, slack(2)),
                (w - z, slack(2)),
            ];
            for (outside, (inside, slack)) in outside.iter_mut().zip(inside) {
                // False for a NaN too.
                *outside &= inside < -slack;
            }
        }
        outside.contains(&true)
    }
}

/// Whether the groups out of the view can be left out. Not when the program
/// asked for the clip status, which wants where each vertex is.
fn leaves_out(cpu: &mut Cpu, view: &View) -> bool {
    d3d::get(cpu, view.device).is_some_and(|d| !d.keeps_clip_status())
}

/// Count a hidden group as the device does a draw that shows nothing: its
/// vertices, on a card that transforms them itself the triangles too, and
/// a change of the target.
fn count(cpu: &mut Cpu, view: &View, vertices: usize, triangles: usize, group: bool) {
    let transforms = d3d::lend(cpu, view.device, |cpu, d| {
        hal::transforms(hal::kind_of(cpu, d))
    });
    let Some(d) = d3d::get(cpu, view.device) else {
        return;
    };
    if transforms == Some(true) {
        d.stats[0] = d.stats[0].wrapping_add(triangles as u32);
    }
    d.stats[4] = d.stats[4].wrapping_add(vertices as u32);
    if group {
        *d.given = d.given.wrapping_add(triangles as u32);
    }
    clip_status::drew(&mut d.clip_status);
    let target = d.target;
    surface::changed(cpu, target);
}

/// How triangles are drawn.
struct Look {
    surface: u32,
    /// Drawn with the device's blending and color keys on, as a group with
    /// a texture or an alpha of less than 1 is, and a decal with a color key.
    blends: bool,
    /// The group's D3DRMMAPPING and quality.
    mapping: u32,
    quality: u32,
    /// The device adds highlights, as it does for a group with a material,
    /// lit or not (`Group::shiny`). A group that lost its light shows it
    /// (`Group::odd`). A decal leaves this as it is.
    shiny: Option<bool>,
    /// The vertices have a specular color, with the fog in its alpha. The
    /// device adds it while its state for that is on.
    specular: bool,
    /// Tested against the depth buffer.
    depth: bool,
}

/// Draw triangles whose vertices are in the space that the device's view
/// matrix takes.
fn send(cpu: &mut Cpu, view: &View, vertices: &[Vertex], order: &[u32], look: Look) {
    prepare(cpu, view, &look);
    if let Some(d) = d3d::get(cpu, view.device) {
        d.transforms[1] = IDENTITY;
    }
    let mut format = pipeline::FVF_XYZ | pipeline::FVF_DIFFUSE | FVF_TEX1;
    if look.specular {
        format |= pipeline::FVF_SPECULAR;
    }
    let Some(layout) = pipeline::Layout::of(format) else {
        return;
    };
    let kind = pipeline::TRIANGLELIST;
    // As DrawPrimitive of an IDirect3DDevice3 does it: a group without
    // perspective correction is cut at the viewport's edges, which
    // shade-win98se.txt ("tilted, mapping 0") has too.
    let _ = draw::draw(cpu, view.device, 3, &layout, kind, vertices, Some(order), 0);
}

/// Give the device the texture and the states of a group.
fn prepare(cpu: &mut Cpu, view: &View, look: &Look) {
    states::set_stage_texture(cpu, view.device, 0, look.surface);
    let fill = match look.quality & FILL {
        0 => 1,
        0x40 => 2,
        _ => 3,
    };
    let shade = if look.quality & SHADE == 0 { 1 } else { 2 };
    for (state, value) in [
        (d3d::RS_TEXTUREPERSPECTIVE, look.mapping >> 2 & 1),
        (d3d::RS_FILLMODE, fill),
        (d3d::RS_SHADEMODE, shade),
        (d3d::RS_WRAPU, look.mapping & 1),
        (d3d::RS_WRAPV, look.mapping >> 1 & 1),
        (RS_ALPHABLEND, u32::from(look.blends)),
        (RS_COLORKEY, u32::from(look.blends)),
        (d3d::RS_ZENABLE, u32::from(look.depth)),
    ] {
        set_state(cpu, view.device, state, value);
    }
    if let Some(on) = look.shiny {
        set_state(cpu, view.device, d3d::RS_SPECULARENABLE, u32::from(on));
    }
}

/// D3DRMRENDERMODE_BLENDEDTRANSPARENCY.
const BLENDEDTRANSPARENCY: u32 = 1;
/// D3DRMMAP_PERSPCORRECT.
const PERSPECTIVE: u32 = 4;

/// A texture among a frame's visuals: a rectangle that faces the camera at
/// the frame's place, without light. The texel of SetDecalOrigin is at that
/// place. SetDecalSize counts in the scene. With SetDecalScale turned off it
/// doesn't count, and the image has its own size in pixels
/// (moving-win98se.txt). The logs have no decal on a turned frame.
fn draw_decal(cpu: &mut Cpu, view: &View, shown: &Shown, texture: &Texture) {
    if shown.surface == 0 {
        return;
    }
    let ([left, top], [width, height], depth) = decal(view, shown, texture);
    // Before the front plane and behind the back one it isn't drawn, and
    // beside the view it is (more-win98se.txt in
    // fixtures/probe-d3drm-device).
    let lens = &view.projection;
    let (z, w) = (depth * lens[10] + lens[14], depth * lens[11] + lens[15]);
    if z < 0.0 || z > w {
        return;
    }
    // One of its own size on the screen is all fog at every depth
    // (rest-win98se.txt).
    let specular = view.fog.map(|fog| match texture.decal_scale {
        0 => 0,
        _ => fog.alpha(depth),
    });
    let corner = |u: f32, v: f32| {
        let mut tex = [[0.0; 4]; 8];
        tex[0] = [u, v, 0.0, 1.0];
        Vertex {
            position: [left + u * width, top - v * height, depth, 1.0],
            diffuse: Some(u32::MAX),
            specular,
            tex,
            ..Vertex::default()
        }
    };
    let vertices = [(0., 0.), (1., 0.), (1., 1.), (0., 1.)].map(|(u, v)| corner(u, v));
    let set_view = |cpu: &mut Cpu, matrix: Matrix| {
        if let Some(d) = d3d::get(cpu, view.device) {
            d.transforms[2] = matrix;
        }
    };
    set_view(cpu, IDENTITY);
    let look = Look {
        surface: shown.surface,
        blends: texture.transparent != 0,
        mapping: PERSPECTIVE,
        quality: visual::GOURAUD,
        shiny: None,
        specular: view.fog.is_some(),
        depth: shown.depth,
    };
    send(cpu, view, &vertices, &[0, 1, 2, 0, 2, 3], look);
    set_view(cpu, view.view);
}

/// Where `draw_decal` draws, as the camera sees it: the upper left corner,
/// the width and the height, and the depth.
fn decal(view: &View, shown: &Shown, texture: &Texture) -> ([f32; 2], [f32; 2], f32) {
    let place = &shown.place;
    let at = frame::transform::moved([place[12], place[13], place[14]], &view.view);
    let lens = &view.projection;
    let [mut width, mut height] = texture.decal_size;
    if texture.decal_scale == 0 {
        let w = at[2] * lens[11] + lens[15];
        [width, height] = texture.size.map(|v| v.max(1) as f32);
        width *= 2.0 * w / (lens[0].abs() * view.area[2] as f32);
        height *= 2.0 * w / (lens[5].abs() * view.area[3] as f32);
    }
    let image = texture.size.map(|v| v.max(1) as f32);
    let origin = texture.decal_origin.map(|v| v as i32 as f32);
    let left = at[0] - origin[0] / image[0] * width;
    let top = at[1] + origin[1] / image[1] * height;
    ([left, top], [width, height], at[2])
}

/// A channel of a lit color from its rounded value, which every one of the
/// logs agrees with.
fn channel(whole: f32) -> u32 {
    whole.min(255.0) as u32
}

/// What a channel of a material's emissive color adds. It is rounded on
/// its own: a half gives 128 (objects-win98se.txt, "emissive").
fn glow(value: f32) -> f32 {
    (255.0 * value).round().clamp(0.0, 255.0)
}

const FVF_TEX1: u32 = 0x100;
#[rustfmt::skip]
pub(super) const IDENTITY: Matrix = [
    1., 0., 0., 0.,
    0., 1., 0., 0.,
    0., 0., 1., 0.,
    0., 0., 0., 1.,
];

/// The vertices of each of a group's faces.
pub(super) fn faces(group: &Group) -> Vec<&[u32]> {
    if group.per_face != 0 {
        let corners = group.data.chunks_exact(group.per_face as usize);
        return corners.collect();
    }
    let mut faces = Vec::new();
    let mut rest = &group.data[..];
    while let Some((&count, data)) = rest.split_first() {
        let (corners, next) = data.split_at(data.len().min(count as usize));
        faces.push(corners);
        rest = next;
    }
    faces
}

/// A group's faces as triangles. Each face is a fan. Those that name a
/// vertex the group doesn't have aren't drawn.
fn triangles(group: &Group) -> Vec<u32> {
    let mut order = Vec::new();
    for corners in faces(group) {
        for i in 2..corners.len() {
            let triangle = [corners[0], corners[i - 1], corners[i]];
            if triangle
                .iter()
                .all(|&v| (v as usize) < group.vertices.len())
            {
                order.extend(triangle);
            }
        }
    }
    order
}

fn dot(a: [f32; 3], b: [f32; 3]) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

fn sub(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    std::array::from_fn(|i| a[i] - b[i])
}

fn normal(v: [f32; 3]) -> [f32; 3] {
    let length = dot(v, v).sqrt();
    if length == 0.0 {
        v
    } else {
        v.map(|c| c / length)
    }
}

/// A frame's axes in the scene, without its scale.
fn axes(place: &Matrix) -> [[f32; 3]; 3] {
    [0, 4, 8].map(|i| normal([place[i], place[i + 1], place[i + 2]]))
}

/// A normal of the frame with these axes in the scene. Its length counts.
fn turned(n: [f32; 3], axes: &[[f32; 3]; 3]) -> [f32; 3] {
    std::array::from_fn(|c| n[0] * axes[0][c] + n[1] * axes[1][c] + n[2] * axes[2][c])
}

/// How much of a spot light is left at an angle of this cosine from its
/// middle: all inside the umbra, nothing outside the penumbra, and less
/// between them in step with the cosine. The angles are across the cone.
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

/// A light as the frame at `origin` has it, the same for each vertex of a
/// group.
struct Beam<'a> {
    lamp: &'a Lamp,
    /// The way from the frame's place to the light.
    to_light: [f32; 3],
    /// Halfway between that and the way to the camera.
    middle: [f32; 3],
    /// Its attenuation can take some of the diffuse light.
    fades: bool,
}

impl Beam<'_> {
    fn of(lamp: &Lamp, origin: [f32; 3], to_eye: [f32; 3]) -> Beam<'_> {
        let to_light = match lamp.kind {
            DIRECTIONAL => lamp.direction.map(|c| -c),
            _ => normal(sub(lamp.position, origin)),
        };
        let middle = normal(std::array::from_fn(|i| to_light[i] + to_eye[i]));
        Beam {
            lamp,
            to_light,
            middle,
            fades: lamp.fades() && lamp.fade != [1.0, 0.0, 0.0],
        }
    }
}

/// How much of each channel the ambient lights give a vertex, and how much
/// the others do. The ambient ones give 1 at most together, the others add
/// up past it: ten point lights turn a group of a tenth of white nearly
/// white (shine-win98se.txt, "diffuse alone"). A parallel point light
/// shines on all of a group the way from the light to its frame's place,
/// and not at all when it is there itself.
fn shine(lamps: &[Beam], at: [f32; 3], normal_there: [f32; 3], place: &Matrix) -> [[f32; 3]; 2] {
    let mut sum = [0.0f32; 3];
    let mut ambient = [0.0f32; 3];
    for beam in lamps {
        let lamp = beam.lamp;
        let sum = match lamp.kind {
            AMBIENT => &mut ambient,
            _ => &mut sum,
        };
        let amount = match lamp.kind {
            AMBIENT => 1.0,
            DIRECTIONAL | PARALLEL_POINT => dot(normal_there, beam.to_light),
            SPOT => {
                let to_light = normal(sub(lamp.position, at));
                dot(normal_there, to_light) * cone(-dot(lamp.direction, to_light), lamp.cone)
            }
            // SetType takes values that aren't types, which light as a
            // point does.
            _ => dot(normal_there, normal(sub(lamp.position, at))),
        };
        let amount = if beam.fades {
            amount * lamp.left(inverse(sub(lamp.position, at), place))
        } else {
            amount
        };
        for (sum, color) in sum.iter_mut().zip(lamp.color) {
            *sum += color * amount.max(0.0);
        }
    }
    [ambient.map(|v| v.min(1.0)), sum]
}

/// The highlight that a material gives a vertex. The two directions, to
/// the light and to the camera, are those from the frame's place, for
/// every vertex of it. A camera at that place has no direction and leaves
/// the light's. Under a light with a place, it also fades with the
/// vertex's distance from the light, as the frame's own axes measure it,
/// and by the light's attenuation as the diffuse light does. This gives
/// each pixel of shine-win98se.txt and fades-win98se.txt. A spot light's
/// cone is a choice: the logs have it only where it is whole.
fn highlight(
    lamps: &[Beam],
    at: [f32; 3],
    normal_there: [f32; 3],
    place: &Matrix,
    material: &Material,
) -> [f32; 3] {
    let mut sum = [0.0f32; 3];
    if material.power <= 0.0 {
        return sum;
    }
    for beam in lamps {
        let lamp = beam.lamp;
        if lamp.kind == AMBIENT {
            continue;
        }
        // One behind the face gives none (cases-win98se.txt, "behind the
        // square"), though the middle can still face it. The logs can't
        // tell the way from the frame's place from the vertex's own.
        if dot(normal_there, beam.to_light) <= 0.0 {
            continue;
        }
        let facing = dot(normal_there, beam.middle);
        if facing <= 0.0 {
            continue;
        }
        let mut amount = facing.powf(material.power);
        if lamp.fades() {
            let away = sub(lamp.position, at);
            let own = inverse(away, place);
            let distance = dot(own, own).sqrt();
            if distance == 0.0 {
                continue;
            }
            amount *= lamp.left(own) / distance;
            if lamp.kind == SPOT {
                amount *= cone(-dot(lamp.direction, normal(away)), lamp.cone);
            }
        }
        for (i, sum) in sum.iter_mut().enumerate() {
            *sum += lamp.color[i] * material.specular[i] * amount;
        }
    }
    sum
}

/// A way in the scene as the frame at `place` measures it: the vector
/// that the frame's turn and scale make `v` of. None is there for a frame
/// that is flat, which gives zeros.
fn inverse(v: [f32; 3], place: &Matrix) -> [f32; 3] {
    let [x, y, z] = [0, 4, 8].map(|i| [place[i], place[i + 1], place[i + 2]]);
    let cross = |a: [f32; 3], b: [f32; 3]| {
        [
            a[1] * b[2] - a[2] * b[1],
            a[2] * b[0] - a[0] * b[2],
            a[0] * b[1] - a[1] * b[0],
        ]
    };
    let volume = dot(x, cross(y, z));
    if volume == 0.0 {
        return [0.0; 3];
    }
    [cross(y, z), cross(z, x), cross(x, y)].map(|axis| dot(v, axis) / volume)
}

/// The DirectDraw texture with the pixels of the texture `at`: its
/// interface, or 0 without one. It is made when the texture is first
/// drawn, and again when the texture quality starts or stops to want
/// mipmaps. Changed gives it new pixels.
fn texture_surface(cpu: &mut Cpu, view: &View, at: u32) -> u32 {
    let Some(texture) = scene::state(cpu, |s| s.textures.get(&at).cloned()) else {
        return 0;
    };
    let kept = *texture.surface;
    let old = ddraw::this(cpu, kept);
    let lost = match old {
        Some((_, id)) => surface::lost(cpu, id),
        None => true,
    };
    let mips = view.quality >= 2;
    let anew = kept == 0 || mips != *texture.mipmapped;
    if !lost && !anew && !*texture.stale {
        return kept;
    }
    // A surface keeps the palette it was made with. One with mipmaps takes
    // the program's, another the one of the last Changed, if there is one.
    let taken = visual::taken_palette(cpu, &texture);
    let colors = match taken {
        _ if !anew => texture.palette.0.clone(),
        Some(colors) if !mips => colors,
        _ => match read_palette(cpu, &texture) {
            Some(colors) => colors,
            None => return 0,
        },
    };
    let Some(picture) = picture(cpu, &texture, &colors) else {
        return 0;
    };
    let [width, height] = picture.sides;
    // The program can have changed the image's size.
    let fits = !lost
        && old.is_some_and(|(_, id)| {
            let s = ddraw::state(cpu).surface(id);
            s.is_some_and(|s| {
                (s.width, s.height, s.format.bits) == (width, height, picture.bits)
            })
        });
    let (interface, id) = match old {
        Some((_, id)) if fits => (kept, id),
        _ => {
            if old.is_some() {
                ddraw::release(cpu, kept);
            }
            let Some(made) = make_surface(cpu, view.device, &picture) else {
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
    let bare = ddraw::state(cpu)
        .surface(id)
        .is_some_and(|s| s.palette == 0);
    if picture.bits == 8
        && (anew || bare)
        && let Some(dd) = d3d::get(cpu, view.device).map(|d| d.ddraw)
    {
        palette::attach_new(cpu, dd, id, &colors);
    }
    // SetDecalTransparency shows with the next pixels.
    if let Some(s) = ddraw::state(cpu).surface_mut(id) {
        s.key_set &= !(1 << surface::KEY_SRC_BLT);
        if let Some(key) = picture.key {
            s.keys[surface::KEY_SRC_BLT] = (key, key);
            s.key_set |= 1 << surface::KEY_SRC_BLT;
        }
    }
    let Some(s) = ddraw::state(cpu).surface(id).cloned() else {
        return 0;
    };
    let row = (picture.bits / 8 * width) as usize;
    for y in 0..height {
        let from = y as usize * row;
        surface::write_bytes(cpu, &s, y * s.pitch, &picture.pixels[from..from + row]);
    }
    surface::changed(cpu, id);
    // The call runs again after a missing page and writes the rest.
    let partly = cpu.bus.guest_faulted();
    if anew {
        visual::take_palette(cpu, &texture, &colors);
    }
    if *texture.given != 0 && !*texture.drawn {
        for _ in 0..DRAWN_REFERENCES {
            ddraw::add_ref(cpu, *texture.given);
        }
    }
    scene::state(cpu, |s| {
        if let Some(t) = s.textures.get_mut(&at) {
            *t.surface = interface;
            *t.drawn = true;
            *t.palette = colors;
            *t.mipmapped = mips;
            *t.size = picture.size;
            *t.stale = partly;
        }
    });
    interface
}

/// The references of a program's surface that a texture made from it holds
/// from its first drawing on, beside the one from its start
/// (surf-win98se.txt, "drawn").
const DRAWN_REFERENCES: u32 = 2;

/// Give back the surfaces of a texture that goes: its own and the one it
/// was made from.
pub(super) fn forget(cpu: &mut Cpu, texture: &Texture) {
    let given = if *texture.drawn {
        1 + DRAWN_REFERENCES
    } else {
        1
    };
    for (at, count) in [(*texture.surface, 1), (*texture.given, given)] {
        for _ in 0..count {
            if ddraw::this(cpu, at).is_some() {
                ddraw::release(cpu, at);
            }
        }
    }
}

fn make_surface(cpu: &mut Cpu, device: u32, picture: &Picture) -> Option<(u32, u32)> {
    let dd = d3d::get(cpu, device)?.ddraw;
    let desc = surface::Desc {
        flags: surface::DDSD_CAPS
            | surface::DDSD_HEIGHT
            | surface::DDSD_WIDTH
            | surface::DDSD_PIXELFORMAT,
        width: picture.sides[0],
        height: picture.sides[1],
        format: surface::rgb_format(picture.bits),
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

/// The surface that a texture was made from, and its id.
fn given(cpu: &mut Cpu, texture: &Texture) -> Option<(u32, Surface)> {
    let (_, id) = ddraw::this(cpu, *texture.given)?;
    Some((id, ddraw::state(cpu).surface(id)?.clone()))
}

/// The palette of a texture's image or surface, or an empty one where the
/// pixels are colors.
pub(super) fn read_palette(cpu: &mut Cpu, texture: &Texture) -> Option<Vec<u32>> {
    if *texture.given != 0 {
        let (id, s) = given(cpu, texture)?;
        let colors = visual::indexed(&s).then(|| palette_argb(cpu, id).to_vec());
        return Some(colors.unwrap_or_default());
    }
    let at = texture.image;
    if !cpu.bus.guest_probe(at, visual::IMAGE_SIZE, false) {
        return None;
    }
    let mut word = |i: u32| cpu.bus.guest_read_32(at + 4 * i);
    let [rgb, count, palette] = [5, 13, 14].map(&mut word);
    if rgb != 0 {
        return Some(Vec::new());
    }
    let count = count.min(256);
    if !cpu.bus.guest_probe(palette, 4 * count as usize, false) {
        return None;
    }
    let colors = (0..count).map(|i| {
        let entry = cpu.bus.guest_read_32(palette + 4 * i);
        (entry & 0xff) << 16 | entry & 0xff00 | entry >> 16 & 0xff
    });
    Some(colors.collect())
}

/// What a texture's surface gets. Pixels with a palette keep it: a color
/// of 128 stays 128 there, and would be 132 in 16 bits
/// (objects-win98se.txt, "textured").
struct Picture {
    /// The size of the program's image, and that of its texture.
    size: [u32; 2],
    sides: [u32; 2],
    /// Bits a pixel: 8 with a palette, else 16.
    bits: u32,
    pixels: Vec<u8>,
    /// The pixel that isn't drawn.
    key: Option<u32>,
}

/// A program's pixels: an image in its memory or a surface.
struct Source {
    size: [u32; 2],
    /// Bits a pixel: 4, or whole bytes.
    bits: u32,
    pitch: u32,
    /// The masks of red, green and blue, or None for a palette.
    masks: Option<[u32; 3]>,
    pixels: Pixels,
}

enum Pixels {
    Memory(u32),
    Surface(Box<Surface>),
}

impl Source {
    fn read(&self, cpu: &mut Cpu, line: u32, row: &mut [u8]) {
        let at = line * self.pitch;
        match &self.pixels {
            Pixels::Memory(buffer) => cpu.bus.guest_read_bytes(buffer + at, row),
            Pixels::Surface(s) => surface::read_bytes(cpu, s, at, row),
        }
    }
}

/// The program's image. None where it isn't there.
fn image(cpu: &mut Cpu, at: u32) -> Option<Source> {
    if !cpu.bus.guest_probe(at, visual::IMAGE_SIZE, false) {
        return None;
    }
    let mut word = |i: u32| cpu.bus.guest_read_32(at + 4 * i);
    let [w, h, depth, rgb, pitch, buffer] = [0, 1, 4, 5, 6, 7].map(&mut word);
    let masks = [9, 10, 11].map(&mut word);
    if w == 0 || h == 0 || w > 4096 || h > 4096 || !matches!(depth, 4 | 8 | 16 | 24 | 32) {
        return None;
    }
    let size = pitch.checked_mul(h)?;
    if !cpu.bus.guest_probe(buffer, size as usize, false) {
        return None;
    }
    Some(Source {
        size: [w, h],
        bits: depth,
        pitch,
        masks: (rgb != 0).then_some(masks),
        pixels: Pixels::Memory(buffer),
    })
}

/// The pixels of a texture, with sides that are a power of two. A surface
/// that isn't a texture's shows nothing of its pixels on Windows. The log
/// can't tell black from not drawn: this draws black.
fn picture(cpu: &mut Cpu, texture: &Texture, colors: &[u32]) -> Option<Picture> {
    let source = if *texture.given == 0 {
        image(cpu, texture.image)?
    } else {
        let (id, s) = given(cpu, texture)?;
        // It has no pixels until the program restores it.
        if surface::lost(cpu, id) {
            return None;
        }
        if s.caps[0] & surface::DDSCAPS_TEXTURE == 0 {
            return Some(Picture {
                size: [s.width, s.height],
                sides: [1, 1],
                bits: 16,
                pixels: vec![0; 2],
                key: None,
            });
        }
        // What a card drew into it goes into its pixels first, and a
        // missing page comes in before anything changes.
        shadow::expose(cpu, id);
        let size = s.size() as usize;
        if s.memory == surface::MEM_SYSTEM && !cpu.bus.guest_probe(s.bits, size, false) {
            return None;
        }
        surface::will_read_rows(cpu, &s, 0, s.pitch, s.height, s.pitch as usize);
        Source {
            size: [s.width, s.height],
            bits: s.format.bits,
            pitch: s.pitch,
            masks: (!visual::indexed(&s)).then_some([s.format.r, s.format.g, s.format.b]),
            pixels: Pixels::Surface(Box::new(s)),
        }
    };
    let [w, h] = source.size;
    let bits = source.bits;
    let line = (w * bits).div_ceil(8);
    let halves = bits == 4 && source.masks.is_none();
    if !(halves || matches!(bits, 8 | 16 | 24 | 32)) || source.pitch < line {
        return None;
    }
    let bytes = (bits / 8) as usize;
    let side = |n: u32| n.next_power_of_two().min(LARGEST);
    let (width, height) = (side(w), side(h));
    let channel = |value: u32, mask: u32| {
        if mask == 0 {
            0
        } else {
            u64::from(value & mask) * 255 / u64::from(mask)
        }
    };
    let clear = (texture.transparent != 0).then(|| rgb565(texture.transparent_color));
    // One entry stands for all those of the color that isn't drawn.
    let shown = |index: usize| rgb565(colors.get(index).copied().unwrap_or(0));
    let clear_index = clear.and_then(|clear| (0..256).find(|&i| shown(i) == clear));
    let indexed = source.masks.is_none();
    let mut pixels = Vec::with_capacity((2 * width * height) as usize);
    let mut row = vec![0; line as usize];
    for y in 0..height {
        source.read(cpu, y * h / height, &mut row);
        for x in 0..width {
            let from = (x * w / width) as usize;
            let mut value = [0; 4];
            if halves {
                // The first pixel is in the low half (changes-win98se.txt
                // in fixtures/probe-d3drm-user, "drawn").
                value[0] = row[from / 2] >> (from % 2 * 4) & 0xf;
            } else {
                value[..bytes].copy_from_slice(&row[from * bytes..][..bytes]);
            }
            let value = u32::from_le_bytes(value);
            let Some(masks) = source.masks else {
                let index = value as usize & 0xff;
                let first = clear_index.filter(|_| Some(shown(index)) == clear);
                pixels.push(first.unwrap_or(index) as u8);
                continue;
            };
            let [r, g, b] = masks.map(|mask| channel(value, mask) as u32);
            pixels.extend(rgb565(r << 16 | g << 8 | b).to_le_bytes());
        }
    }
    let key = if indexed {
        clear_index.map(|i| i as u32)
    } else {
        clear.map(u32::from)
    };
    Some(Picture {
        size: [w, h],
        sides: [width, height],
        bits: if indexed { 8 } else { 16 },
        pixels,
        key,
    })
}

#[cfg(test)]
mod tests {
    use super::super::light::step;
    use super::{Bounds, IDENTITY, Matrix, View, cone};

    /// The Voodoo3 cuts a color to 5, 6 and 5 bits, so its pixels leave
    /// four values at most for green. These are in more-win98se.txt
    /// ("ambient changed", c408), render-win98se.txt ("ambient half",
    /// 8204) and shade-win98se.txt ("spot 0" and "spot 1", with the angle
    /// from the middle in degrees).
    #[test]
    fn lit_colors_land_in_the_steps_of_the_logs() {
        assert_eq!(channel(255.0 * step(0.75)), 192);
        assert_eq!(channel(127.0 * step(0.5)), 64);
        assert_eq!(channel(255.0 * step(0.5)), 128);
        assert_eq!(channel(255.0 * step(1.0)), 255);
        let new = [0.4, 0.5];
        let wide = [0.8, 1.2];
        for (half, angles, green) in [
            (1.1213f32, new, 252),
            (1.2468, new, 248),
            (1.5030, new, 204),
            (1.6325, new, 120),
            (1.7630, new, 28),
            (1.8947, new, 0),
            (1.7630, wide, 244),
            (2.5737, wide, 240),
            (3.2973, wide, 192),
            (3.7598, wide, 136),
        ] {
            let cosine = 10.0 / (100.0 + 2.0 * half * half).sqrt();
            let lit = channel(255.0 * cosine * cone(cosine, angles));
            assert_eq!(lit & !3, green, "{half} {angles:?}");
        }
    }

    /// Squares of half a side `h` at a depth of 10 around `x` and `y`, as the
    /// probe moves them, and what the next Tick cleared (ticks-win98se.txt).
    #[test]
    fn a_tick_clears_the_cells_of_the_log() {
        let mut clip = IDENTITY;
        clip[0] = 2.0;
        clip[5] = 8.0 / 3.0;
        clip[11] = 1.0;
        clip[15] = 0.0;
        let whole = [0, 0, 640, 480];
        let cleared = |h: f32, x, y| {
            let corners = [-h, h].map(|c| [c.to_bits(), c.to_bits(), 0, 0, 0, 0, 0, 0, 0]);
            let place = at(x, y, 10.0);
            if Bounds::of(&corners).hidden(&clip, &place) {
                return None;
            }
            let corners = [[-h, -h, 0.0], [h, h, 0.0]];
            let part = super::on_screen(&corners, &clip, &place, whole)?;
            super::cut(super::cells(part), whole)
        };
        for (h, x, y, to) in [
            (0.05, 0.0, 0.0, [288, 224, 384, 256]),
            (0.5, 0.0, 0.0, [256, 192, 416, 288]),
            (0.8, 0.0, 0.0, [256, 160, 416, 320]),
            (1.0, 0.0, 0.0, [224, 160, 448, 320]),
            (3.0, 0.0, 0.0, [96, 32, 576, 448]),
            (0.5, 0.05, 0.0, [288, 192, 416, 288]),
            (0.5, 0.0, 0.25, [256, 160, 416, 288]),
            (0.5, 0.0, 0.4, [256, 160, 416, 256]),
            (0.5, -2.0, -1.0, [128, 256, 288, 352]),
            (0.5, 4.5, 0.0, [544, 192, 640, 288]),
            (0.5, 0.0, 3.5, [256, 0, 416, 64]),
            // The left edge is at 32, or next to it by the rounding.
            (0.5, -4.0, 0.0, [0, 192, 160, 288]),
        ] {
            assert_eq!(cleared(h, x, y), Some(to), "{h} at {x} {y}");
        }
        assert_eq!(cleared(0.5, 20.0, 0.0), None);

        // Half a square, turned: it goes by the corners that there are, not
        // by the box around them. Then a decal's rectangle (rest-win98se.txt).
        let (sine, cosine) = std::f32::consts::FRAC_PI_4.sin_cos();
        let mut turned = at(0.0, 0.0, 10.0);
        turned[..6].copy_from_slice(&[cosine, sine, 0.0, 0.0, -sine, cosine]);
        let half = [[-1.0, 1.0, 0.0], [1.0, 1.0, 0.0], [1.0, -1.0, 0.0]];
        let part = super::on_screen(&half, &clip, &turned, whole).unwrap();
        assert_eq!(super::cells(part), [224, 128, 448, 256]);
        let decal = [[0.0, 0.0, 0.0], [1.0, -1.0, 0.0]];
        let part = super::on_screen(&decal, &clip, &at(0.0, 0.0, 10.0), whole).unwrap();
        assert_eq!(super::cells(part), [288, 224, 448, 320]);
    }

    /// ForceUpdate's parts in rest-win98se.txt.
    #[test]
    fn a_forced_part_has_the_squares_of_the_log() {
        for (part, to) in [
            ([10, 20, 110, 90], [0, 0, 160, 96]),
            ([200, 200, 256, 256], [192, 192, 288, 256]),
            ([33, 33, 64, 64], [32, 32, 96, 64]),
            ([320, 240, 321, 241], [320, 224, 384, 256]),
            ([600, 440, 640, 480], [576, 416, 640, 480]),
        ] {
            let cleared = super::cut(super::forced(part), [0, 0, 640, 480]);
            assert_eq!(cleared, Some(to), "{part:?}");
        }
    }

    /// SetBufferCount with 2, 3, 2 and 1, as ticks-win98se.txt has it: which
    /// of the Ticks before is cleared, or none for the whole viewport.
    #[test]
    fn buffers_keep_what_they_had_like_windows() {
        let mut drawn = super::Drawn::default();
        let mut ticks = 0;
        let mut tick = |drawn: &mut super::Drawn, count| {
            let old = drawn.go_on(count);
            ticks += 1;
            drawn.buffers[drawn.now as usize] = vec![[ticks; 4]];
            old.map(|old| old[0][0])
        };
        let mut seen = Vec::new();
        for (count, number) in [(2, 7), (3, 7), (2, 3), (1, 2)] {
            (drawn.all, drawn.next) = (true, 0);
            seen.push((0..number).map(|_| tick(&mut drawn, count)).collect::<Vec<_>>());
        }
        let expected = [
            vec![None, None, Some(1), Some(2), Some(3), Some(4), Some(5)],
            vec![None, Some(6), None, Some(8), Some(9), Some(10), Some(11)],
            vec![None, Some(12), Some(15)],
            vec![None, Some(18)],
        ];
        assert_eq!(seen, expected);
    }

    /// A program that draws on without a Tick, or many groups, don't make the
    /// list of what the next one clears longer and longer.
    #[test]
    fn a_ticks_rectangles_stay_few() {
        let mut all = Vec::new();
        for i in 0..1000 {
            super::keep(&mut all, [32 * i, 0, 32 * i + 32, 32]);
            super::keep(&mut all, [32 * i, 0, 32 * i + 32, 32]);
        }
        assert!(all.len() <= super::MOST_RECTS);
        let ends = all.iter().fold([i32::MAX, 0], |e, r| [e[0].min(r[0]), e[1].max(r[2])]);
        assert_eq!(ends, [0, 32000]);
    }

    /// user-win98se.txt has 2.0 for both on a target of 640x480, where a
    /// render's own projection has 2.6667 for y.
    #[test]
    fn a_program_gets_a_projection_with_one_scale() {
        let mut projection = IDENTITY;
        projection[0] = 2.0;
        projection[5] = 8.0 / 3.0;
        let view = View {
            device: 0,
            quality: 0,
            mode: 0,
            area: [0, 0, 640, 480],
            eye: [0.0; 3],
            view: IDENTITY,
            projection,
            fog: None,
        };
        let given = view.for_program();
        assert!((given[5] - 2.0).abs() < 1e-5);
        assert_eq!(given[0], 2.0);
    }

    /// The clip space of a camera at `x` that sees 90 degrees along z, from
    /// 1 to 100.
    fn camera(x: f32) -> Matrix {
        let mut clip = [0.0; 16];
        clip[0] = 1.0;
        clip[5] = 1.0;
        clip[10] = 100.0 / 99.0;
        clip[11] = 1.0;
        clip[12] = -x;
        clip[14] = -100.0 / 99.0;
        clip
    }

    fn at(x: f32, y: f32, z: f32) -> Matrix {
        let mut place = IDENTITY;
        place[12..15].copy_from_slice(&[x, y, z]);
        place
    }

    fn channel(value: f32) -> u32 {
        super::channel(value.round())
    }

    fn hidden(clip: &Matrix, place: &Matrix, vertices: &[[u32; 9]]) -> bool {
        Bounds::of(vertices).hidden(clip, place)
    }

    /// Two vertices, one unit to each side of the frame.
    fn pair() -> [[u32; 9]; 2] {
        [-1f32, 1.0].map(|x| [x.to_bits(), 0, 0, 0, 0, 0, 0, 0, 0])
    }

    // A group left out wrongly would be missing from the picture.
    #[test]
    fn only_a_group_outside_one_plane_is_hidden() {
        let clip = camera(0.0);
        let hides = |x, y, z| hidden(&clip, &at(x, y, z), &pair());
        assert!(!hides(0.0, 0.0, 10.0));
        // One end is in the view, or on its edge.
        assert!(!hides(10.5, 0.0, 10.0));
        assert!(!hides(11.0, 0.0, 10.0));
        assert!(hides(12.0, 0.0, 10.0));
        assert!(hides(-12.0, 0.0, 10.0));
        assert!(hides(0.0, 11.0, 10.0));
        assert!(hides(0.0, -11.0, 10.0));
        assert!(hides(0.0, 0.0, 0.5));
        assert!(hides(0.0, 0.0, -10.0));
        assert!(hides(0.0, 0.0, 101.0));
        // Outside on both sides, with the view between them.
        let wide = pair().map(|mut v| {
            v[0] = (50.0 * f32::from_bits(v[0])).to_bits();
            v
        });
        assert!(!hidden(&clip, &at(0.0, 0.0, 10.0), &wide));
        // From a camera at 40, the frame at the origin is out of the view
        // and the one before it isn't.
        assert!(hidden(&camera(40.0), &at(0.0, 0.0, 10.0), &pair()));
        assert!(!hidden(&camera(40.0), &at(40.0, 0.0, 10.0), &pair()));
    }

    // Far from the scene's origin the sums lose more digits, and could put
    // a vertex near the edge on its other side. There the group has to be
    // drawn.
    #[test]
    fn a_group_that_rounding_could_bring_into_the_view_is_not_hidden() {
        let far = 1e6;
        assert!(!hidden(&camera(far), &at(far + 11.5, 0.0, 10.0), &pair()));
        assert!(hidden(&camera(far), &at(far + 100.0, 0.0, 10.0), &pair()));
    }

    #[test]
    fn a_group_with_a_vertex_that_is_no_number_is_not_hidden() {
        let mut vertices = pair();
        vertices[0][1] = f32::NAN.to_bits();
        assert!(!hidden(&camera(0.0), &at(50.0, 0.0, 10.0), &vertices));
    }
}
