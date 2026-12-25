//! The meshes of an X file, for Retained Mode's mesh builders: the points,
//! faces, normals, texture coordinates and materials that its Mesh object
//! and the objects in it hold.
//!
//! The parser checks each count against what the file holds, so a damaged
//! file fails or gives lists that end early, and no count reserves memory.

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

/// A material and the name of its texture's file.
#[derive(Debug, Default)]
pub(in crate::win32) struct Material {
    /// Red, green, blue and alpha.
    pub color: [f32; 4],
    pub power: f32,
    pub specular: [f32; 3],
    pub emissive: [f32; 3],
    pub texture: Option<Vec<u8>>,
}

/// A Mesh object. The numbers of points, normals and materials are as the
/// file has them, and can name some that it doesn't have.
#[derive(Debug, Default)]
pub(in crate::win32) struct Mesh {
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
}

/// An X file that Retained Mode can't read.
#[derive(Debug)]
pub(in crate::win32) struct BadFile;

/// The top Mesh objects of an X file. Those in Frame objects aren't among
/// them.
pub(in crate::win32) fn meshes(bytes: &[u8]) -> Result<Vec<Mesh>, BadFile> {
    let mut templates = Templates::new();
    let known = Parser::new(TEMPLATES).and_then(|mut p| p.register(&mut templates));
    known.map_err(|_| BadFile)?;
    let mut parser = Parser::new(bytes).map_err(|_| BadFile)?;
    let mut objects = Vec::new();
    while let Some(object) = parser.next_object(&mut templates).map_err(|_| BadFile)? {
        objects.push(object);
    }
    if objects.is_empty() {
        return Err(BadFile);
    }
    let found = objects.iter().filter(|object| object.kind == b"Mesh");
    found
        .map(|object| mesh(object, &objects).ok_or(BadFile))
        .collect()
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

/// The objects in another: its own and those it names, which are among the
/// file's others.
fn children<'a>(object: &'a Object, all: &'a [Object]) -> impl Iterator<Item = &'a Object> {
    object.children.iter().filter_map(move |child| match child {
        Child::Data(object) => Some(object),
        Child::Reference { name, id } => all.iter().find(|object| {
            (name.is_none() || *name == object.name) && (id.is_none() || *id == object.id)
        }),
    })
}

fn mesh(object: &Object, all: &[Object]) -> Option<Mesh> {
    let mut words = Words(&object.payload.bytes);
    let mut mesh = Mesh {
        points: words.list(Words::some)?,
        faces: words.list(|w| w.list(Words::next))?,
        ..Mesh::default()
    };
    for child in children(object, all) {
        let mut words = Words(&child.payload.bytes);
        match child.kind.as_slice() {
            b"MeshNormals" => {
                mesh.normals = words.list(Words::some)?;
                mesh.face_normals = words.list(|w| w.list(Words::next))?;
            }
            b"MeshTextureCoords" => mesh.coordinates = words.list(Words::some)?,
            b"MeshVertexColors" => {
                mesh.colors = words.list(|w| Some((w.next()?, w.floats()?)))?;
            }
            b"MeshMaterialList" => {
                words.next()?;
                mesh.face_materials = words.list(Words::next)?;
                let materials = children(child, all).filter(|c| c.kind == b"Material");
                mesh.materials = materials.map(|m| material(m, all)).collect::<Option<_>>()?;
            }
            _ => {}
        }
    }
    Some(mesh)
}

fn material(object: &Object, all: &[Object]) -> Option<Material> {
    let mut words = Words(&object.payload.bytes);
    let file = children(object, all).find(|c| c.kind == b"TextureFilename");
    Some(Material {
        color: words.floats()?,
        power: words.floats::<1>()?[0],
        specular: words.floats()?,
        emissive: words.floats()?,
        texture: file.and_then(|f| Some(f.payload.strings.first()?.1.clone())),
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
        let [mesh] = &meshes(&file).unwrap()[..] else {
            panic!("one mesh");
        };
        assert_eq!(mesh.points.len(), 3);
        assert_eq!(mesh.faces, [[0, 1, 2]]);
        assert_eq!(mesh.face_normals, [[0, 0, 0]]);
        assert_eq!(mesh.coordinates[1], [0, 1f32.to_bits()]);
        assert_eq!(mesh.face_materials, [0]);
        assert_eq!(mesh.materials[0].color, [1.0, 0.5, 0.25, 1.0]);
        assert_eq!(mesh.materials[0].power, 5.0);
        assert_eq!(mesh.materials[0].texture.as_deref(), Some(&b"a.bmp"[..]));
    }

    /// A material outside the mesh, which the list names.
    #[test]
    fn a_material_list_can_name_its_materials() {
        let file = b"xof 0302txt 0032
            Material Red { 1.0;0.0;0.0;1.0;; 0.0; 0.0;0.0;0.0;; 0.0;0.0;0.0;; }
            Material Blue { 0.0;0.0;1.0;1.0;; 0.0; 0.0;0.0;0.0;; 0.0;0.0;0.0;; }
            Mesh { 3; 0.0;0.0;0.0;, 0.0;1.0;0.0;, 1.0;0.0;0.0;; 1; 3;0,1,2;;
            MeshMaterialList { 1; 1; 0;; { Blue } } }";
        let meshes = meshes(file).unwrap();
        assert_eq!(meshes[0].materials[0].color, [0.0, 0.0, 1.0, 1.0]);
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
            let found = meshes(&file[..end]).ok().map(|m| m.len());
            assert_eq!(found, (end == header).then_some(0), "cut at {end}");
        }
        for at in counts {
            for count in [0, 1, 2, 4, 0xFFFF, 1 << 20, 1 << 31, u32::MAX] {
                let mut bad = file.clone();
                bad[at..at + 4].copy_from_slice(&count.to_le_bytes());
                // Only that it comes back is asked.
                let _ = meshes(&bad);
            }
        }
        for at in 16..file.len() {
            for bits in [0x01, 0x80, 0xFF] {
                let mut bad = file.clone();
                bad[at] ^= bits;
                let _ = meshes(&bad);
            }
        }
    }
}
