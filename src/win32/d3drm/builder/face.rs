//! Retained Mode's faces as objects, on Windows 98 SE (faces-win98se.txt in
//! fixtures/probe-d3drm-builder, and facelist-win98se.txt for those that a
//! builder makes and lists).
//!
//! A program makes a face, gives it its corners and its look, and adds it
//! to a mesh builder. From then on the two are one: what either changes of
//! the face, the other has too. When the builder goes, the face is one by
//! itself again. So a face is kept as one of a builder: one of its own, or
//! the one that it was added to.

use std::collections::HashMap;

use super::{BAD_TYPE, BAD_VALUE, Builder, Cpu, D3DRMERR_BADVALUE, E_OUTOFMEMORY, Look, Point};
use super::{com, dll_index, float, scene, visual, write_floats};

/// D3DRMERR_FACEUSED: MAKE_DDHRESULT(784).
const FACE_USED: u32 = 0x8876_0310;

#[derive(Clone, Debug, Default)]
pub(in crate::win32::d3drm) struct Object {
    /// The block of the builder that it was added to, or 0.
    builder: u32,
    /// Its number among that one's faces.
    at: u32,
    /// The builder with it alone, before that.
    own: Builder,
}

crate::state_fields!(Object { builder, at, own });

impl Object {
    /// The texture and the material that it holds itself.
    pub(in crate::win32::d3drm) fn held(&self) -> Vec<u32> {
        self.own.held()
    }

    /// The size of what it has itself (`Builder::words`).
    pub(in crate::win32::d3drm) fn words(&self) -> usize {
        self.own.words()
    }
}

/// Whether a list with that many has room for as many again. `room` goes
/// through every face there is, so it is only asked each time that a list
/// has doubled, and not for the few corners that most faces have.
fn room(cpu: &mut Cpu, count: usize) -> bool {
    count < 64 || !count.is_power_of_two() || visual::room(cpu, 12 * count)
}

/// CreateFace(out).
pub(in crate::win32::d3drm) fn create(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let Some(root) = super::super::root(cpu, args[0]) else {
        return Some(D3DRMERR_BADVALUE);
    };
    if !com::write_out(cpu, args[1], 0) {
        return Some(BAD_VALUE);
    }
    let Some(base) = visual::new_face(cpu, root) else {
        return Some(E_OUTOFMEMORY);
    };
    let own = Builder {
        faces: vec![super::Face::default()],
        looks: vec![Look::default()],
        ..Builder::default()
    };
    let face = Object {
        own,
        ..Object::default()
    };
    scene::state(cpu, |s| s.faces.insert(base, face));
    // IDirect3DRM3 gives the second version, by its prototype.
    let version = com::interface_of(cpu, dll_index(), args[0]).map_or(0, |(table, _)| table);
    let index = u32::from(version == 2);
    com::write_out(cpu, args[1], base + index * com::HEADER);
    Some(0)
}

/// The version of an interface that names a builder, from 0.
fn version(this: u32, base: u32) -> u32 {
    this.wrapping_sub(base) / com::HEADER
}

/// CreateFace(out) of a mesh builder: a face without corners, behind the
/// others.
pub(in crate::win32::d3drm) fn create_in(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let Some(base) = visual::builder(cpu, args[0]) else {
        return Some(D3DRMERR_BADVALUE);
    };
    if !com::write_out(cpu, args[1], 0) {
        return Some(BAD_VALUE);
    }
    let count = scene::state(cpu, |s| s.builders.get(&base).map_or(0, |b| b.faces.len()));
    if !room(cpu, count) {
        return Some(E_OUTOFMEMORY);
    }
    let Some(face) = make(cpu, base, &[count as u32]).and_then(|mut made| made.pop()) else {
        return Some(E_OUTOFMEMORY);
    };
    scene::state(cpu, |s| {
        if let Some(b) = s.builders.get_mut(&base) {
            b.stale = true;
            let look = b.look(Look::default());
            b.faces.push(super::Face {
                look,
                ..super::Face::default()
            });
        }
    });
    let view = u32::from(version(args[0], base) == 2);
    com::write_out(cpu, args[1], face + view * com::HEADER);
    Some(0)
}

