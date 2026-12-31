//! Retained Mode viewport interfaces on Windows 98 SE.
//! See fixtures/probe-d3drm-viewport for creation and lifetime.

use super::scene::View;
use super::{BAD_VALUE, Cpu, D3DRMERR_BADVALUE, E_OUTOFMEMORY, Guid, com, dll_index};
use crate::win32::ddraw::{self, d3d};
use crate::win32::stubs;
use crate::win32::task::{self, Next, Task};

const FIRST: usize = 14;
const VIEWS: u32 = 4;
const REFS: u32 = VIEWS * com::HEADER;
const ROOT: u32 = REFS + 4;
const DEVICE: u32 = ROOT + 4;
const CAMERA: u32 = DEVICE + 4;
const X: u32 = CAMERA + 4;
const Y: u32 = X + 4;
const WIDTH: u32 = Y + 4;
const HEIGHT: u32 = WIDTH + 4;
const NEXT: u32 = HEIGHT + 4;
const APP_DATA: u32 = NEXT + 4;
const SIZE: u32 = APP_DATA + 4;

const VIEW: Guid = Guid::new(
    0xeb16cb02,
    0xd271,
    0x11ce,
    [0xac, 0x48, 0, 0, 0xc0, 0x38, 0x25, 0xa1],
);
const VIEW2: Guid = Guid::new(
    0x4a1b1be6,
    0xbfed,
    0x11d1,
    [0x8e, 0xd8, 0, 0xa0, 0xc9, 0x67, 0xa4, 0x82],
);

fn object(cpu: &mut Cpu, this: u32) -> Option<(usize, u32)> {
    let (vt, _) = com::interface_of(cpu, dll_index(), this)?;
    if !(FIRST..FIRST + VIEWS as usize).contains(&vt) {
        return None;
    }
    let at = this.checked_sub((vt - FIRST) as u32 * com::HEADER)?;
    Some((vt, at))
}

// Front, back and field, in setter order. Like the device settings,
// a separate block keeps the original object size in saved processes.
// All views start with the object's address as their shared id. The
// first setter replaces that id with the block address.
const DEFAULTS: [f32; 3] = [1.0, 100.0, 0.5];
const DISTANCE_SIZE: usize = std::mem::size_of_val(&DEFAULTS);

fn distances(cpu: &mut Cpu, at: u32) -> Option<u32> {
    let id = cpu.bus.guest_read_32(at + 4);
    (id != at && id != 0).then_some(id)
}

pub(super) fn set_distance<const I: usize>(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let Some((_, at)) = object(cpu, args[0]) else {
        return Some(D3DRMERR_BADVALUE);
    };
    if !cpu.bus.guest_probe(at, (VIEWS * com::HEADER) as usize, true) {
        return Some(D3DRMERR_BADVALUE);
    }
    let saved = distances(cpu, at);
    // SetBack checks the current front. SetFront can
    // move past the back. A rejected call keeps all three settings.
    let lower = if I == 1 {
        saved.map_or(DEFAULTS[0], |block| {
            f32::from_bits(cpu.bus.guest_read_32(block))
        })
    } else {
        0.0
    };
    if cpu.bus.guest_faulted() {
        return None;
    }
    // Windows rejects the tested quiet NaN as well as equality.
    if f32::from_bits(args[1]).partial_cmp(&lower) != Some(std::cmp::Ordering::Greater) {
        return Some(BAD_VALUE);
    }
    let block = if let Some(block) = saved {
        block
    } else {
        let Some(block) = crate::win32::with_process(cpu, |p, bus| {
            p.heap.alloc(&mut p.memory, bus, DISTANCE_SIZE as u32)
        }) else {
            return Some(E_OUTOFMEMORY);
        };
        // Finish probing before publishing any pointers: a page fault
        // restarts the entire setter.
        if !cpu.bus.guest_probe(block, DISTANCE_SIZE, true) {
            crate::win32::with_process(cpu, |p, bus| p.heap.free(&p.memory, bus, block));
            return Some(E_OUTOFMEMORY);
        }
        super::write_floats(cpu, block, &DEFAULTS);
        for i in 0..VIEWS {
            cpu.bus.guest_write_32(at + i * com::HEADER + 4, block);
        }
        block
    };
    cpu.bus.guest_write_32(block + 4 * I as u32, args[1]);
    Some(0)
}

