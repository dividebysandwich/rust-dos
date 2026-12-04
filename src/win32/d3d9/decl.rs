//! Vertex declarations (IDirect3DVertexDeclaration9), SetFVF and
//! GetFVF.
//!
//! A declaration's elements (D3DVERTEXELEMENT9) are kept as two words
//! each: the stream and the offset, then the type, method, usage and
//! usage index, one a byte. A device draws with a declaration as
//! Direct3D 8 draws with an FVF code when it lays out a vertex of
//! stream 0 as one does (`to_fvf`), which is how a vertex already
//! transformed (D3DDECLUSAGE_POSITIONT) is drawn. Otherwise its
//! elements are Direct3D 8's fixed-function registers (`inputs`), each
//! from its own stream and offset, drawn as a declaration of Direct3D
//! 8's is (`d3d8::shader::DECLARATION9`).

use super::{D3D_OK, D3DERR_INVALIDCALL, V_DECLARATION9, d3d8, d8device, d8shader, d8states};
use crate::cpu::Cpu;
use crate::win32::com;
use crate::win32::d3d8::draw::{OutElement, OutLayout, Written};

/// D3DDECL_END's two words.
const END: [u32; 2] = [0xFF, 17];
/// The most elements a declaration has (MAXD3DDECLLENGTH).
const MOST: usize = 64;

// D3DDECLTYPE.
const FLOAT1: u32 = 0;
const FLOAT2: u32 = 1;
const FLOAT3: u32 = 2;
const FLOAT4: u32 = 3;
const D3DCOLOR: u32 = 4;
const UBYTE4: u32 = 5;
/// The last type there is: FLOAT16_4.
const LAST_TYPE: u32 = 16;

// D3DDECLUSAGE.
const POSITION: u32 = 0;
const BLENDWEIGHT: u32 = 1;
const BLENDINDICES: u32 = 2;
const NORMAL: u32 = 3;
const PSIZE: u32 = 4;
const TEXCOORD: u32 = 5;
const POSITIONT: u32 = 9;
const COLOR: u32 = 10;
const FOG: u32 = 11;
/// The last usage there is: SAMPLE.
const LAST_USAGE: u32 = 13;

/// An element, from its two words.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Element {
    stream: u32,
    offset: u32,
    kind: u32,
    method: u32,
    usage: u32,
    index: u32,
}

impl Element {
    fn of(w: &[u32; 2]) -> Element {
        Element {
            stream: w[0] & 0xFFFF,
            offset: w[0] >> 16,
            kind: w[1] & 0xFF,
            method: w[1] >> 8 & 0xFF,
            usage: w[1] >> 16 & 0xFF,
            index: w[1] >> 24,
        }
    }

    fn words(&self) -> [u32; 2] {
        [
            self.stream | self.offset << 16,
            self.kind | self.method << 8 | self.usage << 16 | self.index << 24,
        ]
    }
}

fn elements(words: &[u32]) -> impl Iterator<Item = Element> + '_ {
    words.as_chunks::<2>().0.iter().map(Element::of)
}

/// The elements as Direct3D 8's fixed-function registers: None if one
/// is a transformed position, which no register is.
pub fn inputs(words: &[u32]) -> Option<d8shader::Decl> {
    let mut decl = d8shader::Decl::default();
    for e in elements(words) {
        let reg = match (e.usage, e.index) {
            (POSITION, 0) => d8shader::REG_POSITION,
            (POSITION, 1) => d8shader::REG_POSITION2,
            (BLENDWEIGHT, 0) => d8shader::REG_BLENDWEIGHT,
            (BLENDINDICES, 0) => d8shader::REG_BLENDINDICES,
            (NORMAL, 0) => d8shader::REG_NORMAL,
            (NORMAL, 1) => d8shader::REG_NORMAL2,
            (PSIZE, 0) => 4,
            (COLOR, 0) => d8shader::REG_DIFFUSE,
            (COLOR, 1) => d8shader::REG_SPECULAR,
            (TEXCOORD, i @ 0..=7) => d8shader::REG_TEXCOORD0 + i,
            (POSITIONT, _) => return None,
            // Tangents, binormals, fog and the rest the fixed-function
            // pipeline doesn't read.
            _ => continue,
        };
        if e.method != 0 {
            continue;
        }
        decl.inputs.push(d8shader::Input {
            stream: e.stream,
            offset: e.offset,
            kind: e.kind,
            reg,
        });
    }
    Some(decl)
}