/// New objects for the faces of the builder `base` with these numbers, each
/// with one reference. The builder holds none of its faces' objects
/// (facelist-win98se.txt), so a face can have had one before that went. None
/// without memory, or if a page has to be waited for: then there is none of
/// them.
fn make(cpu: &mut Cpu, base: u32, numbers: &[u32]) -> Option<Vec<u32>> {
    let root = visual::root_of(cpu, base)?;
    let made = visual::new_faces(cpu, root, numbers.len())?;
    scene::state(cpu, |s| {
        for (&face, &at) in made.iter().zip(numbers) {
            let object = Object {
                builder: base,
                at,
                ..Object::default()
            };
            s.faces.insert(face, object);
        }
    });
    Some(made)
}

/// The objects of a builder's faces `range`, each with a new reference. A
/// face keeps the object that it has, but for one that is going. None as
/// `make` gives it: then nothing has changed.
fn objects(cpu: &mut Cpu, base: u32, range: std::ops::Range<u32>) -> Option<Vec<u32>> {
    let mut all: HashMap<u32, u32> = scene::state(cpu, |s| {
        let own = s.faces.iter().filter(|(_, f)| f.builder == base);
        let own = own.filter(|(face, _)| s.objects.get(*face).is_some_and(|o| o.stays()));
        own.map(|(&face, f)| (f.at, face)).collect()
    });
    let missing: Vec<u32> = range.clone().filter(|at| !all.contains_key(at)).collect();
    let made = make(cpu, base, &missing)?;
    for face in range.clone().filter_map(|at| all.get(&at)) {
        visual::retain(cpu, *face);
    }
    all.extend(missing.into_iter().zip(made));
    Some(range.map(|at| all[&at]).collect())
}

/// Write an array of a builder's faces `range` to `out`. AddFaces asks for
/// those that it is about to add. None if a page has to be waited for: then,
/// and without memory, nothing has changed.
pub(super) fn give_list(
    cpu: &mut Cpu,
    base: u32,
    range: std::ops::Range<u32>,
    out: u32,
) -> Option<u32> {
    let Some(array) = scene::array_block(cpu, scene::FACES)? else {
        return Some(E_OUTOFMEMORY);
    };
    let Some(faces) = objects(cpu, base, range) else {
        com::free_interface(cpu, array);
        return (!cpu.bus.guest_faulted()).then_some(E_OUTOFMEMORY);
    };
    scene::fill_array(cpu, array, faces);
    com::write_out(cpu, out, array);
    Some(0)
}

/// GetFaces(array): all of the builder's faces. It succeeds without an
/// output too.
pub(in crate::win32::d3drm) fn list(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let Some(base) = visual::builder(cpu, args[0]) else {
        return Some(D3DRMERR_BADVALUE);
    };
    if args[1] == 0 {
        return Some(0);
    }
    if !cpu.bus.guest_probe(args[1], 4, true) {
        return Some(BAD_VALUE);
    }
    let count = scene::state(cpu, |s| s.builders.get(&base).map_or(0, |b| b.faces.len()));
    give_list(cpu, base, 0..count as u32, args[1])
}

/// GetFace(number, out) of the second and third versions. Past the last
/// face Windows' second version says that it worked and gives a pointer to
/// something else. Here it fails as the third one does.
pub(in crate::win32::d3drm) fn one(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let Some(base) = visual::builder(cpu, args[0]) else {
        return Some(D3DRMERR_BADVALUE);
    };
    if !com::write_out(cpu, args[2], 0) {
        return Some(BAD_VALUE);
    }
    let count = scene::state(cpu, |s| s.builders.get(&base).map_or(0, |b| b.faces.len()));
    let at = args[1];
    if at as usize >= count {
        return Some(BAD_VALUE);
    }
    let Some(faces) = objects(cpu, base, at..at + 1) else {
        return Some(E_OUTOFMEMORY);
    };
    let view = u32::from(version(args[0], base) == 2);
    com::write_out(cpu, args[2], faces[0] + view * com::HEADER);
    Some(0)
}

