//! Retained Mode mesh builders on Windows 98 SE: what a program makes a
//! mesh in, by hand or from an X file.
//!
//! The object is like a mesh's or a texture's (`visual`). A builder keeps
//! its points, normals and faces apart; CreateMesh makes groups of them.
//! See fixtures/probe-d3drm-builder.

pub(super) mod face;

use std::collections::{HashMap, HashSet};

use super::material::Material;
use super::scene;
use super::visual::{self, Group, Mesh};
use super::{BAD_TYPE, BAD_VALUE, Cpu, D3DRMERR_BADVALUE, E_OUTOFMEMORY, Vector, com, dll_index};
use super::{cross, float, read_floats, sub, write_floats};
use crate::savestate::Since;
use crate::win32::d3dxof;
use crate::win32::task::{self, Next, Task};

/// D3DRMERR_BADFILE: MAKE_DDHRESULT(788).
const BAD_FILE: u32 = 0x8876_0314;
/// D3DRMERR_FILENOTFOUND: MAKE_DDHRESULT(787).
const FILE_NOT_FOUND: u32 = 0x8876_0313;

#[derive(Clone, Debug)]
pub(super) struct Builder {
    /// Its points, each with its place in the texture and its color.
    points: Vec<Point>,
    normals: Vec<Vector>,
    faces: Vec<Face>,
    /// What the faces look like. The builder holds a reference of each
    /// texture and material here.
    looks: Vec<Look>,
    quality: u32,
    perspective: u32,
    /// D3DRMCOLORSOURCE: from the faces (0) or the points (1).
    source: u32,
    /// The groups in `State::meshes` under its block, which draw it, are
    /// from before a change.
    stale: bool,
    /// The files of textures that a Load has still to ask the program for,
    /// each with the look it is for. The first is asked for first.
    files: Vec<(u32, Vec<u8>)>,
    /// The name that a file gave its mesh.
    name: Vec<u8>,
    /// AddFaces refuses a normal that isn't there, as it does for a builder
    /// that IDirect3DRM3 made (outside-win98se.txt).
    checks: Since<{ scene::NAMES_SAVED }, bool>,
}

#[derive(Clone, Debug)]
struct Point {
    at: Vector,
    place: [f32; 2],
    color: u32,
}

#[derive(Clone, Debug, Default)]
struct Face {
    /// The numbers of each corner's point and normal.
    corners: Vec<[u32; 2]>,
    look: u32,
    /// The texture wraps around: D3DRMMAP_WRAPU and WRAPV.
    wraps: u32,
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
struct Look {
    color: u32,
    /// The blocks of its texture and its material, or 0.
    texture: u32,
    material: u32,
}

impl Default for Look {
    fn default() -> Self {
        Look {
            color: 0xffff_ffff,
            texture: 0,
            material: 0,
        }
    }
}

impl Default for Builder {
    fn default() -> Self {
        Builder {
            points: Vec::new(),
            normals: Vec::new(),
            faces: Vec::new(),
            looks: Vec::new(),
            quality: visual::GOURAUD,
            perspective: 1,
            source: 0,
            stale: true,
            files: Vec::new(),
            name: Vec::new(),
            checks: Since(false),
        }
    }
}

crate::state_fields!(Builder {
    points,
    normals,
    faces,
    looks,
    quality,
    perspective,
    source,
    stale,
    files,
    name,
    checks
});
crate::state_fields!(Point { at, place, color });
crate::state_fields!(Face {
    corners,
    look,
    wraps
});
crate::state_fields!(Look {
    color,
    texture,
    material
});

impl Default for Point {
    fn default() -> Self {
        Point {
            at: [0.0; 3],
            place: [0.0; 2],
            color: 0xffff_ffff,
        }
    }
}

/// D3DRMLIGHT_ON, in a quality.
const LIT: u32 = 8;
/// Its fill modes, the greatest of them D3DRMFILL_SOLID, and its shading.
const FILL: u32 = 0x1c0;
const SOLID: u32 = 0x80;
const SHADE: u32 = 7;

impl Builder {
    /// The textures and materials it holds a reference of.
    pub(super) fn held(&self) -> Vec<u32> {
        let held = self.looks.iter().flat_map(|l| [l.texture, l.material]);
        held.filter(|&at| at != 0).collect()
    }

    /// Its size in words, some for each part included.
    pub(super) fn words(&self) -> usize {
        let corners: usize = self.faces.iter().map(|f| 8 + 2 * f.corners.len()).sum();
        64 + 6 * self.points.len() + 3 * self.normals.len() + corners
    }

    /// The place of a look like that one among its looks.
    fn look(&mut self, look: Look) -> u32 {
        let found = self.looks.iter().position(|l| *l == look);
        found.unwrap_or_else(|| {
            self.looks.push(look);
            self.looks.len() - 1
        }) as u32
    }

    /// The normal of a face, of length 1, or zeros. Only its last three
    /// corners count, also where it isn't flat or turns inwards there
    /// (odd-win98se.txt, "bent").
    fn across(&self, face: &Face) -> Vector {
        match face.corners.len() {
            0..3 => [0.0; 3],
            n => self.turn(face, n - 2),
        }
    }

    /// The normal of a face that is in no mesh builder: that of its first
    /// three corners, whatever comes after them (faces-win98se.txt, "rest").
    fn across_first(&self, face: &Face) -> Vector {
        match face.corners.len() {
            0..3 => [0.0; 3],
            _ => self.turn(face, 1),
        }
    }

    /// The normal at a corner, which goes by the two beside it.
    fn turn(&self, face: &Face, i: usize) -> Vector {
        let n = face.corners.len();
        let at = |i: usize| self.points[face.corners[i % n][0] as usize].at;
        whole(cross(sub(at(i), at(i + n - 1)), sub(at(i + 1), at(i))))
    }

    /// Whether a face is flat and turns the same way at each corner. One
    /// that is a thousandth off is flat. How much more is isn't in the log.
    fn even_face(&self, face: &Face) -> bool {
        let across = self.across(face);
        let n = face.corners.len();
        n == 3 || (0..n).all(|i| super::dot(self.turn(face, i), across) > 0.999)
    }

    /// Give each point one normal, between those of the faces around it.
    fn smooth(&mut self) {
        self.normals = vec![[0.0; 3]; self.points.len()];
        for corner in self.faces.iter_mut().flat_map(|f| &mut f.corners) {
            corner[1] = corner[0];
        }
        self.renew();
    }

