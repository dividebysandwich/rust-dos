//! A viewport's Pick and its IDirect3DRMPickedArray on Windows 98 SE.
//!
//! The evidence is in fixtures/probe-d3drm-objects: the last part of
//! objects-win98se.txt, and cases-win98se.txt.

use super::render::{places, tree};
use super::visual::Group;
use super::{BAD_VALUE, Cpu, D3DRMERR_BADVALUE, E_OUTOFMEMORY, com, dll_index};
use super::{builder, frame, render, scene, viewport, visual};

/// IDirect3DRMPickedArray's vtable.
const PICKED: usize = 38;

/// What a point of the target shows of one group of a mesh.
#[derive(Clone, Debug, Default)]
struct Pick {
    /// The mesh, or the mesh builder that is a visual itself.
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
/// first, each face on its own. The scene counts as it is now, drawn or
/// not, but the viewport sees it from where it last saw its camera, and
/// sees a camera that moved only after this. Textures among the visuals
/// don't count, nor do faces turned away. Whatever a group's quality or
/// alpha, it is found.
pub(super) fn pick(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let Some(at) = viewport::block(cpu, args[0]) else {
        return Some(D3DRMERR_BADVALUE);
    };
    if !cpu.bus.guest_probe(args[3], 4, true) {
        // Windows writes to a null output, which raises an access
        // violation in the program.
        return Some(BAD_VALUE);
    }
    let Some(seen) = viewport::view_of(cpu, at) else {
        return Some(BAD_VALUE);
    };
    let point = [args[1], args[2]].map(|v| f64::from(v as i32));
    let camera = viewport::camera_of(cpu, at);
    let root = frame::top(cpu, camera);
    let order = tree::<true>(cpu, root);
    let there = places(cpu, &order, render::IDENTITY)?;
    // Its first row and column aren't in the viewport either.
    let inside = [0, 1].iter().all(|&i| {
        let [from, size] = [seen.area[i], seen.area[i + 2]].map(f64::from);
        point[i] > from && point[i] < from + size
    });
    let ray = Ray::new(&viewport::lens(cpu, at), point);
    let mut found_at: Vec<(f64, Pick)> = Vec::new();
    // Of hits of one depth the frames' order decides, and the sort modes
    // don't count (moving-win98se.txt, "pick order").
    for (i, mesh) in in_turn(cpu, &order) {
        let place = &there[i];
        builder::draw_as(cpu, mesh);
        let found = scene::state(cpu, |s| {
            let groups = s.meshes.get(&mesh).map(|m| m.groups.iter());
            let groups = groups.into_iter().flatten().enumerate();
            let mut all = Vec::new();
            for (id, group) in groups.filter(|_| inside) {
                let hits = ray.faces(group, place, &seen.view);
                all.extend(hits.into_iter().map(|(face, z)| (id as u32, face, z)));
            }
            all
        });
        for (group, face, z) in found {
            let position = [point[0] as f32, point[1] as f32, ray.depth(z)];
            let own = builder::picked(cpu, mesh, group, face);
            let (group, face) = own.map_or((group, face), |face| (0, face));
            let pick = Pick {
                mesh,
                frames: path(&order, i),
                face,
                group,
                position,
            };
            found_at.push((z, pick));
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
    // Last, since a call that runs again after a missing page has to see
    // the camera at its old place once more.
    for &(node, _) in &order {
        frame::transform::refresh(cpu, node);
    }
    sort(&mut found_at);
    let picks = found_at.into_iter().map(|(_, pick)| pick).collect();
    scene::state(cpu, |s| s.picked.insert(array, Picked { refs: 1, picks }));
    com::write_out(cpu, args[3], array);
    Some(0)
}

/// The visuals of the frames of a `tree`, each with its frame's place
/// there: a frame's own and those of the frames among them in the order
/// that they were added, then those of the frames under it.
fn in_turn(cpu: &mut Cpu, order: &[(u32, Option<usize>)]) -> Vec<(usize, u32)> {
    let mut under = render::below(order);
    let mut all = Vec::new();
    // Frames, and visuals of one.
    let mut pending = vec![(0, None)];
    while let Some((i, visual)) = pending.pop() {
        if let Some(visual) = visual {
            all.push((i, visual));
            continue;
        }
        let mut next = std::mem::take(&mut under[i]).into_iter().peekable();
        let mut turns = Vec::new();
        for visual in scene::visuals(cpu, order[i].0) {
            // The tree has the frames among them first, in this order.
            turns.push(match next.next_if(|&at| order[at].0 == visual) {
                Some(frame) => (frame, None),
                None => (i, Some(visual)),
            });
        }
        turns.extend(next.map(|frame| (frame, None)));
        pending.extend(turns.into_iter().rev());
    }
    all
}

/// Sort by the depth. Those of one depth come out in the order that the
/// C library's sort for short lists leaves, which all the logs agree with:
/// the first of the farthest changes places with the last, and so on.
fn sort<T>(list: &mut [(f64, T)]) {
    for last in (1..list.len()).rev() {
        let mut farthest = 0;
        for i in 1..=last {
            if list[i].0 > list[farthest].0 {
                farthest = i;
            }
        }
        list.swap(farthest, last);
    }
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
    fn new(lens: &viewport::Lens, point: [f64; 2]) -> Ray {
        // Of two faces with a side at the point, the one to its right is
        // hit, or else the one below, as when they are drawn.
        let nudge = [1e-6, 1e-9];
        let [x, y] = [0, 1].map(|i| {
            let away = point[i] + nudge[i] - lens.center[i];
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

    /// The faces of a group that face the camera on this line, and how far
    /// away each is.
    fn faces(&self, group: &Group, place: &[f32; 16], view: &[f32; 16]) -> Vec<(u32, f64)> {
        let seen: Vec<[f64; 3]> = group
            .vertices
            .iter()
            .map(|v| {
                let at = [v[0], v[1], v[2]].map(f32::from_bits);
                let at = frame::transform::moved(at, place);
                frame::transform::moved(at, view).map(f64::from)
            })
            .collect();
        let mut hits = Vec::new();
        for (face, corners) in render::faces(group).into_iter().enumerate() {
            let hit = (2..corners.len())
                .find_map(|i| self.meets(&seen, [corners[0], corners[i - 1], corners[i]]));
            hits.extend(hit.map(|z| (face as u32, z)));
        }
        hits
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
    let mesh_there = visual::mesh(cpu, pick.mesh).or_else(|| visual::builder(cpu, pick.mesh));
    let there = mesh_there == Some(pick.mesh)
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

#[cfg(test)]
mod tests {
    use super::sort;

    /// objects-win98se.txt ("one mesh twice") and cases-win98se.txt ("three
    /// meshes at one depth", "a frame among the visuals"): what the scene
    /// has in its order, and Windows' list.
    #[test]
    fn picks_of_one_depth_come_in_windows_order() {
        for (depths, order) in [
            (&[10., 30., 30., 8.][..], &[3, 0, 2, 1][..]),
            (&[10., 10., 10.], &[1, 2, 0]),
            (&[10., 9., 8., 9., 8., 6.], &[5, 2, 4, 3, 1, 0]),
        ] {
            let mut list: Vec<(f64, usize)> = depths
                .iter()
                .copied()
                .enumerate()
                .map(|(i, z)| (z, i))
                .collect();
            sort(&mut list);
            let got: Vec<usize> = list.into_iter().map(|(_, i)| i).collect();
            assert_eq!(got, order);
        }
    }
}
