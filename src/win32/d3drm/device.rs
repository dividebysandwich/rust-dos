//! Retained Mode wrappers of immediate-mode devices. See
//! fixtures/probe-d3drm-device for Windows 98 SE ownership counts.

use super::{Cpu, D3DRMERR_BADVALUE, E_OUTOFMEMORY, Guid, com, dll_index};
use crate::win32::{ddraw, stubs};

const FIRST: usize = 8;
const VIEWS: u32 = 6;
const REFS: u32 = VIEWS * com::HEADER;
const ROOT: u32 = REFS + 4;
const D3D: u32 = ROOT + 4;
const DEVICE: u32 = D3D + 4;
const TARGET: u32 = DEVICE + 4;
const WIDTH: u32 = TARGET + 4;
const HEIGHT: u32 = WIDTH + 4;
const SIZE: u32 = HEIGHT + 4;

const DEVICE1: Guid = Guid::new(
    0xe9e19280,
    0x6e05,
    0x11cf,
    [0xac, 0x4a, 0, 0, 0xc0, 0x38, 0x25, 0xa1],
);
const DEVICE2: Guid = Guid::new(
    0x4516ec78,
    0x8f20,
    0x11d0,
    [0x9b, 0x6d, 0, 0, 0xc0, 0x78, 0x1b, 0xc3],
);
const DEVICE3: Guid = Guid::new(
    0x549f498b,
    0xbfeb,
    0x11d1,
    [0x8e, 0xd8, 0, 0xa0, 0xc9, 0x67, 0xa4, 0x82],
);
const WIN_DEVICE: Guid = Guid::new(
    0xc5016cc0,
    0xd273,
    0x11ce,
    [0xac, 0x48, 0, 0, 0xc0, 0x38, 0x25, 0xa1],
);

// The first wrapper keeps one extra DirectDraw reference until the
// last wrapper is released, even across distinct DirectDraw instances.
fn retain_draw(cpu: &mut Cpu, draw: u32, legacy: bool) {
    let at = stubs::var_address(dll_index(), super::VAR_DEVICE_OWNER);
    let count = cpu.bus.guest_read_32(at + 4);
    if count == 0 {
        ddraw::add_ref(cpu, draw);
        cpu.bus.guest_write_32(at, draw);
    }
    cpu.bus.guest_write_32(at + 4, count.wrapping_add(1));
    for _ in 0..if legacy { 2 } else { 3 } {
        ddraw::add_ref(cpu, draw);
    }
}

fn drop_draw(cpu: &mut Cpu, draw: u32, legacy: bool) {
    let at = stubs::var_address(dll_index(), super::VAR_DEVICE_OWNER);
    let count = cpu.bus.guest_read_32(at + 4).saturating_sub(1);
    cpu.bus.guest_write_32(at + 4, count);
    if count == 0 {
        let first = cpu.bus.guest_read_32(at);
        cpu.bus.guest_write_32(at, 0);
        ddraw::release(cpu, first);
    }
    for _ in 0..if legacy { 2 } else { 3 } {
        ddraw::release(cpu, draw);
    }
}

fn base(cpu: &mut Cpu, this: u32) -> Option<u32> {
    let (vt, id) = com::interface_of(cpu, dll_index(), this)?;
    (FIRST..FIRST + VIEWS as usize).contains(&vt).then_some(id)
}

pub(super) fn create(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let (this, d3d, device, out) = (args[0], args[1], args[2], args[3]);
    let Some(owner) = super::root(cpu, this) else {
        return Some(D3DRMERR_BADVALUE);
    };
    if !com::write_out(cpu, out, 0) {
        return Some(D3DRMERR_BADVALUE);
    }
    let Some((version, _)) = com::interface_of(cpu, dll_index(), this) else {
        return Some(D3DRMERR_BADVALUE);
    };
    let legacy = version == super::VT_D3DRM;
    let Some((draw_vt, _)) = ddraw::this(cpu, d3d) else {
        return Some(D3DRMERR_BADVALUE);
    };
    let Some((device_vt, id)) = ddraw::this(cpu, device) else {
        return Some(D3DRMERR_BADVALUE);
    };
    let Some(immediate) = ddraw::d3d::object(cpu, id).and_then(|o| o.device.as_ref()) else {
        return Some(D3DRMERR_BADVALUE);
    };
    let expected = if legacy {
        (ddraw::V_D3D1, ddraw::V_DEVICE1)
    } else {
        (ddraw::V_D3D2, ddraw::V_DEVICE2)
    };
    if (draw_vt, device_vt) != expected {
        return Some(D3DRMERR_BADVALUE);
    }
    // A v1 interface queried from a newer device does not supply
    // the surface-created device the first root expects.
    if legacy && immediate.version != 1 {
        return Some(com::E_NOINTERFACE);
    }
    // The target stays fixed at wrap time. Even a v3 device
    // exposed as Device2 holds the target's first interface here.
    let surface = immediate.target;
    let original = immediate.target_iface;
    let from_four = immediate.version == 3
        && matches!(ddraw::this(cpu, original), Some((ddraw::V_SURFACE4, _)));
    let target = ddraw::iface(cpu, surface, ddraw::V_SURFACE1);
    if target == 0 {
        return Some(E_OUTOFMEMORY);
    }
    let Some(s) = ddraw::state(cpu).surface(surface) else {
        return Some(D3DRMERR_BADVALUE);
    };
    let (width, height) = (s.width, s.height);
    let Some(at) = com::new_interface(cpu, dll_index(), FIRST, 0, SIZE - com::HEADER) else {
        return Some(E_OUTOFMEMORY);
    };
    for i in 0..VIEWS {
        let view = at + i * com::HEADER;
        cpu.bus
            .guest_write_32(view, stubs::vtable_address(dll_index(), FIRST + i as usize));
        cpu.bus.guest_write_32(view + 4, at);
    }
    cpu.bus.guest_write_32(at + REFS, 1);
    cpu.bus.guest_write_32(at + ROOT, owner);
    cpu.bus.guest_write_32(at + D3D, d3d);
    cpu.bus.guest_write_32(at + DEVICE, device);
    cpu.bus.guest_write_32(at + TARGET, target);
    cpu.bus.guest_write_32(at + WIDTH, width);
    cpu.bus.guest_write_32(at + HEIGHT, height);
    for _ in 0..2 {
        super::add_ref(cpu, &[owner]);
        ddraw::add_ref(cpu, device);
    }
    if from_four {
        ddraw::retain_rm_target(cpu, target);
    } else {
        ddraw::add_ref(cpu, target);
    }
    if legacy {
        ddraw::add_ref(cpu, target);
    }
    // Retain the supplied Direct3D object even when another made
    // the device.
    retain_draw(cpu, d3d, legacy);
    cpu.bus
        .guest_write_32(out, at + version as u32 * com::HEADER);
    Some(0)
}