    /// Work each normal out again, between those of the faces with it.
    fn renew(&mut self) {
        let mut sums = vec![([0.0; 3], 0.0f32); self.normals.len()];
        for face in &self.faces {
            let normal = self.across(face);
            for &[_, corner] in &face.corners {
                let Some((sum, faces)) = sums.get_mut(corner as usize) else {
                    continue;
                };
                *sum = super::add(*sum, normal);
                *faces += 1.0;
            }
        }
        let mean = |(sum, faces): (Vector, f32)| match faces {
            0.0 => sum,
            _ => sum.map(|c| c / faces),
        };
        self.normals = sums.into_iter().map(mean).collect();
    }

    fn even(&mut self) {
        for normal in &mut self.normals {
            *normal = whole(*normal);
        }
    }

    /// The groups of its mesh: one for each look and wraps that its faces
    /// have, the last ones met first. Corners that are alike share a vertex.
    /// With flat shading the vertices don't have their own normals.
    fn groups(&self) -> Vec<Group> {
        type Seen = HashMap<visual::Vertex, u32>;
        let mut groups: Vec<(Group, Seen, HashSet<u32>)> = Vec::new();
        // The place there of the group of a look with its wraps.
        let mut places: HashMap<(&Look, u32), usize> = HashMap::new();
        let lit = self.quality & LIT != 0;
        let smooth = self.quality & SHADE != 0;
        for face in &self.faces {
            if face.corners.len() < 3 {
                continue;
            }
            let look = &self.looks[face.look as usize];
            let i = *places.entry((look, face.wraps)).or_insert_with(|| {
                let group = Group {
                    per_face: face.corners.len() as u32,
                    color: look.color,
                    mapping: face.wraps | if self.perspective != 0 { 4 } else { 0 },
                    quality: self.quality,
                    texture: look.texture,
                    material: Since(look.material),
                    ..Group::default()
                };
                groups.push((group, Seen::new(), HashSet::new()));
                groups.len() - 1
            });
            let (group, seen, first) = &mut groups[i];
            if group.per_face != face.corners.len() as u32 || !self.even_face(face) {
                group.per_face = 0;
            }
            group.faces += 1;
            let start = group.data.len() + 1;
            group.data.push(face.corners.len() as u32);
            for &[point, normal] in &face.corners {
                let point = &self.points[point as usize];
                let normal = self.normals.get(normal as usize).copied();
                let normal = normal.filter(|_| smooth);
                let color = match self.source {
                    0 => group.color,
                    _ => point.color,
                };
                let mut vertex = [0; 9];
                let floats = [point.at, normal.unwrap_or_default()].concat();
                let floats = floats.into_iter().chain(point.place).map(f32::to_bits);
                for (word, float) in vertex.iter_mut().zip(floats) {
                    *word = float;
                }
                vertex[8] = color;
                let vertices = &mut group.vertices;
                let index = *seen.entry(vertex).or_insert_with(|| {
                    vertices.push(vertex);
                    vertices.len() as u32 - 1
                });
                group.data.push(index);
            }
            if lit && !smooth {
                self.flatten(face, group, start, first);
            }
        }
        // Flat faces with as many corners each go without their counts.
        for (group, ..) in &mut groups {
            if group.per_face != 0 {
                let each = group.per_face as usize + 1;
                let faces = group.data.chunks_exact(each);
                group.data = faces.flat_map(|f| &f[1..]).copied().collect();
            }
        }
        groups.into_iter().rev().map(|(group, ..)| group).collect()
    }

