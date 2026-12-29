//! Retained Mode meshes and textures on Windows 98 SE.
//!
//! The program holds a block of interface headers. What the object is
//! made of is host state, by the block's address. See
//! fixtures/probe-d3drm-meshes.

use super::render::Bounds;
use super::{BAD_TYPE, BAD_VALUE, Cpu, D3DRMERR_BADVALUE, E_OUTOFMEMORY, Guid, com, dll_index};
use super::{
    frame, scene,
    scene::{BUILDERS_SAVED, SURFACES_SAVED, VISUALS_SAVED},
};
use crate::savestate::Since;
use crate::win32::ddraw::{
    self,
    surface::{self, Surface},
};
use crate::win32::kernel32;
use crate::win32::stubs;
use crate::win32::task::{self, Next, Task};

/// The first of a mesh's vtables: its own, Object2's and IUnknown's.
const MESH: usize = 24;
const MESH_VIEWS: usize = 3;
/// A texture's: its three versions, Object2's and IUnknown's.
const TEXTURE: usize = MESH + MESH_VIEWS;
const TEXTURE_VIEWS: usize = 5;
/// A material's: its two versions, Object2's and IUnknown's.
const MATERIAL: usize = TEXTURE + TEXTURE_VIEWS;
const MATERIAL_VIEWS: usize = 4;
/// A mesh builder's: its three versions, Object2's and IUnknown's.
const BUILDER: usize = 39;
const BUILDER_VIEWS: usize = 5;
/// A user visual's: its own, Object2's and IUnknown's.
const USER: usize = BUILDER + BUILDER_VIEWS;
const USER_VIEWS: usize = 3;
/// A face's: its two versions, Object2's and IUnknown's.
const FACE: usize = USER + USER_VIEWS;
const FACE_VIEWS: usize = 4;

/// The interfaces of an object of the class with that first vtable.
const fn views_of(first: usize) -> usize {
    match first {
        MESH => MESH_VIEWS,
        TEXTURE => TEXTURE_VIEWS,
        BUILDER => BUILDER_VIEWS,
        USER => USER_VIEWS,
        FACE => FACE_VIEWS,
        _ => MATERIAL_VIEWS,
    }
}

const fn versioned(first: u32, second: u16, third: u16, last: [u8; 8]) -> Guid {
    Guid::new(first, second, third, last)
}
const V1: [u8; 8] = [0xac, 0x48, 0, 0, 0xc0, 0x38, 0x25, 0xa1];
const IID_VISUAL: Guid = versioned(0xeb16_cb04, 0xd271, 0x11ce, V1);
const IID_TEXTURE: Guid = versioned(0xeb16_cb09, 0xd271, 0x11ce, V1);
const IID_TEXTURE2: Guid = versioned(
    0x120f_30c0,
    0x1629,
    0x11d0,
    [0x94, 0x1c, 0, 0x80, 0xc8, 0x0c, 0xfa, 0x7b],
);
const IID_TEXTURE3: Guid = versioned(
    0xff6b_7f73,
    0xa40e,
    0x11d1,
    [0x91, 0xf9, 0, 0, 0xf8, 0x75, 0x8e, 0x66],
);
const IID_FACE: Guid = versioned(0xeb16_cb07, 0xd271, 0x11ce, V1);
const IID_FACE2: Guid = versioned(
    0x4516_ec81,
    0x8f20,
    0x11d0,
    [0x9b, 0x6d, 0, 0, 0xc0, 0x78, 0x1b, 0xc3],
);
const IID_USER_VISUAL: Guid = versioned(
    0x5916_3de0,
    0x6d43,
    0x11cf,
    [0xac, 0x4a, 0, 0, 0xc0, 0x38, 0x25, 0xa1],
);
const IID_MESH: Guid = versioned(
    0xa3a8_0d01,
    0x6e12,
    0x11cf,
    [0xac, 0x4a, 0, 0, 0xc0, 0x38, 0x25, 0xa1],
);

const IID_BUILDER: Guid = versioned(
    0xa3a8_0d02,
    0x6e12,
    0x11cf,
    [0xac, 0x4a, 0, 0, 0xc0, 0x38, 0x25, 0xa1],
);
const IID_BUILDER2: Guid = versioned(
    0x4516_ec77,
    0x8f20,
    0x11d0,
    [0x9b, 0x6d, 0, 0, 0xc0, 0x78, 0x1b, 0xc3],
);
const IID_BUILDER3: Guid = versioned(
    0x4516_ec82,
    0x8f20,
    0x11d0,
    [0x9b, 0x6d, 0, 0, 0xc0, 0x78, 0x1b, 0xc3],
);

const IID_MATERIAL: Guid = versioned(0xeb16_cb0b, 0xd271, 0x11ce, V1);
const IID_MATERIAL2: Guid = versioned(
    0xff6b_7f75,
    0xa40e,
    0x11d1,
    [0x91, 0xf9, 0, 0, 0xf8, 0x75, 0x8e, 0x66],
);

/// What meshes, textures, materials and mesh builders have in common.
#[derive(Clone, Debug, Default)]
pub(super) struct Object {
    refs: u32,
    root: u32,
    app_data: u32,
    /// The program's functions to call when it goes, and their
    /// arguments, in the order it added them.
    callbacks: Vec<(u32, u32)>,
}

/// A vertex as D3DRMVERTEX has it: the position, the normal, the place in
/// the texture and the color.
pub(super) type Vertex = [u32; 9];

#[derive(Clone, Debug, Default)]
pub(super) struct Group {
    pub vertices: Vec<Vertex>,
    /// The vertices of a face, or 0 where each face starts with its own
    /// count.
    pub per_face: u32,
    pub faces: u32,
    pub data: Vec<u32>,
    pub color: u32,
    pub mapping: u32,
    pub quality: u32,
    /// The texture's block, or 0.
    pub texture: u32,
    /// The material's, or 0.
    pub material: Since<SURFACES_SAVED, u32>,
    /// What its vertices were made ready for (`make_ready`).
    pub ready: Since<BUILDERS_SAVED, u32>,
    /// It was drawn with a material and didn't change since, so it is drawn
    /// with highlights, also once the material is gone. A new color,
    /// quality, mapping or texture, other vertices and Translate or Scale
    /// end that, and SetGroupMaterial doesn't. A clone doesn't have it
    /// (fixtures/probe-d3drm-builder, keeps-win98se.txt, "calls", and
    /// flags-win98se.txt, "groups").
    pub shiny: Since<BUILDERS_SAVED, bool>,
    /// What `bounds` found. Every change of a vertex drops it, through
    /// `start_anew`. It isn't saved.
    pub around: Option<Bounds>,
}

/// `Group::ready`: nothing yet, a drawing with light, or one without.
const FOR_LIGHT: u32 = 1;
const FOR_NO_LIGHT: u32 = 2;

