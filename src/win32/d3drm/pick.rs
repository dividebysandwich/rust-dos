//! A viewport's Pick and its IDirect3DRMPickedArray on Windows 98 SE.
//!
//! The evidence is the last part of
//! fixtures/probe-d3drm-objects/objects-win98se.txt.

use super::render::{places, tree};
use super::visual::Group;
use super::{BAD_VALUE, Cpu, D3DRMERR_BADVALUE, E_OUTOFMEMORY, com, dll_index};
use super::{frame, render, scene, viewport, visual};

/// IDirect3DRMPickedArray's vtable.
const PICKED: usize = 38;

/// What a point of the target shows of one group of a mesh.
#[derive(Clone, Debug, Default)]
struct Pick {
    mesh: u32,
    /// The frames from the scene down to the mesh's.
    frames: Vec<u32>,
    face: u32,
    group: u32,
    /// The point as the program gave it, and its depth.
    position: [f32; 3],
}

#[derive(Clone, Debug, Default)]
pub(super) struct Picked {
    refs: u32,
    picks: Vec<Pick>,
}

crate::state_fields!(Pick {
    mesh,
    frames,
    face,
    group,
    position
});
crate::state_fields!(Picked { refs, picks });

/// Pick(x, y, out): what is at a point of the device's target, the nearest
/// first. The scene counts as it is now, drawn or not. Textures among the
/// visuals don't count, nor do faces turned away. Whatever a group's
/// quality or alpha, it is found.
pub(super) fn pick(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let Some(at) = viewport::block(cpu, args[0]) else {
        return Some(D3DRMERR_BADVALUE);
    };
    if !cpu.bus.guest_probe(args[3], 4, true) {
        // Windows writes to a null output, which raises an access
        // violation in the program.
        return Some(BAD_VALUE);
    }
    if viewport::view_of(cpu, at).is_none() {
        return Some(BAD_VALUE);
    }
    let camera = viewport::camera_of(cpu, at);
    let root = frame::top(cpu, camera);
    let order = tree::<true>(cpu, root);
    for &(node, _) in &order {
        frame::transform::refresh(cpu, node);
    }
    let there = places(cpu, &order, render::IDENTITY)?;
    let (_, view) = frame::transform::camera(cpu, camera);
    let ray = Ray::new(&viewport::lens(cpu, at), [args[1], args[2]]);
    let mut found_at: Vec<(f64, Pick)> = Vec::new();
    for (i, (&(node, _), place)) in order.iter().zip(&there).enumerate() {
        for mesh in scene::visuals(cpu, node) {
            let found = scene::state(cpu, |s| {
                let groups = s.meshes.get(&mesh).map(|m| m.groups.iter());
                let groups = groups.into_iter().flatten().enumerate();
                let hit = |(id, group)| Some((id as u32, ray.first(group, place, &view)?));
                groups.filter_map(hit).collect::<Vec<_>>()
            });
            for (group, (face, z)) in found {
                let point = [args[1], args[2]].map(|v| v as i32 as f32);
                let position = [point[0], point[1], ray.depth(z)];
                // Of two at one depth the later comes first.
                let to = found_at.partition_point(|&(before, _)| before < z);
                let pick = Pick {
                    mesh,
                    frames: path(&order, i),
                    face,
                    group,
                    position,
                };
                found_at.insert(to, (z, pick));
            }
        }
    }
    if cpu.bus.guest_faulted() {
        return None;
    }
    let Some(array) = com::new_interface(cpu, dll_index(), PICKED, 0, 0) else {
        return Some(E_OUTOFMEMORY);
    };
    if !cpu.bus.guest_probe(array, com::HEADER as usize, true) {
        com::free_interface(cpu, array);
        return None;
    }
    let picks = found_at.into_iter().map(|(_, pick)| pick).collect();
    scene::state(cpu, |s| s.picked.insert(array, Picked { refs: 1, picks }));
    com::write_out(cpu, args[3], array);
    Some(0)
}

/// The frames of a `tree` from its top down to the one at `i`.
fn path(order: &[(u32, Option<usize>)], i: usize) -> Vec<u32> {
    let mut frames = vec![order[i].0];
    let mut above = order[i].1;
    while let Some(i) = above {
        frames.push(order[i].0);
        above = order[i].1;
    }
    frames.reverse();
    frames
}

/// The line of what a camera sees at one point, in the camera's space.
struct Ray {
    from: [f64; 3],
    /// Its z is 1, so a distance along it is a depth.
    way: [f64; 3],
    front: f64,
    back: f64,
    perspective: bool,
    /// -1 where the projection mirrors the picture, else 1.
    side: f64,
}

impl Ray {
    fn new(lens: &viewport::Lens, point: [u32; 2]) -> Ray {
        let [x, y] = [0, 1].map(|i| {
            let away = f64::from(point[i] as i32) - lens.center[i];
            away / lens.scale[i]
        });
        let (from, way) = if lens.perspective {
            ([0.0; 3], [x, y, 1.0])
        } else {
            ([x, y, 0.0], [0.0, 0.0, 1.0])
        };
        Ray {
            from,
            way,
            front: lens.front,
            back: lens.back,
            perspective: lens.perspective,
            side: -(lens.scale[0] * lens.scale[1]).signum(),
        }
    }

