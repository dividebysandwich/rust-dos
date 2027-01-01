//! Retained Mode frame ownership on Windows 98 SE.
//! See fixtures/probe-d3drm-frames for the interface and lifetime tests.

pub(super) mod place;
pub(super) mod transform;

use super::{Cpu, D3DRMERR_BADVALUE, E_OUTOFMEMORY, Guid, com, dll_index};
use crate::win32::stubs;

pub(super) const FIRST: usize = 3;
const VIEWS: u32 = 5;
/// The place of a frame's IUnknown among its interfaces.
pub(super) const UNKNOWN_VIEW: u32 = 4;
/// The vtable of the third interface.
pub(super) const FRAME3_VIEW: usize = FIRST + 2;
const REFS: u32 = VIEWS * com::HEADER;
const OWNER: u32 = REFS + 4;
const PARENT: u32 = OWNER + 4;
const CHILD: u32 = PARENT + 4;
const NEXT: u32 = CHILD + 4;
const SIZE: u32 = NEXT + 4;
/// D3DRMFOGMETHOD_ANY, which a frame made by the third interface has.
const ANY_FOG: u32 = 4;

const fn original(id: u32) -> Guid {
    Guid::new(
        id,
        0xd271,
        0x11ce,
        [0xac, 0x48, 0, 0, 0xc0, 0x38, 0x25, 0xa1],
    )
}

const FRAME: Guid = original(0xeb16cb03);
const FRAME2: Guid = Guid::new(
    0xc3dfbd60,
    0x3988,
    0x11d0,
    [0x9e, 0xc2, 0, 0, 0xc0, 0x29, 0x1a, 0xc3],
);
const FRAME3: Guid = Guid::new(
    0xff6b7f70,
    0xa40e,
    0x11d1,
    [0x91, 0xf9, 0, 0, 0xf8, 0x75, 0x8e, 0x66],
);
const VISUAL: Guid = original(0xeb16cb04);

/// Bring in or make what a new matrix of the frame needs. False if there
/// is no memory for it.
pub(super) fn prepare(cpu: &mut Cpu, base: u32) -> bool {
    transform::prepare(cpu, base)
}

// Every frame holds its creating root's first interface. The first
// live frame also takes one shared reference that lasts until the
// last frame goes, even across distinct Direct3DRMCreate calls.
fn retain_owner(cpu: &mut Cpu, first: u32) {
    let slot = stubs::var_address(dll_index(), super::VAR_FRAME_OWNER);
    let count = cpu.bus.guest_read_32(slot + 4);
    if count == 0 {
        cpu.bus.guest_write_32(slot, first);
        super::add_ref(cpu, &[first]);
    }
    cpu.bus.guest_write_32(slot + 4, count.wrapping_add(1));
    super::add_ref(cpu, &[first]);
}

fn drop_owner(cpu: &mut Cpu, first: u32) {
    let slot = stubs::var_address(dll_index(), super::VAR_FRAME_OWNER);
    let count = cpu.bus.guest_read_32(slot + 4).saturating_sub(1);
    cpu.bus.guest_write_32(slot + 4, count);
    if count == 0 {
        let shared = cpu.bus.guest_read_32(slot);
        cpu.bus.guest_write_32(slot, 0);
        super::release(cpu, &[shared]);
    }
    super::release(cpu, &[first]);
}

pub(super) fn object(cpu: &mut Cpu, this: u32) -> Option<(usize, u32)> {
    let (vt, _) = com::interface_of(cpu, dll_index(), this)?;
    if !(FIRST..FIRST + VIEWS as usize).contains(&vt) {
        return None;
    }
    let base = this.checked_sub((vt - FIRST) as u32 * com::HEADER)?;
    Some((vt, base))
}

/// The frame that a call was given as an argument, or how it fails
/// without one: a null pointer isn't an object, and another object has
/// the wrong type.
pub(super) fn argument(cpu: &mut Cpu, at: u32) -> Result<u32, u32> {
    match object(cpu, at) {
        Some((_, base)) => Ok(base),
        None if at == 0 => Err(D3DRMERR_BADVALUE),
        None => Err(super::BAD_TYPE),
    }
}