/// Whether the elements have a transformed position
/// (D3DDECLUSAGE_POSITIONT): the vertices are drawn as they are then,
/// and no vertex shader runs on them, as Wine's `use_vs` has it.
pub fn transformed(words: &[u32]) -> bool {
    elements(words).any(|e| e.usage == POSITIONT)
}

/// The elements as the input registers of a vertex shader whose DCL
/// instructions are `declared` (`d8shader::declared_inputs`): each
/// element goes to the register declared with its usage and index.
/// Those no register is declared for aren't read; a register that no
/// element loads keeps 0, 0, 0, 1.
pub fn shader_inputs(words: &[u32], declared: &[(u32, u32, u32)]) -> d8shader::Decl {
    let mut decl = d8shader::Decl::default();
    for e in elements(words) {
        let reg = declared
            .iter()
            .find(|&&(usage, index, _)| usage == e.usage && index == e.index)
            .map(|&(_, _, reg)| reg);
        let Some(reg) = reg.filter(|&r| r < d8shader::FUNCTION_INPUTS) else {
            continue;
        };
        if e.method != 0 {
            continue;
        }
        decl.inputs.push(d8shader::Input {
            stream: e.stream,
            offset: e.offset,
            kind: e.kind,
            reg,
        });
    }
    decl
}

/// The FVF code that lays out a vertex as the elements do, if one does:
/// all of them in stream 0, one after the other in an FVF vertex's
/// order, from offset 0.
pub fn to_fvf(words: &[u32]) -> Option<u32> {
    let list: Vec<Element> = elements(words).collect();
    let mut at = 0;
    let mut fvf = 0;
    let mut i = 0;
    let mut next = |usage: u32, index: u32, kinds: &[u32]| -> Option<u32> {
        let e = list.get(i)?;
        if e.usage != usage || e.index != index || !kinds.contains(&e.kind) {
            return None;
        }
        if e.stream != 0 || e.method != 0 || e.offset != at {
            return None;
        }
        at += d8shader::input_size(e.kind)?;
        i += 1;
        Some(e.kind)
    };
    if next(POSITION, 0, &[FLOAT3]).is_some() {
        fvf |= 0x2;
    } else if next(POSITIONT, 0, &[FLOAT4]).is_some() {
        fvf |= 0x4;
    } else {
        return None;
    }
    if next(NORMAL, 0, &[FLOAT3]).is_some() {
        fvf |= 0x10;
    }
    if next(PSIZE, 0, &[FLOAT1]).is_some() {
        fvf |= 0x20;
    }
    if next(COLOR, 0, &[D3DCOLOR]).is_some() {
        fvf |= 0x40;
    }
    if next(COLOR, 1, &[D3DCOLOR]).is_some() {
        fvf |= 0x80;
    }
    let mut sets = 0;
    while sets < 8 {
        let Some(kind) = next(TEXCOORD, sets, &[FLOAT1, FLOAT2, FLOAT3, FLOAT4]) else {
            break;
        };
        // D3DFVF_TEXCOORDSIZE: 2 values 0, 3 values 1, 4 values 2, 1
        // value 3.
        let size = match kind {
            FLOAT2 => 0,
            FLOAT3 => 1,
            FLOAT4 => 2,
            _ => 3,
        };
        fvf |= size << (16 + 2 * sets);
        sets += 1;
    }
    fvf |= sets << 8;
    (i == list.len()).then_some(fvf)
}

/// The vertices that ProcessVertices writes with a vertex shader, as
/// the elements lay them out: each element in stream 0 holds the
/// shader's output of its usage and index. A transformed position
/// (POSITIONT) is oPos as the viewport maps it to the screen, an
/// untransformed one (POSITION) oPos as the shader wrote it, and a
/// usage that no fixed-function output has, such as a normal, the
/// vs_3_0 output register declared with it. None if an element is in
/// another stream or of another type than floats and D3DCOLOR.
pub fn out_layout(words: &[u32]) -> Option<OutLayout> {
    let mut out = OutLayout {
        size: 0,
        elements: Vec::new(),
    };
    for e in elements(words) {
        let floats = match e.kind {
            FLOAT1..=FLOAT4 => e.kind - FLOAT1 + 1,
            D3DCOLOR => 0,
            _ => return None,
        };
        let what = match (e.usage, e.index) {
            (POSITIONT, 0) => Written::Position,
            (POSITION, 0) => Written::ShaderPosition,
            (COLOR, i @ 0..=1) => Written::Color(i as u8),
            (TEXCOORD, i @ 0..=7) => Written::Tex(i as u8),
            (FOG, 0) => Written::Fog,
            (PSIZE, 0) => Written::PointSize,
            (usage @ ..=LAST_USAGE, index @ 0..=15) => Written::Declared(usage as u8, index as u8),
            _ => return None,
        };
        if e.stream != 0 || e.method != 0 {
            return None;
        }
        out.size = out.size.max(e.offset + d8shader::input_size(e.kind)?);
        out.elements.push(OutElement {
            offset: e.offset,
            what,
            floats,
        });
    }
    Some(out)
}