/// Run `f` with the builder that has the face, and its number there.
fn with<T>(cpu: &mut Cpu, this: u32, f: impl FnOnce(&Builder, usize) -> T) -> Option<T> {
    let (_, base) = visual::face(cpu, this)?;
    scene::state(cpu, |s| {
        let face = s.faces.get(&base)?;
        let builder = match face.builder {
            0 => &face.own,
            at => s.builders.get(&at)?,
        };
        let at = face.at as usize;
        (at < builder.faces.len()).then(|| f(builder, at))
    })
}

/// The same, to change it.
fn change<T>(cpu: &mut Cpu, this: u32, f: impl FnOnce(&mut Builder, usize) -> T) -> Option<T> {
    let (_, base) = visual::face(cpu, this)?;
    scene::state(cpu, |s| {
        let face = s.faces.get_mut(&base)?;
        let builder = match face.builder {
            0 => &mut face.own,
            at => s.builders.get_mut(&at)?,
        };
        builder.stale = true;
        let at = face.at as usize;
        (at < builder.faces.len()).then(|| f(builder, at))
    })
}

/// Whether the face is in no builder. None if `this` is none.
fn alone(cpu: &mut Cpu, this: u32) -> Option<bool> {
    let (_, base) = visual::face(cpu, this)?;
    scene::state(cpu, |s| Some(s.faces.get(&base)?.builder == 0))
}

/// AddFace(face) of a mesh builder. A face can only be in one, and once.
pub(in crate::win32::d3drm) fn add(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let Some(base) = visual::builder(cpu, args[0]) else {
        return Some(D3DRMERR_BADVALUE);
    };
    let Some((_, face)) = visual::face(cpu, args[1]) else {
        return Some(match args[1] {
            0 => D3DRMERR_BADVALUE,
            _ => BAD_TYPE,
        });
    };
    if alone(cpu, face) != Some(true) {
        return Some(FACE_USED);
    }
    let count = scene::state(cpu, |s| s.builders.get(&base).map_or(0, |b| b.faces.len()));
    if !room(cpu, count) {
        return Some(E_OUTOFMEMORY);
    }
    // The references of its look that the builder has already.
    let spare = scene::state(cpu, |s| {
        let object = s.faces.get_mut(&face)?;
        let b = s.builders.get_mut(&base)?;
        b.stale = true;
        let mut own = std::mem::take(&mut object.own);
        object.builder = base;
        object.at = b.faces.len() as u32;
        let from = [b.points.len() as u32, b.normals.len() as u32];
        let looks = b.looks.len();
        let mut new = own.faces.swap_remove(0);
        new.look = b.look(own.looks[new.look as usize].clone());
        for corner in &mut new.corners {
            *corner = [corner[0] + from[0], corner[1].wrapping_add(from[1])];
        }
        b.points.append(&mut own.points);
        b.normals.append(&mut own.normals);
        b.faces.push(new);
        Some(match b.looks.len() > looks {
            true => Vec::new(),
            false => own.held(),
        })
    });
    for held in spare.unwrap_or_default() {
        visual::drop_ref(cpu, held);
    }
    Some(0)
}

/// The builder `base` has gone or was emptied: the faces that were in it
/// keep what they had there.
pub(in crate::win32::d3drm) fn leave(cpu: &mut Cpu, base: u32, builder: &Builder) {
    let held = scene::state(cpu, |s| {
        let mut held = Vec::new();
        for object in s.faces.values_mut().filter(|f| f.builder == base) {
            let mut own = Builder::default();
            if let Some(face) = builder.faces.get(object.at as usize) {
                let mut alone = face.clone();
                for (i, corner) in alone.corners.iter_mut().enumerate() {
                    let [point, normal] = corner.map(|i| i as usize);
                    own.points.push(builder.points[point].clone());
                    let normal = builder.normals.get(normal).copied();
                    own.normals.push(normal.unwrap_or_default());
                    *corner = [i as u32; 2];
                }
                own.looks.push(builder.looks[alone.look as usize].clone());
                alone.look = 0;
                own.faces.push(alone);
            }
            held.extend(own.held());
            *object = Object {
                own,
                ..Object::default()
            };
        }
        held
    });
    for at in held {
        visual::retain(cpu, at);
    }
}