    /// The nearest face of a group that faces the camera on this line, and
    /// how far away it is. The log has no group with two such faces.
    fn first(&self, group: &Group, place: &[f32; 16], view: &[f32; 16]) -> Option<(u32, f64)> {
        let seen: Vec<[f64; 3]> = group
            .vertices
            .iter()
            .map(|v| {
                let at = [v[0], v[1], v[2]].map(f32::from_bits);
                let at = frame::transform::moved(at, place);
                frame::transform::moved(at, view).map(f64::from)
            })
            .collect();
        let mut best: Option<(u32, f64)> = None;
        for (face, corners) in render::faces(group).into_iter().enumerate() {
            for i in 2..corners.len() {
                let triangle = [corners[0], corners[i - 1], corners[i]];
                let Some(z) = self.meets(&seen, triangle) else {
                    continue;
                };
                if best.is_none_or(|(_, before)| z < before) {
                    best = Some((face as u32, z));
                }
            }
        }
        best
    }

    /// How far along the line a triangle is, between the front and the
    /// back plane.
    fn meets(&self, seen: &[[f64; 3]], triangle: [u32; 3]) -> Option<f64> {
        let [a, b, c] = triangle.map(|i| seen.get(i as usize).copied());
        let (a, b, c) = (a?, b?, c?);
        let (ab, ac, from) = (sub(b, a), sub(c, a), sub(self.from, a));
        // The camera looks along z, x is to the right and y is up. A face
        // whose corners go round clockwise has its normal towards it.
        let normal = cross(ab, ac);
        let facing = -dot(normal, self.way);
        if facing * self.side <= 0.0 {
            return None;
        }
        let z = dot(normal, from) / facing;
        let turn = cross(from, self.way);
        let u = dot(ac, turn) / facing;
        let v = -dot(ab, turn) / facing;
        let inside = u >= 0.0 && v >= 0.0 && u + v <= 1.0;
        (inside && z >= self.front && z <= self.back).then_some(z)
    }

    /// The depth buffer's value, of which Windows gives 16 bits: 0.909088
    /// at 10, where the exact one is 0.909091.
    fn depth(&self, z: f64) -> f32 {
        let mut depth = (z - self.front) / (self.back - self.front);
        if self.perspective {
            depth *= self.back / z;
        }
        ((depth * 65536.0).floor() / 65536.0) as f32
    }
}

fn sub(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    std::array::from_fn(|i| a[i] - b[i])
}

fn dot(a: [f64; 3], b: [f64; 3]) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

fn cross(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}

pub(super) fn add_ref(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let refs = scene::state(cpu, |s| {
        let array = s.picked.get_mut(&args[0])?;
        array.refs += 1;
        Some(array.refs)
    });
    Some(refs.unwrap_or(0))
}

/// Release. The array holds no reference of its meshes, whose counts don't
/// change with it.
pub(super) fn release(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    if !cpu.bus.guest_probe(args[0], com::HEADER as usize, true) {
        return None;
    }
    let left = scene::state(cpu, |s| {
        let array = s.picked.get_mut(&args[0])?;
        array.refs -= 1;
        let left = array.refs;
        if left == 0 {
            s.picked.remove(&args[0]);
        }
        Some(left)
    });
    if left == Some(0) {
        com::free_interface(cpu, args[0]);
    }
    Some(left.unwrap_or(0))
}

pub(super) fn size(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    Some(scene::state(cpu, |s| {
        s.picked.get(&args[0]).map_or(0, |a| a.picks.len() as u32)
    }))
}

/// GetPick(index, visual, frames, description). Each output can be null.
/// Past the end none is written.
pub(super) fn get(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let &[this, index, mesh, frames, desc] = args else {
        return Some(D3DRMERR_BADVALUE);
    };
    let pick = scene::state(cpu, |s| {
        s.picked.get(&this)?.picks.get(index as usize).cloned()
    });
    let Some(pick) = pick else {
        return Some(BAD_VALUE);
    };
    // The program can have released them since.
    let there = visual::mesh(cpu, pick.mesh) == Some(pick.mesh)
        && pick.frames.iter().all(|&f| frame::object(cpu, f).is_some());
    if !there {
        return Some(BAD_VALUE);
    }
    for (out, size) in [(mesh, 4), (frames, 4), (desc, 20)] {
        if out != 0 && !cpu.bus.guest_probe(out, size, true) {
            return Some(BAD_VALUE);
        }
    }
    if frames != 0 {
        let Some(array) = scene::new_array(cpu, scene::FRAMES, pick.frames)? else {
            return Some(E_OUTOFMEMORY);
        };
        cpu.bus.guest_write_32(frames, array);
    }
    if mesh != 0 {
        visual::retain(cpu, pick.mesh);
        cpu.bus.guest_write_32(mesh, pick.mesh);
    }
    if desc != 0 {
        cpu.bus.guest_write_32(desc, pick.face);
        cpu.bus.guest_write_32(desc + 4, pick.group);
        super::write_floats(cpu, desc + 8, &pick.position);
    }
    Some(0)
}
