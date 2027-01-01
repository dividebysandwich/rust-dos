//! Retained Mode frame lights on Windows 98 SE.
//! See fixtures/probe-d3drm-frames for the ownership observations.

use super::{Cpu, D3DRMERR_BADVALUE, E_OUTOFMEMORY, Guid, com, dll_index};
use crate::win32::stubs;

const LIGHT: Guid = Guid::new(
    0xeb16cb08,
    0xd271,
    0x11ce,
    [0xac, 0x48, 0, 0, 0xc0, 0x38, 0x25, 0xa1],
);
const FIRST: usize = 18;
const VIEWS: u32 = 3;
const REFS: u32 = VIEWS * com::HEADER;
const ROOT: u32 = REFS + 4;
const TYPE: u32 = ROOT + 4;
const COLOR: u32 = TYPE + 4;
const FRAME: u32 = COLOR + 4;
const NEXT: u32 = FRAME + 4;
const SIZE: u32 = NEXT + 4;

pub(super) fn object(cpu: &mut Cpu, this: u32) -> Option<u32> {
    let (vt, id) = com::interface_of(cpu, dll_index(), this)?;
    let index = vt.checked_sub(FIRST)?;
    (index < VIEWS as usize && id.checked_add(index as u32 * com::HEADER) == Some(this))
        .then_some(id)
}

pub(super) fn create(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let Some(root) = super::root(cpu, args[0]) else {
        return Some(D3DRMERR_BADVALUE);
    };
    let (color, out) = match args {
        [_, _, packed, out] => (packed | 0xff00_0000, *out),
        [_, _, r, g, b, out] => (
            super::color(super::float(*r), super::float(*g), super::float(*b), 1.0),
            *out,
        ),
        _ => return Some(D3DRMERR_BADVALUE),
    };
    if !com::write_out(cpu, out, 0) {
        return Some(D3DRMERR_BADVALUE);
    }
    let Some(base) = com::new_interface(cpu, dll_index(), FIRST, 0, SIZE - com::HEADER) else {
        return Some(E_OUTOFMEMORY);
    };
    for i in 0..VIEWS {
        let at = base + i * com::HEADER;
        let table = stubs::vtable_address(dll_index(), FIRST + i as usize);
        cpu.bus.guest_write_32(at, table);
        cpu.bus.guest_write_32(at + 4, base);
    }
    super::add_ref(cpu, &[root])?;
    cpu.bus.guest_write_32(base + REFS, 1);
    cpu.bus.guest_write_32(base + ROOT, root);
    cpu.bus.guest_write_32(base + TYPE, args[1]);
    cpu.bus.guest_write_32(base + COLOR, color);
    if let [_, _, r, g, b, _] = args {
        let exact = [r, g, b].map(|&word| super::float(word));
        super::scene::state(cpu, |s| s.light_colors.insert(base, exact));
    }
    com::write_out(cpu, out, base);
    Some(0)
}

/// A channel of a light's color as it lights, in steps of 255. These are
/// one above those of its D3DCOLOR for some values: three quarters of
/// white give 192 on Windows 98 SE. The logs have quarters only, so the
/// steps between them are a choice.
pub(super) fn step(value: f32) -> f32 {
    (value * 256.0).floor().clamp(0.0, 255.0) / 255.0
}

const PARALLEL_POINT: u32 = 4;

/// A light's D3DRMLIGHTTYPE and its color as it lights a mesh, each channel
/// from 0 to 1, and as the program gave it, which can be outside that.
pub(super) fn kind_and_colors(cpu: &mut Cpu, base: u32) -> (u32, [[f32; 3]; 2]) {
    let kind = cpu.bus.guest_read_32(base + TYPE);
    let packed = cpu.bus.guest_read_32(base + COLOR);
    // A parallel point light takes its D3DCOLOR: a half gives 127
    // (objects-win98se.txt, "light 3 before", 39e0), where a directional
    // one gives 128.
    let exact = super::scene::state(cpu, |s| s.light_colors.get(&base).copied());
    let bytes = [16, 8, 0].map(|shift| (packed >> shift & 0xff) as f32 * (1.0 / 255.0));
    let given = exact.unwrap_or(bytes);
    let lights = match kind {
        PARALLEL_POINT => bytes,
        _ => exact.map_or(bytes, |color| color.map(step)),
    };
    (kind, [lights, given])
}

pub(super) fn query(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let Some(base) = object(cpu, args[0]) else {
        return Some(D3DRMERR_BADVALUE);
    };
    let Some(iid) = Guid::read(cpu, args[1]) else {
        return Some(D3DRMERR_BADVALUE);
    };
    let index = match iid {
        LIGHT | super::OBJECT => 0,
        super::OBJECT2 => 1,
        com::IID_IUNKNOWN => 2,
        _ => return Some(com::CLASS_E_CLASSNOTAVAILABLE),
    };
    if !com::write_out(cpu, args[2], base + index * com::HEADER) {
        return Some(D3DRMERR_BADVALUE);
    }
    increment(cpu, base);
    Some(0)
}