pub(super) fn create(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let Some((version, _)) = com::interface_of(cpu, dll_index(), args[0]) else {
        return Some(D3DRMERR_BADVALUE);
    };
    let Some(owner) = super::root(cpu, args[0]) else {
        return Some(D3DRMERR_BADVALUE);
    };
    let parent = match argument(cpu, args[1]) {
        Ok(parent) => parent,
        Err(_) if args[1] == 0 => 0,
        Err(error) => return Some(error),
    };
    if !com::write_out(cpu, args[2], 0) {
        return Some(D3DRMERR_BADVALUE);
    }
    // The new frame goes behind the parent's others, whose pages have to
    // be there before anything is counted.
    let owned = stubs::var_address(dll_index(), super::VAR_FRAME_OWNER);
    super::reach(cpu, owner);
    cpu.bus.guest_probe(owned, 8, true);
    if parent != 0 && hold(cpu, parent) {
        for sibling in children(cpu, parent) {
            hold(cpu, sibling);
        }
    }
    if cpu.bus.guest_faulted() {
        return None;
    }
    let Some(base) = com::new_interface(cpu, dll_index(), FIRST, 0, SIZE - com::HEADER) else {
        return Some(E_OUTOFMEMORY);
    };
    for i in 0..VIEWS {
        let at = base + i * com::HEADER;
        cpu.bus
            .guest_write_32(at, stubs::vtable_address(dll_index(), FIRST + i as usize));
        cpu.bus.guest_write_32(at + 4, base);
    }
    if parent != 0 && !transform::prepare_child(cpu, parent, base) {
        com::free_interface(cpu, base);
        return Some(E_OUTOFMEMORY);
    }
    if version == super::VT_D3DRM3 {
        super::scene::with(cpu, base, |f| f.fog.method = ANY_FOG);
    }
    retain_owner(cpu, owner);
    cpu.bus.guest_write_32(base + OWNER, owner);
    cpu.bus
        .guest_write_32(base + REFS, if parent == 0 { 1 } else { 2 });
    if parent != 0 {
        link(cpu, parent, base);
    }
    com::write_out(cpu, args[2], base + version as u32 * com::HEADER);
    Some(0)
}

pub(super) fn query(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let Some((_, base)) = object(cpu, args[0]) else {
        return Some(D3DRMERR_BADVALUE);
    };
    let Some(iid) = Guid::read(cpu, args[1]) else {
        return Some(D3DRMERR_BADVALUE);
    };
    let index = match iid {
        FRAME | super::OBJECT | VISUAL => 0,
        FRAME2 => 1,
        FRAME3 => 2,
        super::OBJECT2 => 3,
        com::IID_IUNKNOWN => UNKNOWN_VIEW,
        // Unlike the root, a frame leaves the output untouched.
        _ => return Some(com::CLASS_E_CLASSNOTAVAILABLE),
    };
    if !com::write_out(cpu, args[2], base + index * com::HEADER) {
        return Some(D3DRMERR_BADVALUE);
    }
    increment(cpu, base);
    Some(0)
}

/// A frame's children, oldest first. A chain that a program broke ends
/// where it stops making sense.
pub(super) fn children(cpu: &mut Cpu, parent: u32) -> Vec<u32> {
    let mut list = Vec::new();
    let mut seen = std::collections::HashSet::new();
    let mut at = cpu.bus.guest_read_32(parent + CHILD);
    while at != 0 && seen.insert(at) {
        if object(cpu, at) != Some((FIRST, at)) || cpu.bus.guest_read_32(at + PARENT) != parent {
            break;
        }
        list.push(at);
        at = cpu.bus.guest_read_32(at + NEXT);
    }
    list
}

// A new child goes to the end of its parent's list.
fn link(cpu: &mut Cpu, parent: u32, child: u32) {
    let last = children(cpu, parent)
        .last()
        .map_or(parent + CHILD, |at| at + NEXT);
    cpu.bus.guest_write_32(last, child);
    cpu.bus.guest_write_32(child + NEXT, 0);
    cpu.bus.guest_write_32(child + PARENT, parent);
}