pub(super) fn query(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let Some(at) = base(cpu, args[0]) else {
        return Some(D3DRMERR_BADVALUE);
    };
    let Some(iid) = Guid::read(cpu, args[1]) else {
        return Some(D3DRMERR_BADVALUE);
    };
    let index = match iid {
        DEVICE1 | super::OBJECT => 0,
        DEVICE2 => 1,
        DEVICE3 => 2,
        super::OBJECT2 => 3,
        WIN_DEVICE => 4,
        com::IID_IUNKNOWN => 5,
        _ => return Some(com::CLASS_E_CLASSNOTAVAILABLE),
    };
    if !com::write_out(cpu, args[2], at + index * com::HEADER) {
        return Some(D3DRMERR_BADVALUE);
    }
    increment(cpu, at);
    Some(0)
}

fn increment(cpu: &mut Cpu, at: u32) -> u32 {
    let count = cpu.bus.guest_read_32(at + REFS).wrapping_add(1);
    cpu.bus.guest_write_32(at + REFS, count);
    count
}

pub(super) fn add(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let Some(at) = base(cpu, args[0]) else {
        return Some(D3DRMERR_BADVALUE);
    };
    Some(increment(cpu, at))
}

pub(super) fn release(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let Some(at) = base(cpu, args[0]) else {
        return Some(D3DRMERR_BADVALUE);
    };
    let count = cpu.bus.guest_read_32(at + REFS).saturating_sub(1);
    cpu.bus.guest_write_32(at + REFS, count);
    if count == 0 {
        let owner = cpu.bus.guest_read_32(at + ROOT);
        let d3d = cpu.bus.guest_read_32(at + D3D);
        let immediate = cpu.bus.guest_read_32(at + DEVICE);
        let target = cpu.bus.guest_read_32(at + TARGET);
        ddraw::release(cpu, target);
        for _ in 0..2 {
            ddraw::release(cpu, immediate);
            super::release(cpu, &[owner]);
        }
        let legacy = matches!(ddraw::this(cpu, d3d), Some((ddraw::V_D3D1, _)));
        if legacy {
            ddraw::release(cpu, target);
        }
        drop_draw(cpu, d3d, legacy);
        for i in 1..VIEWS {
            cpu.bus.guest_write_32(at + i * com::HEADER, 0);
        }
        com::free_interface(cpu, at);
    }
    Some(count)
}

fn dimension(cpu: &mut Cpu, this: u32, field: u32) -> Option<u32> {
    let Some(at) = base(cpu, this) else {
        return Some(0);
    };
    Some(cpu.bus.guest_read_32(at + field))
}

pub(super) fn width(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    dimension(cpu, args[0], WIDTH)
}

pub(super) fn height(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    dimension(cpu, args[0], HEIGHT)
}

fn immediate(cpu: &mut Cpu, args: &[u32], vt: usize) -> Option<u32> {
    let Some(at) = base(cpu, args[0]) else {
        return Some(D3DRMERR_BADVALUE);
    };
    let ptr = cpu.bus.guest_read_32(at + DEVICE);
    let Some((source, id)) = ddraw::this(cpu, ptr) else {
        return Some(D3DRMERR_BADVALUE);
    };
    if source == ddraw::V_DEVICE1 && vt == ddraw::V_DEVICE2 {
        // Both views clear the pointer. Device2 reports success,
        // whereas Device3 reports BADVALUE.
        let second =
            matches!(com::interface_of(cpu, dll_index(), args[0]), Some((v, _)) if v == FIRST + 1);
        return Some(if com::write_out(cpu, args[1], 0) && second {
            0
        } else {
            D3DRMERR_BADVALUE
        });
    }
    Some(ddraw::give(cpu, id, vt, args[1]))
}

pub(super) fn get(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    immediate(cpu, args, ddraw::V_DEVICE1)
}

pub(super) fn get2(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    immediate(cpu, args, ddraw::V_DEVICE2)
}