pub(super) fn increment(cpu: &mut Cpu, base: u32) -> u32 {
    let count = cpu.bus.guest_read_32(base + REFS).wrapping_add(1);
    cpu.bus.guest_write_32(base + REFS, count);
    count
}

fn decrement(cpu: &mut Cpu, base: u32) -> u32 {
    let remaining = cpu.bus.guest_read_32(base + REFS).saturating_sub(1);
    cpu.bus.guest_write_32(base + REFS, remaining);
    if remaining == 0 {
        // The frame's reference went to a Release too many. Without
        // this, the list would lead to a freed block.
        if cpu.bus.guest_read_32(base + FRAME) != 0 {
            unlink(cpu, base);
        }
        let root = cpu.bus.guest_read_32(base + ROOT);
        super::release(cpu, &[root]);
        super::scene::state(cpu, |s| s.light_colors.remove(&base));
        super::scene::state(cpu, |s| s.light_cones.remove(&base));
        super::scene::state(cpu, |s| s.light_reach.remove(&base));
        super::names::forget(cpu, base);
        for i in 1..VIEWS {
            cpu.bus.guest_write_32(base + i * com::HEADER, 0);
        }
        com::free_interface(cpu, base);
    }
    remaining
}

/// `frame::hold` of a light, and its root's pages.
pub(super) fn hold(cpu: &mut Cpu, base: u32) -> bool {
    if object(cpu, base) != Some(base) {
        return false;
    }
    if cpu.bus.guest_probe(base, SIZE as usize, true) {
        let root = cpu.bus.guest_read_32(base + ROOT);
        super::reach(cpu, root);
    }
    !cpu.bus.guest_faulted()
}

pub(super) fn add(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    Some(object(cpu, args[0]).map_or(0, |base| increment(cpu, base)))
}

pub(super) fn release(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let Some(base) = object(cpu, args[0]) else {
        return Some(0);
    };
    reach(cpu);
    if !hold(cpu, base) {
        return None;
    }
    Some(decrement(cpu, base))
}

pub(super) fn color(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    Some(object(cpu, args[0]).map_or(0, |base| cpu.bus.guest_read_32(base + COLOR)))
}

/// SetColor(color) and SetColorRGB(red, green, blue).
pub(super) fn set_color(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let Some(base) = object(cpu, args[0]) else {
        return Some(D3DRMERR_BADVALUE);
    };
    if !cpu.bus.guest_probe(base, SIZE as usize, true) {
        return None;
    }
    let packed = match args {
        [_, packed] => {
            super::scene::state(cpu, |s| s.light_colors.remove(&base));
            packed | 0xff00_0000
        }
        &[_, r, g, b] => {
            let [r, g, b] = [r, g, b].map(super::float);
            super::scene::state(cpu, |s| s.light_colors.insert(base, [r, g, b]));
            super::color(r, g, b, 1.0)
        }
        _ => return Some(D3DRMERR_BADVALUE),
    };
    cpu.bus.guest_write_32(base + COLOR, packed);
    Some(0)
}

/// SetUmbra (0) and SetPenumbra (1): a spot light's angles.
pub(super) fn set_cone<const WHICH: usize>(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let Some(base) = object(cpu, args[0]) else {
        return Some(D3DRMERR_BADVALUE);
    };
    let angle = super::float(args[1]);
    super::scene::state(cpu, |s| {
        let cone = s.light_cones.entry(base).or_insert(NEW_CONE);
        cone[WHICH] = angle;
        // A smaller penumbra takes the umbra along. That a larger umbra
        // does the same to the penumbra isn't in the log.
        if cone[0] > cone[1] {
            cone[1 - WHICH] = angle;
        }
    });
    Some(0)
}

/// GetUmbra (0) and GetPenumbra (1).
pub(super) fn angle<const WHICH: usize>(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let value = match object(cpu, args[0]) {
        Some(base) => cone(cpu, base)[WHICH],
        None => 0.0,
    };
    super::ret_float(cpu, value)
}

/// SetRange (0) and the constant (1), linear (2) and quadratic (3)
/// attenuation, which take any value.
pub(super) fn set_reach<const WHICH: usize>(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let Some(base) = object(cpu, args[0]) else {
        return Some(D3DRMERR_BADVALUE);
    };
    let value = super::float(args[1]);
    super::scene::state(cpu, |s| {
        s.light_reach.entry(base).or_insert(NEW_REACH)[WHICH] = value;
    });
    Some(0)
}

/// The getters of `set_reach`.
pub(super) fn reach_value<const WHICH: usize>(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let value = match object(cpu, args[0]) {
        Some(base) => reach_of(cpu, base)[WHICH],
        None => 0.0,
    };
    super::ret_float(cpu, value)
}

/// A new light's range and attenuation.
const NEW_REACH: [f32; 4] = [256.0, 1.0, 0.0, 0.0];