pub(super) fn distance<const I: usize>(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let value = match object(cpu, args[0]) {
        Some((_, at)) => distances(cpu, at).map_or(DEFAULTS[I], |block| {
            f32::from_bits(cpu.bus.guest_read_32(block + 4 * I as u32))
        }),
        None => 0.0,
    };
    // A restarted call does not roll back an x87 push.
    if cpu.bus.guest_faulted() {
        return None;
    }
    super::ret_float(cpu, value)
}

fn increment(cpu: &mut Cpu, at: u32) -> u32 {
    let n = cpu.bus.guest_read_32(at + REFS).wrapping_add(1);
    cpu.bus.guest_write_32(at + REFS, n);
    n
}

pub(super) fn add(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let Some((_, at)) = object(cpu, args[0]) else {
        return Some(0);
    };
    Some(increment(cpu, at))
}

fn head() -> u32 {
    stubs::var_address(dll_index(), super::VAR_VIEWPORTS)
}

pub(super) fn create(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let [this, device, camera, x, y, width, height, out] = args[..] else {
        return Some(D3DRMERR_BADVALUE);
    };
    if !com::write_out(cpu, out, 0) {
        return Some(D3DRMERR_BADVALUE);
    }
    let Some(owner) = super::root(cpu, this) else {
        return Some(D3DRMERR_BADVALUE);
    };
    let Some(device) = super::device::base(cpu, device) else {
        return Some(D3DRMERR_BADVALUE);
    };
    let camera = match super::frame::argument(cpu, camera) {
        Ok(camera) => camera,
        Err(error) => return Some(error),
    };
    let w = super::device::width(cpu, &[device])?;
    let h = super::device::height(cpu, &[device])?;
    if x > w || width > w - x || y > h || height > h - y {
        return Some(BAD_VALUE);
    }
    let second = com::interface_of(cpu, dll_index(), this)?.0 == super::VT_D3DRM3;
    let list = head();
    if !cpu.bus.guest_probe(list, 4, true) {
        return Some(D3DRMERR_BADVALUE);
    }
    let next = cpu.bus.guest_read_32(list);
    let Some(at) = com::new_interface(cpu, dll_index(), FIRST, 0, SIZE - com::HEADER) else {
        return Some(E_OUTOFMEMORY);
    };
    if !cpu.bus.guest_probe(at, SIZE as usize, true) {
        com::free_interface(cpu, at);
        return Some(E_OUTOFMEMORY);
    }
    for i in 0..VIEWS {
        let view = at + i * com::HEADER;
        cpu.bus
            .guest_write_32(view, stubs::vtable_address(dll_index(), FIRST + i as usize));
        cpu.bus.guest_write_32(view + 4, at);
    }
    for (field, value) in [
        (REFS, 1),
        (ROOT, owner),
        (DEVICE, device),
        (CAMERA, camera),
        (X, x),
        (Y, y),
        (WIDTH, width),
        (HEIGHT, height),
        (NEXT, next),
        (APP_DATA, 0),
    ] {
        cpu.bus.guest_write_32(at + field, value);
    }
    super::add_ref(cpu, &[owner]);
    super::add_ref(cpu, &[owner]);
    super::frame::add(cpu, &[camera]);
    cpu.bus.guest_write_32(list, at);
    cpu.bus
        .guest_write_32(out, at + u32::from(second) * com::HEADER);
    Some(0)
}

pub(super) fn query(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let Some((_, at)) = object(cpu, args[0]) else {
        return Some(D3DRMERR_BADVALUE);
    };
    let Some(iid) = Guid::read(cpu, args[1]) else {
        return Some(D3DRMERR_BADVALUE);
    };
    let index = match iid {
        VIEW | super::OBJECT => 0,
        VIEW2 => 1,
        super::OBJECT2 => 2,
        com::IID_IUNKNOWN => 3,
        _ => return Some(com::CLASS_E_CLASSNOTAVAILABLE),
    };
    if !com::write_out(cpu, args[2], at + index * com::HEADER) {
        return Some(D3DRMERR_BADVALUE);
    }
    increment(cpu, at);
    Some(0)
}

