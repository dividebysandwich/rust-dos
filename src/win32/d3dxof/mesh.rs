//! The meshes of an X file, for Retained Mode's mesh builders: the points,
//! faces, normals, texture coordinates and materials that its Mesh object
//! and the objects in it hold.
//!
//! The parser checks each count against what the file holds, so a damaged
//! file fails or gives lists that end early, and no count reserves memory.
//! A file can name one of its objects any number of times, so each part of
//! the mesh is read once.

use std::collections::HashMap;
use std::collections::hash_map::Entry;

use super::super::com::Guid;
use super::parser::{Child, Object, Parser, Templates};

/// The templates of Retained Mode's own files, which a file needn't bring:
/// the ones of the X file format's description.
const TEMPLATES: &[u8] = br#"xof 0302txt 0064
template Header { <3D82AB43-62DA-11cf-AB39-0020AF71E433>
 WORD major; WORD minor; DWORD flags; }
template Vector { <3D82AB5E-62DA-11cf-AB39-0020AF71E433>
 FLOAT x; FLOAT y; FLOAT z; }
template Coords2d { <F6F23F44-7686-11cf-8F52-0040333594A3>
 FLOAT u; FLOAT v; }
template Quaternion { <10DD46A3-775B-11cf-8F52-0040333594A3>
 FLOAT s; Vector v; }
template Matrix4x4 { <F6F23F45-7686-11cf-8F52-0040333594A3>
 array FLOAT matrix[16]; }
template ColorRGBA { <35FF44E0-6C7C-11cf-8F52-0040333594A3>
 FLOAT red; FLOAT green; FLOAT blue; FLOAT alpha; }
template ColorRGB { <D3E16E81-7835-11cf-8F52-0040333594A3>
 FLOAT red; FLOAT green; FLOAT blue; }
template IndexedColor { <1630B820-7842-11cf-8F52-0040333594A3>
 DWORD index; ColorRGBA indexColor; }
template Boolean { <4885AE61-78E8-11cf-8F52-0040333594A3>
 DWORD truefalse; }
template Boolean2d { <4885AE63-78E8-11cf-8F52-0040333594A3>
 Boolean u; Boolean v; }
template MaterialWrap { <4885AE60-78E8-11cf-8F52-0040333594A3>
 Boolean u; Boolean v; }
template TextureFilename { <A42790E1-7810-11cf-8F52-0040333594A3>
 STRING filename; }
template Material { <3D82AB4D-62DA-11cf-AB39-0020AF71E433>
 ColorRGBA faceColor; FLOAT power; ColorRGB specularColor;
 ColorRGB emissiveColor; [...] }
template MeshFace { <3D82AB5F-62DA-11cf-AB39-0020AF71E433>
 DWORD nFaceVertexIndices;
 array DWORD faceVertexIndices[nFaceVertexIndices]; }
template MeshFaceWraps { <4885AE62-78E8-11cf-8F52-0040333594A3>
 DWORD nFaceWrapValues; array Boolean2d faceWrapValues[nFaceWrapValues]; }
template MeshTextureCoords { <F6F23F40-7686-11cf-8F52-0040333594A3>
 DWORD nTextureCoords; array Coords2d textureCoords[nTextureCoords]; }
template MeshMaterialList { <F6F23F42-7686-11cf-8F52-0040333594A3>
 DWORD nMaterials; DWORD nFaceIndexes;
 array DWORD faceIndexes[nFaceIndexes]; [Material] }
template MeshNormals { <F6F23F43-7686-11cf-8F52-0040333594A3>
 DWORD nNormals; array Vector normals[nNormals];
 DWORD nFaceNormals; array MeshFace faceNormals[nFaceNormals]; }
template MeshVertexColors { <1630B821-7842-11cf-8F52-0040333594A3>
 DWORD nVertexColors; array IndexedColor vertexColors[nVertexColors]; }
template Mesh { <3D82AB44-62DA-11cf-AB39-0020AF71E433>
 DWORD nVertices; array Vector vertices[nVertices];
 DWORD nFaces; array MeshFace faces[nFaces]; [...] }