// Its corners.

/// AddVertex(x, y, z): a corner with a point and a normal of its own.
pub(in crate::win32::d3drm) fn add_vertex(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let at = [1, 2, 3].map(|i| float(args[i]));
    let Some(alone) = alone(cpu, args[0]) else {
        return Some(D3DRMERR_BADVALUE);
    };
    let count = with(cpu, args[0], |b, _| b.points.len()).unwrap_or(0);
    if !room(cpu, count) {
        return Some(E_OUTOFMEMORY);
    }
    let done = change(cpu, args[0], |b, i| {
        let before = match alone {
            true => b.across_first(&b.faces[i]),
            false => b.across(&b.faces[i]),
        };
        // Its color counts only if the builder's come from the points.
        b.points.push(Point {
            at,
            color: 0,
            ..Point::default()
        });
        b.normals.push(before);
        let new = [b.points.len() as u32 - 1, b.normals.len() as u32 - 1];
        b.faces[i].corners.push(new);
        let across = b.across(&b.faces[i]);
        if b.faces[i].corners.len() == 3 {
            // Until its third corner it faces nowhere. Those that have no
            // normal yet all get the way that it faces now.
            for [_, normal] in b.faces[i].corners.clone() {
                if let Some(normal) = b.normals.get_mut(normal as usize)
                    && *normal == [0.0; 3]
                {
                    *normal = across;
                }
            }
        }
    });
    Some(done.map_or(D3DRMERR_BADVALUE, |()| 0))
}

/// AddVertexAndNormalIndexed(point, normal): a corner with those of the
/// builder that it is in.
pub(in crate::win32::d3drm) fn add_indexed(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let (point, normal) = (args[1], args[2]);
    match alone(cpu, args[0]) {
        None => return Some(D3DRMERR_BADVALUE),
        Some(true) => return Some(super::super::NOT_FOUND),
        Some(false) => {}
    }
    let count = with(cpu, args[0], |b, i| b.faces[i].corners.len()).unwrap_or(0);
    if !room(cpu, count) {
        return Some(E_OUTOFMEMORY);
    }
    let done = change(cpu, args[0], |b, i| {
        let there = (point as usize) < b.points.len() && (normal as usize) < b.normals.len();
        if there {
            b.faces[i].corners.push([point, normal]);
        }
        there
    });
    Some(if done == Some(true) { 0 } else { BAD_VALUE })
}

pub(in crate::win32::d3drm) fn vertex_count(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    Some(with(cpu, args[0], |b, i| b.faces[i].corners.len() as u32).unwrap_or(0))
}

/// GetVertexIndex(corner): the number of its point in the builder, or -1
/// past the last one. Windows faults for a face that is in no builder.
pub(in crate::win32::d3drm) fn vertex_index(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let of = |b: &Builder, i: usize| Some(b.faces[i].corners.get(args[1] as usize)?[0]);
    Some(with(cpu, args[0], of).flatten().unwrap_or(u32::MAX))
}

/// Write a point and a normal where the program wants them.
fn give(cpu: &mut Cpu, to: [u32; 2], vectors: [super::Vector; 2]) {
    for (to, vector) in to.into_iter().zip(vectors) {
        if to != 0 {
            write_floats(cpu, to, &vector);
        }
    }
}

/// Each corner's point and normal.
fn corners(b: &Builder, i: usize) -> Vec<[super::Vector; 2]> {
    let corners = b.faces[i].corners.iter();
    let of = |&[point, normal]: &[u32; 2]| {
        let normal = b.normals.get(normal as usize).copied();
        [b.points[point as usize].at, normal.unwrap_or_default()]
    };
    corners.map(of).collect()
}