// Views have weak device links. Check addresses and reject cycles
// while walking the guest's list. Never follow a stale device link
// after its wrapper address has been reused.
fn links(cpu: &mut Cpu) -> Option<Vec<u32>> {
    let mut list = Vec::new();
    let mut seen = std::collections::HashSet::new();
    if !cpu.bus.guest_probe(head(), 4, true) {
        return None;
    }
    let mut node = cpu.bus.guest_read_32(head());
    while node != 0 {
        if !seen.insert(node)
            || !cpu.bus.guest_probe(node, SIZE as usize, true)
            || object(cpu, node) != Some((FIRST, node))
        {
            return None;
        }
        list.push(node);
        node = cpu.bus.guest_read_32(node + NEXT);
    }
    Some(list)
}

pub(super) fn detach(cpu: &mut Cpu, device: u32) -> bool {
    let Some(nodes) = links(cpu) else {
        return false;
    };
    for at in nodes {
        if cpu.bus.guest_read_32(at + DEVICE) == device {
            cpu.bus.guest_write_32(at + DEVICE, 0);
        }
    }
    true
}

// The per-process list lives in guest memory. Existing viewports in
// saved processes retain their original size, with no callbacks.
const CALLBACK_SIZE: usize = 16;

fn callbacks() -> u32 {
    stubs::var_address(dll_index(), super::VAR_CALLBACKS)
}

/// The block of a viewport or a device, whose ends call the functions on
/// the list and go in the same task (`destroy`).
pub(super) fn owner(cpu: &mut Cpu, this: u32) -> Option<u32> {
    match object(cpu, this) {
        Some((_, at)) => Some(at),
        None => super::device::base(cpu, this),
    }
}

pub(super) fn register(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let Some(at) = owner(cpu, args[0]) else {
        return Some(D3DRMERR_BADVALUE);
    };
    let list = callbacks();
    if args[1] == 0 && super::device::base(cpu, at).is_some() {
        return Some(BAD_VALUE);
    }
    if args[1] == 0 || !cpu.bus.guest_probe(list, 4, true) {
        return Some(D3DRMERR_BADVALUE);
    }
    let Some(node) = crate::win32::with_process(cpu, |p, bus| {
        p.heap.alloc(&mut p.memory, bus, CALLBACK_SIZE as u32)
    }) else {
        return Some(E_OUTOFMEMORY);
    };
    if !cpu.bus.guest_probe(node, CALLBACK_SIZE, true) {
        free_callback(cpu, node);
        return Some(E_OUTOFMEMORY);
    }
    let next = cpu.bus.guest_read_32(list);
    cpu.bus.guest_write_32(node, next);
    cpu.bus.guest_write_32(node + 4, at);
    cpu.bus.guest_write_32(node + 8, args[1]);
    cpu.bus.guest_write_32(node + 12, args[2]);
    cpu.bus.guest_write_32(list, node);
    Some(0)
}

fn free_callback(cpu: &mut Cpu, node: u32) {
    crate::win32::with_process(cpu, |p, bus| p.heap.free(&p.memory, bus, node));
}

// Remove either a specific registration or the next notification for
// this viewport or device. Check every link before trusting a guest list.
fn take_callback(
    cpu: &mut Cpu,
    at: u32,
    key: Option<(u32, u32)>,
) -> Result<Option<(u32, u32)>, ()> {
    let mut prev = callbacks();
    let mut seen = std::collections::HashSet::new();
    if !cpu.bus.guest_probe(prev, 4, true) {
        return Err(());
    }
    loop {
        let node = cpu.bus.guest_read_32(prev);
        if node == 0 {
            return Ok(None);
        }
        if !seen.insert(node) || !cpu.bus.guest_probe(node, CALLBACK_SIZE, true) {
            return Err(());
        }
        let pair = (
            cpu.bus.guest_read_32(node + 8),
            cpu.bus.guest_read_32(node + 12),
        );
        if cpu.bus.guest_read_32(node + 4) == at && key.is_none_or(|k| k == pair) {
            let next = cpu.bus.guest_read_32(node);
            cpu.bus.guest_write_32(prev, next);
            free_callback(cpu, node);
            return Ok(Some(pair));
        }
        prev = node;
    }
}

pub(super) fn unregister(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let Some(at) = owner(cpu, args[0]) else {
        return Some(D3DRMERR_BADVALUE);
    };
    if args[1] == 0 && super::device::base(cpu, at).is_some() {
        return Some(BAD_VALUE);
    }
    match take_callback(cpu, at, Some((args[1], args[2]))) {
        Ok(_) => Some(0),
        Err(()) => Some(D3DRMERR_BADVALUE),
    }
}