/// AddChild(child): the child leaves its parent, if it has one, and goes
/// to the end of this frame's children. It stays where it is in the
/// scene.
pub(super) fn add_child(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let Some((_, parent)) = object(cpu, args[0]) else {
        return Some(D3DRMERR_BADVALUE);
    };
    let child = match argument(cpu, args[1]) {
        Ok(child) => child,
        Err(error) => return Some(error),
    };
    // What Windows does when a frame gets itself or a frame above it as
    // a child isn't known.
    let mut at = parent;
    let mut seen = std::collections::HashSet::new();
    while at != 0 {
        if at == child || !seen.insert(at) {
            return Some(D3DRMERR_BADVALUE);
        }
        at = cpu.bus.guest_read_32(at + PARENT);
    }
    transform::refresh(cpu, parent);
    transform::refresh(cpu, child);
    let old = cpu.bus.guest_read_32(child + PARENT);
    for list in [parent, old] {
        if list != 0 && hold(cpu, list) {
            for sibling in children(cpu, list) {
                hold(cpu, sibling);
            }
        }
    }
    hold(cpu, child);
    // Nothing has changed yet, so a missing page can run the call again.
    if cpu.bus.guest_faulted() {
        return None;
    }
    if !transform::adopt(cpu, parent, child) {
        return Some(E_OUTOFMEMORY);
    }
    place::keep_motion(cpu, child, parent);
    if old == 0 {
        increment(cpu, child);
    } else {
        unlink(cpu, old, child);
    }
    link(cpu, parent, child);
    Some(0)
}

/// DeleteChild(child): the child stays where it is in the scene, as the
/// root of its own.
pub(super) fn delete_child(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let Some((_, parent)) = object(cpu, args[0]) else {
        return Some(D3DRMERR_BADVALUE);
    };
    let child = match argument(cpu, args[1]) {
        Ok(child) => child,
        Err(error) => return Some(error),
    };
    if cpu.bus.guest_read_32(child + PARENT) != parent {
        return Some(super::NOT_FOUND);
    }
    children(cpu, parent);
    // `reach` leaves out the matrices of a child that stays.
    transform::reach(cpu, child);
    if !reach(cpu, &[child]) {
        return None;
    }
    transform::detach(cpu, child, parent);
    unlink(cpu, parent, child);
    release(cpu, &[child]);
    Some(0)
}

pub(super) fn increment(cpu: &mut Cpu, base: u32) -> u32 {
    let count = cpu.bus.guest_read_32(base + REFS).wrapping_add(1);
    cpu.bus.guest_write_32(base + REFS, count);
    count
}

pub(super) fn add(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let Some((_, base)) = object(cpu, args[0]) else {
        return Some(D3DRMERR_BADVALUE);
    };
    Some(increment(cpu, base))
}

fn unlink(cpu: &mut Cpu, parent: u32, child: u32) {
    let list = children(cpu, parent);
    if let Some(i) = list.iter().position(|&at| at == child) {
        let before = if i == 0 {
            parent + CHILD
        } else {
            list[i - 1] + NEXT
        };
        let next = cpu.bus.guest_read_32(child + NEXT);
        cpu.bus.guest_write_32(before, next);
    }
    cpu.bus.guest_write_32(child + NEXT, 0);
    cpu.bus.guest_write_32(child + PARENT, 0);
}

// A missing page runs the whole call again, and what it wrote, freed or
// changed in the host's state by then isn't undone. So a call that gives
// up references brings in every page that takes before it changes
// anything: the objects that go with them, their matrices, their lights,
// and the owners of all of them. Each entry of `given` is one reference.
// False if one has to be waited for.
pub(super) fn reach(cpu: &mut Cpu, given: &[u32]) -> bool {
    let mut pending = given.to_vec();
    let mut lost = std::collections::HashMap::new();
    while let Some(node) = pending.pop() {
        if super::visual::object(cpu, node).is_some() {
            super::visual::reach(cpu, node);
            continue;
        }
        if !hold(cpu, node) || object(cpu, node).map(|(_, base)| base) != Some(node) {
            continue;
        }
        // It goes with its last reference, which more than one of the
        // others can hold.
        let count = lost.entry(node).or_insert(0u32);
        *count += 1;
        if *count != cpu.bus.guest_read_32(node + REFS).max(1) {
            continue;
        }
        transform::reach(cpu, node);
        let owner = cpu.bus.guest_read_32(node + OWNER);
        super::reach(cpu, owner);
        pending.extend(super::scene::visual_frames(cpu, node));
        pending.extend(super::scene::held(cpu, node));
        // A child that stays needs its place in the scene, and so does
        // what is under it (`transform::detach`).
        for child in children(cpu, node) {
            pending.push(child);
            hold_tree(cpu, child);
        }
        // One that the program released too often leaves its parent's
        // list.
        let parent = cpu.bus.guest_read_32(node + PARENT);
        if parent != 0 && hold(cpu, parent) {
            children(cpu, parent);
            transform::world(cpu, parent);
        }
    }
    let slot = stubs::var_address(dll_index(), super::VAR_FRAME_OWNER);
    if cpu.bus.guest_probe(slot, 8, true) {
        let shared = cpu.bus.guest_read_32(slot);
        super::reach(cpu, shared);
    }
    super::light::reach(cpu);
    !cpu.bus.guest_faulted()
}