template FrameTransformMatrix { <F6F23F41-7686-11cf-8F52-0040333594A3>
 Matrix4x4 frameMatrix; }
template Frame { <3D82AB46-62DA-11cf-AB39-0020AF71E433> [...] }
template FloatKeys { <10DD46A9-775B-11cf-8F52-0040333594A3>
 DWORD nValues; array FLOAT values[nValues]; }
template TimedFloatKeys { <F406B180-7B3B-11cf-8F52-0040333594A3>
 DWORD time; FloatKeys tfkeys; }
template AnimationKey { <10DD46A8-775B-11cf-8F52-0040333594A3>
 DWORD keyType; DWORD nKeys; array TimedFloatKeys keys[nKeys]; }
template AnimationOptions { <E2BF56C0-840F-11cf-8F52-0040333594A3>
 DWORD openclosed; DWORD positionquality; }
template Animation { <3D82AB4F-62DA-11cf-AB39-0020AF71E433> [...] }
template AnimationSet { <3D82AB50-62DA-11cf-AB39-0020AF71E433> [Animation] }
"#;

/// The ids of the templates that are read. An object is known by its
/// template's id, as IDirectXFileData's GetType gives it: a file can bring
/// the template under another name, such as TextureFileName.
const MESH: Guid = Guid::new(0x3d82_ab44, 0x62da, 0x11cf, MESHES);
const MATERIAL: Guid = Guid::new(0x3d82_ab4d, 0x62da, 0x11cf, MESHES);
const NORMALS: Guid = Guid::new(0xf6f2_3f43, 0x7686, 0x11cf, PARTS);
const COORDINATES: Guid = Guid::new(0xf6f2_3f40, 0x7686, 0x11cf, PARTS);
const COLORS: Guid = Guid::new(0x1630_b821, 0x7842, 0x11cf, PARTS);
const MATERIALS: Guid = Guid::new(0xf6f2_3f42, 0x7686, 0x11cf, PARTS);
const WRAPS: Guid = Guid::new(0x4885_ae62, 0x78e8, 0x11cf, PARTS);
const TEXTURE: Guid = Guid::new(0xa427_90e1, 0x7810, 0x11cf, PARTS);
const MESHES: [u8; 8] = [0xab, 0x39, 0, 0x20, 0xaf, 0x71, 0xe4, 0x33];
const PARTS: [u8; 8] = [0x8f, 0x52, 0, 0x40, 0x33, 0x35, 0x94, 0xa3];

/// More than the name of a file has. A longer one of a texture is damage,
/// as is a list of more materials than `MOST_MATERIALS`.
pub(in crate::win32) const LONGEST_NAME: usize = 1023;
const MOST_MATERIALS: usize = 1 << 16;
/// And one whose materials name more textures than any file has, all taken
/// together: a list can name one material any number of times.
const MOST_TEXTURES: usize = 4096;

/// A material and the names of its textures' files.
#[derive(Clone, Debug, Default)]
pub(in crate::win32) struct Material {
    /// Red, green, blue and alpha.
    pub color: [f32; 4],
    pub power: f32,
    pub specular: [f32; 3],
    pub emissive: [f32; 3],
    /// One for each TextureFilename.
    pub textures: Vec<Vec<u8>>,
}

/// A Mesh object. The numbers of points, normals and materials are as the
/// file has them, and can name some that it doesn't have.
#[derive(Debug, Default)]
pub(in crate::win32) struct Mesh {
    pub name: Option<Vec<u8>>,
    /// The words of the points' three floats.
    pub points: Vec<[u32; 3]>,
    pub faces: Vec<Vec<u32>>,
    pub normals: Vec<[u32; 3]>,
    /// Each face's normals, or nothing without MeshNormals.
    pub face_normals: Vec<Vec<u32>>,
    pub coordinates: Vec<[u32; 2]>,
    /// The points with a color of their own.
    pub colors: Vec<(u32, [f32; 4])>,
    pub materials: Vec<Material>,
    pub face_materials: Vec<u32>,
    /// How the texture wraps on each face, in u (1) and v (2).
    pub wraps: Vec<u32>,
}

/// An X file that Retained Mode can't read.
#[derive(Debug)]
pub(in crate::win32) struct BadFile;