/// Where a viewport or a device has its count of references.
fn count_at(cpu: &mut Cpu, at: u32) -> u32 {
    match object(cpu, at) {
        Some(_) => at + REFS,
        None => at + super::device::REFS,
    }
}

/// Release of a viewport or a device.
pub(super) fn release(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let Some(at) = owner(cpu, args[0]) else {
        return Some(0);
    };
    let count = count_at(cpu, at);
    let n = cpu.bus.guest_read_32(count).saturating_sub(1);
    if n != 0 {
        cpu.bus.guest_write_32(count, n);
        return Some(n);
    }
    // The guest may release other viewports during a notification.
    // Re-find our list position after all calls have returned.
    if task::current_scratch(cpu, task::VIEWPORT_DESTROY, |_, vars| {
        vars.contains(&at)
    })
    .is_some()
    {
        return Some(0);
    }
    // The task can't go back once it has called one of the functions, so
    // what the end touches is brought in first, with the stack for them.
    task::reach(cpu, 0, 2);
    if !super::scene::reach_all(cpu, &[at]) {
        return None;
    }
    task::start(cpu, task::VIEWPORT_DESTROY, vec![at], 0)
}

/// Give a reference of each of these viewports and devices up, as an array
/// that goes does. The task takes those that go one after the other.
pub(super) fn release_all(cpu: &mut Cpu, items: &[u32]) -> Option<u32> {
    let mut last = Vec::new();
    for &at in items {
        let count = count_at(cpu, at);
        let n = cpu.bus.guest_read_32(count).saturating_sub(1);
        if n != 0 {
            cpu.bus.guest_write_32(count, n);
        } else if task::current_scratch(cpu, task::VIEWPORT_DESTROY, |_, vars| {
            vars.contains(&at)
        })
        .is_none()
        {
            last.push(at);
        }
    }
    if last.is_empty() {
        // The array can have held the last references of meshes and faces.
        return super::visual::settle(cpu, 0);
    }
    task::start(cpu, task::VIEWPORT_DESTROY, last, 0)
}

/// Bring a viewport in before it is counted. False if it is none.
pub(super) fn hold(cpu: &mut Cpu, at: u32) -> bool {
    object(cpu, at) == Some((FIRST, at)) && {
        cpu.bus.guest_probe(at, SIZE as usize, true);
        true
    }
}

/// Bring in the list of viewports.
pub(super) fn reach_links(cpu: &mut Cpu) {
    let _ = links(cpu);
}

/// Bring in what the last release of a viewport touches, but for its
/// camera, which others can hold too (`scene::reach_all`).
pub(super) fn reach(cpu: &mut Cpu, at: u32) {
    if !hold(cpu, at) || !cpu.bus.guest_probe(at, SIZE as usize, true) {
        return;
    }
    reach_links(cpu);
    reach_callbacks(cpu);
    let owner = cpu.bus.guest_read_32(at + ROOT);
    super::reach(cpu, owner);
}

/// Bring in the list of the functions for the ends of viewports and
/// devices.
pub(super) fn reach_callbacks(cpu: &mut Cpu) {
    let mut seen = std::collections::HashSet::new();
    let mut node = callbacks();
    while cpu.bus.guest_probe(node, 4, true) {
        node = cpu.bus.guest_read_32(node);
        if node == 0 || !seen.insert(node) {
            break;
        }
        cpu.bus.guest_probe(node, CALLBACK_SIZE, true);
    }
}

/// The viewports of a device, the oldest first.
pub(super) fn of_device(cpu: &mut Cpu, device: u32) -> Option<Vec<u32>> {
    let mut list = links(cpu)?;
    list.retain(|&at| cpu.bus.guest_read_32(at + DEVICE) == device);
    list.reverse();
    Some(list)
}