    /// Flat shading takes the light at a face's first vertex, and that has
    /// the face's own normal: the first of its vertices that isn't another
    /// face's first already comes to the front. With none left the first
    /// one gets a copy, which isn't in the log.
    fn flatten(&self, face: &Face, group: &mut Group, start: usize, first: &mut HashSet<u32>) {
        let normal = self.across(face).map(f32::to_bits);
        let corners = &mut group.data[start..];
        match corners.iter().position(|&v| !first.contains(&v)) {
            Some(i) => corners.rotate_left(i),
            None => {
                group.vertices.push(group.vertices[corners[0] as usize]);
                corners[0] = group.vertices.len() as u32 - 1;
            }
        }
        first.insert(corners[0]);
        group.vertices[corners[0] as usize][3..6].copy_from_slice(&normal);
    }
}

/// `v` with a length of 1, or `v` itself without one.
fn whole(v: Vector) -> Vector {
    if super::dot(v, v) == 0.0 {
        v
    } else {
        super::normalize(v)
    }
}

pub(super) fn create(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let Some(root) = super::root(cpu, args[0]) else {
        return Some(D3DRMERR_BADVALUE);
    };
    if !com::write_out(cpu, args[1], 0) {
        return Some(BAD_VALUE);
    }
    let Some(base) = visual::new_builder(cpu, root) else {
        return Some(E_OUTOFMEMORY);
    };
    // Each root gives its own version of the interface.
    let version = com::interface_of(cpu, dll_index(), args[0]).map_or(0, |(table, _)| table);
    let builder = Builder {
        // Only the third one's has perspective correction
        // (faces-win98se.txt).
        perspective: u32::from(version == 2),
        checks: Since(version == 2),
        ..Builder::default()
    };
    scene::state(cpu, |s| s.builders.insert(base, builder));
    com::write_out(cpu, args[1], base + version as u32 * com::HEADER);
    Some(0)
}

/// Run `f` with a builder to look at.
fn with<T>(cpu: &mut Cpu, this: u32, f: impl FnOnce(&Builder) -> T) -> Option<T> {
    let base = visual::builder(cpu, this)?;
    scene::state(cpu, |s| s.builders.get(&base).map(f))
}

/// Run `f` with a builder to change.
fn change<T>(cpu: &mut Cpu, this: u32, f: impl FnOnce(&mut Builder) -> T) -> Option<T> {
    let base = visual::builder(cpu, this)?;
    scene::state(cpu, |s| {
        let builder = s.builders.get_mut(&base)?;
        builder.stale = true;
        Some(f(builder))
    })
}

fn set(cpu: &mut Cpu, args: &[u32], f: impl FnOnce(&mut Builder)) -> Option<u32> {
    let done = change(cpu, args[0], f);
    Some(done.map_or(D3DRMERR_BADVALUE, |()| 0))
}

fn get(cpu: &mut Cpu, args: &[u32], f: impl FnOnce(&Builder) -> u32) -> Option<u32> {
    Some(with(cpu, args[0], f).unwrap_or(0))
}

// Load.

/// D3DRMLOADOPTIONS: where the file is from, and which of its meshes is
/// wanted, the first one without any of these. The rest change nothing.
const SOURCES: u32 = 0xf;
const WHICH: u32 = 0x70;

/// What the program's function for textures is given on the stack: the
/// pointer that it writes to, and the name, which ends in a 0.
const SCRATCH: u32 = 4 + d3dxof::mesh::LONGEST_NAME as u32 + 1;

/// Load(source, name, options, callback, argument): the points, faces and
/// materials of an X file's mesh, behind what the builder has. The
/// program's function gives a texture for each file that the materials
/// name.
pub(super) fn load(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let [this, source, name, options, callback, context] = args[..] else {
        return Some(D3DRMERR_BADVALUE);
    };
    let Some(base) = visual::builder(cpu, this) else {
        return Some(D3DRMERR_BADVALUE);
    };
    if options & WHICH != 0 {
        if name == 0 {
            return Some(BAD_VALUE);
        }
        let what = "MeshBuilder_Load of a mesh by its name or place";
        return crate::win32::not_written(cpu, super::DLL.name, what, com::E_NOTIMPL);
    }
    if source == 0 && options & SOURCES == 0 {
        return Some(FILE_NOT_FOUND);
    }
    let bytes = match d3dxof::source_bytes(cpu, source, options & SOURCES)? {
        Ok(bytes) => bytes,
        Err(_) if cpu.bus.guest_faulted() => return None,
        Err(d3dxof::FILE_NOT_FOUND) => return Some(FILE_NOT_FOUND),
        Err(_) => return Some(BAD_FILE),
    };
    let mut part = match d3dxof::mesh::first_mesh(&bytes) {
        Ok(Some(mesh)) => read(mesh),
        Ok(None) => return Some(super::NOT_FOUND),
        Err(_) => return Some(BAD_FILE),
    };
    if !visual::room(cpu, part.builder.words()) {
        return Some(E_OUTOFMEMORY);
    }
    let asks = callback != 0 && !part.builder.files.is_empty();
    // Nothing changes before each page that the call touches is there, the
    // task's stack too: a call that ran again would load the mesh twice.
    visual::reach(cpu, base);
    if asks {
        task::reach(cpu, SCRATCH, 3);
    }
    if cpu.bus.guest_faulted() {
        return None;
    }
    let Some(root) = visual::root_of(cpu, base) else {
        return Some(D3DRMERR_BADVALUE);
    };
    for (look, material) in std::mem::take(&mut part.materials).into_iter().enumerate() {
        let Some(at) = visual::new_material(cpu, root) else {
            for held in part.builder.held() {
                visual::drop_ref(cpu, held);
            }
            return visual::settle(cpu, E_OUTOFMEMORY);
        };
        scene::state(cpu, |s| s.materials.insert(at, material));
        part.builder.looks[look].material = at;
    }
    if callback == 0 {
        // Windows would read them itself, which LoadTexture has to be
        // there for.
        for (_, name) in std::mem::take(&mut part.builder.files) {
            cpu.bus.log_string(&format!(
                "[D3DRM] {} isn't loaded: the program gave no function for its mesh's textures",
                crate::dosstr::from_bytes(&name)
            ));
        }
    }
    change(cpu, base, |b| b.join(part));
    if !asks {
        return visual::settle(cpu, 0);
    }
    let vars = vec![base, callback, context];
    task::start(cpu, task::RETAINED_TEXTURES, vars, SCRATCH)
}

/// The task: it asks the program for one texture after another. One that
/// it fails to give leaves the material without a texture, and the mesh
/// loads all the same.
pub(in crate::win32) fn textures(cpu: &mut Cpu, task: &mut Task, answer: u32) -> Next {
    let (base, out) = (task.var(0), task.scratch);
    let next = |cpu: &mut Cpu| scene::state(cpu, |s| s.builders.get(&base)?.files.first().cloned());
    if task.step == 1 {
        // The builder takes the reference that the function gives. What a
        // failure leaves there doesn't count, wherever it points, and a
        // pointer that can't be read is no texture.
        let given = cpu.bus.guest_read_32(out);
        let texture = match answer as i32 {
            0.. => visual::texture(cpu, given),
            _ => None,
        };
        cpu.bus.take_access_violation();
        let new = texture.unwrap_or(0);
        let before = scene::state(cpu, |s| {
            let builder = s.builders.get_mut(&base)?;
            builder.stale = true;
            let (look, _) = (!builder.files.is_empty()).then(|| builder.files.remove(0))?;
            let look = builder.looks.get_mut(look as usize)?;
            Some(std::mem::replace(&mut look.texture, new))
        });
        // The function can have given the builder a texture itself, which
        // this one replaces, or have taken away what this one is for.
        visual::drop_ref(cpu, before.unwrap_or(new));
    }
    let Some((_, name)) = next(cpu) else {
        task.kind = task::RETAINED_DESTROY;
        task.vars = vec![0];
        task.vars.extend(visual::take_leaving(cpu));
        return visual::destroy(cpu, task, 0);
    };
    cpu.bus.guest_write_32(out, 0);
    for (i, byte) in name.into_iter().chain([0]).enumerate() {
        cpu.bus.guest_write_8(out + 4 + i as u32, byte);
    }
    Next::call(task.var(1), &[out + 4, task.var(2), out], 1)
}

/// What a file's mesh brings.
struct Part {
    /// Its points, normals and faces, and a look for each material.
    builder: Builder,
    /// The materials, which are those of its first looks.
    materials: Vec<Material>,
    /// The texture coordinates and the colors, by the numbers of the points
    /// that they are for.
    places: Vec<[f32; 2]>,
    colors: Vec<(u32, u32)>,
}

fn read(mut mesh: d3dxof::mesh::Mesh) -> Part {
    let mut builder = Builder {
        name: mesh.name.take().unwrap_or_default(),
        ..Builder::default()
    };
    let points = mesh.points.iter().map(|at| Point {
        at: at.map(f32::from_bits),
        ..Point::default()
    });
    builder.points = points.collect();
    let mut materials = Vec::new();
    for (i, material) in mesh.materials.iter_mut().enumerate() {
        builder.looks.push(Look {
            color: packed(material.color),
            ..Look::default()
        });
        // That of two files the second texture stays isn't in the logs.
        for file in std::mem::take(&mut material.textures) {
            builder.files.push((i as u32, file));
        }
        let own = Material::with(material.power, material.specular, material.emissive);
        materials.push(own);
    }
    let own_normals = !mesh.face_normals.is_empty() && !mesh.normals.is_empty();
    for (i, face) in mesh.faces.iter().enumerate() {
        // A list with one number has the material of every face, and one
        // with fewer than there are faces leaves the rest without any.
        let look = match mesh.face_materials[..] {
            [all] => Some(all),
            _ => mesh.face_materials.get(i).copied(),
        };
        let look = match look.filter(|&look| (look as usize) < mesh.materials.len()) {
            Some(look) => look,
            None => builder.plain(mesh.materials.len()),
        };
        // A corner without its point is left out, and if the file has
        // normals also one without its normal.
        let corners = face.iter().enumerate().filter_map(|(k, &point)| {
            let normal = match own_normals {
                true => *mesh.face_normals.get(i)?.get(k)?,
                false => 0,
            };
            let there = (point as usize) < mesh.points.len()
                && (!own_normals || (normal as usize) < mesh.normals.len());
            there.then_some([point, normal])
        });
        let corners = corners.collect();
        builder.faces.push(Face {
            corners,
            look,
            wraps: mesh.wraps.get(i).copied().unwrap_or(0),
        });
    }
    if own_normals {
        builder.normals = mesh.normals.iter().map(|n| n.map(f32::from_bits)).collect();
    } else {
        builder.smooth();
        builder.even();
    }
    let places = mesh.coordinates.iter().map(|p| p.map(f32::from_bits));
    let colors = mesh.colors.iter().map(|&(point, c)| (point, packed(c)));
    Part {
        builder,
        materials,
        places: places.collect(),
        colors: colors.collect(),
    }
}

/// A file's color. Its channels are cut off to whole steps of 255.
fn packed([r, g, b, a]: [f32; 4]) -> u32 {
    let [r, g, b, a] = [r, g, b, a].map(|c| (255.0 * c.clamp(0.0, 1.0)) as u32);
    a << 24 | r << 16 | g << 8 | b
}

impl Builder {
    /// Put a file's mesh behind what is here. Its texture coordinates and
    /// colors go to the first points all the same, as on Windows, which
    /// again-win98se.txt has for a second file. A point that the file has none
    /// for keeps its own.
    fn join(&mut self, part: Part) {
        let mut new = part.builder;
        let from = [self.points.len() as u32, self.normals.len() as u32];
        let looks = self.looks.len() as u32;
        let plain = self.looks.iter().position(|l| *l == Look::default());
        let plain = plain.map(|i| i as u32);
        for face in &mut new.faces {
            // Faces without a material are alike whatever file they are of.
            let look = &new.looks[face.look as usize];
            let plain = (*look == Look::default()).then_some(plain).flatten();
            face.look = plain.unwrap_or(looks + face.look);
            for corner in &mut face.corners {
                *corner = [corner[0] + from[0], corner[1] + from[1]];
            }
        }
        self.points.append(&mut new.points);
        self.normals.append(&mut new.normals);
        self.faces.append(&mut new.faces);
        for (look, file) in new.files {
            self.files.push((looks + look, file));
        }
        self.looks.append(&mut new.looks);
        for (point, place) in self.points.iter_mut().zip(part.places) {
            point.place = place;
        }
        if !new.name.is_empty() {
            self.name = new.name;
        }
        if !part.colors.is_empty() {
            self.source = 1;
        }
        for (point, color) in part.colors {
            if let Some(point) = self.points.get_mut(point as usize) {
                point.color = color;
            }
        }
    }
}

// The mesh.

pub(super) fn create_mesh(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let Some(base) = visual::builder(cpu, args[0]) else {
        return Some(D3DRMERR_BADVALUE);
    };
    if !com::write_out(cpu, args[1], 0) {
        return Some(BAD_VALUE);
    }
    let groups = with(cpu, base, Builder::groups)?;
    let mesh = Mesh { groups };
    if !visual::room(cpu, mesh.words()) {
        return Some(E_OUTOFMEMORY);
    }
    let root = visual::root_of(cpu, base)?;
    let Some(made) = visual::give_mesh(cpu, root, mesh) else {
        return Some(E_OUTOFMEMORY);
    };
    com::write_out(cpu, args[1], made);
    Some(0)
}

/// Bring the groups that draw a builder among a frame's visuals up to
/// date. They are kept under its own block.
pub(super) fn draw_as(cpu: &mut Cpu, base: u32) {
    let groups = scene::state(cpu, |s| {
        let builder = s.builders.get_mut(&base).filter(|b| b.stale)?;
        builder.stale = false;
        Some(builder.groups())
    });
    if let Some(groups) = groups {
        // They hold no references of their own: the builder holds each
        // texture and material until it changes, and then this is done
        // again before they are drawn.
        scene::state(cpu, |s| s.meshes.insert(base, Mesh { groups }));
    }
}

/// The number that Pick gives a face of a group of a builder's mesh: its
/// place among the builder's own faces. The group is 0 there.
pub(super) fn picked(cpu: &mut Cpu, base: u32, group: u32, face: u32) -> Option<u32> {
    let place = |b: &Builder| {
        let mut looks = Vec::new();
        let mut places = Vec::new();
        for (i, face) in b.faces.iter().enumerate() {
            if face.corners.len() < 3 {
                continue;
            }
            let look = (&b.looks[face.look as usize], face.wraps);
            let at = looks.iter().position(|&l| l == look);
            let at = at.unwrap_or_else(|| {
                looks.push(look);
                places.push(Vec::new());
                looks.len() - 1
            });
            places[at].push(i as u32);
        }
        let group = places.iter().rev().nth(group as usize)?;
        group.get(face as usize).copied()
    };
    scene::state(cpu, |s| s.builders.get(&base).map(place))?
}

impl Builder {
    /// The program gave it another name, or none.
    pub(super) fn forget_name(&mut self) {
        self.name.clear();
    }
}

/// The name that a builder has from its file.
pub(super) fn name(cpu: &mut Cpu, base: u32) -> Vec<u8> {
    scene::state(cpu, |s| s.builders.get(&base).map(|b| b.name.clone())).unwrap_or_default()
}

// What the builder is made of.

impl Builder {
    /// The look of faces without a material, behind the first `from`.
    fn plain(&mut self, from: usize) -> u32 {
        let found = self.looks[from..]
            .iter()
            .position(|l| *l == Look::default());
        match found {
            Some(i) => (from + i) as u32,
            None => {
                self.looks.push(Look::default());
                self.looks.len() as u32 - 1
            }
        }
    }