/// The elements of a declaration that says what the FVF code `fvf`
/// does.
pub fn from_fvf(fvf: u32) -> Option<Vec<u32>> {
    let mut list = Vec::new();
    let mut at = 0;
    let mut push = |kind: u32, usage: u32, index: u32| {
        let e = Element {
            stream: 0,
            offset: at,
            kind,
            method: 0,
            usage,
            index,
        };
        list.extend(e.words());
        at += d8shader::input_size(kind).unwrap_or(4);
    };
    // D3DFVF_POSITION_MASK: XYZ, XYZRHW, XYZB1 to XYZB5 and XYZW.
    let weights = match fvf & 0x400E {
        0x2 => {
            push(FLOAT3, POSITION, 0);
            0
        }
        0x4 => {
            push(FLOAT4, POSITIONT, 0);
            0
        }
        0x4002 => {
            push(FLOAT4, POSITION, 0);
            0
        }
        p @ (0x6 | 0x8 | 0xA | 0xC | 0xE) => {
            push(FLOAT3, POSITION, 0);
            (p - 0x4) / 2
        }
        _ => return None,
    };
    if weights > 0 {
        // The last of D3DFVF_LASTBETA_UBYTE4's or LASTBETA_D3DCOLOR's
        // weights is the indices.
        let indices = fvf & (0x1000 | 0x8000);
        let floats = if indices != 0 { weights - 1 } else { weights };
        // FLOAT1 to FLOAT4: XYZB5 without a LASTBETA has five weights,
        // which no declaration type holds.
        if floats > 4 {
            return None;
        }
        if floats > 0 {
            push(floats - 1, BLENDWEIGHT, 0);
        }
        if indices != 0 {
            let kind = if fvf & 0x1000 != 0 { UBYTE4 } else { D3DCOLOR };
            push(kind, BLENDINDICES, 0);
        }
    }
    if fvf & 0x10 != 0 {
        push(FLOAT3, NORMAL, 0);
    }
    if fvf & 0x20 != 0 {
        push(FLOAT1, PSIZE, 0);
    }
    if fvf & 0x40 != 0 {
        push(D3DCOLOR, COLOR, 0);
    }
    if fvf & 0x80 != 0 {
        push(D3DCOLOR, COLOR, 1);
    }
    let sets = (fvf >> 8 & 0xF).min(8);
    for t in 0..sets {
        let kind = match fvf >> (16 + 2 * t) & 3 {
            0 => FLOAT2,
            1 => FLOAT3,
            2 => FLOAT4,
            _ => FLOAT1,
        };
        push(kind, TEXCOORD, t);
    }
    Some(list)
}

/// A declaration of the device `device` with the elements `words`, with
/// `refs` references: its id, or 0.
fn new_declaration(cpu: &mut Cpu, device: u32, words: Vec<u32>, refs: u32) -> u32 {
    let o = d3d8::Object {
        device,
        extra: crate::savestate::Since(words),
        ..d3d8::Object::default()
    };
    d3d8::add(cpu, o, V_DECLARATION9, refs)
}

/// CreateVertexDeclaration(this, elements, out).
pub fn create_vertex_declaration(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let [this, at, out] = args[..] else {
        return Some(D3DERR_INVALIDCALL);
    };
    let (id, _) = hr!(d8device::this_device(cpu, this));
    if !com::write_out(cpu, out, 0) || at == 0 {
        return Some(D3DERR_INVALIDCALL);
    }
    let mut words = Vec::new();
    for k in 0..=MOST as u32 {
        let e = at + 8 * k;
        if !cpu.bus.guest_probe(e, 8, false) {
            return Some(D3DERR_INVALIDCALL);
        }
        let w = [cpu.bus.guest_read_32(e), cpu.bus.guest_read_32(e + 4)];
        if w[0] & 0xFFFF == END[0] && w[1] & 0xFF == END[1] {
            break;
        }
        if k as usize == MOST {
            return Some(D3DERR_INVALIDCALL);
        }
        let el = Element::of(&w);
        let ok = el.stream < d8device::STREAMS as u32
            && el.kind <= LAST_TYPE
            && el.usage <= LAST_USAGE
            && el.method <= 6
            && el.offset.is_multiple_of(4);
        if !ok {
            return Some(D3DERR_INVALIDCALL);
        }
        words.extend(w);
    }
    let decl = new_declaration(cpu, id, words, 1);
    if decl == 0 {
        return Some(com::E_OUTOFMEMORY);
    }
    let iface = d3d8::iface(cpu, decl);
    com::write_out(cpu, out, iface);
    Some(D3D_OK)
}