/// The first top Mesh object of an X file, or None without one. Those in
/// Frame objects don't count. What is damaged behind it doesn't either
/// (odd-win98se.txt, "a second mesh cut off").
pub(in crate::win32) fn first_mesh(bytes: &[u8]) -> Result<Option<Mesh>, BadFile> {
    let mut templates = Templates::new();
    let known = Parser::new(TEMPLATES).and_then(|mut p| p.register(&mut templates));
    known.map_err(|_| BadFile)?;
    let mut parser = Parser::new(bytes).map_err(|_| BadFile)?;
    let mut objects = Vec::new();
    let is_mesh = |object: &&Object| object.guid == MESH;
    loop {
        match parser.next_object(&mut templates) {
            Ok(Some(object)) => objects.push(object),
            Ok(None) if !objects.is_empty() => break,
            Err(_) if objects.iter().any(|o| is_mesh(&o)) => break,
            _ => return Err(BadFile),
        }
    }
    let mut index = Index::default();
    for object in &objects {
        index.add(object);
    }
    let first = objects.iter().find(is_mesh);
    first
        .map(|object| read_mesh(object, &index).ok_or(BadFile))
        .transpose()
}

/// The words of an object's own fields, in their order.
struct Words<'a>(&'a [u8]);

impl Words<'_> {
    fn next(&mut self) -> Option<u32> {
        let (word, rest) = self.0.split_first_chunk()?;
        self.0 = rest;
        Some(u32::from_le_bytes(*word))
    }

    fn some<const N: usize>(&mut self) -> Option<[u32; N]> {
        let mut words = [0; N];
        for word in &mut words {
            *word = self.next()?;
        }
        Some(words)
    }

    fn floats<const N: usize>(&mut self) -> Option<[f32; N]> {
        Some(self.some()?.map(f32::from_bits))
    }

    /// A count and that many of what `f` reads.
    fn list<T>(&mut self, mut f: impl FnMut(&mut Self) -> Option<T>) -> Option<Vec<T>> {
        let count = self.next()?;
        // Not reserved by the count: it grows with what the file has.
        let mut list = Vec::new();
        for _ in 0..count {
            list.push(f(self)?);
        }
        Some(list)
    }
}

/// A file's objects by their names and ids, those in others too. The first
/// one of a name counts.
#[derive(Default)]
struct Index<'a> {
    names: HashMap<&'a [u8], &'a Object>,
    ids: HashMap<Guid, &'a Object>,
}

impl<'a> Index<'a> {
    fn add(&mut self, object: &'a Object) {
        if let Some(name) = &object.name {
            self.names.entry(name.as_slice()).or_insert(object);
        }
        if let Some(id) = object.id {
            self.ids.entry(id).or_insert(object);
        }
        for child in &object.children {
            if let Child::Data(child) = child {
                self.add(child);
            }
        }
    }