    /// GetGeometry's face data: for each face the number of its corners
    /// and each one's point and normal, and a 0 at the end.
    fn face_data(&self) -> Vec<u32> {
        let mut data = Vec::new();
        for face in &self.faces {
            data.push(face.corners.len() as u32);
            data.extend(face.corners.iter().flatten());
        }
        data.push(0);
        data
    }
}

pub(super) fn point_count(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    get(cpu, args, |b| b.points.len() as u32)
}

pub(super) fn normal_count(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    get(cpu, args, |b| b.normals.len() as u32)
}

pub(super) fn face_count(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    get(cpu, args, |b| b.faces.len() as u32)
}

/// GetGeometry(points, vectors, normals, vectors, size, face data), which
/// the first two interfaces call GetVertices. The size counts words. A
/// null list gets the count alone. At a list too short for all of it the
/// call fails, with the ones before it written (short-win98se.txt in
/// fixtures/probe-d3drm-builder).
pub(super) fn geometry(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let lists = with(cpu, args[0], |b| {
        let points = b.points.iter().flat_map(|p| p.at.map(f32::to_bits));
        let normals = b.normals.iter().flat_map(|n| n.map(f32::to_bits));
        [
            (3, points.collect()),
            (3, normals.collect()),
            (1, b.face_data()),
        ]
    });
    let Some(lists): Option<[(usize, Vec<u32>); 3]> = lists else {
        return Some(D3DRMERR_BADVALUE);
    };
    let pairs = args[1..].as_chunks::<2>().0.iter().zip(&lists);
    for (&[count, list], (each, words)) in pairs {
        if count == 0 {
            continue;
        }
        if !cpu.bus.guest_probe(count, 4, true) {
            return Some(BAD_VALUE);
        }
        if list != 0 {
            if (cpu.bus.guest_read_32(count) as usize) < words.len() / each {
                return Some(BAD_VALUE);
            }
            if !cpu.bus.guest_probe(list, 4 * words.len(), true) {
                return Some(BAD_VALUE);
            }
            for (i, &word) in words.iter().enumerate() {
                cpu.bus.guest_write_32(list + 4 * i as u32, word);
            }
        }
        cpu.bus.guest_write_32(count, (words.len() / each) as u32);
    }
    Some(0)
}

/// GetBox(box), zeros without points.
pub(super) fn bounds(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let corners = with(cpu, args[0], |b| {
        let mut points = b.points.iter().map(|p| p.at);
        let first = points.next()?;
        Some(points.fold([first; 2], |[low, high], p| {
            [
                std::array::from_fn(|i| low[i].min(p[i])),
                std::array::from_fn(|i| high[i].max(p[i])),
            ]
        }))
    });
    let Some(corners) = corners else {
        return Some(D3DRMERR_BADVALUE);
    };
    if !cpu.bus.guest_probe(args[1], 24, true) {
        return Some(BAD_VALUE);
    }
    write_floats(cpu, args[1], corners.unwrap_or_default().as_flattened());
    Some(0)
}

/// AddFaces(points, vectors, normals, vectors, face data, faces). Without
/// normals the data has the points alone, and each point gets the mean of
/// the normals around it, which can be shorter than 1.
pub(super) fn add_faces(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let [this, count, points, normal_count, normals, data, out] = args[..] else {
        return Some(D3DRMERR_BADVALUE);
    };
    let Some((before, checks)) = with(cpu, this, |b| {
        ([b.points.len() as u32, b.normals.len() as u32], *b.checks)
    }) else {
        return Some(D3DRMERR_BADVALUE);
    };
    if out != 0 && !cpu.bus.guest_probe(out, 4, true) {
        return Some(BAD_VALUE);
    }
    // A call that fails leaves a null there (faults-win98se.txt).
    if out != 0 {
        cpu.bus.guest_write_32(out, 0);
    }
    if data == 0 || count > MOST || normal_count > MOST {
        return Some(BAD_VALUE);
    }
    let vectors = |cpu: &mut Cpu, at: u32, count: u32| -> Option<Vec<Vector>> {
        if count > 0 && !cpu.bus.guest_probe(at, 12 * count as usize, false) {
            return None;
        }
        (0..count).map(|i| read_floats(cpu, at + 12 * i)).collect()
    };
    let new_points = vectors(cpu, points, count)?;
    let new_normals = vectors(cpu, normals, normal_count)?;
    let mut faces = Vec::new();
    let word = |cpu: &mut Cpu, i: u32| {
        let word = cpu.bus.guest_read_32(data.wrapping_add(4 * i));
        (!cpu.bus.guest_faulted()).then_some(word)
    };
    let mut next = 0;
    loop {
        let corners = word(cpu, next)?;
        if corners == 0 {
            break;
        }
        // Too many, or data that never ends.
        if corners > MOST || next > MOST {
            return Some(BAD_VALUE);
        }
        next += 1;
        let mut face = Face::default();
        for _ in 0..corners {
            let point = word(cpu, next)?;
            next += 1;
            let mut normal = 0;
            if normal_count != 0 {
                normal = word(cpu, next)?;
                next += 1;
            }
            // The first two roots' builders take a normal that isn't there,
            // as two faces of Agile Warrior F-111X's first mission have it.
            // Windows then reads the memory behind its list, and here
            // `groups` takes 0 for it. They take a point too, with what is
            // behind that list, and spoil the heap. That is refused here, and
            // so is the point -1, which the third root takes.
            let missing = checks && normal as i32 >= normal_count as i32;
            if point >= count || normal_count != 0 && missing {
                return Some(BAD_VALUE);
            }
            face.corners
                .push([before[0] + point, before[1].wrapping_add(normal)]);
        }
        faces.push(face);
    }
    if !visual::room(cpu, 12 * new_points.len() + 16 * faces.len()) {
        return Some(E_OUTOFMEMORY);
    }
    // The array first: nothing is added if there is no memory for it, or if
    // the call has to run again for a page of it.
    if out != 0 {
        let base = visual::builder(cpu, this)?;
        let first = with(cpu, this, |b| b.faces.len())? as u32;
        let given = face::give_list(cpu, base, first..first + faces.len() as u32, out);
        if given != Some(0) {
            return given;
        }
    }
    set(cpu, args, |b| {
        let look = b.plain(0);
        let mut new = Builder {
            points: new_points
                .into_iter()
                .map(|at| Point {
                    at,
                    ..Point::default()
                })
                .collect(),
            normals: new_normals,
            ..Builder::default()
        };
        for face in &mut faces {
            face.look = look;
        }
        if normal_count == 0 {
            // The new points' own numbers, for `smooth`.
            for corner in faces.iter_mut().flat_map(|f| &mut f.corners) {
                corner[0] -= before[0];
            }
            new.faces = faces;
            new.smooth();
            faces = new.faces;
            for corner in faces.iter_mut().flat_map(|f| &mut f.corners) {
                *corner = [corner[0] + before[0], corner[1] + before[1]];
            }
        }
        b.points.append(&mut new.points);
        b.normals.append(&mut new.normals);
        b.faces.append(&mut faces);
    })
}

/// More than any program needs, which keeps a bad count from filling the
/// host's memory.
const MOST: u32 = 1 << 22;
/// The same for the normals of one point, each of which a face with a
/// crease angle is held against. Past them, each face gets one of its own.
const MOST_HEADS: usize = 1 << 10;

/// ReserveSpace(points, normals, faces): room for as many. The counts
/// stay as they are. On Windows SetVertex takes a number in that room, which
/// is refused here (triangles-win98se.txt in fixtures/probe-d3drm-device).
pub(super) fn reserve(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    Some(with(cpu, args[0], |_| 0).unwrap_or(D3DRMERR_BADVALUE))
}

/// AddMesh(mesh): a point and a normal for each vertex of its groups.
pub(super) fn add_mesh(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    if with(cpu, args[0], |_| ()).is_none() {
        return Some(D3DRMERR_BADVALUE);
    }
    let Some(mesh) = visual::with_mesh(cpu, args[1], |m| m.clone()) else {
        return Some(if args[1] == 0 { BAD_VALUE } else { BAD_TYPE });
    };
    if !visual::room(cpu, mesh.words()) {
        return Some(E_OUTOFMEMORY);
    }
    let mut held = Vec::new();
    let done = set(cpu, args, |b| {
        for group in &mesh.groups {
            let look = Look {
                color: group.color,
                texture: group.texture,
                material: *group.material,
            };
            let looks = b.looks.len();
            let look = b.look(look);
            if b.looks.len() > looks {
                held.extend([group.texture, *group.material]);
            }
            let from = [b.points.len() as u32, b.normals.len() as u32];
            for vertex in &group.vertices {
                let [x, y, z, nx, ny, nz, u, v, _] = vertex.map(f32::from_bits);
                b.points.push(Point {
                    at: [x, y, z],
                    place: [u, v],
                    color: vertex[8],
                });
                b.normals.push([nx, ny, nz]);
            }
            let there = group.vertices.len() as u32;
            for corners in super::render::faces(group) {
                let corners = corners.iter().filter(|&&v| v < there);
                b.faces.push(Face {
                    corners: corners.map(|v| [from[0] + v, from[1] + v]).collect(),
                    look,
                    // That these come too isn't in the logs.
                    wraps: group.mapping & 3,
                });
            }
        }
    });
    for at in held {
        visual::retain(cpu, at);
    }
    done
}

/// AddMeshBuilder(builder, options): its points, normals and faces behind
/// this one's. The normals get a length of 1. The options changed nothing
/// with the only value tried, 0.
pub(super) fn add_builder(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    if with(cpu, args[0], |_| ()).is_none() {
        return Some(D3DRMERR_BADVALUE);
    }
    let Some(mut other) = with(cpu, args[1], Clone::clone) else {
        return Some(if args[1] == 0 { BAD_VALUE } else { BAD_TYPE });
    };
    if !visual::room(cpu, other.words()) {
        return Some(E_OUTOFMEMORY);
    }
    // A face with a normal that isn't there ends the call once the points and
    // normals are there (faults-win98se.txt, "added").
    let normals = other.normals.len();
    let mut corners = other.faces.iter().flat_map(|f| &f.corners);
    let missing = corners.any(|c| c[1] as usize >= normals);
    if missing {
        other.faces.clear();
        other.looks.clear();
    }
    other.even();
    let mut held = Vec::new();
    let done = set(cpu, args, |b| {
        let from = [b.points.len() as u32, b.normals.len() as u32];
        let mut looks = Vec::new();
        for look in &other.looks {
            let before = b.looks.len();
            looks.push(b.look(look.clone()));
            if b.looks.len() > before {
                held.extend([look.texture, look.material]);
            }
        }
        for face in &mut other.faces {
            face.look = looks[face.look as usize];
            for corner in &mut face.corners {
                *corner = [corner[0] + from[0], corner[1].wrapping_add(from[1])];
            }
        }
        b.points.append(&mut other.points);
        b.normals.append(&mut other.normals);
        b.faces.append(&mut other.faces);
    });
    for at in held {
        visual::retain(cpu, at);
    }
    if missing { Some(BAD_VALUE) } else { done }
}

/// GenerateNormals of the first interface: the corners keep the normals
/// that they share, and those are worked out again.
pub(super) fn renew(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    set(cpu, args, |b| {
        b.renew();
        b.even();
    })
}

/// D3DRMGENERATENORMALS_USECREASEANGLE.
const CREASE: u32 = 2;

/// GenerateNormals(crease, options): with a crease angle, faces around a
/// point that turn away from each other by more have normals of their own
/// there.
pub(super) fn generate_normals(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let (crease, options) = (float(args[1]), args[2]);
    if options & CREASE == 0 {
        return renew(cpu, args);
    }
    set(cpu, args, |b| {
        // The corners at each point, in the order of the faces.
        let mut around: Vec<Vec<(usize, usize)>> = vec![Vec::new(); b.points.len()];
        for (f, face) in b.faces.iter().enumerate() {
            for (c, &[point, _]) in face.corners.iter().enumerate() {
                around[point as usize].push((f, c));
            }
        }
        let across: Vec<Vector> = b.faces.iter().map(|f| b.across(f)).collect();
        let limit = crease.min(std::f32::consts::PI).cos();
        b.normals.clear();
        for corners in around {
            // Each face joins the first normal there that it is close to.
            // Which it joins where more are isn't in the log.
            let first = b.normals.len();
            let mut heads: Vec<Vector> = Vec::new();
            for (f, c) in corners {
                let near = heads
                    .iter()
                    .take(MOST_HEADS)
                    .position(|&h| super::dot(h, across[f]) >= limit);
                let i = near.unwrap_or_else(|| {
                    heads.push(across[f]);
                    b.normals.push([0.0; 3]);
                    heads.len() - 1
                });
                let sum = &mut b.normals[first + i];
                *sum = super::add(*sum, across[f]);
                b.faces[f].corners[c][1] = (first + i) as u32;
            }
        }
        b.even();
    })
}

/// Scale(x, y, z). The normals stay, but turn with an axis that a number
/// below 0 turns.
pub(super) fn scale(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let by = [1, 2, 3].map(|i| float(args[i]));
    set(cpu, args, |b| {
        for point in &mut b.points {
            point.at = std::array::from_fn(|i| point.at[i] * by[i]);
        }
        for normal in &mut b.normals {
            *normal = std::array::from_fn(|i| normal[i] * 1f32.copysign(by[i]));
        }
    })
}

pub(super) fn translate(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let by = [1, 2, 3].map(|i| float(args[i]));
    set(cpu, args, |b| {
        for point in &mut b.points {
            point.at = super::add(point.at, by);
        }
    })
}

/// Empty(options): the builder has nothing any more, the settings of a new
/// one and no perspective correction. What AddFaces checks still goes by the
/// root that made it (short-win98se.txt in fixtures/probe-d3drm-builder), and
/// its name stays (faults-win98se.txt there).
pub(super) fn empty(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let Some(base) = visual::builder(cpu, args[0]) else {
        return Some(D3DRMERR_BADVALUE);
    };
    visual::reach(cpu, base);
    if cpu.bus.guest_faulted() {
        return None;
    }
    let old = change(cpu, base, |b| {
        let new = Builder {
            perspective: 0,
            name: std::mem::take(&mut b.name),
            checks: b.checks,
            ..Builder::default()
        };
        std::mem::replace(b, new)
    })?;
    face::leave(cpu, base, &old);
    for held in old.held() {
        visual::drop_ref(cpu, held);
    }
    visual::settle(cpu, 0)
}

// Its settings.

/// SetQuality(quality). A fill mode that there isn't changes nothing.
pub(super) fn set_quality(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    if args[1] & FILL > SOLID {
        return Some(BAD_VALUE);
    }
    set(cpu, args, |b| b.quality = args[1])
}

pub(super) fn quality(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    get(cpu, args, |b| b.quality)
}

pub(super) fn set_perspective(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    set(cpu, args, |b| b.perspective = args[1])
}

pub(super) fn perspective(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    get(cpu, args, |b| b.perspective)
}

/// SetColorSource(source) takes any value, and any but 0 is the points.
pub(super) fn set_source(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    set(cpu, args, |b| b.source = u32::from(args[1] != 0))
}

pub(super) fn source(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    get(cpu, args, |b| b.source)
}

pub(super) fn set_topology(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let wraps = u32::from(args[1] != 0) | u32::from(args[2] != 0) << 1;
    set(cpu, args, |b| {
        for face in &mut b.faces {
            face.wraps = wraps;
        }
    })
}

/// SetColor(color) and SetColorRGB(red, green, blue): of all its faces.
pub(super) fn set_color(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let color = match args {
        [_, packed] => *packed,
        &[_, r, g, b] => super::color(float(r), float(g), float(b), 1.0),
        _ => return Some(D3DRMERR_BADVALUE),
    };
    set(cpu, args, |b| {
        for look in &mut b.looks {
            look.color = color;
        }
    })
}

/// SetTexture(texture) and SetMaterial(material) of all its faces, or none
/// with a null pointer.
pub(super) fn set_held<const MATERIAL: bool>(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let Some(base) = visual::builder(cpu, args[0]) else {
        return Some(D3DRMERR_BADVALUE);
    };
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
    visual::reach(cpu, base);
    if cpu.bus.guest_faulted() {
        return None;
    }
    let old = change(cpu, base, |b| {
        let place = |look: &mut Look| match MATERIAL {
            true => std::mem::replace(&mut look.material, new),
            false => std::mem::replace(&mut look.texture, new),
        };
        b.looks.iter_mut().map(place).collect::<Vec<_>>()
    })?;
    for _ in &old {
        visual::retain(cpu, new);
    }
    for before in old {
        visual::drop_ref(cpu, before);
    }
    visual::settle(cpu, 0)
}

/// One of its points, normals or their values: past their end the call
/// fails.
fn set_one<T>(
    cpu: &mut Cpu,
    args: &[u32],
    list: impl FnOnce(&mut Builder) -> &mut Vec<T>,
    f: impl FnOnce(&mut T),
) -> Option<u32> {
    let done = change(cpu, args[0], |b| list(b).get_mut(args[1] as usize).map(f));
    Some(match done {
        None => D3DRMERR_BADVALUE,
        Some(None) => BAD_VALUE,
        Some(Some(())) => 0,
    })
}

pub(super) fn set_point(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let at = [2, 3, 4].map(|i| float(args[i]));
    set_one(cpu, args, |b| &mut b.points, |p| p.at = at)
}

pub(super) fn set_normal(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let normal = [2, 3, 4].map(|i| float(args[i]));
    set_one(cpu, args, |b| &mut b.normals, |n| *n = normal)
}

pub(super) fn set_coordinates(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let place = [2, 3].map(|i| float(args[i]));
    set_one(cpu, args, |b| &mut b.points, |p| p.place = place)
}

/// SetVertexColor(index, color) and SetVertexColorRGB(index, red, green,
/// blue).
pub(super) fn set_point_color(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let color = match args {
        [_, _, packed] => *packed,
        &[_, _, r, g, b] => super::color(float(r), float(g), float(b), 1.0),
        _ => return Some(D3DRMERR_BADVALUE),
    };
    set_one(cpu, args, |b| &mut b.points, |p| p.color = color)
}

pub(super) fn point_color(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    get(cpu, args, |b| {
        b.points.get(args[1] as usize).map_or(0, |p| p.color)
    })
}

/// GetTextureCoordinates(index, u, v).
pub(super) fn coordinates(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let place = with(cpu, args[0], |b| {
        b.points.get(args[1] as usize).map(|p| p.place)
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

/// AddVertex(x, y, z) and AddNormal, which return the new one's number.
pub(super) fn add_one<const NORMAL: bool>(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let at = [1, 2, 3].map(|i| float(args[i]));
    let count = with(cpu, args[0], |b| match NORMAL {
        true => b.normals.len(),
        false => b.points.len(),
    });
    // `room` goes through every face there is, so it is only asked each time
    // that the list has doubled, for as much again.
    let count = count.unwrap_or(0);
    if count.is_power_of_two() && !visual::room(cpu, 6 * count) {
        return Some(u32::MAX);
    }
    let number = change(cpu, args[0], |b| {
        if NORMAL {
            b.normals.push(at);
            return b.normals.len() - 1;
        }
        b.points.push(Point {
            at,
            ..Point::default()
        });
        b.points.len() - 1
    });
    Some(number.map_or(u32::MAX, |n| n as u32))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn triangle() -> d3dxof::mesh::Mesh {
        let one = 1f32.to_bits();
        d3dxof::mesh::Mesh {
            points: vec![[0; 3], [0, one, 0], [one, 0, 0]],
            faces: vec![vec![0, 1, 2]],
            ..Default::default()
        }
    }

    /// Windows gives a second file's coordinates to the first points
    /// (builder-win98se.txt, "twice"). A file without any leaves what they
    /// have, and one with a color for one point leaves the others' colors
    /// (again-win98se.txt, "second files").
    #[test]
    fn a_second_file_changes_only_the_points_it_has_something_for() {
        let mut builder = Builder::default();
        let mut mesh = triangle();
        mesh.coordinates = vec![[0.25f32.to_bits(), 0.5f32.to_bits()]; 3];
        mesh.colors = vec![(0, [1.0, 0.0, 0.0, 1.0]), (1, [0.0, 1.0, 0.0, 1.0])];
        builder.join(read(mesh));
        let mut second = triangle();
        second.colors = vec![(1, [0.0, 0.0, 1.0, 1.0])];
        builder.join(read(second));
        let places: Vec<_> = builder.points.iter().map(|p| p.place).collect();
        let [own, none] = [[0.25, 0.5], [0.0; 2]];
        assert_eq!(places, [own, own, own, none, none, none]);
        let colors: Vec<_> = builder.points.iter().map(|p| p.color).collect();
        let white = 0xffff_ffff;
        assert_eq!(
            colors,
            [0xffff_0000, 0xff00_00ff, white, white, white, white]
        );
        assert_eq!(builder.source, 1);
    }

    /// Faces whose material's number is past the list have none, and the
    /// others keep theirs.
    #[test]
    fn faces_past_the_materials_have_none() {
        let mut mesh = triangle();
        mesh.faces.push(vec![0, 1, 2]);
        let blue = d3dxof::mesh::Material {
            color: [0.0, 0.0, 1.0, 1.0],
            ..Default::default()
        };
        mesh.materials = vec![blue];
        mesh.face_materials = vec![1, 0];
        let part = read(mesh);
        let looks = part
            .builder
            .faces
            .iter()
            .map(|f| &part.builder.looks[f.look as usize]);
        let colors: Vec<_> = looks.map(|look| look.color).collect();
        assert_eq!(colors, [0xffff_ffff, 0xff00_00ff]);
        assert_eq!(part.materials.len(), 1);
    }

    /// A builder of a file's text, and its groups.
    fn groups_of(mesh: &str) -> (Builder, Vec<Group>) {
        let file = format!("xof 0302txt 0032\nMesh {{ {mesh} }}");
        let mesh = d3dxof::mesh::first_mesh(file.as_bytes()).unwrap().unwrap();
        let mut builder = Builder::default();
        builder.join(read(mesh));
        let groups = builder.groups();
        (builder, groups)
    }

    const STRIP: &str = "6; 0.0;0.0;0.0;, 0.0;1.0;0.0;, 1.0;0.0;0.0;,
        1.0;1.0;0.0;, 2.0;0.0;0.0;, 2.0;1.0;0.0;;
        4; 3;0,1,2;, 3;2,1,3;, 3;2,3,4;, 3;4,3,5;;";

    /// odd-win98se.txt, "bent": a face's normal is that of its last three
    /// corners, and a group with a bent one keeps the counts in its data.
    #[test]
    fn a_bent_face_has_the_normal_of_its_last_corners() {
        let (builder, groups) = groups_of(
            "5; 0.0;0.0;0.0;, 0.0;1.0;0.0;, 1.0;2.0;1.0;, 2.0;1.0;0.0;, 2.0;0.0;3.0;;
            1; 5;0,1,2,3,4;;",
        );
        let expected = [-0.784_465, -0.588_348, -0.196_116];
        let off = sub(builder.normals[0], expected);
        assert!(super::super::dot(off, off) < 1e-10, "{:?}", builder.normals);
        assert_eq!(groups[0].per_face, 0);
        assert_eq!(groups[0].data, [5, 0, 1, 2, 3, 4]);
    }

    /// The same log, "two indices for four faces" and "wraps, 1 0 and 0 1".
    #[test]
    fn faces_differ_by_their_material_and_their_wraps() {
        let material =
            |color| format!("Material {{ {color};1.0;; 0.0; 0.0;0.0;0.0;; 0.0;0.0;0.0;; }}");
        let [red, green] = ["1.0;0.0;0.0", "0.0;1.0;0.0"].map(material);
        let list = format!("{STRIP} MeshMaterialList {{ 2; 2; 0,1;; {red} {green} }}");
        let (_, groups) = groups_of(&list);
        let found: Vec<_> = groups.iter().map(|g| (g.color, g.faces)).collect();
        let expected = [(0xffff_ffff, 2), (0xff00_ff00, 1), (0xffff_0000, 1)];
        assert_eq!(found, expected);
        let wraps = format!("{STRIP} MeshFaceWraps {{ 4; 1;0;, 0;1;, 0;1;, 1;0;;; }}");
        let (_, groups) = groups_of(&wraps);
        let found: Vec<_> = groups.iter().map(|g| (g.mapping, g.faces)).collect();
        assert_eq!(found, [(6, 2), (5, 2)]);
    }

    /// The same log, "normals for one of two faces" and "a normal that
    /// isn't there": what has no normal in a file with normals goes.
    #[test]
    fn corners_without_their_normal_are_left_out() {
        let normals = "MeshNormals { 1; 0.0;1.0;0.0;; 2; 3;0,0,0;, 3;0,7,0;; }";
        let (builder, groups) = groups_of(&format!("{STRIP} {normals}"));
        let corners: Vec<_> = builder.faces.iter().map(|f| f.corners.len()).collect();
        assert_eq!(corners, [3, 2, 0, 0]);
        assert_eq!(groups[0].faces, 1);
    }
}