impl Group {
    /// Make the vertices ready for a first drawing, with or without light.
    ///
    /// Windows keeps them so until the next SetVertices, Translate or Scale
    /// or a drawing in a frame's color, whatever the quality becomes
    /// (fixtures/probe-d3drm-builder, unlit-win98se.txt, "lit again", and
    /// odd-win98se.txt, "ready" and "alike"). A vertex for light has its
    /// normal's y and z where one without has its two colors.
    pub fn make_ready(&mut self, lit: bool) {
        if *self.ready == 0 {
            *self.ready = if lit { FOR_LIGHT } else { FOR_NO_LIGHT };
        }
    }

    /// It was drawn with a frame's color and material. Its next drawing with
    /// its own makes the vertices ready again, and without light that also
    /// ends its highlights (flags-win98se.txt, "frame's look" and "groups").
    pub fn show_as_frame(&mut self, lit: bool) {
        *self.ready = 0;
        *self.shiny &= lit;
    }

    /// Its vertices are other ones: nothing of an earlier drawing counts.
    pub fn start_anew(&mut self) {
        self.around = None;
        *self.ready = 0;
        *self.shiny = false;
    }

    /// The color and the specular color that a drawing without light gives
    /// a vertex: its own, whatever the group's is, or bits of its normal.
    pub fn unlit_colors(&self, vertex: &Vertex) -> [u32; 2] {
        match *self.ready {
            FOR_LIGHT => [vertex[4], vertex[5]],
            _ => [vertex[8], 0],
        }
    }

    /// Whether `unlit_colors` has a specular one.
    pub fn odd(&self, lit: bool) -> bool {
        !lit && *self.ready == FOR_LIGHT
    }

    /// Whether light falls on its vertices' own normals (`lit_normal`).
    pub fn takes_light(&self) -> bool {
        *self.ready != FOR_NO_LIGHT
    }

    /// The box around its vertices.
    pub fn bounds(&mut self) -> Bounds {
        let vertices = &self.vertices;
        *self.around.get_or_insert_with(|| Bounds::of(vertices))
    }

    /// The normal that light falls on. Once made ready for no light, the
    /// vertices show only the ambient light, as without a normal.
    pub fn lit_normal(&self, vertex: &Vertex) -> super::Vector {
        match *self.ready {
            FOR_NO_LIGHT => [0.0; 3],
            _ => Self::normal(vertex),
        }
    }

    pub fn normal(vertex: &Vertex) -> super::Vector {
        [3, 4, 5].map(|i| f32::from_bits(vertex[i]))
    }

    /// The objects it holds a reference of. Either can be 0.
    fn held(&self) -> [u32; 2] {
        [self.texture, *self.material]
    }
}

#[derive(Clone, Debug, Default)]
pub(super) struct Mesh {
    pub groups: Vec<Group>,
}

#[derive(Clone, Debug, Default)]
pub(super) struct Texture {
    /// The program's D3DRMIMAGE, or 0 for a texture from a surface.
    pub image: u32,
    /// The interface of the program's surface that it was made from, of
    /// which it holds a reference, or 0.
    pub given: Since<SURFACES_SAVED, u32>,
    /// It was drawn, and holds more references of that surface.
    pub drawn: Since<SURFACES_SAVED, bool>,
    colors: u32,
    shades: u32,
    pub decal_size: [f32; 2],
    pub decal_origin: [u32; 2],
    pub decal_scale: u32,
    pub transparent: u32,
    pub transparent_color: u32,
    /// The DirectDraw surface with its pixels, once it was drawn, and
    /// the palette they were read with (`render::texture_surface`).
    pub surface: Since<VISUALS_SAVED, u32>,
    pub palette: Since<VISUALS_SAVED, Vec<u32>>,
    /// The palette that the next surface without mipmaps gets.
    taken: Since<VISUALS_SAVED, Vec<u32>>,
    /// The size of the image that the pixels are from.
    pub size: Since<VISUALS_SAVED, [u32; 2]>,
    /// The program changed the pixels since.
    pub stale: Since<VISUALS_SAVED, bool>,
    /// The surface was made for a texture quality of 2 or more, which
    /// wants mipmaps.
    pub mipmapped: Since<VISUALS_SAVED, bool>,
}

crate::state_fields!(Object {
    refs,
    root,
    app_data,
    callbacks
});
crate::state_fields!(Group {
    vertices,
    per_face,
    faces,
    data,
    color,
    mapping,
    quality,
    texture,
    material,
    ready,
    shiny
} skip { around });
crate::state_fields!(Mesh { groups });
crate::state_fields!(Texture {
    image,
    given,
    drawn,
    colors,
    shades,
    decal_size,
    decal_origin,
    decal_scale,
    transparent,
    transparent_color,
    surface,
    palette,
    taken,
    size,
    stale,
    mipmapped
});

/// The block and the vtable's place, from the class's first, of one of
/// the interfaces of a mesh, a texture, a material or a mesh builder.
fn view<const FIRST: usize>(cpu: &mut Cpu, this: u32) -> Option<(usize, u32)> {
    let (table, base) = com::interface_of(cpu, dll_index(), this)?;
    of_class(cpu, FIRST, table, base, this)
}

/// `view` for the class with the vtable `first`, where `this` has the vtable
/// `table` and names the block `base`.
fn of_class(
    cpu: &mut Cpu,
    first: usize,
    table: usize,
    base: u32,
    this: u32,
) -> Option<(usize, u32)> {
    let index = table.checked_sub(first)?;
    let own = index < views_of(first) && base.checked_add(index as u32 * com::HEADER) == Some(this);
    (own && scene::state(cpu, |s| s.objects.contains_key(&base))).then_some((index, base))
}

/// The block of the mesh, texture, mesh builder or user visual `this` is an
/// interface of. Render asks this for each visual, so its vtable is looked
/// up once.
pub(super) fn object(cpu: &mut Cpu, this: u32) -> Option<u32> {
    let (table, base) = com::interface_of(cpu, dll_index(), this)?;
    let of = |&first: &usize| (first..first + views_of(first)).contains(&table);
    let first = [MESH, TEXTURE, BUILDER, USER].into_iter().find(of)?;
    of_class(cpu, first, table, base, this).map(|(_, base)| base)
}

/// The first vtable of the class and the block of the mesh, texture, mesh
/// builder or material `this` is an interface of.
fn counted(cpu: &mut Cpu, this: u32) -> Option<(usize, u32)> {
    if let Some(base) = mesh(cpu, this) {
        return Some((MESH, base));
    }
    if let Some(base) = texture(cpu, this) {
        return Some((TEXTURE, base));
    }
    if let Some(base) = builder(cpu, this) {
        return Some((BUILDER, base));
    }
    if let Some((_, base)) = view::<USER>(cpu, this) {
        return Some((USER, base));
    }
    if let Some((_, base)) = face(cpu, this) {
        return Some((FACE, base));
    }
    material(cpu, this).map(|base| (MATERIAL, base))
}

/// The IUnknown interface of a mesh, a texture or a mesh builder: its last
/// one.
pub(super) fn unknown(cpu: &mut Cpu, base: u32) -> Option<u32> {
    let base = object(cpu, base)?;
    let (class, _) = counted(cpu, base)?;
    Some(base + (views_of(class) as u32 - 1) * com::HEADER)
}