/// A light's range and attenuation. The range changes nothing that
/// fixtures/probe-d3drm-places draws.
pub(super) fn reach_of(cpu: &mut Cpu, base: u32) -> [f32; 4] {
    super::scene::state(cpu, |s| s.light_reach.get(&base).copied()).unwrap_or(NEW_REACH)
}

/// SetType(type), which takes any value.
pub(super) fn set_kind(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let Some(base) = object(cpu, args[0]) else {
        return Some(D3DRMERR_BADVALUE);
    };
    cpu.bus.guest_write_32(base + TYPE, args[1]);
    Some(0)
}

/// A new light's umbra and penumbra, across the whole cone.
const NEW_CONE: [f32; 2] = [0.4, 0.5];

pub(super) fn cone(cpu: &mut Cpu, base: u32) -> [f32; 2] {
    super::scene::state(cpu, |s| s.light_cones.get(&base).copied()).unwrap_or(NEW_CONE)
}

pub(super) fn kind(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    Some(object(cpu, args[0]).map_or(0, |base| cpu.bus.guest_read_32(base + TYPE)))
}

// Old frames have no space for a light list. Each attached light
// belongs to just one frame, so keep the link in the light itself.
// The list head is in the DLL's per-process guest data.
fn attached() -> u32 {
    stubs::var_address(dll_index(), super::VAR_LIGHTS)
}

pub(super) fn attach(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let Some((_, frame)) = super::frame::object(cpu, args[0]) else {
        return Some(D3DRMERR_BADVALUE);
    };
    let Some(light) = object(cpu, args[1]) else {
        return Some(if args[1] == 0 {
            D3DRMERR_BADVALUE
        } else {
            super::BAD_TYPE
        });
    };
    let list = attached();
    if !cpu.bus.guest_probe(light, SIZE as usize, true) || !cpu.bus.guest_probe(list, 4, true) {
        return Some(D3DRMERR_BADVALUE);
    }
    // A repeat keeps a single reference. A transfer changes which
    // frame will release that reference. Both put the light last.
    if cpu.bus.guest_read_32(light + FRAME) == 0 {
        increment(cpu, light);
    } else {
        unlink(cpu, light);
    }
    let next = cpu.bus.guest_read_32(list);
    cpu.bus.guest_write_32(light + NEXT, next);
    cpu.bus.guest_write_32(list, light);
    cpu.bus.guest_write_32(light + FRAME, frame);
    Some(0)
}

/// Bring in the attached lights and their roots (`frame::reach`).
pub(super) fn reach(cpu: &mut Cpu) {
    for light in all(cpu) {
        let root = cpu.bus.guest_read_32(light + ROOT);
        super::reach(cpu, root);
    }
}

/// The lights with a frame, the last added first.
fn all(cpu: &mut Cpu) -> Vec<u32> {
    let mut list = Vec::new();
    let mut seen = std::collections::HashSet::new();
    let mut link = attached();
    while cpu.bus.guest_probe(link, 4, true) {
        let light = cpu.bus.guest_read_32(link);
        if light == 0
            || !seen.insert(light)
            || object(cpu, light) != Some(light)
            || !cpu.bus.guest_probe(light, SIZE as usize, true)
        {
            break;
        }
        list.push(light);
        link = light + NEXT;
    }
    list
}

fn unlink(cpu: &mut Cpu, light: u32) {
    let list = all(cpu);
    if let Some(i) = list.iter().position(|&at| at == light) {
        let before = if i == 0 {
            attached()
        } else {
            list[i - 1] + NEXT
        };
        let next = cpu.bus.guest_read_32(light + NEXT);
        cpu.bus.guest_write_32(before, next);
    }
    cpu.bus.guest_write_32(light + NEXT, 0);
    cpu.bus.guest_write_32(light + FRAME, 0);
}

/// A frame's lights in the order it got them.
pub(super) fn lights_of(cpu: &mut Cpu, frame: u32) -> Vec<u32> {
    let mut list = all(cpu);
    list.retain(|&light| cpu.bus.guest_read_32(light + FRAME) == frame);
    list.reverse();
    list
}

/// Frame_DeleteLight(light).
pub(super) fn detach(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let Some((_, frame)) = super::frame::object(cpu, args[0]) else {
        return Some(D3DRMERR_BADVALUE);
    };
    let Some(light) = object(cpu, args[1]) else {
        return Some(if args[1] == 0 {
            D3DRMERR_BADVALUE
        } else {
            super::BAD_TYPE
        });
    };
    if cpu.bus.guest_read_32(light + FRAME) != frame {
        return Some(super::NOT_FOUND);
    }
    reach(cpu);
    if !hold(cpu, light) {
        return None;
    }
    unlink(cpu, light);
    decrement(cpu, light);
    Some(0)
}

pub(super) fn drop_frame(cpu: &mut Cpu, frame: u32) {
    for light in lights_of(cpu, frame) {
        unlink(cpu, light);
        decrement(cpu, light);
    }
}