/// Bring in the blocks and matrices of a frame and all under it.
fn hold_tree(cpu: &mut Cpu, base: u32) {
    let mut under = vec![base];
    let mut seen = std::collections::HashSet::new();
    while let Some(node) = under.pop() {
        if seen.insert(node) && hold(cpu, node) {
            transform::reach(cpu, node);
            under.extend(children(cpu, node));
        }
    }
}

/// Bring in the whole block of a frame or a light, so that it can be
/// counted without a fault. False if it has to be waited for.
pub(super) fn hold(cpu: &mut Cpu, base: u32) -> bool {
    match object(cpu, base) {
        Some(_) => cpu.bus.guest_probe(base, SIZE as usize, true),
        None => super::light::hold(cpu, base),
    }
}

pub(super) fn release(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let Some((_, base)) = object(cpu, args[0]) else {
        return Some(D3DRMERR_BADVALUE);
    };
    if !reach(cpu, &[base]) {
        return None;
    }
    let mut pending = vec![base];
    let mut result = 0;
    // A parent owns its children. Release deep trees iteratively.
    while let Some(node) = pending.pop() {
        // A visual can be gone already: a frame doesn't know what draws
        // it, so one that the program released too often stays there.
        if object(cpu, node) != Some((FIRST, node)) {
            continue;
        }
        let count = cpu.bus.guest_read_32(node + REFS).saturating_sub(1);
        cpu.bus.guest_write_32(node + REFS, count);
        if node == base {
            result = count;
        }
        if count != 0 {
            continue;
        }
        for child in children(cpu, node) {
            transform::detach(cpu, child, node);
            cpu.bus.guest_write_32(child + PARENT, 0);
            cpu.bus.guest_write_32(child + NEXT, 0);
            pending.push(child);
        }
        // The parent's reference went to a Release too many. Without
        // this, its list would lead to a freed block.
        let parent = cpu.bus.guest_read_32(node + PARENT);
        if parent != 0 {
            unlink(cpu, parent, node);
        }
        transform::free(cpu, node);
        super::light::drop_frame(cpu, node);
        pending.extend(super::scene::drop_frame(cpu, node));
        let owner = cpu.bus.guest_read_32(node + OWNER);
        drop_owner(cpu, owner);
        for i in 1..VIEWS {
            cpu.bus.guest_write_32(node + i * com::HEADER, 0);
        }
        super::names::forget(cpu, node);
        com::free_interface(cpu, node);
    }
    Some(result)
}

fn relation(cpu: &mut Cpu, args: &[u32], scene: bool) -> Option<u32> {
    let Some((vt, mut target)) = object(cpu, args[0]) else {
        return Some(D3DRMERR_BADVALUE);
    };
    if scene {
        // The links live in guest memory. A broken chain must not
        // trap the host in an endless walk.
        let mut visited = std::collections::HashSet::new();
        loop {
            if !visited.insert(target) {
                return Some(D3DRMERR_BADVALUE);
            }
            let parent = cpu.bus.guest_read_32(target + PARENT);
            if parent == 0 {
                break;
            }
            target = parent;
        }
    } else {
        target = cpu.bus.guest_read_32(target + PARENT);
    }
    let off = if target != 0 && vt == FRAME3_VIEW {
        2 * com::HEADER
    } else {
        0
    };
    if !com::write_out(cpu, args[1], target + off) {
        return Some(super::BAD_VALUE);
    }
    if target != 0 {
        increment(cpu, target);
    }
    Some(0)
}

/// The frame above a frame, or 0.
pub(super) fn above(cpu: &mut Cpu, base: u32) -> u32 {
    cpu.bus.guest_read_32(base + PARENT)
}

/// The frame at the top of a frame's scene.
pub(super) fn top(cpu: &mut Cpu, base: u32) -> u32 {
    let mut at = base;
    let mut seen = std::collections::HashSet::new();
    while seen.insert(at) {
        match above(cpu, at) {
            0 => break,
            parent => at = parent,
        }
    }
    at
}

pub(super) fn parent(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    relation(cpu, args, false)
}
pub(super) fn scene(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    relation(cpu, args, true)
}