pub(super) fn builder(cpu: &mut Cpu, this: u32) -> Option<u32> {
    view::<BUILDER>(cpu, this).map(|(_, base)| base)
}

/// A face's: which of its interfaces `this` is, and its block.
pub(super) fn face(cpu: &mut Cpu, this: u32) -> Option<(usize, u32)> {
    view::<FACE>(cpu, this)
}

pub(super) fn new_face(cpu: &mut Cpu, root: u32) -> Option<u32> {
    new::<FACE>(cpu, root)
}

pub(super) fn new_builder(cpu: &mut Cpu, root: u32) -> Option<u32> {
    new::<BUILDER>(cpu, root)
}

/// The root that an object holds.
pub(super) fn root_of(cpu: &mut Cpu, base: u32) -> Option<u32> {
    scene::state(cpu, |s| s.objects.get(&base).map(|o| o.root))
}

/// A mesh object made of `mesh`, with references of what that holds.
pub(super) fn give_mesh(cpu: &mut Cpu, root: u32, mesh: Mesh) -> Option<u32> {
    let base = new::<MESH>(cpu, root)?;
    for held in mesh.groups.iter().flat_map(Group::held) {
        retain(cpu, held);
    }
    scene::state(cpu, |s| s.meshes.insert(base, mesh));
    Some(base)
}

pub(super) fn mesh(cpu: &mut Cpu, this: u32) -> Option<u32> {
    view::<MESH>(cpu, this).map(|(_, base)| base)
}

pub(super) fn texture(cpu: &mut Cpu, this: u32) -> Option<u32> {
    view::<TEXTURE>(cpu, this).map(|(_, base)| base)
}

pub(super) fn material(cpu: &mut Cpu, this: u32) -> Option<u32> {
    view::<MATERIAL>(cpu, this).map(|(_, base)| base)
}

pub(super) fn new_material(cpu: &mut Cpu, root: u32) -> Option<u32> {
    new::<MATERIAL>(cpu, root)
}

/// A new object of a class, with one reference and one to its root.
fn new<const FIRST: usize>(cpu: &mut Cpu, root: u32) -> Option<u32> {
    let views = views_of(FIRST) as u32;
    // The call runs again after a missing page, so nothing is counted
    // before all of them are there.
    super::reach(cpu, root);
    if cpu.bus.guest_faulted() {
        return None;
    }
    let base = com::new_interface(cpu, dll_index(), FIRST, 0, (views - 1) * com::HEADER)?;
    if !cpu.bus.guest_probe(base, (views * com::HEADER) as usize, true) {
        com::free_interface(cpu, base);
        return None;
    }
    for i in 0..views {
        let at = base + i * com::HEADER;
        let table = stubs::vtable_address(dll_index(), FIRST + i as usize);
        cpu.bus.guest_write_32(at, table);
        cpu.bus.guest_write_32(at + 4, base);
    }
    super::add_ref(cpu, &[root])?;
    let object = Object {
        refs: 1,
        root,
        ..Object::default()
    };
    scene::state(cpu, |s| s.objects.insert(base, object));
    Some(base)
}

pub(super) fn retain(cpu: &mut Cpu, base: u32) -> u32 {
    scene::state(cpu, |s| {
        s.objects.get_mut(&base).map_or(0, |o| {
            o.refs += 1;
            o.refs
        })
    })
}

/// Give a reference up. An object without any left waits for `settle`,
/// since the program has functions to call first.
pub(super) fn drop_ref(cpu: &mut Cpu, base: u32) -> u32 {
    // The program's function for its end can take a reference and give it
    // up again. The object goes once, after the function.
    let going = task::current_scratch(cpu, task::RETAINED_DESTROY, |_, vars| {
        vars.iter().skip(1).any(|&at| at == base)
    });
    scene::state(cpu, |s| {
        let Some(object) = s.objects.get_mut(&base) else {
            return 0;
        };
        if object.refs == 0 {
            return 0;
        }
        object.refs -= 1;
        if object.refs == 0 && going.is_none() {
            s.leaving.push(base);
        }
        object.refs
    })
}

/// Bring in what the end of a mesh or a texture touches: its block, its
/// root, its surfaces, and the same of what it holds. A call can't
/// run again after a missing page once the object is gone.
pub(super) fn reach(cpu: &mut Cpu, base: u32) {
    let held = scene::state(cpu, |s| {
        let groups = s.meshes.get(&base).map(|mesh| mesh.groups.iter());
        let groups = groups.into_iter().flatten();
        let builder = s.builders.get(&base);
        let held = builder.into_iter().flat_map(|b| b.held());
        let face = s.faces.get(&base).into_iter().flat_map(|f| f.held());
        held.chain(face)
            .chain(groups.flat_map(Group::held))
            .collect::<Vec<u32>>()
    });
    for at in std::iter::once(base).chain(held) {
        let root = scene::state(cpu, |s| s.objects.get(&at).map(|o| o.root));
        if let Some(root) = root {
            let views = counted(cpu, at).map_or(1, |(first, _)| views_of(first));
            cpu.bus.guest_probe(at, views * com::HEADER as usize, true);
            super::reach(cpu, root);
            let surfaces = with_texture(cpu, at, |t| [*t.surface, *t.given]);
            for surface in surfaces.unwrap_or_default() {
                if surface != 0 {
                    cpu.bus.guest_probe(surface, com::HEADER as usize, true);
                }
            }
        }
    }
}

/// The meshes and textures that wait for their end, for a task that goes
/// on with `destroy`.
pub(super) fn take_leaving(cpu: &mut Cpu) -> Vec<u32> {
    scene::state(cpu, |s| std::mem::take(&mut *s.leaving))
}

/// Return `result` from a call that may have given up the last reference
/// of meshes and textures, once those have gone.
pub(super) fn settle(cpu: &mut Cpu, result: u32) -> Option<u32> {
    let leaving = take_leaving(cpu);
    if leaving.is_empty() {
        return Some(result);
    }
    let vars = std::iter::once(result).chain(leaving).collect();
    task::start(cpu, task::RETAINED_DESTROY, vars, 0)
}