    fn find(&self, name: Option<&[u8]>, id: Option<Guid>) -> Option<&'a Object> {
        let found = match (id, name) {
            (Some(id), _) => self.ids.get(&id),
            (None, Some(name)) => self.names.get(name),
            (None, None) => None,
        };
        let found = found.copied()?;
        (name.is_none() || found.name.as_deref() == name).then_some(found)
    }

    /// The objects in another, its own and those it names, in their order.
    /// One that it names and the file doesn't have is None.
    fn children(&self, object: &'a Object) -> impl Iterator<Item = Option<&'a Object>> {
        object.children.iter().map(move |child| match child {
            Child::Data(object) => Some(object),
            Child::Reference { name, id } => self.find(name.as_deref(), *id),
        })
    }

    /// The last object of a template in another, which is the one that
    /// counts where there are more.
    fn last(&self, object: &'a Object, template: Guid) -> Option<&'a Object> {
        let all = self.children(object).flatten();
        all.filter(|child| child.guid == template).last()
    }
}

fn read_mesh<'a>(object: &'a Object, index: &Index<'a>) -> Option<Mesh> {
    let mut words = Words(&object.payload.bytes);
    let mut mesh = Mesh {
        name: object.name.clone(),
        points: words.list(Words::some)?,
        faces: words.list(|w| w.list(Words::next))?,
        ..Mesh::default()
    };
    if let Some(normals) = index.last(object, NORMALS) {
        let mut words = Words(&normals.payload.bytes);
        mesh.normals = words.list(Words::some)?;
        mesh.face_normals = words.list(|w| w.list(Words::next))?;
    }
    if let Some(places) = index.last(object, COORDINATES) {
        mesh.coordinates = Words(&places.payload.bytes).list(Words::some)?;
    }
    if let Some(colors) = index.last(object, COLORS) {
        let mut words = Words(&colors.payload.bytes);
        mesh.colors = words.list(|w| Some((w.next()?, w.floats()?)))?;
    }
    if let Some(wraps) = index.last(object, WRAPS) {
        let mut words = Words(&wraps.payload.bytes);
        mesh.wraps = words.list(|w| {
            let [u, v] = w.some()?.map(|word| u32::from(word != 0));
            Some(u | v << 1)
        })?;
    }
    if let Some(list) = index.last(object, MATERIALS) {
        let mut words = Words(&list.payload.bytes);
        words.next()?;
        let faces = words.list(Words::next)?;
        // A name that the file doesn't have takes the whole list away, on
        // Windows too (again-win98se.txt, "names").
        if index.children(list).all(|child| child.is_some()) {
            mesh.face_materials = faces;
            mesh.materials = read_materials(list, index)?;
        }
    }
    Some(mesh)
}

fn read_materials<'a>(list: &'a Object, index: &Index<'a>) -> Option<Vec<Material>> {
    if list.children.len() > MOST_MATERIALS {
        return None;
    }
    let mut read: HashMap<*const Object, Material> = HashMap::new();
    let mut materials = Vec::new();
    let mut textures = 0;
    let objects = index.children(list).flatten();
    for object in objects.filter(|child| child.guid == MATERIAL) {
        let material = match read.entry(std::ptr::from_ref(object)) {
            Entry::Occupied(before) => before.get().clone(),
            Entry::Vacant(new) => new.insert(read_material(object, index)?).clone(),
        };
        textures += material.textures.len();
        if textures > MOST_TEXTURES {
            return None;
        }
        materials.push(material);
    }
    Some(materials)
}