pub(in crate::win32) fn destroy(cpu: &mut Cpu, task: &mut Task, _: u32) -> Next {
    let at = task.var(0);
    if task.step == 0 {
        // The callback of one before it can have taken a reference.
        let count = count_at(cpu, at);
        let n = cpu.bus.guest_read_32(count).saturating_sub(1);
        if n != 0 {
            cpu.bus.guest_write_32(count, n);
            // This is an array's release, whose own count is 0.
            return after(cpu, task, 0);
        }
    }
    // Windows 98 SE passes the original Object (Viewport1) to the
    // cdecl callback even for final Release through Viewport2.
    match take_callback(cpu, at, None) {
        Ok(Some((target, arg))) => return Next::call(target, &[at, arg], 1),
        Err(()) => return after(cpu, task, D3DRMERR_BADVALUE),
        Ok(None) => {}
    }
    if super::device::base(cpu, at).is_some() {
        let result = super::device::finish(cpu, at);
        return after(cpu, task, result);
    }
    let Some(nodes) = links(cpu) else {
        return after(cpu, task, D3DRMERR_BADVALUE);
    };
    let Some(i) = nodes.iter().position(|&n| n == at) else {
        return after(cpu, task, D3DRMERR_BADVALUE);
    };
    let prev = if i == 0 { head() } else { nodes[i - 1] + NEXT };
    let next = cpu.bus.guest_read_32(at + NEXT);
    let owner = cpu.bus.guest_read_32(at + ROOT);
    let camera = cpu.bus.guest_read_32(at + CAMERA);
    let block = distances(cpu, at);
    cpu.bus.guest_write_32(prev, next);
    super::frame::release(cpu, &[camera]);
    super::release(cpu, &[owner]);
    super::release(cpu, &[owner]);
    if let Some(block) = block {
        crate::win32::with_process(cpu, |p, bus| p.heap.free(&p.memory, bus, block));
    }
    super::scene::state(cpu, |s| {
        s.views.remove(&at);
        s.drawn.remove(&at);
    });
    drop_immediate(cpu, at);
    super::names::forget(cpu, at);
    for i in 1..VIEWS {
        cpu.bus.guest_write_32(at + i * com::HEADER, 0);
    }
    com::free_interface(cpu, at);
    after(cpu, task, 0)
}

/// Go on after the end of the task's first one: with the next one, then
/// with what went with the cameras' frames, in the task for it.
fn after(cpu: &mut Cpu, task: &mut Task, result: u32) -> Next {
    if task.vars.len() > 1 {
        task.vars.remove(0);
        return Next::call(0, &[], 0);
    }
    let leaving = super::visual::take_leaving(cpu);
    if leaving.is_empty() {
        return Next::Done(result);
    }
    task.kind = task::RETAINED_DESTROY;
    task.vars = std::iter::once(result).chain(leaving).collect();
    Next::call(0, &[], 0)
}

fn relation(cpu: &mut Cpu, args: &[u32], field: u32) -> Option<u32> {
    let Some((vt, at)) = object(cpu, args[0]) else {
        return Some(D3DRMERR_BADVALUE);
    };
    if args[1] == 0 {
        return Some(BAD_VALUE);
    }
    let base = cpu.bus.guest_read_32(at + field);
    let ptr = if vt == FIRST + 1 && base != 0 {
        base + 2 * com::HEADER
    } else {
        base
    };
    if !com::write_out(cpu, args[1], ptr) {
        return Some(D3DRMERR_BADVALUE);
    }
    if base != 0 {
        if field == DEVICE {
            super::device::add(cpu, &[ptr]);
        } else {
            super::frame::add(cpu, &[ptr]);
        }
    }
    Some(0)
}

pub(super) fn device(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    relation(cpu, args, DEVICE)
}
pub(super) fn camera(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    relation(cpu, args, CAMERA)
}

fn read(cpu: &mut Cpu, this: u32, field: u32) -> Option<u32> {
    let Some((_, at)) = object(cpu, this) else {
        return Some(0);
    };
    Some(cpu.bus.guest_read_32(at + field))
}

pub(super) fn set_app_data(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let Some((_, at)) = object(cpu, args[0]) else {
        return Some(D3DRMERR_BADVALUE);
    };
    cpu.bus.guest_write_32(at + APP_DATA, args[1]);
    Some(0)
}

pub(super) fn app_data(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    read(cpu, args[0], APP_DATA)
}

pub(super) fn x(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    read(cpu, args[0], X)
}
pub(super) fn y(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    read(cpu, args[0], Y)
}
pub(super) fn width(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    read(cpu, args[0], WIDTH)
}
pub(super) fn height(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    read(cpu, args[0], HEIGHT)
}
pub(super) fn uniform(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let Some((_, at)) = object(cpu, args[0]) else {
        return Some(0);
    };
    Some(view(cpu, at).uniform)
}
pub(super) fn projection(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let Some((_, at)) = object(cpu, args[0]) else {
        return Some(0);
    };
    Some(view(cpu, at).projection)
}