/// The task: its variables are the result and the objects that go. The
/// functions the program added last are called first.
pub(in crate::win32) fn destroy(cpu: &mut Cpu, task: &mut Task, _: u32) -> Next {
    while let Some(&base) = task.vars.get(1) {
        let callback = scene::state(cpu, |s| s.objects.get_mut(&base)?.callbacks.pop());
        if let Some((target, arg)) = callback {
            return Next::call(target, &[base, arg], 1);
        }
        task.vars.remove(1);
        let Some(object) = scene::state(cpu, |s| s.objects.remove(&base)) else {
            continue;
        };
        if let Some(texture) = scene::state(cpu, |s| s.textures.remove(&base)) {
            super::render::forget(cpu, &texture);
        }
        let mesh = scene::state(cpu, |s| s.meshes.remove(&base));
        scene::state(cpu, |s| (s.materials.remove(&base), s.users.remove(&base)));
        if let Some((block, _)) = scene::state(cpu, |s| s.loaded.remove(&base)) {
            kernel32::global_free(cpu, block);
        }
        // The groups that draw a builder hold nothing (`builder::draw_as`).
        let held = match scene::state(cpu, |s| s.builders.remove(&base)) {
            Some(builder) => {
                super::builder::face::leave(cpu, base, &builder);
                builder.held()
            }
            None => {
                let face = scene::state(cpu, |s| s.faces.remove(&base));
                let groups = mesh.unwrap_or_default().groups;
                let groups = groups.iter().flat_map(Group::held);
                groups.chain(face.unwrap_or_default().held()).collect()
            }
        };
        for held in held {
            drop_ref(cpu, held);
        }
        task.vars.extend(take_leaving(cpu));
        com::free_interface(cpu, base);
        super::release(cpu, &[object.root]);
    }
    Next::Done(task.var(0))
}

pub(super) fn add_ref(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let Some((_, base)) = counted(cpu, args[0]) else {
        return Some(0);
    };
    Some(retain(cpu, base))
}

pub(super) fn release(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let Some((_, base)) = counted(cpu, args[0]) else {
        return Some(0);
    };
    reach(cpu, base);
    if cpu.bus.guest_faulted() {
        return None;
    }
    let left = drop_ref(cpu, base);
    settle(cpu, left)
}

pub(super) fn query(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let Some((class, base)) = counted(cpu, args[0]) else {
        return Some(D3DRMERR_BADVALUE);
    };
    let Some(iid) = Guid::read(cpu, args[1]) else {
        return Some(D3DRMERR_BADVALUE);
    };
    let last = views_of(class) as u32 - 1;
    let index = match iid {
        super::OBJECT => 0,
        IID_VISUAL if class != MATERIAL && class != FACE => 0,
        IID_MESH if class == MESH => 0,
        IID_USER_VISUAL if class == USER => 0,
        IID_FACE if class == FACE => 0,
        IID_FACE2 if class == FACE => 1,
        IID_TEXTURE if class == TEXTURE => 0,
        IID_TEXTURE2 if class == TEXTURE => 1,
        IID_TEXTURE3 if class == TEXTURE => 2,
        IID_BUILDER if class == BUILDER => 0,
        IID_BUILDER2 if class == BUILDER => 1,
        IID_BUILDER3 if class == BUILDER => 2,
        IID_MATERIAL if class == MATERIAL => 0,
        IID_MATERIAL2 if class == MATERIAL => 1,
        super::OBJECT2 => last - 1,
        com::IID_IUNKNOWN => last,
        _ => return Some(com::CLASS_E_CLASSNOTAVAILABLE),
    };
    if !com::write_out(cpu, args[2], base + index * com::HEADER) {
        return Some(D3DRMERR_BADVALUE);
    }
    retain(cpu, base);
    Some(0)
}

fn with_object<T>(cpu: &mut Cpu, this: u32, f: impl FnOnce(&mut Object) -> T) -> Option<T> {
    let (_, base) = counted(cpu, this)?;
    scene::state(cpu, |s| s.objects.get_mut(&base).map(f))
}

pub(super) fn set_app_data(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let set = with_object(cpu, args[0], |o| o.app_data = args[1]);
    Some(set.map_or(D3DRMERR_BADVALUE, |()| 0))
}

pub(super) fn app_data(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    Some(with_object(cpu, args[0], |o| o.app_data).unwrap_or(0))
}

/// AddDestroyCallback(function, argument).
pub(super) fn add_callback(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    if args[1] == 0 {
        return Some(BAD_VALUE);
    }
    let added = with_object(cpu, args[0], |o| o.callbacks.push((args[1], args[2])));
    Some(added.map_or(D3DRMERR_BADVALUE, |()| 0))
}

/// DeleteDestroyCallback(function, argument) succeeds without one too.
pub(super) fn delete_callback(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let done = with_object(cpu, args[0], |o| {
        if let Some(i) = o.callbacks.iter().rposition(|&c| c == (args[1], args[2])) {
            o.callbacks.remove(i);
        }
    });
    Some(done.map_or(D3DRMERR_BADVALUE, |()| 0))
}

/// GetClassName(size, name): the size counts the terminating zero.
pub(super) fn class_name(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let [this, size, name] = args[..] else {
        return Some(D3DRMERR_BADVALUE);
    };
    let Some((class, _)) = counted(cpu, this) else {
        return Some(D3DRMERR_BADVALUE);
    };
    let class: &[u8] = match class {
        MESH => b"Mesh\0",
        TEXTURE => b"Texture\0",
        BUILDER => b"Builder\0",
        USER => b"UserVisual\0",
        FACE => b"Face\0",
        _ => b"Material\0",
    };
    give_text(cpu, size, name, class)
}

/// Write a text with its 0 to `name`, and its length to `size`, which has
/// the room there.
fn give_text(cpu: &mut Cpu, size: u32, name: u32, class: &[u8]) -> Option<u32> {
    if !cpu.bus.guest_probe(size, 4, true) {
        return Some(BAD_VALUE);
    }
    if name != 0 {
        if (cpu.bus.guest_read_32(size) as usize) < class.len() {
            return Some(com::E_INVALIDARG);
        }
        if !cpu.bus.guest_probe(name, class.len(), true) {
            return Some(BAD_VALUE);
        }
        for (i, &byte) in class.iter().enumerate() {
            cpu.bus.guest_write_8(name + i as u32, byte);
        }
    }
    cpu.bus.guest_write_32(size, class.len() as u32);
    Some(0)
}

/// GetName(size, name). While SetName is missing, only a mesh builder has
/// one, from its file (odd-win98se.txt, "named"). The others give the size
/// 0 and an empty string. How a short room fails isn't in the log.
pub(super) fn name(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    if counted(cpu, args[0]).is_none() {
        return Some(D3DRMERR_BADVALUE);
    }
    if args[1] == 0 {
        return Some(com::E_INVALIDARG);
    }
    if !cpu.bus.guest_probe(args[1], 4, true) {
        return Some(BAD_VALUE);
    }
    let own = match builder(cpu, args[0]) {
        Some(base) => Some(super::builder::name(cpu, base)),
        None => object(cpu, args[0])
            .and_then(|base| scene::state(cpu, |s| Some(s.loaded.get(&base)?.1.clone()))),
    };
    if let Some(mut own) = own.filter(|own| !own.is_empty()) {
        own.push(0);
        return give_text(cpu, args[1], args[2], &own);
    }
    let room = cpu.bus.guest_read_32(args[1]);
    if args[2] != 0 && room != 0 {
        if !cpu.bus.guest_probe(args[2], 1, true) {
            return Some(BAD_VALUE);
        }
        cpu.bus.guest_write_8(args[2], 0);
    }
    cpu.bus.guest_write_32(args[1], 0);
    Some(0)
}

// User visuals.

