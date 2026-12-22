//! Retained Mode frame ownership on Windows 98 SE.
//! See fixtures/probe-d3drm-frames for the interface and lifetime tests.

pub(super) mod transform;

use super::{Cpu, D3DRMERR_BADVALUE, E_OUTOFMEMORY, Guid, com, dll_index};
use crate::win32::stubs;

const FIRST: usize = 3;
const VIEWS: u32 = 5;
const REFS: u32 = VIEWS * com::HEADER;
const OWNER: u32 = REFS + 4;
const PARENT: u32 = OWNER + 4;
const CHILD: u32 = PARENT + 4;
const NEXT: u32 = CHILD + 4;
const SIZE: u32 = NEXT + 4;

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

pub(super) fn create(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let Some((version, _)) = com::interface_of(cpu, dll_index(), args[0]) else {
        return Some(D3DRMERR_BADVALUE);
    };
    let Some(owner) = super::root(cpu, args[0]) else {
        return Some(D3DRMERR_BADVALUE);
    };
    let parent = if args[1] == 0 {
        0
    } else if let Some((_, p)) = object(cpu, args[1]) {
        p
    } else {
        return Some(D3DRMERR_BADVALUE);
    };
    if !com::write_out(cpu, args[2], 0) {
        return Some(D3DRMERR_BADVALUE);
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
    retain_owner(cpu, owner);
    cpu.bus.guest_write_32(base + OWNER, owner);
    cpu.bus
        .guest_write_32(base + REFS, if parent == 0 { 1 } else { 2 });
    if parent != 0 {
        let next = cpu.bus.guest_read_32(parent + CHILD);
        cpu.bus.guest_write_32(base + PARENT, parent);
        cpu.bus.guest_write_32(base + NEXT, next);
        cpu.bus.guest_write_32(parent + CHILD, base);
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
        com::IID_IUNKNOWN => 4,
        // Unlike the root, a frame leaves the output untouched.
        _ => return Some(com::CLASS_E_CLASSNOTAVAILABLE),
    };
    if !com::write_out(cpu, args[2], base + index * com::HEADER) {
        return Some(D3DRMERR_BADVALUE);
    }
    increment(cpu, base);
    Some(0)
}

fn increment(cpu: &mut Cpu, base: u32) -> u32 {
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

/// A frame's children. The walk ends at a link that isn't to one of its
/// frames, and takes each only once.
fn children(cpu: &mut Cpu, parent: u32) -> Vec<u32> {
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

// A missing page runs the whole call again, and what it wrote and
// freed by then isn't undone. So bring in every page the release of a
// frame touches before it changes anything: the frames that go with it,
// their children, the matrices, the lights and the roots.
fn reach(cpu: &mut Cpu, base: u32) -> bool {
    let mut pending = vec![base];
    let mut seen = std::collections::HashSet::new();
    while let Some(node) = pending.pop() {
        if !seen.insert(node) || !cpu.bus.guest_probe(node, SIZE as usize, true) {
            continue;
        }
        transform::reach(cpu, node);
        if cpu.bus.guest_read_32(node + REFS) > 1 {
            continue;
        }
        let owner = cpu.bus.guest_read_32(node + OWNER);
        super::reach(cpu, owner);
        pending.extend(children(cpu, node));
        // One that the program released too often leaves its parent's
        // list.
        let parent = cpu.bus.guest_read_32(node + PARENT);
        if node == base && parent != 0 && cpu.bus.guest_probe(parent, SIZE as usize, true) {
            for sibling in children(cpu, parent) {
                cpu.bus.guest_probe(sibling, SIZE as usize, true);
            }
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

pub(super) fn release(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let Some((_, base)) = object(cpu, args[0]) else {
        return Some(D3DRMERR_BADVALUE);
    };
    if !reach(cpu, base) {
        return None;
    }
    let mut pending = vec![base];
    let mut result = 0;
    let mut done = std::collections::HashSet::new();
    // A parent owns its children. Release deep trees iteratively.
    while let Some(node) = pending.pop() {
        // A program can write links that lead to a frame twice.
        if !done.insert(node) {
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
        let owner = cpu.bus.guest_read_32(node + OWNER);
        drop_owner(cpu, owner);
        for i in 1..VIEWS {
            cpu.bus.guest_write_32(node + i * com::HEADER, 0);
        }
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
    let off = if target != 0 && vt == FIRST + 2 {
        2 * com::HEADER
    } else {
        0
    };
    if !com::write_out(cpu, args[1], target + off) {
        return Some(D3DRMERR_BADVALUE);
    }
    if target != 0 {
        increment(cpu, target);
    }
    Some(0)
}

pub(super) fn parent(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    relation(cpu, args, false)
}
pub(super) fn scene(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    relation(cpu, args, true)
}