/// GetDeclaration(this, elements, count): the elements with D3DDECL_END
/// and their count with it; only the count with no elements.
pub fn get_declaration(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let [this, at, count_at] = args[..] else {
        return Some(D3DERR_INVALIDCALL);
    };
    let words = match d3d8::of(cpu, this) {
        Some((V_DECLARATION9, id)) => d3d8::state(cpu)
            .object(id)
            .map(|o| o.extra.0.clone())
            .unwrap_or_default(),
        _ => return Some(D3DERR_INVALIDCALL),
    };
    let count = words.len() as u32 / 2 + 1;
    if !com::write_out(cpu, count_at, count) {
        return Some(D3DERR_INVALIDCALL);
    }
    if at == 0 {
        return Some(D3D_OK);
    }
    if !cpu.bus.guest_probe(at, count as usize * 8, true) {
        return Some(D3DERR_INVALIDCALL);
    }
    for (i, w) in words.iter().chain(&END).enumerate() {
        cpu.bus.guest_write_32(at + 4 * i as u32, *w);
    }
    Some(D3D_OK)
}

/// SetVertexDeclaration(this, declaration): NULL for none. The device
/// draws with the FVF code the declaration lays out, if it is one.
pub fn set_vertex_declaration(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let [this, decl] = args[..] else {
        return Some(D3DERR_INVALIDCALL);
    };
    let (id, _) = hr!(d8device::this_device(cpu, this));
    let (object, words) = if decl == 0 {
        (0, Vec::new())
    } else {
        match d3d8::of(cpu, decl) {
            Some((V_DECLARATION9, o)) => {
                let words = d3d8::state(cpu).object(o).map(|o| o.extra.0.clone());
                (o, words.unwrap_or_default())
            }
            _ => return Some(D3DERR_INVALIDCALL),
        }
    };
    let shader = if object == 0 {
        0
    } else {
        to_fvf(&words).unwrap_or(d8shader::DECLARATION9)
    };
    set_both(cpu, id, object, shader);
    Some(D3D_OK)
}

/// Set the declaration `decl` and the vertex shader (an FVF code, or
/// `DECLARATION9`), in a state block too while one is recorded.
fn set_both(cpu: &mut Cpu, id: u32, decl: u32, shader: u32) {
    let x = d8states::change(d8states::EXTRA, super::states::X_DECL, 0, vec![decl]);
    d8states::set(cpu, id, x);
    let v = d8states::change(d8states::VSHADER, 0, 0, vec![shader]);
    d8states::set(cpu, id, v);
}

/// GetVertexDeclaration(this, out): after SetFVF, a declaration of the
/// FVF code, which the device keeps as its own.
pub fn get_vertex_declaration(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let [this, out] = args[..] else {
        return Some(D3DERR_INVALIDCALL);
    };
    let (id, d) = hr!(d8device::this_device(cpu, this));
    if !com::write_out(cpu, out, 0) {
        return Some(D3DERR_INVALIDCALL);
    }
    let mut decl = d.nine.as_ref().map_or(0, |n| n.decl);
    let fvf = d.vertex_shader;
    if decl == 0 && fvf != 0 && !d8shader::is_handle(fvf) && fvf != d8shader::DECLARATION9 {
        let Some(words) = from_fvf(fvf) else {
            return Some(D3D_OK);
        };
        decl = new_declaration(cpu, id, words, 0);
        super::states::set_decl_now(cpu, id, decl);
    }
    if decl != 0 {
        d3d8::give(cpu, decl, out);
    }
    Some(D3D_OK)
}

/// SetFVF(this, fvf): the device draws with the FVF code, and with no
/// declaration. An FVF code of 0 changes nothing, as on Windows.
pub fn set_fvf(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let [this, fvf] = args[..] else {
        return Some(D3DERR_INVALIDCALL);
    };
    let (id, _) = hr!(d8device::this_device(cpu, this));
    if fvf != 0 {
        set_both(cpu, id, 0, fvf);
    }
    Some(D3D_OK)
}