/// CreateUserVisual(function, argument, out).
pub(super) fn create_user(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let [this, function, context, out] = args[..] else {
        return Some(D3DRMERR_BADVALUE);
    };
    let Some(root) = super::root(cpu, this) else {
        return Some(D3DRMERR_BADVALUE);
    };
    if !com::write_out(cpu, out, 0) || function == 0 {
        return Some(BAD_VALUE);
    }
    let Some(base) = new::<USER>(cpu, root) else {
        return Some(E_OUTOFMEMORY);
    };
    scene::state(cpu, |s| s.users.insert(base, (function, context)));
    com::write_out(cpu, out, base);
    Some(0)
}

// Meshes.

pub(super) fn create_mesh(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let Some(root) = super::root(cpu, args[0]) else {
        return Some(D3DRMERR_BADVALUE);
    };
    if !com::write_out(cpu, args[1], 0) {
        return Some(BAD_VALUE);
    }
    let Some(base) = new::<MESH>(cpu, root) else {
        return Some(E_OUTOFMEMORY);
    };
    scene::state(cpu, |s| s.meshes.insert(base, Mesh::default()));
    com::write_out(cpu, args[1], base);
    Some(0)
}

/// Clone(outer, iid, out): the copy has its own groups and none of the
/// callbacks or the program's data.
pub(super) fn clone_mesh(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let [this, outer, iid, out] = args[..] else {
        return Some(D3DRMERR_BADVALUE);
    };
    let Some(base) = mesh(cpu, this) else {
        return Some(D3DRMERR_BADVALUE);
    };
    if outer != 0 {
        return Some(com::CLASS_E_NOAGGREGATION);
    }
    if !com::write_out(cpu, out, 0) {
        return Some(BAD_VALUE);
    }
    let (root, words) = scene::state(cpu, |s| {
        let words = s.meshes.get(&base).map_or(0, Mesh::words);
        (s.objects[&base].root, words)
    });
    if !room(cpu, words) {
        return Some(E_OUTOFMEMORY);
    }
    let Some(copy) = new::<MESH>(cpu, root) else {
        return Some(E_OUTOFMEMORY);
    };
    let groups = scene::state(cpu, |s| {
        let mut mesh = s.meshes.get(&base).cloned().unwrap_or_default();
        // The copy's own first drawing decides (`make_ready`), as on Windows
        // (again-win98se.txt, "copies").
        for group in &mut mesh.groups {
            group.start_anew();
        }
        let held: Vec<u32> = mesh.groups.iter().flat_map(Group::held).collect();
        s.meshes.insert(copy, mesh);
        held
    });
    for held in groups {
        retain(cpu, held);
    }
    let result = query(cpu, &[copy, iid, out])?;
    // The query's reference is the program's.
    drop_ref(cpu, copy);
    settle(cpu, result)
}

pub(super) fn with_mesh<T>(cpu: &mut Cpu, this: u32, f: impl FnOnce(&mut Mesh) -> T) -> Option<T> {
    let base = mesh(cpu, this)?;
    scene::state(cpu, |s| s.meshes.get_mut(&base).map(f))
}

/// AddGroup(vertices, faces, vertices per face, data, out). The indexes
/// in the data aren't checked. New vertices are all zeros.
pub(super) fn add_group(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let [this, count, faces, per_face, data, out] = args[..] else {
        return Some(D3DRMERR_BADVALUE);
    };
    if mesh(cpu, this).is_none() {
        return Some(D3DRMERR_BADVALUE);
    }
    if count == 0 || data == 0 || count > MOST || faces > MOST || per_face > MOST {
        if out != 0 && !com::write_out(cpu, out, 0) {
            return None;
        }
        return Some(BAD_VALUE);
    }
    let mut words = Vec::new();
    if per_face != 0 {
        let size = faces.checked_mul(per_face).filter(|&n| n <= MOST);
        let Some(size) = size else {
            return Some(BAD_VALUE);
        };
        words = read_words(cpu, data, size)?;
    } else {
        for _ in 0..faces {
            let at = data + 4 * words.len() as u32;
            let n = read_words(cpu, at, 1)?[0];
            if n > MOST || words.len() as u32 + n >= MOST {
                return Some(BAD_VALUE);
            }
            words.extend(read_words(cpu, at, n + 1)?);
        }
    }
    if out != 0 && !cpu.bus.guest_probe(out, 4, true) {
        return Some(BAD_VALUE);
    }
    if !room(cpu, 9 * count as usize + words.len()) {
        return Some(E_OUTOFMEMORY);
    }
    let id = with_mesh(cpu, this, |mesh| {
        mesh.groups.push(Group {
            vertices: vec![[0; 9]; count as usize],
            per_face,
            faces,
            data: words,
            color: 0xffff_ffff,
            mapping: 0,
            quality: GOURAUD,
            texture: 0,
            material: Since(0),
            ready: Since(0),
            shiny: Since(false),
            around: None,
        });
        mesh.groups.len() as u32 - 1
    })?;
    if out != 0 {
        cpu.bus.guest_write_32(out, id);
    }
    Some(0)
}

/// More than any program needs of vertices, faces or their words, which
/// keeps a bad count from filling the host's memory.
const MOST: u32 = 1 << 22;
/// The same for the words of all meshes together.
const MOST_IN_ALL: usize = 1 << 26;

impl Mesh {
    /// The words of its groups, with some for each group itself.
    pub(super) fn words(&self) -> usize {
        let groups = self.groups.iter();
        groups
            .map(|g| 32 + 9 * g.vertices.len() + g.data.len())
            .sum()
    }
}

/// Whether the meshes, mesh builders and faces can take that many words more.
pub(super) fn room(cpu: &mut Cpu, words: usize) -> bool {
    let used: usize = scene::state(cpu, |s| {
        let meshes: usize = s.meshes.values().map(Mesh::words).sum();
        let faces: usize = s.faces.values().map(|f| f.words()).sum();
        meshes + faces + s.builders.values().map(|b| b.words()).sum::<usize>()
    });
    used + words <= MOST_IN_ALL
}

/// D3DRMRENDER_GOURAUD: Gouraud shading, lit and solid.
pub(super) const GOURAUD: u32 = 0x89;
/// D3DRMGROUP_ALLGROUPS.
const ALL_GROUPS: u32 = u32::MAX;

fn read_words(cpu: &mut Cpu, at: u32, count: u32) -> Option<Vec<u32>> {
    if count > 0 && !cpu.bus.guest_probe(at, 4 * count as usize, false) {
        return None;
    }
    let words = (0..count)
        .map(|i| cpu.bus.guest_read_32(at + 4 * i))
        .collect();
    Some(words)
}

/// The groups a setter's id names: one, or all of them.
fn groups(mesh: &mut Mesh, id: u32) -> Option<&mut [Group]> {
    if id == ALL_GROUPS {
        return Some(&mut mesh.groups);
    }
    mesh.groups.get_mut(id as usize).map(std::slice::from_mut)
}