/// GetVertex(corner, point, normal). The places can be null.
pub(in crate::win32::d3drm) fn vertex(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let Some(all) = with(cpu, args[0], corners) else {
        return Some(D3DRMERR_BADVALUE);
    };
    let Some(&vectors) = all.get(args[1] as usize) else {
        return Some(BAD_VALUE);
    };
    let to = [args[2], args[3]];
    let written = |&at: &u32| at == 0 || cpu.bus.guest_probe(at, 12, true);
    if !to.iter().all(written) {
        return Some(BAD_VALUE);
    }
    give(cpu, to, vectors);
    Some(0)
}

/// GetVertices(count, points, normals). A count too small for the lists
/// fails.
pub(in crate::win32::d3drm) fn vertices(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let [this, count, points, normals] = args[..] else {
        return Some(D3DRMERR_BADVALUE);
    };
    let Some(all) = with(cpu, this, corners) else {
        return Some(D3DRMERR_BADVALUE);
    };
    if !cpu.bus.guest_probe(count, 4, true) {
        return Some(BAD_VALUE);
    }
    let lists = [points, normals].into_iter().filter(|&at| at != 0);
    for list in lists {
        if (cpu.bus.guest_read_32(count) as usize) < all.len()
            || !all.is_empty() && !cpu.bus.guest_probe(list, 12 * all.len(), true)
        {
            return Some(BAD_VALUE);
        }
    }
    cpu.bus.guest_write_32(count, all.len() as u32);
    for (i, &vectors) in all.iter().enumerate() {
        let to = [points, normals].map(|at| match at {
            0 => 0,
            at => at + 12 * i as u32,
        });
        give(cpu, to, vectors);
    }
    Some(0)
}

/// GetNormal(out): that of its last three corners in a builder, of its first
/// three outside one, or zeros without them.
pub(in crate::win32::d3drm) fn normal(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let across = match alone(cpu, args[0]) {
        Some(true) => Builder::across_first,
        _ => Builder::across,
    };
    let Some(normal) = with(cpu, args[0], |b, i| across(b, &b.faces[i])) else {
        return Some(D3DRMERR_BADVALUE);
    };
    if !cpu.bus.guest_probe(args[1], 12, true) {
        return Some(BAD_VALUE);
    }
    write_floats(cpu, args[1], &normal);
    Some(0)
}

/// SetTextureCoordinates(corner, u, v).
pub(in crate::win32::d3drm) fn set_coordinates(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let place = [2, 3].map(|i| float(args[i]));
    let done = change(cpu, args[0], |b, i| {
        let &[point, _] = b.faces[i].corners.get(args[1] as usize)?;
        b.points[point as usize].place = place;
        Some(())
    });
    Some(match done {
        None => D3DRMERR_BADVALUE,
        Some(None) => BAD_VALUE,
        Some(Some(())) => 0,
    })
}

/// GetTextureCoordinates(corner, u, v).
pub(in crate::win32::d3drm) fn coordinates(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let place = with(cpu, args[0], |b, i| {
        let &[point, _] = b.faces[i].corners.get(args[1] as usize)?;
        Some(b.points[point as usize].place)
    });
    let Some(place) = place else {
        return Some(D3DRMERR_BADVALUE);
    };
    let Some(place) = place else {
        return Some(BAD_VALUE);
    };
    if !args[2..].iter().all(|&at| cpu.bus.guest_probe(at, 4, true)) {
        return Some(BAD_VALUE);
    }
    for (&at, value) in args[2..].iter().zip(place) {
        cpu.bus.guest_write_32(at, value.to_bits());
    }
    Some(0)
}

// Its look.

impl Builder {
    /// The look of face `i` for a change to it alone: a copy, if another
    /// face has the same one, whose texture and material go to `held`.
    fn own_look(&mut self, i: usize, held: &mut Vec<u32>) -> &mut Look {
        let look = self.faces[i].look;
        let mut others = self.faces.iter().enumerate();
        if others.any(|(k, face)| k != i && face.look == look) {
            let copy = self.looks[look as usize].clone();
            held.extend([copy.texture, copy.material]);
            self.looks.push(copy);
            self.faces[i].look = self.looks.len() as u32 - 1;
        }
        &mut self.looks[self.faces[i].look as usize]
    }
}

