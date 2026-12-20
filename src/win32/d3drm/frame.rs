//! Retained Mode frame ownership on Windows 98 SE.
//! See fixtures/probe-d3drm-frames for the interface and lifetime tests.

use super::{Cpu, D3DRMERR_BADVALUE, E_OUTOFMEMORY, Guid, com, dll_index};
use crate::win32::{stubs, with_process};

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
const OBJECT: Guid = original(0xeb16cb00);
const VISUAL: Guid = original(0xeb16cb04);
const OBJECT2: Guid = Guid::new(
    0x4516ec7c,
    0x8f20,
    0x11d0,
    [0x9b, 0x6d, 0, 0, 0xc0, 0x78, 0x1b, 0xc3],
);

// Older root blocks have only room for the pointer to the aligned
// RM2/RM3 pair. While frames exist, tag a pointer to a record holding
// that same pair pointer and the frame count. No COM pointer moves.
pub(super) fn pair_slot(cpu: &mut Cpu, first: u32) -> u32 {
    let id = cpu.bus.guest_read_32(first + 4);
    if id & 1 == 0 { first + 4 } else { id & !1 }
}

fn retain_owner(cpu: &mut Cpu, first: u32) -> Option<()> {
    let slot = pair_slot(cpu, first);
    if slot == first + 4 {
        let record = with_process(cpu, |p, bus| p.heap.alloc(&mut p.memory, bus, 8))?;
        let pair = cpu.bus.guest_read_32(slot);
        cpu.bus.guest_write_32(record, pair);
        cpu.bus.guest_write_32(record + 4, 1);
        cpu.bus.guest_write_32(slot, record | 1);
        super::add_ref(cpu, &[first]);
    } else {
        let count = cpu.bus.guest_read_32(slot + 4);
        cpu.bus.guest_write_32(slot + 4, count.wrapping_add(1));
    }
    super::add_ref(cpu, &[first]);
    Some(())
}

fn drop_owner(cpu: &mut Cpu, first: u32) {
    let slot = pair_slot(cpu, first);
    let count = cpu.bus.guest_read_32(slot + 4).saturating_sub(1);
    if count == 0 {
        let pair = cpu.bus.guest_read_32(slot);
        cpu.bus.guest_write_32(first + 4, pair);
        with_process(cpu, |p, bus| p.heap.free(&p.memory, bus, slot));
        super::release(cpu, &[first]);
    } else {
        cpu.bus.guest_write_32(slot + 4, count);
    }
    super::release(cpu, &[first]);
}

fn object(cpu: &mut Cpu, this: u32) -> Option<(usize, u32)> {
    let (vt, id) = com::interface_of(cpu, dll_index(), this)?;
    (vt >= FIRST && vt < FIRST + VIEWS as usize).then_some((vt, id))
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
    if retain_owner(cpu, owner).is_none() {
        com::free_interface(cpu, base);
        return Some(E_OUTOFMEMORY);
    }
    for i in 0..VIEWS {
        let at = base + i * com::HEADER;
        cpu.bus
            .guest_write_32(at, stubs::vtable_address(dll_index(), FIRST + i as usize));
        cpu.bus.guest_write_32(at + 4, base);
    }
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
        FRAME | OBJECT | VISUAL => 0,
        FRAME2 => 1,
        FRAME3 => 2,
        OBJECT2 => 3,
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

pub(super) fn release(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let Some((_, base)) = object(cpu, args[0]) else {
        return Some(D3DRMERR_BADVALUE);
    };
    let mut pending = vec![base];
    let mut result = 0;
    // A parent owns its children. Release deep trees iteratively.
    while let Some(node) = pending.pop() {
        let count = cpu.bus.guest_read_32(node + REFS).saturating_sub(1);
        cpu.bus.guest_write_32(node + REFS, count);
        if node == base {
            result = count;
        }
        if count != 0 {
            continue;
        }
        let mut child = cpu.bus.guest_read_32(node + CHILD);
        while child != 0 && cpu.bus.guest_read_32(child + PARENT) == node {
            cpu.bus.guest_write_32(child + PARENT, 0);
            pending.push(child);
            let next = cpu.bus.guest_read_32(child + NEXT);
            cpu.bus.guest_write_32(child + NEXT, 0);
            child = next;
        }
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