/// Set the color, quality or mapping of the groups that a setter names.
fn set_groups(cpu: &mut Cpu, args: &[u32], f: impl Fn(&mut Group)) -> Option<u32> {
    let f = |g: &mut Group| {
        let before = (g.color, g.quality, g.mapping);
        f(g);
        *g.shiny &= before == (g.color, g.quality, g.mapping);
    };
    let done = with_mesh(cpu, args[0], |mesh| {
        groups(mesh, args[1]).map(|g| g.iter_mut().for_each(f))
    });
    Some(match done {
        None => D3DRMERR_BADVALUE,
        Some(None) => BAD_VALUE,
        Some(Some(())) => 0,
    })
}

/// A value of one group, or 0 without that group.
fn of_group(cpu: &mut Cpu, args: &[u32], f: impl FnOnce(&Group) -> u32) -> Option<u32> {
    let value = with_mesh(cpu, args[0], |mesh| {
        mesh.groups.get(args[1] as usize).map(f)
    });
    Some(value.flatten().unwrap_or(0))
}

pub(super) fn set_group_color(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    set_groups(cpu, args, |g| g.color = args[2])
}

pub(super) fn set_group_color_rgb(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let [r, g, b] = [2, 3, 4].map(|i| super::float(args[i]));
    let color = super::color(r, g, b, 1.0);
    set_groups(cpu, args, |g| g.color = color)
}

pub(super) fn set_group_mapping(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    set_groups(cpu, args, |g| g.mapping = args[2])
}

pub(super) fn set_group_quality(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    set_groups(cpu, args, |g| g.quality = args[2])
}

pub(super) fn group_color(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    of_group(cpu, args, |g| g.color)
}

pub(super) fn group_mapping(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    of_group(cpu, args, |g| g.mapping)
}

pub(super) fn group_quality(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    of_group(cpu, args, |g| g.quality)
}

pub(super) fn group_count(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    Some(with_mesh(cpu, args[0], |mesh| mesh.groups.len() as u32).unwrap_or(0))
}

/// SetGroupTexture(id, texture), or none with a null pointer.
pub(super) fn set_group_texture(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let new = match args[2] {
        0 => 0,
        at => match texture(cpu, at) {
            Some(base) => base,
            None => return Some(BAD_TYPE),
        },
    };
    if mesh(cpu, args[0]).is_none() {
        return Some(D3DRMERR_BADVALUE);
    }
    let set = change_groups(cpu, args, new, |g| {
        *g.shiny &= g.texture == new;
        std::mem::replace(&mut g.texture, new)
    })?;
    settle(cpu, if set { 0 } else { BAD_VALUE })
}

/// Give a mesh's group, or all of them, another texture or material with
/// `set`, which returns the old one, and count the references. False
/// without that group.
pub(super) fn change_groups(
    cpu: &mut Cpu,
    args: &[u32],
    new: u32,
    set: impl Fn(&mut Group) -> u32,
) -> Option<bool> {
    let held = with_mesh(cpu, args[0], |mesh| {
        mesh.groups.iter().flat_map(Group::held).collect::<Vec<_>>()
    });
    for at in held.unwrap_or_default() {
        reach(cpu, at);
    }
    if cpu.bus.guest_faulted() {
        return None;
    }
    let old = with_mesh(cpu, args[0], |mesh| {
        groups(mesh, args[1]).map(|g| g.iter_mut().map(set).collect::<Vec<_>>())
    });
    let Some(old) = old.flatten() else {
        return Some(false);
    };
    for _ in &old {
        retain(cpu, new);
    }
    for before in old {
        drop_ref(cpu, before);
    }
    Some(true)
}

/// GetGroupTexture(id, out): the texture's first interface.
pub(super) fn group_texture(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let texture = with_mesh(cpu, args[0], |mesh| {
        Some(mesh.groups.get(args[1] as usize)?.texture)
    });
    let texture = texture.flatten();
    if !com::write_out(cpu, args[2], texture.unwrap_or(0)) {
        return Some(BAD_VALUE);
    }
    let Some(texture) = texture else {
        return Some(BAD_VALUE);
    };
    retain(cpu, texture);
    Some(0)
}

/// GetGroup(id, vertices, faces, vertices per face, size, data). Each
/// output can be null. The size counts words.
pub(super) fn group(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let [this, id, vertices, faces, per_face, size, data] = args[..] else {
        return Some(D3DRMERR_BADVALUE);
    };
    if mesh(cpu, this).is_none() {
        return Some(D3DRMERR_BADVALUE);
    }
    for out in [vertices, faces, per_face, size] {
        if out != 0 && !cpu.bus.guest_probe(out, 4, true) {
            return Some(BAD_VALUE);
        }
    }
    let found = with_mesh(cpu, this, |mesh| mesh.groups.get(id as usize).cloned()).flatten();
    let there = found.is_some();
    let group = found.unwrap_or_default();
    let mut words = group.data.len() as u32;
    let mut result = if there { 0 } else { BAD_VALUE };
    if there && size != 0 && data != 0 {
        if cpu.bus.guest_read_32(size) < words {
            words = 0;
            result = com::E_INVALIDARG;
        } else if !cpu.bus.guest_probe(data, 4 * words as usize, true) {
            return Some(BAD_VALUE);
        } else {
            for (i, &word) in group.data.iter().enumerate() {
                cpu.bus.guest_write_32(data + 4 * i as u32, word);
            }
        }
    }
    let counts = [
        group.vertices.len() as u32,
        group.faces,
        group.per_face,
        words,
    ];
    for (out, value) in [vertices, faces, per_face, size].into_iter().zip(counts) {
        if out != 0 {
            cpu.bus.guest_write_32(out, value);
        }
    }
    Some(result)
}

/// SetVertices(id, first, count, vertices).
pub(super) fn set_vertices(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let [this, id, first, count, from] = args[..] else {
        return Some(D3DRMERR_BADVALUE);
    };
    if let Some(error) = no_vertices(cpu, this, id, first, count) {
        return Some(error);
    }
    let words = read_words(cpu, from, 9 * count)?;
    with_mesh(cpu, this, |mesh| {
        let group = &mut mesh.groups[id as usize];
        group.start_anew();
        let to = &mut group.vertices[first as usize..];
        for (to, from) in to.iter_mut().zip(words.as_chunks::<9>().0) {
            *to = *from;
        }
    });
    Some(0)
}

/// GetVertices(id, first, count, out).
pub(super) fn vertices(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let [this, id, first, count, out] = args[..] else {
        return Some(D3DRMERR_BADVALUE);
    };
    if let Some(error) = no_vertices(cpu, this, id, first, count) {
        return Some(error);
    }
    if !cpu.bus.guest_probe(out, 36 * count as usize, true) {
        return Some(BAD_VALUE);
    }
    let words = with_mesh(cpu, this, |mesh| {
        let all = &mesh.groups[id as usize].vertices;
        all[first as usize..(first + count) as usize].concat()
    });
    for (i, word) in words.unwrap_or_default().into_iter().enumerate() {
        cpu.bus.guest_write_32(out + 4 * i as u32, word);
    }
    Some(0)
}