/// SetColor(color) and SetColorRGB(red, green, blue).
pub(in crate::win32::d3drm) fn set_color(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let color = match args {
        [_, packed] => *packed,
        &[_, r, g, b] => super::super::color(float(r), float(g), float(b), 1.0),
        _ => return Some(D3DRMERR_BADVALUE),
    };
    let mut held = Vec::new();
    let done = change(cpu, args[0], |b, i| b.own_look(i, &mut held).color = color);
    for at in held {
        visual::retain(cpu, at);
    }
    Some(done.map_or(D3DRMERR_BADVALUE, |()| 0))
}

pub(in crate::win32::d3drm) fn color(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let color = |b: &Builder, i: usize| b.looks[b.faces[i].look as usize].color;
    Some(with(cpu, args[0], color).unwrap_or(0))
}

/// SetTexture(texture) and SetMaterial(material), or none with a null
/// pointer.
pub(in crate::win32::d3drm) fn set_held<const MATERIAL: bool>(
    cpu: &mut Cpu,
    args: &[u32],
) -> Option<u32> {
    let found = if MATERIAL {
        visual::material(cpu, args[1])
    } else {
        visual::texture(cpu, args[1])
    };
    let new = match (args[1], found) {
        (0, _) => 0,
        (_, Some(new)) => new,
        _ => return Some(BAD_TYPE),
    };
    let place = |look: &Look| match MATERIAL {
        true => look.material,
        false => look.texture,
    };
    let Some(old) = with(cpu, args[0], |b, i| {
        place(&b.looks[b.faces[i].look as usize])
    }) else {
        return Some(D3DRMERR_BADVALUE);
    };
    visual::reach(cpu, old);
    if cpu.bus.guest_faulted() {
        return None;
    }
    let mut held = vec![new];
    change(cpu, args[0], |b, i| {
        let look = b.own_look(i, &mut held);
        match MATERIAL {
            true => look.material = new,
            false => look.texture = new,
        }
    });
    for at in held {
        visual::retain(cpu, at);
    }
    visual::drop_ref(cpu, old);
    visual::settle(cpu, 0)
}

/// GetTexture(out) and GetMaterial(out), as the version of the face's own
/// interface has them, or null.
pub(in crate::win32::d3drm) fn held<const MATERIAL: bool>(
    cpu: &mut Cpu,
    args: &[u32],
) -> Option<u32> {
    let Some((version, _)) = visual::face(cpu, args[0]) else {
        return Some(D3DRMERR_BADVALUE);
    };
    let of = |b: &Builder, i: usize| {
        let look = &b.looks[b.faces[i].look as usize];
        if MATERIAL {
            look.material
        } else {
            look.texture
        }
    };
    let at = with(cpu, args[0], of).unwrap_or(0);
    // IDirect3DRMFace2 has IDirect3DRMTexture3 and IDirect3DRMMaterial2.
    let index = match (version, MATERIAL) {
        (0, _) => 0,
        (_, true) => 1,
        (_, false) => 2,
    };
    let given = if at == 0 { 0 } else { at + index * com::HEADER };
    if !com::write_out(cpu, args[1], given) {
        return Some(BAD_VALUE);
    }
    visual::retain(cpu, at);
    Some(0)
}

/// SetTextureTopology(u, v).
pub(in crate::win32::d3drm) fn set_topology(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let wraps = u32::from(args[1] != 0) | u32::from(args[2] != 0) << 1;
    let done = change(cpu, args[0], |b, i| b.faces[i].wraps = wraps);
    Some(done.map_or(D3DRMERR_BADVALUE, |()| 0))
}

/// GetTextureTopology(u, v): 0 or 1 for each.
pub(in crate::win32::d3drm) fn topology(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let Some(wraps) = with(cpu, args[0], |b, i| b.faces[i].wraps) else {
        return Some(D3DRMERR_BADVALUE);
    };
    if !args[1..].iter().all(|&at| cpu.bus.guest_probe(at, 4, true)) {
        return Some(BAD_VALUE);
    }
    for (i, &at) in args[1..].iter().enumerate() {
        cpu.bus.guest_write_32(at, wraps >> i & 1);
    }
    Some(0)
}