fn view(cpu: &mut Cpu, at: u32) -> View {
    super::scene::state(cpu, |s| s.views.get(&at).cloned()).unwrap_or_default()
}

/// SetUniformScaling and SetProjection take any value and give it back.
pub(super) fn set_uniform(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let Some((_, at)) = object(cpu, args[0]) else {
        return Some(D3DRMERR_BADVALUE);
    };
    super::scene::state(cpu, |s| s.views.entry(at).or_default().uniform = args[1]);
    Some(0)
}

pub(super) fn set_projection(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let Some((_, at)) = object(cpu, args[0]) else {
        return Some(D3DRMERR_BADVALUE);
    };
    super::scene::state(cpu, |s| s.views.entry(at).or_default().projection = args[1]);
    Some(0)
}

/// SetCamera(frame). The viewport holds a reference to its camera.
pub(super) fn set_camera(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let Some((_, at)) = object(cpu, args[0]) else {
        return Some(D3DRMERR_BADVALUE);
    };
    let camera = match super::frame::argument(cpu, args[1]) {
        Ok(camera) => camera,
        Err(error) => return Some(error),
    };
    let old = cpu.bus.guest_read_32(at + CAMERA);
    if !super::frame::hold(cpu, camera) || !super::frame::reach(cpu, &[old]) {
        return None;
    }
    super::frame::increment(cpu, camera);
    cpu.bus.guest_write_32(at + CAMERA, camera);
    super::frame::release(cpu, &[old]);
    super::visual::settle(cpu, 0)
}

/// Configure(x, y, width, height): the part of the device's target that
/// the viewport draws in.
pub(super) fn configure(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let Some((_, at)) = object(cpu, args[0]) else {
        return Some(D3DRMERR_BADVALUE);
    };
    let [_, x, y, width, height] = args[..] else {
        return Some(D3DRMERR_BADVALUE);
    };
    let device = cpu.bus.guest_read_32(at + DEVICE);
    // The device wrapper can go before its viewports.
    if super::device::base(cpu, device).is_none() {
        return Some(BAD_VALUE);
    }
    let w = super::device::width(cpu, &[device])?;
    let h = super::device::height(cpu, &[device])?;
    if x > w || width > w - x || y > h || height > h - y {
        return Some(BAD_VALUE);
    }
    for (field, value) in [(X, x), (Y, y), (WIDTH, width), (HEIGHT, height)] {
        cpu.bus.guest_write_32(at + field, value);
    }
    super::render::clear_all(cpu, at);
    Some(0)
}

/// ForceUpdate(x1, y1, x2, y2): the next Tick clears that part too.
pub(super) fn force_update(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let Some((_, at)) = object(cpu, args[0]) else {
        return Some(D3DRMERR_BADVALUE);
    };
    let [_, x1, y1, x2, y2] = args[..] else {
        return Some(D3DRMERR_BADVALUE);
    };
    let device = cpu.bus.guest_read_32(at + DEVICE);
    let w = super::device::width(cpu, &[device])?;
    let h = super::device::height(cpu, &[device])?;
    if x1 > x2 || y1 > y2 || x2 > w || y2 > h {
        return Some(BAD_VALUE);
    }
    super::render::touch_next(cpu, at, [x1, y1, x2, y2].map(|v| v as i32));
    Some(0)
}

/// How a viewport projects what its camera sees.
pub(super) struct Lens {
    /// The middle of the viewport on the target.
    pub center: [f64; 2],
    /// Pixels per unit: at a distance of 1 with a perspective, else at
    /// any.
    pub scale: [f64; 2],
    pub front: f64,
    pub back: f64,
    pub perspective: bool,
    /// The type is one of D3DRMPROJECTIONTYPE's.
    pub known: bool,
}

// D3DRMPROJECTIONTYPE. The right-handed ones mirror x.
const ORTHOGRAPHIC: u32 = 1;
const RIGHT_HAND_PERSPECTIVE: u32 = 2;
const RIGHT_HAND_ORTHOGRAPHIC: u32 = 3;