/// How a call fails that names vertices the mesh doesn't have.
fn no_vertices(cpu: &mut Cpu, this: u32, id: u32, first: u32, count: u32) -> Option<u32> {
    let size = with_mesh(cpu, this, |mesh| {
        mesh.groups
            .get(id as usize)
            .map_or(0, |g| g.vertices.len() as u32)
    });
    let Some(size) = size else {
        return Some(D3DRMERR_BADVALUE);
    };
    let end = first.checked_add(count);
    (size == 0 || end.is_none_or(|end| end > size)).then_some(BAD_VALUE)
}

/// Change each coordinate of a mesh's vertices. The normals stay. They are
/// made ready again, as after SetVertices.
fn move_vertices(cpu: &mut Cpu, args: &[u32], f: impl Fn(f32, f32) -> f32) -> Option<u32> {
    let done = with_mesh(cpu, args[0], |mesh| {
        for group in &mut mesh.groups {
            group.start_anew();
        }
        for vertex in mesh.groups.iter_mut().flat_map(|g| &mut g.vertices) {
            for (word, &by) in vertex.iter_mut().zip(&args[1..4]) {
                *word = f(super::float(*word), super::float(by)).to_bits();
            }
        }
    });
    Some(done.map_or(D3DRMERR_BADVALUE, |()| 0))
}

pub(super) fn scale(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    move_vertices(cpu, args, |at, by| at * by)
}

pub(super) fn translate(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    move_vertices(cpu, args, |at, by| at + by)
}

/// GetBox(box): the least and the greatest of each coordinate over all
/// groups, or zeros without vertices.
pub(super) fn mesh_box(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let corners = with_mesh(cpu, args[0], |mesh| {
        let points = mesh.groups.iter().flat_map(|g| &g.vertices);
        points
            .map(|v| [v[0], v[1], v[2]].map(super::float))
            .fold(None, |corners, p| {
                let [low, high]: [[f32; 3]; 2] = corners.unwrap_or([p, p]);
                Some([
                    std::array::from_fn(|i| low[i].min(p[i])),
                    std::array::from_fn(|i| high[i].max(p[i])),
                ])
            })
    });
    let Some(corners) = corners else {
        return Some(D3DRMERR_BADVALUE);
    };
    if !cpu.bus.guest_probe(args[1], 24, true) {
        return Some(BAD_VALUE);
    }
    super::write_floats(cpu, args[1], corners.unwrap_or_default().as_flattened());
    Some(0)
}

// Textures.

/// CreateTexture(image, out). The image and its pixels stay the
/// program's.
pub(super) fn create_texture(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let Some(root) = super::root(cpu, args[0]) else {
        return Some(D3DRMERR_BADVALUE);
    };
    let [_, image, out] = args[..] else {
        return Some(D3DRMERR_BADVALUE);
    };
    if !com::write_out(cpu, out, 0) {
        return Some(BAD_VALUE);
    }
    if image == 0 {
        return Some(BAD_VALUE);
    }
    if !cpu.bus.guest_probe(image, IMAGE_SIZE, false) {
        return Some(BAD_VALUE);
    }
    let word = |cpu: &mut Cpu, at| cpu.bus.guest_read_32(image + at);
    let bare = word(cpu, IMAGE_BUFFER) == 0;
    let indexed = word(cpu, IMAGE_RGB) == 0;
    let no_palette = word(cpu, IMAGE_PALETTE_SIZE) == 0 || word(cpu, IMAGE_PALETTE) == 0;
    if bare || indexed && no_palette {
        return Some(BAD_VALUE);
    }
    make_texture(cpu, args[0], root, out, image, 0)
}

/// CreateTextureFromSurface(surface, out). One with 8 bits needs its
/// palette by now.
pub(super) fn create_from_surface(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let Some(root) = super::root(cpu, args[0]) else {
        return Some(D3DRMERR_BADVALUE);
    };
    let [_, given, out] = args[..] else {
        return Some(D3DRMERR_BADVALUE);
    };
    if !com::write_out(cpu, out, 0) {
        return Some(BAD_VALUE);
    }
    let usable = match ddraw::this(cpu, given) {
        Some((_, id)) => ddraw::state(cpu)
            .surface(id)
            .is_some_and(|s| !indexed(s) || s.palette != 0),
        None => false,
    };
    if !usable {
        return Some(BAD_VALUE);
    }
    make_texture(cpu, args[0], root, out, 0, given)
}

/// Whether a surface has 8 bits a pixel that a palette gives colors.
pub(super) fn indexed(s: &Surface) -> bool {
    s.format.flags & surface::DDPF_PALETTEINDEXED8 != 0
}

/// Texture3's GetSurface(flags, out): the surface it was made from.
pub(super) fn given_surface(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let Some(given) = with_texture(cpu, args[0], |t| *t.given) else {
        return Some(D3DRMERR_BADVALUE);
    };
    if !com::write_out(cpu, args[2], given) {
        return Some(BAD_VALUE);
    }
    if given == 0 {
        return Some(super::NOT_FOUND);
    }
    ddraw::add_ref(cpu, given);
    Some(0)
}

/// Make the texture of an image or of a surface.
pub(super) fn make_texture(
    cpu: &mut Cpu,
    maker: u32,
    root: u32,
    out: u32,
    image: u32,
    given: u32,
) -> Option<u32> {
    // The version of the root that made it decides the interface.
    let index = com::interface_of(cpu, dll_index(), maker).map_or(0, |(table, _)| match table {
        super::VT_D3DRM2 => 1,
        super::VT_D3DRM3 => 2,
        _ => 0,
    });
    let defaults = stubs::var_address(dll_index(), super::VAR_TEXTURE_DEFAULTS);
    let colors = cpu.bus.guest_read_32(defaults) ^ 8;
    let shades = cpu.bus.guest_read_32(defaults + 4) ^ 16;
    if given != 0 {
        cpu.bus.guest_probe(given, com::HEADER as usize, true);
    }
    if cpu.bus.guest_faulted() {
        return None;
    }
    let Some(base) = new::<TEXTURE>(cpu, root) else {
        return Some(E_OUTOFMEMORY);
    };
    let texture = Texture {
        image,
        given: Since(given),
        colors,
        shades,
        decal_size: [1.0; 2],
        decal_scale: 1,
        transparent_color: 0xff00_0000,
        ..Texture::default()
    };
    if given != 0 {
        ddraw::add_ref(cpu, given);
    }
    scene::state(cpu, |s| s.textures.insert(base, texture));
    com::write_out(cpu, out, base + index * com::HEADER);
    Some(0)
}

// D3DRMIMAGE's fields.
const IMAGE_RGB: u32 = 20;
const IMAGE_BUFFER: u32 = 28;
const IMAGE_PALETTE_SIZE: u32 = 52;
const IMAGE_PALETTE: u32 = 56;
pub(super) const IMAGE_SIZE: usize = 60;

fn with_texture<T>(cpu: &mut Cpu, this: u32, f: impl FnOnce(&mut Texture) -> T) -> Option<T> {
    let base = texture(cpu, this)?;
    scene::state(cpu, |s| s.textures.get_mut(&base).map(f))
}