/// GetFVF(this, out): the FVF code the device draws with, 0 for a
/// declaration that none lays out.
pub fn get_fvf(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let [this, out] = args[..] else {
        return Some(D3DERR_INVALIDCALL);
    };
    let (_, d) = hr!(d8device::this_device(cpu, this));
    let fvf = match d.vertex_shader {
        d8shader::DECLARATION9 => 0,
        h if d8shader::is_handle(h) => 0,
        h => h,
    };
    if !com::write_out(cpu, out, fvf) {
        return Some(D3DERR_INVALIDCALL);
    }
    Some(D3D_OK)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_fvf_code_and_its_declaration_go_both_ways() {
        // XYZ, a normal, a diffuse color and two sets of 2 and 3.
        let fvf = 0x2 | 0x10 | 0x40 | 2 << 8 | 1 << 18;
        let words = from_fvf(fvf).unwrap();
        assert_eq!(words.len(), 2 * 5);
        assert_eq!(to_fvf(&words), Some(fvf));
        // Transformed vertices, as the 2D parts of a game draw them.
        let tl = 0x4 | 0x40 | 1 << 8;
        assert_eq!(to_fvf(&from_fvf(tl).unwrap()), Some(tl));
    }

    #[test]
    fn process_vertices_writes_what_the_elements_hold() {
        let element = |offset, kind, usage, index| {
            Element {
                stream: 0,
                offset,
                kind,
                method: 0,
                usage,
                index,
            }
            .words()
        };
        // A transformed position, a texture coordinate set of 3 and a
        // diffuse colour after it.
        let words = [
            element(0, FLOAT4, POSITIONT, 0),
            element(16, FLOAT3, TEXCOORD, 2),
            element(28, D3DCOLOR, COLOR, 0),
        ]
        .concat();
        let out = out_layout(&words).unwrap();
        assert_eq!(out.size, 32);
        let parts: Vec<_> = out
            .elements
            .iter()
            .map(|e| (e.offset, e.what, e.floats))
            .collect();
        assert_eq!(
            parts,
            [
                (0, Written::Position, 4),
                (16, Written::Tex(2), 3),
                (28, Written::Color(0), 0)
            ]
        );
        // A normal is the vs_3_0 output declared as one, and an
        // untransformed position oPos as the shader wrote it.
        let normal = [words.clone(), element(32, FLOAT3, NORMAL, 0).to_vec()].concat();
        let out = out_layout(&normal).unwrap();
        assert_eq!(out.elements[3].what, Written::Declared(NORMAL as u8, 0));
        let position = element(0, FLOAT3, POSITION, 0);
        let out = out_layout(&position).unwrap();
        assert_eq!(out.elements[0].what, Written::ShaderPosition);
        // A type that isn't floats or a D3DCOLOR.
        assert_eq!(out_layout(&element(0, UBYTE4, NORMAL, 0)), None);
        // A point size is the shader's oPts.
        let psize = [words, element(32, FLOAT1, PSIZE, 0).to_vec()].concat();
        let out = out_layout(&psize).unwrap();
        assert_eq!(out.size, 36);
        assert_eq!(out.elements[3].what, Written::PointSize);
    }

    #[test]
    fn transformed_vertices_bypass_a_vertex_shader() {
        let tl = 0x4 | 0x40 | 1 << 8;
        assert!(transformed(&from_fvf(tl).unwrap()));
        assert!(!transformed(&from_fvf(0x2 | 0x40).unwrap()));
    }

    #[test]
    fn blend_weights_are_float1_to_float4() {
        let kinds = |fvf: u32| -> Option<Vec<u32>> {
            Some(elements(&from_fvf(fvf)?).map(|e| e.kind).collect())
        };
        // XYZB5 with LASTBETA_UBYTE4: four weights and the indices.
        assert_eq!(kinds(0xE | 0x1000), Some(vec![FLOAT3, FLOAT4, UBYTE4]));
        // XYZB5 without a LASTBETA: five weights, which no type holds.
        assert_eq!(kinds(0xE), None);
    }

    #[test]
    fn a_declaration_of_two_streams_is_no_fvf_code_and_has_registers() {
        let pos = Element {
            stream: 0,
            offset: 0,
            kind: FLOAT3,
            method: 0,
            usage: POSITION,
            index: 0,
        };
        let uv = Element {
            stream: 1,
            offset: 4,
            kind: 15,
            method: 0,
            usage: TEXCOORD,
            index: 1,
        };
        let words: Vec<u32> = [pos, uv].iter().flat_map(|e| e.words()).collect();
        assert_eq!(to_fvf(&words), None);
        let decl = inputs(&words).unwrap();
        assert_eq!(decl.inputs.len(), 2);
        assert_eq!(decl.inputs[1].reg, d8shader::REG_TEXCOORD0 + 1);
        assert_eq!((decl.inputs[1].stream, decl.inputs[1].offset), (1, 4));
    }
}
