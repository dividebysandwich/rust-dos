//! Retained Mode viewport interfaces on Windows 98 SE.
//! See fixtures/probe-d3drm-viewport for creation and lifetime.

use super::{Cpu, D3DRMERR_BADVALUE, E_OUTOFMEMORY, Guid, com, dll_index};
use crate::win32::stubs;
use crate::win32::task::{self, Next, Task};

// SDK d3drm.h: BADVALUE is 790. The older shared constant above
// contains 781 (BADOBJECT), used for the existing object failures.
const VIEWPORT_BAD_VALUE: u32 = 0x8876_0316;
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
        return Some(VIEWPORT_BAD_VALUE);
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
    let Some((_, camera)) = super::frame::object(cpu, camera) else {
        return Some(D3DRMERR_BADVALUE);
    };
    let w = super::device::width(cpu, &[device])?;
    let h = super::device::height(cpu, &[device])?;
    if x > w || width > w - x || y > h || height > h - y {
        return Some(VIEWPORT_BAD_VALUE);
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

pub(super) fn register(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let Some((_, at)) = object(cpu, args[0]) else {
        return Some(D3DRMERR_BADVALUE);
    };
    let list = callbacks();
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
// this viewport. Check every link before trusting a guest list.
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
    let Some((_, at)) = object(cpu, args[0]) else {
        return Some(D3DRMERR_BADVALUE);
    };
    match take_callback(cpu, at, Some((args[1], args[2]))) {
        Ok(_) => Some(0),
        Err(()) => Some(D3DRMERR_BADVALUE),
    }
}

pub(super) fn release(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let Some((_, at)) = object(cpu, args[0]) else {
        return Some(0);
    };
    let n = cpu.bus.guest_read_32(at + REFS).saturating_sub(1);
    if n != 0 {
        cpu.bus.guest_write_32(at + REFS, n);
        return Some(n);
    }
    // The guest may release other viewports during a notification.
    // Re-find our list position after all calls have returned.
    if task::current_scratch(cpu, task::VIEWPORT_DESTROY, |_, vars| {
        vars.first() == Some(&at)
    })
    .is_some()
    {
        return Some(0);
    }
    task::start(cpu, task::VIEWPORT_DESTROY, vec![at], 0)
}

pub(in crate::win32) fn destroy(cpu: &mut Cpu, task: &mut Task, _: u32) -> Next {
    let at = task.var(0);
    // Windows 98 SE passes the original Object (Viewport1) to the
    // cdecl callback even for final Release through Viewport2.
    match take_callback(cpu, at, None) {
        Ok(Some((target, arg))) => return Next::call(target, &[at, arg], 1),
        Err(()) => return Next::Done(D3DRMERR_BADVALUE),
        Ok(None) => {}
    }
    let Some(nodes) = links(cpu) else {
        return Next::Done(D3DRMERR_BADVALUE);
    };
    let Some(i) = nodes.iter().position(|&n| n == at) else {
        return Next::Done(D3DRMERR_BADVALUE);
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
    for i in 1..VIEWS {
        cpu.bus.guest_write_32(at + i * com::HEADER, 0);
    }
    com::free_interface(cpu, at);
    Next::Done(0)
}

fn relation(cpu: &mut Cpu, args: &[u32], field: u32) -> Option<u32> {
    let Some((vt, at)) = object(cpu, args[0]) else {
        return Some(D3DRMERR_BADVALUE);
    };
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
pub(super) fn uniform(_: &mut Cpu, _: &[u32]) -> Option<u32> {
    Some(1)
}
pub(super) fn projection(_: &mut Cpu, _: &[u32]) -> Option<u32> {
    Some(0)
}