fn set_texture_value(cpu: &mut Cpu, args: &[u32], f: impl FnOnce(&mut Texture)) -> Option<u32> {
    Some(with_texture(cpu, args[0], f).map_or(D3DRMERR_BADVALUE, |()| 0))
}

fn texture_value(cpu: &mut Cpu, args: &[u32], f: impl FnOnce(&mut Texture) -> u32) -> Option<u32> {
    Some(with_texture(cpu, args[0], f).unwrap_or(0))
}

pub(super) fn image(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    texture_value(cpu, args, |t| t.image)
}

impl Texture {
    /// Whether both show the program's same image or surface.
    fn shares(&self, other: &Texture) -> bool {
        (self.image, *self.given) == (other.image, *other.given)
    }
}

/// The palette that the textures of an image share: it was read at the
/// last Changed or when a surface was made.
pub(super) fn taken_palette(cpu: &mut Cpu, texture: &Texture) -> Option<Vec<u32>> {
    scene::state(cpu, |s| {
        let mut of_image = s.textures.values().filter(|t| t.shares(texture));
        of_image
            .find(|t| !t.taken.is_empty())
            .map(|t| t.taken.to_vec())
    })
}

pub(super) fn take_palette(cpu: &mut Cpu, texture: &Texture, colors: &[u32]) {
    scene::state(cpu, |s| {
        for t in s.textures.values_mut().filter(|t| t.shares(texture)) {
            *t.taken = colors.to_vec();
        }
    });
}

/// Changed(pixels, palette): the picture takes up new pixels. A new palette
/// waits until the texture quality starts or stops to want mipmaps, as on
/// Windows 98 SE.
pub(super) fn changed(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    if args[2] != 0
        && let Some(texture) = with_texture(cpu, args[0], |t| t.clone())
    {
        let colors = super::render::read_palette(cpu, &texture);
        // A palette that the program can't read itself changes nothing
        // here. The logs don't have that case.
        if !cpu.bus.take_access_violation() && cpu.bus.guest_faulted() {
            return None;
        }
        if let Some(colors) = colors {
            take_palette(cpu, &texture, &colors);
        }
    }
    set_texture_value(cpu, args, |t| *t.stale |= args[1] != 0)
}

/// D3DRMTEXTURE_CHANGEDPIXELS and D3DRMTEXTURE_CHANGEDPALETTE.
const CHANGED: [u32; 2] = [0x40, 0x80];

/// Texture3's Changed(what, count, rectangles). The whole picture is taken
/// again whatever the rectangles.
pub(super) fn changed3(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let [this, what, count, rectangles] = args[..] else {
        return Some(D3DRMERR_BADVALUE);
    };
    if texture(cpu, this).is_none() {
        return Some(D3DRMERR_BADVALUE);
    }
    if what & !(CHANGED[0] | CHANGED[1]) != 0 {
        return Some(BAD_VALUE);
    }
    if count != 0 && rectangles == 0 {
        return Some(com::E_INVALIDARG);
    }
    let [pixels, palette] = CHANGED.map(|bit| what & bit);
    changed(cpu, &[this, pixels, palette])
}

pub(super) fn set_decal_size(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let size = [args[1], args[2]].map(super::float);
    set_texture_value(cpu, args, |t| t.decal_size = size)
}

/// SetDecalOrigin(x, y), in the image's pixels.
pub(super) fn set_decal_origin(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    set_texture_value(cpu, args, |t| t.decal_origin = [args[1], args[2]])
}

pub(super) fn set_decal_scale(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    set_texture_value(cpu, args, |t| t.decal_scale = args[1])
}

pub(super) fn set_colors(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    set_texture_value(cpu, args, |t| t.colors = args[1])
}

pub(super) fn colors(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    texture_value(cpu, args, |t| t.colors)
}

pub(super) fn set_shades(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    set_texture_value(cpu, args, |t| t.shades = args[1])
}

pub(super) fn shades(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    texture_value(cpu, args, |t| t.shades)
}

pub(super) fn set_transparency(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    set_texture_value(cpu, args, |t| t.transparent = u32::from(args[1] != 0))
}

pub(super) fn transparency(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    texture_value(cpu, args, |t| t.transparent)
}

pub(super) fn set_transparent_color(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    set_texture_value(cpu, args, |t| t.transparent_color = args[1])
}

pub(super) fn transparent_color(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    texture_value(cpu, args, |t| t.transparent_color)
}

pub(super) fn decal_scale(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    texture_value(cpu, args, |t| t.decal_scale)
}

/// GetDecalSize and GetDecalOrigin(x, y).
fn pair(cpu: &mut Cpu, args: &[u32], f: impl FnOnce(&mut Texture) -> [u32; 2]) -> Option<u32> {
    let Some(values) = with_texture(cpu, args[0], f) else {
        return Some(D3DRMERR_BADVALUE);
    };
    if !cpu.bus.guest_probe(args[1], 4, true) || !cpu.bus.guest_probe(args[2], 4, true) {
        return Some(BAD_VALUE);
    }
    for (&out, value) in args[1..].iter().zip(values) {
        cpu.bus.guest_write_32(out, value);
    }
    Some(0)
}

pub(super) fn decal_size(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    pair(cpu, args, |t| t.decal_size.map(f32::to_bits))
}

pub(super) fn decal_origin(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    pair(cpu, args, |t| t.decal_origin)
}

/// A frame's SetTexture and SetSceneBackgroundImage(texture), or none
/// with a null pointer: its slot 0 and 1.
pub(super) fn set_frame_texture<const SLOT: usize>(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let Some((_, base)) = frame::object(cpu, args[0]) else {
        return Some(D3DRMERR_BADVALUE);
    };
    let new = match args[1] {
        0 => 0,
        at => match texture(cpu, at) {
            Some(base) => base,
            None => return Some(BAD_TYPE),
        },
    };
    let old = scene::with(cpu, base, |f| f.textures[SLOT]);
    reach(cpu, old);
    if cpu.bus.guest_faulted() {
        return None;
    }
    retain(cpu, new);
    let old = scene::with(cpu, base, |f| std::mem::replace(&mut f.textures[SLOT], new));
    drop_ref(cpu, old);
    settle(cpu, 0)
}

/// GetTexture(out): the texture's first interface, or its Texture3 from
/// Frame3, whose method returns that type.
pub(super) fn frame_texture(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let Some((view, base)) = frame::object(cpu, args[0]) else {
        return Some(D3DRMERR_BADVALUE);
    };
    let texture = scene::with(cpu, base, |f| f.textures[0]);
    let third = texture != 0 && view == frame::FIRST + 2;
    if args[1] == 0 {
        return Some(BAD_VALUE);
    }
    let given = texture + if third { 2 * com::HEADER } else { 0 };
    if !com::write_out(cpu, args[1], given) {
        return Some(BAD_VALUE);
    }
    retain(cpu, texture);
    Some(0)
}