pub(super) fn lens(cpu: &mut Cpu, at: u32) -> Lens {
    let [x, y, w, h] =
        [X, Y, WIDTH, HEIGHT].map(|field| f64::from(cpu.bus.guest_read_32(at + field)));
    let mut set = DEFAULTS;
    if let Some(block) = distances(cpu, at) {
        for (i, value) in set.iter_mut().enumerate() {
            *value = f32::from_bits(cpu.bus.guest_read_32(block + 4 * i as u32));
        }
    }
    let [front, back, field] = set.map(f64::from);
    let view = view(cpu, at);
    let perspective = !matches!(view.projection, ORTHOGRAPHIC | RIGHT_HAND_ORTHOGRAPHIC);
    let unit = if perspective {
        front / field
    } else {
        1.0 / field
    };
    let half = if view.uniform != 0 {
        [w.max(h) / 2.0; 2]
    } else {
        [w / 2.0, h / 2.0]
    };
    let right = matches!(
        view.projection,
        RIGHT_HAND_PERSPECTIVE | RIGHT_HAND_ORTHOGRAPHIC
    );
    Lens {
        center: [x + w / 2.0, y + h / 2.0],
        scale: [half[0] * if right { -unit } else { unit }, -half[1] * unit],
        front,
        back,
        perspective,
        known: view.projection <= RIGHT_HAND_ORTHOGRAPHIC,
    }
}

/// The viewport's block, if `this` is one of its interfaces.
pub(super) fn block(cpu: &mut Cpu, this: u32) -> Option<u32> {
    object(cpu, this).map(|(_, at)| at)
}

/// The device of a viewport.
pub(super) fn device_of(cpu: &mut Cpu, at: u32) -> u32 {
    cpu.bus.guest_read_32(at + DEVICE)
}

/// GetDirect3DViewport(out): the immediate mode viewport with the same part
/// of the target, for the program's own drawing. It is made the first time
/// that one is asked for, and stays with the device. What the program sets
/// in it counts until the next Render (`renew`).
pub(super) fn immediate(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let Some((_, at)) = object(cpu, args[0]) else {
        return Some(D3DRMERR_BADVALUE);
    };
    if !com::write_out(cpu, args[1], 0) {
        return Some(BAD_VALUE);
    }
    let Some(view) = view_of(cpu, at) else {
        return Some(BAD_VALUE);
    };
    // The call runs again after a missing page.
    if cpu.bus.guest_faulted() {
        return None;
    }
    let made = make_immediate(cpu, at, &view);
    Some(ddraw::give(cpu, made, ddraw::V_VIEWPORT1, args[1]))
}

/// The immediate mode viewport of `at`, which is made if there is none on
/// its device.
pub(super) fn make_immediate(cpu: &mut Cpu, at: u32, view: &super::render::View) -> u32 {
    let old = super::scene::state(cpu, |s| s.immediate.get(&at).copied());
    if let Some(old) = old.filter(|&old| d3d::viewport::is_on(cpu, old, view.device)) {
        return old;
    }
    drop_immediate(cpu, at);
    let made = d3d::viewport::add_to(cpu, view.device);
    d3d::viewport::set_area(cpu, made, view.area, view.most());
    // The reference keeps its id from another object.
    let held = ddraw::iface(cpu, made, ddraw::V_VIEWPORT1);
    ddraw::add_ref(cpu, held);
    super::scene::state(cpu, |s| s.immediate.insert(at, made));
    made
}

/// Take the immediate mode viewport of `at` from its device and give it up.
fn drop_immediate(cpu: &mut Cpu, at: u32) {
    if let Some(made) = super::scene::state(cpu, |s| s.immediate.remove(&at)) {
        let device = d3d::viewport::device(cpu, made);
        d3d::viewport::take_from_device(cpu, made, device);
        let held = ddraw::iface(cpu, made, ddraw::V_VIEWPORT1);
        ddraw::release(cpu, held);
    }
}

/// A Render of the viewport `at` brings its immediate mode viewport up to
/// date, with the scene's `lights` as D3DLIGHTs without their size.
pub(super) fn renew(
    cpu: &mut Cpu,
    at: u32,
    view: &super::render::View,
    lights: impl Iterator<Item = [u32; 18]>,
) {
    let made = super::scene::state(cpu, |s| s.immediate.get(&at).copied());
    if let Some(made) = made.filter(|&made| d3d::viewport::is_on(cpu, made, view.device)) {
        d3d::viewport::set_area(cpu, made, view.area, view.most());
        let lights: Vec<_> = lights.collect();
        d3d::viewport::set_lights(cpu, made, &lights);
    }
}

/// The block of a viewport's camera.
pub(super) fn camera_of(cpu: &mut Cpu, at: u32) -> u32 {
    cpu.bus.guest_read_32(at + CAMERA)
}