fn read_material<'a>(object: &'a Object, index: &Index<'a>) -> Option<Material> {
    let mut words = Words(&object.payload.bytes);
    let parts = index.children(object).flatten();
    let files = parts.filter(|child| child.guid == TEXTURE);
    let names = files.filter_map(|file| Some(&file.payload.strings.first()?.1));
    let mut textures = Vec::new();
    for name in names {
        if name.len() > LONGEST_NAME || textures.len() == MOST_TEXTURES {
            return None;
        }
        textures.push(name.clone());
    }
    Some(Material {
        color: words.floats()?,
        power: words.floats::<1>()?[0],
        specular: words.floats()?,
        emissive: words.floats()?,
        textures,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn token(file: &mut Vec<u8>, code: u16) {
        file.extend(code.to_le_bytes());
    }

    fn name(file: &mut Vec<u8>, value: &str) {
        token(file, 1);
        file.extend((value.len() as u32).to_le_bytes());
        file.extend(value.as_bytes());
    }

    fn integers(file: &mut Vec<u8>, values: &[u32]) {
        token(file, 6);
        file.extend((values.len() as u32).to_le_bytes());
        file.extend(values.iter().flat_map(|v| v.to_le_bytes()));
    }

    fn floats(file: &mut Vec<u8>, values: &[f32]) {
        token(file, 7);
        file.extend((values.len() as u32).to_le_bytes());
        file.extend(values.iter().flat_map(|v| v.to_le_bytes()));
    }

    const OPEN: u16 = 10;
    const CLOSE: u16 = 11;

    /// A triangle with a material and its texture, as games ship them, in
    /// the binary form. The words of the counts are where `counts` says.
    fn triangle() -> (Vec<u8>, Vec<usize>) {
        let mut file = b"xof 0303bin 0032".to_vec();
        let mut counts = Vec::new();
        let f = &mut file;
        name(f, "Header");
        token(f, OPEN);
        integers(f, &[1, 0, 1]);
        token(f, CLOSE);
        name(f, "Mesh");
        token(f, OPEN);
        counts.push(f.len() + 6);
        integers(f, &[3]);
        floats(f, &[0., 0., 0., 0., 1., 0., 1., 0., 0.]);
        counts.extend([f.len() + 6, f.len() + 10]);
        integers(f, &[1, 3, 0, 1, 2]);
        name(f, "MeshMaterialList");
        token(f, OPEN);
        counts.extend([f.len() + 6, f.len() + 10]);
        integers(f, &[1, 1, 0]);
        name(f, "Material");
        token(f, OPEN);
        floats(f, &[1., 0.5, 0.25, 1., 5., 0., 0., 0., 0., 0., 0.]);
        name(f, "TextureFilename");
        token(f, OPEN);
        token(f, 2);
        f.extend(5u32.to_le_bytes());
        f.extend(b"a.bmp");
        token(f, 20);
        token(f, CLOSE);
        token(f, CLOSE);
        token(f, CLOSE);
        name(f, "MeshNormals");
        token(f, OPEN);
        counts.push(f.len() + 6);
        integers(f, &[1]);
        floats(f, &[0., 0., -1.]);
        counts.push(f.len() + 6);
        integers(f, &[1, 3, 0, 0, 0]);
        token(f, CLOSE);
        name(f, "MeshTextureCoords");
        token(f, OPEN);
        counts.push(f.len() + 6);
        integers(f, &[3]);
        floats(f, &[0., 0., 0., 1., 1., 0.]);
        token(f, CLOSE);
        token(f, CLOSE);
        (file, counts)
    }

    #[test]
    fn a_mesh_brings_its_faces_materials_and_normals() {
        let (file, _) = triangle();
        let mesh = first_mesh(&file).unwrap().unwrap();
        assert_eq!(mesh.points.len(), 3);
        assert_eq!(mesh.faces, [[0, 1, 2]]);
        assert_eq!(mesh.face_normals, [[0, 0, 0]]);
        assert_eq!(mesh.coordinates[1], [0, 1f32.to_bits()]);
        assert_eq!(mesh.face_materials, [0]);
        let [material] = &mesh.materials[..] else {
            panic!("one material");
        };
        assert_eq!(material.color, [1.0, 0.5, 0.25, 1.0]);
        assert_eq!(material.power, 5.0);
        assert_eq!(material.textures, [b"a.bmp"]);
    }

    /// Materials outside the mesh, which the list names: one at the top and
    /// one in another object. With one that isn't in the file the mesh has
    /// none of them (again-win98se.txt, "the second isn't there").
    #[test]
    fn a_material_list_can_name_its_materials() {
        let file = "xof 0302txt 0032
            Material Red { 1.0;0.0;0.0;1.0;; 0.0; 0.0;0.0;0.0;; 0.0;0.0;0.0;; }
            Frame { Mesh { 0;; 0;;
            MeshMaterialList { 1; 0;;
            Material Blue { 0.0;0.0;1.0;1.0;; 0.0; 0.0;0.0;0.0;; 0.0;0.0;0.0;; } } } }
            Mesh { 3; 0.0;0.0;0.0;, 0.0;1.0;0.0;, 1.0;0.0;0.0;; 1; 3;0,1,2;;
            MeshMaterialList { 2; 1; 1;; { Red } { Blue } } }";
        let colors = |file: &str| {
            let mesh = first_mesh(file.as_bytes()).unwrap().unwrap();
            assert_eq!(mesh.materials.is_empty(), mesh.face_materials.is_empty());
            let colors = mesh.materials.iter().map(|m| m.color);
            colors.collect::<Vec<_>>()
        };
        let [red, blue] = [[1.0, 0.0, 0.0, 1.0], [0.0, 0.0, 1.0, 1.0]];
        assert_eq!(colors(file), [red, blue]);
        let gone = file.replace("{ Red } {", "{ Red } { Gone } {");
        assert!(colors(&gone).is_empty());
    }

    /// The ids here are those of `TEMPLATES`, which a file can bring under
    /// another name. By its name this one's texture was lost.
    #[test]
    fn a_template_goes_by_its_id() {
        let file = b"xof 0302txt 0032
            template TextureFileName { <A42790E1-7810-11cf-8F52-0040333594A3>
            STRING filename; }
            Mesh { 3; 0.0;0.0;0.0;, 0.0;1.0;0.0;, 1.0;0.0;0.0;; 1; 3;0,1,2;;
            MeshMaterialList { 1; 1; 0;;
            Material { 1.0;0.0;0.0;1.0;; 0.0; 0.0;0.0;0.0;; 0.0;0.0;0.0;;
            TextureFileName { \"a.bmp\"; } } } }";
        let mesh = first_mesh(file).unwrap().unwrap();
        let [material] = &mesh.materials[..] else {
            panic!("one material");
        };
        assert_eq!(material.textures, [b"a.bmp"]);
    }

    /// What is damaged behind the first mesh doesn't count
    /// (odd-win98se.txt, "a second mesh cut off").
    #[test]
    fn damage_behind_the_first_mesh_is_not_read() {
        let (mut file, _) = triangle();
        let whole = file.clone();
        file.extend(&whole[16..whole.len() - 20]);
        let mesh = first_mesh(&file).unwrap().unwrap();
        assert_eq!(mesh.points.len(), 3);
    }

    /// A list that names one material thousands of times holds as many copies
    /// of its textures' names, so there is an end to both.
    #[test]
    fn too_many_textures_in_a_list_fail() {
        for (times, reads) in [(MOST_TEXTURES, true), (MOST_TEXTURES + 1, false)] {
            let file = format!(
                "xof 0302txt 0032
                Material M {{ 1.0;0.0;0.0;1.0;; 0.0; 0.0;0.0;0.0;; 0.0;0.0;0.0;;
                TextureFilename {{ \"a\"; }} }}
                Mesh {{ 3; 0.0;0.0;0.0;, 0.0;1.0;0.0;, 1.0;0.0;0.0;; 1; 3;0,1,2;;
                MeshMaterialList {{ 1; 1; 0;; {} }} }}",
                "{M} ".repeat(times)
            );
            assert_eq!(first_mesh(file.as_bytes()).is_ok(), reads, "{times}");
        }
    }

    /// A name that no file can have is damage.
    #[test]
    fn a_texture_name_longer_than_a_path_fails() {
        for (length, reads) in [(LONGEST_NAME, true), (LONGEST_NAME + 1, false)] {
            let file = format!(
                "xof 0302txt 0032
                Mesh {{ 3; 0.0;0.0;0.0;, 0.0;1.0;0.0;, 1.0;0.0;0.0;; 1; 3;0,1,2;;
                MeshMaterialList {{ 1; 1; 0;;
                Material {{ 1.0;0.0;0.0;1.0;; 0.0; 0.0;0.0;0.0;; 0.0;0.0;0.0;;
                TextureFilename {{ \"{}\"; }} }} }} }}",
                "a".repeat(length)
            );
            assert_eq!(first_mesh(file.as_bytes()).is_ok(), reads, "{length}");
        }
    }

    /// A file that ends inside an object fails, and one that ends after its
    /// Header has no mesh. Counts that say something else than what is there
    /// fail or give what the file has. Counts of 4 thousand million items
    /// end the test here if one reserves memory for them.
    #[test]
    fn damaged_files_fail_without_a_panic() {
        let (file, counts) = triangle();
        let header = 50;
        for end in 0..file.len() {
            let found = first_mesh(&file[..end]).ok().map(|m| m.is_some());
            assert_eq!(found, (end == header).then_some(false), "cut at {end}");
        }
        for at in counts {
            for count in [0, 1, 2, 4, 0xFFFF, 1 << 20, 1 << 31, u32::MAX] {
                let mut bad = file.clone();
                bad[at..at + 4].copy_from_slice(&count.to_le_bytes());
                // Only that it comes back is asked.
                let _ = first_mesh(&bad);
            }
        }
        for at in 16..file.len() {
            for bits in [0x01, 0x80, 0xFF] {
                let mut bad = file.clone();
                bad[at] ^= bits;
                let _ = first_mesh(&bad);
            }
        }
    }
}