/// How a render sees the scene, or None without a device.
pub(super) fn view_of(cpu: &mut Cpu, at: u32) -> Option<super::render::View> {
    let wrapper = cpu.bus.guest_read_32(at + DEVICE);
    let wrapper = super::device::base(cpu, wrapper)?;
    let device = super::device::immediate_id(cpu, wrapper)?;
    let quality = super::device::texture_quality(cpu, &[wrapper])?;
    let mode = super::device::render_mode(cpu, &[wrapper])?;
    let area = [X, Y, WIDTH, HEIGHT].map(|field| cpu.bus.guest_read_32(at + field));
    let camera = cpu.bus.guest_read_32(at + CAMERA);
    let (place, view) = super::frame::transform::camera(cpu, camera);
    let lens = lens(cpu, at);
    let mut projection = [0.0f64; 16];
    projection[0] = lens.scale[0] * 2.0 / f64::from(area[2].max(1));
    projection[5] = lens.scale[1] * -2.0 / f64::from(area[3].max(1));
    projection[10] = 1.0 / (lens.back - lens.front);
    if lens.perspective {
        projection[10] *= lens.back;
        projection[11] = 1.0;
    } else {
        projection[15] = 1.0;
    }
    projection[14] = -lens.front * projection[10];
    Some(super::render::View {
        device,
        quality,
        mode,
        area,
        eye: [place[12], place[13], place[14]],
        view,
        projection: projection.map(|v| v as f32),
        fog: None,
    })
}

/// Transform(dst, src): a point of the scene to the target's pixels, a
/// D3DRMVECTOR4D that isn't divided by its w yet.
pub(super) fn transform(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let Some((_, at)) = object(cpu, args[0]) else {
        return Some(D3DRMERR_BADVALUE);
    };
    if !cpu.bus.guest_probe(args[2], 12, false) || !cpu.bus.guest_probe(args[1], 16, true) {
        return Some(D3DRMERR_BADVALUE);
    }
    let point = super::read_floats(cpu, args[2])?;
    let camera = cpu.bus.guest_read_32(at + CAMERA);
    let (_, back) = super::frame::transform::camera(cpu, camera);
    let [x, y, z] = super::frame::transform::moved(point, &back).map(f64::from);
    let lens = lens(cpu, at);
    let depth = 1.0 / (lens.back - lens.front);
    let (w, depth) = if lens.perspective {
        (z, depth * lens.back)
    } else {
        (1.0, depth)
    };
    if !lens.known {
        // Windows gives no numbers for type 4 and meaningless ones for
        // -1, both with a w of 1.
        super::write_floats(cpu, args[1], &[f32::NAN, f32::NAN, f32::NAN, 1.0]);
        return Some(0);
    }
    let to = [
        x * lens.scale[0] + w * lens.center[0],
        y * lens.scale[1] + w * lens.center[1],
        (z - lens.front) * depth,
        w,
    ];
    super::write_floats(cpu, args[1], &to.map(|v| v as f32));
    Some(0)
}

/// InverseTransform(dst, src): from a D3DRMVECTOR4D of the target's
/// pixels to the scene.
pub(super) fn inverse_transform(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let Some((_, at)) = object(cpu, args[0]) else {
        return Some(D3DRMERR_BADVALUE);
    };
    if !cpu.bus.guest_probe(args[2], 16, false) || !cpu.bus.guest_probe(args[1], 12, true) {
        return Some(D3DRMERR_BADVALUE);
    }
    let [x, y, z, w]: [f32; 4] = super::read_floats(cpu, args[2])?;
    let point = [x, y, z].map(|v| f64::from(v) / f64::from(w));
    let [x, y, z] = point;
    let lens = lens(cpu, at);
    let range = lens.back - lens.front;
    let (z, w) = if lens.perspective {
        let z = lens.front * lens.back / (lens.back - z * range);
        (z, z)
    } else {
        (lens.front + z * range, 1.0)
    };
    let seen = if lens.known {
        [
            (x - lens.center[0]) / lens.scale[0] * w,
            (y - lens.center[1]) / lens.scale[1] * w,
            z,
        ]
    } else {
        point
    };
    let camera = cpu.bus.guest_read_32(at + CAMERA);
    let (place, _) = super::frame::transform::camera(cpu, camera);
    let to = super::frame::transform::moved(seen.map(|v| v as f32), &place);
    super::write_floats(cpu, args[1], &to);
    Some(0)
}
