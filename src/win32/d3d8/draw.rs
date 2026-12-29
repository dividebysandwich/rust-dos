//! Drawing: DrawPrimitive, DrawIndexedPrimitive and their UP forms
//! (vertices and indices in the program's memory), and
//! ProcessVertices. The vertices come from the streams as the vertex
//! shader says: an FVF code's from stream 0, a declaration's registers
//! from the streams it names. They go through Direct3D 7's pipeline
//! (`ddraw::d3d::draw`) on the inner device, or through the shader's
//! function (`shader.rs`) and then the pipeline's clipping and the HAL.
//! Patches the card can't draw.

use super::super::ddraw::d3d::draw as inner_draw;
use super::super::ddraw::d3d::pipeline::{self, Blend, Layout, Processed, Vertex};
use super::super::ddraw::d3d::vertexbuffer::Clipped;
use super::device::{Constants, Device, get, inner, this_id};
use super::program::Program;
use super::shader::{
    self, Decl, REG_BLENDINDICES, REG_BLENDWEIGHT, REG_DIFFUSE, REG_NORMAL, REG_NORMAL2,
    REG_POSITION, REG_POSITION2, REG_SPECULAR, REG_TEXCOORD0, REGISTERS,
};
use super::states::{index_size, world_matrices};
use super::{D3D_OK, D3DERR_INVALIDCALL, state};
use crate::cpu::Cpu;
use crate::win32::trace3d::Pass;
use std::sync::Arc;

/// The vertices `count` primitives of `kind` take.
fn vertex_count(kind: u32, count: u32) -> Option<u32> {
    Some(match kind {
        pipeline::POINTLIST => count,
        pipeline::LINELIST => count.checked_mul(2)?,
        pipeline::LINESTRIP => count.checked_add(1)?,
        pipeline::TRIANGLELIST => count.checked_mul(3)?,
        pipeline::TRIANGLESTRIP | pipeline::TRIANGLEFAN => count.checked_add(2)?,
        _ => return None,
    })
}

/// A stream's vertices: where they start in memory and their stride.
#[derive(Clone, Copy, Debug, Default)]
struct Source {
    at: u32,
    stride: u32,
    buffer: u32,
}

/// The streams of the device `id`, as its vertex buffers have them:
/// from Direct3D 9's offset into each, past which a buffer has to have
/// something.
fn sources(cpu: &mut Cpu, id: u32) -> Vec<Option<Source>> {
    let Some(d) = get(cpu, id) else {
        return Vec::new();
    };
    let streams: Vec<(u32, u32, u32)> = d
        .streams
        .iter()
        .enumerate()
        .map(|(k, &(vb, stride))| (vb, stride, d.nine.as_ref().map_or(0, |n| n.offset(k))))
        .collect();
    streams
        .into_iter()
        .map(|(vb, stride, offset)| {
            let b = state(cpu).object(vb)?.buffer.as_ref()?;
            if offset >= b.size {
                return None;
            }
            Some(Source {
                at: b.memory + offset,
                stride,
                buffer: vb,
            })
        })
        .collect()
}

/// The bytes of `count` vertices from vertex `first` of a stream, `len`
/// bytes of each read.
fn stream_bytes(cpu: &mut Cpu, s: Source, first: u32, count: u32, len: u32) -> Option<Vec<u8>> {
    if count == 0 {
        return Some(Vec::new());
    }
    let start = s.at as u64 + first as u64 * s.stride as u64;
    let span = (count as u64 - 1) * s.stride as u64 + len as u64;
    if span > 0x400_0000 || start + span > u32::MAX as u64 {
        return None;
    }
    if !cpu.bus.guest_probe(start as u32, span as usize, false) {
        return None;
    }
    let mut out = vec![0; span as usize];
    cpu.bus.guest_read_bytes(start as u32, &mut out);
    Some(out)
}

/// The vertex `k` of a stream's bytes.
fn vertex_bytes(bytes: &[u8], stride: u32, k: u32, len: u32) -> &[u8] {
    let at = (k * stride) as usize;
    bytes.get(at..at + len as usize).unwrap_or(&[])
}

/// How the device's vertices are read and processed now.
enum Shading {
    Fixed(Layout),
    /// A declaration's registers, drawn by the fixed-function pipeline,
    /// or run through a function's program.
    Decl(Decl, Option<Arc<Program>>),
}

fn shading(d: &Device) -> Option<Shading> {
    let h = d.vertex_shader;
    // Direct3D 9's vertex shader, which a declaration or an FVF code
    // feeds.
    if let Some((decl, program)) = d.nine.as_ref().and_then(|n| n.shader(h)) {
        return Some(Shading::Decl(decl, Some(program)));
    }
    if h == shader::DECLARATION9 {
        // Direct3D 9's vertex declaration, drawn by the fixed-function
        // pipeline.
        let decl = d.nine.as_ref()?.declaration()?;
        return Some(Shading::Decl(decl, None));
    }
    if shader::is_handle(h) {
        let s = shader::get_shader(d, h)?;
        let decl = shader::parse_decl(&s.decl)?;
        return Some(Shading::Decl(decl, s.program.clone()));
    }
    Some(Shading::Fixed(Layout::of_d3d8(h)?))
}

/// The bytes of one stream's vertices, as a declaration reads them.
struct StreamBytes {
    stream: u32,
    stride: u32,
    /// How many bytes of each vertex the declaration reads.
    len: u32,
    bytes: Vec<u8>,
}

impl StreamBytes {
    /// The bytes of the vertex `k`.
    fn vertex(&self, k: u32) -> &[u8] {
        vertex_bytes(&self.bytes, self.stride, k, self.len)
    }
}

/// What a declaration reads of `count` vertices from `first`, each
/// stream once, by its number.
fn decl_streams(
    cpu: &mut Cpu,
    decl: &Decl,
    sources: &[Option<Source>],
    first: u32,
    count: u32,
) -> Option<Vec<StreamBytes>> {
    let mut streams: Vec<u32> = decl.inputs.iter().map(|i| i.stream).collect();
    streams.sort();
    streams.dedup();
    let read = |stream| {
        let src = (*sources.get(stream as usize)?)?;
        let len = decl
            .inputs
            .iter()
            .filter(|i| i.stream == stream)
            .map(|i| i.offset + shader::input_size(i.kind).unwrap_or(4))
            .max()
            .unwrap_or(4);
        Some(StreamBytes {
            stream,
            stride: src.stride,
            len,
            bytes: stream_bytes(cpu, src, first, count, len)?,
        })
    };
    streams.into_iter().map(read).collect()
}

/// The registers of `count` vertices, as a declaration loads them from
/// its streams, for a function's program. All of a stream's elements are
/// loaded into one vertex before the next: each pass over the vertices
/// goes through all their registers' memory.
fn registers(decl: &Decl, streams: &[StreamBytes], count: u32) -> Vec<[[f32; 4]; REGISTERS]> {
    let mut out = vec![[[0.0, 0.0, 0.0, 1.0]; REGISTERS]; count as usize];
    for s in streams {
        let inputs: Vec<_> = decl
            .inputs
            .iter()
            .filter(|i| i.stream == s.stream)
            .collect();
        for (k, regs) in out.iter_mut().enumerate() {
            let v = s.vertex(k as u32);
            for i in &inputs {
                let at = i.offset as usize;
                regs[i.reg as usize] = shader::fetch(i.kind, v.get(at..).unwrap_or(&[]));
            }
        }
    }
    out
}

/// The layout that has a fixed-function declaration's parts.
fn decl_layout(decl: &Decl) -> Layout {
    let input = |r: u32| decl.inputs.iter().find(|i| i.reg == r);
    let has = |r: u32| input(r).is_some();
    // How many values a register of the type `kind` loads.
    let values = |kind: u32| shader::values(kind) as u32;
    let mut layout = Layout {
        normal: has(REG_NORMAL).then_some(0),
        diffuse: has(REG_DIFFUSE).then_some(0),
        specular: has(REG_SPECULAR).then_some(0),
        weights: input(REG_BLENDWEIGHT).map_or(0, |i| values(i.kind)),
        indices: has(REG_BLENDINDICES).then_some(0),
        ..Layout::default()
    };
    // The texture coordinate sets up to the last the declaration loads,
    // each with the values of its register's type: a texture matrix puts
    // its 1 after the last of them. A set it doesn't load has the
    // register's four, 0, 0, 0 and 1.
    layout.textures = (0..8)
        .rev()
        .find(|&t| has(REG_TEXCOORD0 + t))
        .map_or(0, |t| t as usize + 1);
    for t in 0..layout.textures {
        let numbers = input(REG_TEXCOORD0 + t as u32).map_or(4, |i| values(i.kind));
        layout.tex[t] = (0, numbers);
    }
    layout
}

/// How many vertices `decl_vertices` fills at a time: 14 KB of them.
const BLOCK: usize = 64;

/// `count` vertices of a fixed-function declaration, and their layout.
/// Each has what the declaration's registers would hold (0, 0, 0 and 1
/// in one it doesn't load), read straight from the streams: the
/// registers of a level's vertices are much memory to go through.
fn decl_vertices(decl: &Decl, streams: &[StreamBytes], count: u32) -> (Layout, Vec<Vertex>) {
    let layout = decl_layout(decl);
    let has = |r: u32| decl.inputs.iter().any(|i| i.reg == r);
    const UNSET: [f32; 4] = [0.0, 0.0, 0.0, 1.0];
    let black = pipeline::color(UNSET);
    let blank = Vertex {
        position: UNSET,
        diffuse: layout.diffuse.map(|_| black),
        specular: layout.specular.map(|_| black),
        tex: [UNSET; 8],
        weights: UNSET,
        indices: [0, 0, 0, 1],
        position2: has(REG_POSITION2).then_some([0.0; 3]),
        normal2: has(REG_NORMAL2).then_some([0.0; 3]),
        ..Vertex::default()
    };
    let mut out = vec![blank; count as usize];
    let xyz = |v: [f32; 4]| [v[0], v[1], v[2]];
    // One element after the other, in blocks that stay in the cache.
    for (first, block) in (0..).step_by(BLOCK).zip(out.chunks_mut(BLOCK)) {
        for s in streams {
            for i in decl.inputs.iter().filter(|i| i.stream == s.stream) {
                match i.reg {
                    REG_POSITION => load(s, i, first, block, |v, r| {
                        v.position = [r[0], r[1], r[2], 1.0]
                    }),
                    REG_BLENDWEIGHT => load(s, i, first, block, |v, r| v.weights = r),
                    // The indices as D3DVSDT_UBYTE4, which the documentation
                    // asks for, loads them: each byte's value.
                    REG_BLENDINDICES => load(s, i, first, block, |v, r| {
                        v.indices = r.map(|x| x.clamp(0.0, 255.0) as u8);
                    }),
                    REG_NORMAL => load(s, i, first, block, |v, r| v.normal = xyz(r)),
                    REG_DIFFUSE => load(s, i, first, block, |v, r| {
                        v.diffuse = Some(pipeline::color(r))
                    }),
                    REG_SPECULAR => load(s, i, first, block, |v, r| {
                        v.specular = Some(pipeline::color(r))
                    }),
                    REG_POSITION2 => load(s, i, first, block, |v, r| v.position2 = Some(xyz(r))),
                    REG_NORMAL2 => load(s, i, first, block, |v, r| v.normal2 = Some(xyz(r))),
                    r if (REG_TEXCOORD0..REG_TEXCOORD0 + 8).contains(&r) => {
                        let t = (r - REG_TEXCOORD0) as usize;
                        load(s, i, first, block, |v, r| v.tex[t] = r);
                    }
                    _ => {}
                }
            }
        }
    }
    (layout, out)
}

/// Give `set` each vertex of `out`, the first of which is the vertex
/// `first`, with the value of its input `i`: two to four floats and
/// colors, which most vertices are made of, in loops of their own.
fn load(
    s: &StreamBytes,
    i: &shader::Input,
    first: u32,
    out: &mut [Vertex],
    set: impl Fn(&mut Vertex, [f32; 4]),
) {
    match i.kind {
        1 => fill(s, i, first, out, set, |b| shader::fetch(1, b)),
        2 => fill(s, i, first, out, set, |b| shader::fetch(2, b)),
        3 => fill(s, i, first, out, set, |b| shader::fetch(3, b)),
        4 => fill(s, i, first, out, set, |b| shader::fetch(4, b)),
        kind => fill(s, i, first, out, set, |b| shader::fetch(kind, b)),
    }
}

fn fill(
    s: &StreamBytes,
    i: &shader::Input,
    first: u32,
    out: &mut [Vertex],
    set: impl Fn(&mut Vertex, [f32; 4]),
    fetch: impl Fn(&[u8]) -> [f32; 4],
) {
    let at = i.offset as usize;
    for (k, v) in (first..).zip(out) {
        set(v, fetch(s.vertex(k).get(at..).unwrap_or(&[])));
    }
}

// Geometry blending's render states and their values.
const RS_VERTEXBLEND: u32 = 151;
const RS_INDEXEDVERTEXBLENDENABLE: u32 = 167;
const RS_TWEENFACTOR: u32 = 170;
const VBF_TWEENING: u32 = 255;
const VBF_0WEIGHTS: u32 = 256;

/// The world matrices indexed vertex blending chooses among: the 256 of
/// software vertex processing, which every device here does.
const INDEXED_MATRICES: u32 = 256;

/// How many world matrices indexed blending of a device needs, whose
/// world matrices past the fourth are `worlds` (`Device::worlds`): up
/// to one past the last it has set, with the four the inner device
/// keeps, and one identity more. An index past them names a matrix
/// that is still the identity, so `Blend::Weights` takes it as the last
/// of its matrices, and a draw doesn't copy all 256 when a program sets
/// a few dozen.
fn indexed_matrices(worlds: &[(u32, [u32; 16])]) -> usize {
    let last = worlds
        .iter()
        .filter_map(|w| w.0.checked_sub(256))
        .filter(|&k| k < INDEXED_MATRICES)
        .max()
        .map_or(3, |k| k.max(3));
    last as usize + 2
}

/// How the device `id` blends vertices of `layout`, if it does:
/// as D3DRS_VERTEXBLEND says, which Direct3D 8's software vertex
/// processing does on the processor whatever the card can do.
///
/// D3DVBF_1WEIGHTS to 3WEIGHTS take that many weights from the vertex,
/// and 0WEIGHTS none, with one matrix more than weights. With
/// D3DRS_INDEXEDVERTEXBLENDENABLE and indices in the vertex, the
/// indices name the matrices; otherwise they are the world matrices 0
/// to 3, which the documentation says indexing disabled amounts to. A
/// vertex without weights is drawn by the world matrix alone when the
/// state asks for some, as Wine's `process_vertices_strided` has it.
fn blend(cpu: &mut Cpu, id: u32, layout: &Layout) -> Option<Blend> {
    if layout.rhw {
        return None;
    }
    let i = inner(cpu, id)?;
    let mode = i.state(RS_VERTEXBLEND);
    let count = match mode {
        VBF_TWEENING => return Some(Blend::Tween(f32::from_bits(i.state(RS_TWEENFACTOR)))),
        VBF_0WEIGHTS => 0,
        1..=3 if layout.weights > 0 => mode as usize,
        _ => return None,
    };
    let indexed = i.state(RS_INDEXEDVERTEXBLENDENABLE) != 0 && layout.indices.is_some();
    // Only a draw that blends copies the device's world matrices past
    // the inner device's, and none of its other fields.
    let worlds = get(cpu, id)?.worlds.clone();
    let i = inner(cpu, id)?;
    let n = if indexed { indexed_matrices(&worlds) } else { 4 };
    let matrices = world_matrices(&worlds, i, n);
    Some(Blend::Weights {
        count,
        indexed,
        matrices,
    })
}

/// The most vertices one draw takes.
const MAX_VERTICES: u32 = 0x10_0000;

/// DirectX 8.0a writes x and y in the homogeneous unit viewport, with
/// y pointing up. Z and W retain their clip coordinates.
fn clipped_position([x, y, z, w]: [f32; 4]) -> [f32; 4] {
    [(x + w) * 0.5, (y + w) * 0.5, z, w]
}

/// Recover positions written by ProcessVertices and still present at
/// the same offsets. A program can change color or texture coordinates
/// in a locked buffer and still draw the clipped positions.
fn clipped_vertices(
    cpu: &mut Cpu,
    src: Source,
    first: u32,
    vertices: &[Vertex],
) -> Vec<(usize, Clipped)> {
    let Some(buffer) = state(cpu).object(src.buffer).and_then(|o| o.buffer.as_ref()) else {
        return Vec::new();
    };
    if buffer.clipped.0.is_empty() || vertices.is_empty() {
        return Vec::new();
    }
    let start = src.at - buffer.memory + first * src.stride;
    let end = start + (vertices.len() as u32 - 1) * src.stride;
    buffer
        .clipped
        .0
        .range(start..=end)
        .filter_map(|(&offset, &clipped)| {
            let offset = offset - start;
            let i = (offset / src.stride) as usize;
            (offset.is_multiple_of(src.stride)
                && vertices[i].position.map(f32::to_bits)
                    == clipped_position(clipped.clip).map(f32::to_bits))
            .then_some((i, clipped))
        })
        .collect()
}

/// Draw `kind` primitives of the `count` vertices from `first` of the
/// streams `sources`, in the order `order` (places among them) or as
/// they are.
fn draw_vertices(
    cpu: &mut Cpu,
    id: u32,
    kind: u32,
    sources: &[Option<Source>],
    first: u32,
    count: u32,
    order: Option<&[u32]>,
) -> u32 {
    // As many as D3D7's draws take: each is held on the host, and a
    // stride of 0 lets a small buffer stand for any count.
    if count > MAX_VERTICES {
        return D3DERR_INVALIDCALL;
    }
    let Some((shading, inner)) = get(cpu, id).map(|d| (shading(d), d.inner)) else {
        return D3DERR_INVALIDCALL;
    };
    let Some(shading) = shading else {
        return D3DERR_INVALIDCALL;
    };
    match shading {
        Shading::Fixed(layout) => {
            let Some(src) = sources.first().copied().flatten() else {
                return D3DERR_INVALIDCALL;
            };
            let len = layout.size.min(src.stride.max(1));
            let Some(bytes) = stream_bytes(cpu, src, first, count, len) else {
                return D3DERR_INVALIDCALL;
            };
            let vertices: Vec<Vertex> = (0..count)
                .map(|k| layout.read(vertex_bytes(&bytes, src.stride, k, len)))
                .collect();
            let clipped = if layout.rhw && len >= 16 && src.buffer != 0 {
                clipped_vertices(cpu, src, first, &vertices)
            } else {
                Vec::new()
            };
            let b = blend(cpu, id, &layout);
            let _ = inner_draw::draw_blended(
                cpu, inner, 8, &layout, kind, &vertices, order, 0, b, &clipped,
            );
        }
        Shading::Decl(decl, program) => {
            let Some(streams) = decl_streams(cpu, &decl, sources, first, count) else {
                return D3DERR_INVALIDCALL;
            };
            if let Some(program) = program {
                let regs = registers(&decl, &streams, count);
                run_function(cpu, id, kind, &program, &regs, order);
            } else {
                let (layout, vertices) = decl_vertices(&decl, &streams, count);
                let b = blend(cpu, id, &layout);
                let _ = inner_draw::draw_blended(
                    cpu, inner, 8, &layout, kind, &vertices, order, 0, b, &[],
                );
            }
        }
    }
    D3D_OK
}

/// What a vertex shader's program reads of its device besides the
/// vertices: the float constants, which the device shares
/// (`Constants`), and Direct3D 9's integer and boolean ones. Taken from
/// the device so that the call needn't copy it.
struct ShaderInputs {
    floats: Constants,
    ints: Vec<[u32; 4]>,
    bools: Vec<u32>,
}

impl ShaderInputs {
    fn of(d: &Device) -> ShaderInputs {
        let (ints, bools) = d
            .nine
            .as_ref()
            .map_or((Vec::new(), Vec::new()), |n| (n.vs_int.clone(), n.vs_bool.clone()));
        ShaderInputs {
            floats: d.constants.clone(),
            ints,
            bools,
        }
    }

    fn bindings<'a>(&'a self, program: &Program) -> super::program::Bindings<'a> {
        program.bindings(&self.floats, &self.ints, &self.bools)
    }
}

/// Run the vertices' registers through a shader's program and draw
/// what comes out.
fn run_function(
    cpu: &mut Cpu,
    id: u32,
    kind: u32,
    program: &Program,
    regs: &[[[f32; 4]; REGISTERS]],
    order: Option<&[u32]>,
) {
    let Some((inner, inputs)) = get(cpu, id).map(|d| (d.inner, ShaderInputs::of(d))) else {
        return;
    };
    let layout = Layout::default();
    let Some(setup) = inner_draw::setup(cpu, Pass::Draw, inner, 8, &layout, 0) else {
        return;
    };
    let clamp = |c: [f32; 4]| c.map(|x| x.clamp(0.0, 1.0));
    let bindings = inputs.bindings(program);
    let verts: Vec<Processed> = program
        .run(&bindings, regs)
        .into_iter()
        .map(|o| {
            let mut specular = clamp(o.colors[1]);
            specular[3] = o.fog.clamp(0.0, 1.0);
            let mut p = Processed {
                clip: o.position,
                diffuse: clamp(o.colors[0]),
                specular,
                tex: o.tex,
                ..Processed::default()
            };
            p.code = pipeline::codes(&setup, &p);
            p
        })
        .collect();
    let all: Vec<u32>;
    let order = match order {
        Some(o) => o,
        None => {
            all = (0..regs.len() as u32).collect();
            &all
        }
    };
    if let Some(prims) = pipeline::assemble(kind, order) {
        inner_draw::draw_processed(cpu, inner, &setup, &verts, &prims);
    }
}

/// DrawPrimitive(this, type, start vertex, primitives).
pub fn draw_primitive(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let [this, kind, start, prims] = args[..] else {
        return Some(D3DERR_INVALIDCALL);
    };
    let id = hr!(this_id(cpu, this));
    let Some(count) = vertex_count(kind, prims) else {
        return Some(D3DERR_INVALIDCALL);
    };
    if prims == 0 {
        return Some(D3D_OK);
    }
    let sources = sources(cpu, id);
    Some(draw_vertices(cpu, id, kind, &sources, start, count, None))
}

/// `count` indices of `size` bytes at `at`, each with `base` added.
fn read_indices(cpu: &mut Cpu, at: u32, size: u32, count: u32, base: u32) -> Option<Vec<u32>> {
    let len = count as u64 * size as u64;
    if len > 0x400_0000 || !cpu.bus.guest_probe(at, len as usize, false) {
        return None;
    }
    let mut bytes = vec![0; len as usize];
    cpu.bus.guest_read_bytes(at, &mut bytes);
    Some(
        bytes
            .chunks_exact(size as usize)
            .map(|b| {
                let i = if size == 4 {
                    u32::from_le_bytes([b[0], b[1], b[2], b[3]])
                } else {
                    u16::from_le_bytes([b[0], b[1]]) as u32
                };
                i.wrapping_add(base)
            })
            .collect(),
    )
}

/// Draw `kind` primitives of the vertices `indices` (in the streams).
fn draw_indexed(
    cpu: &mut Cpu,
    id: u32,
    kind: u32,
    sources: &[Option<Source>],
    indices: &[u32],
) -> u32 {
    let (Some(&lo), Some(&hi)) = (indices.iter().min(), indices.iter().max()) else {
        return D3D_OK;
    };
    if hi - lo > 0x10_0000 {
        return D3DERR_INVALIDCALL;
    }
    let order: Vec<u32> = indices.iter().map(|&i| i - lo).collect();
    draw_vertices(cpu, id, kind, sources, lo, hi - lo + 1, Some(&order))
}

/// DrawIndexedPrimitive(this, type, min index, vertices, start index,
/// primitives): the vertices are the ones the indices name.
pub fn draw_indexed_primitive(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let [this, kind, _, _, start, prims] = args[..] else {
        return Some(D3DERR_INVALIDCALL);
    };
    let id = hr!(this_id(cpu, this));
    let Some(count) = vertex_count(kind, prims) else {
        return Some(D3DERR_INVALIDCALL);
    };
    if prims == 0 {
        return Some(D3D_OK);
    }
    let Some((ib, base)) = get(cpu, id).map(|d| d.indices) else {
        return Some(D3DERR_INVALIDCALL);
    };
    let Some((format, memory, size_of)) =
        state(cpu).object(ib).and_then(|o| o.buffer.as_ref()).map(|b| (b.format, b.memory, b.size))
    else {
        return Some(D3DERR_INVALIDCALL);
    };
    let size = index_size(format);
    let end = (start as u64 + count as u64) * size as u64;
    if end > size_of as u64 {
        return Some(D3DERR_INVALIDCALL);
    }
    let Some(indices) = read_indices(cpu, memory + start * size, size, count, base) else {
        return Some(D3DERR_INVALIDCALL);
    };
    let sources = sources(cpu, id);
    Some(draw_indexed(cpu, id, kind, &sources, &indices))
}

/// Stream 0 (and the index buffer) as the UP methods leave them: none.
fn reset_stream(cpu: &mut Cpu, id: u32, indices: bool) {
    let Some(d) = get(cpu, id) else {
        return;
    };
    let old = std::mem::take(&mut d.streams[0]).0;
    let old_ib = if indices {
        std::mem::take(&mut d.indices).0
    } else {
        0
    };
    for b in [old, old_ib] {
        if b != 0 {
            super::let_go(cpu, b);
        }
    }
}

/// DrawPrimitiveUP(this, type, primitives, vertices, stride).
pub fn draw_primitive_up(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let [this, kind, prims, at, stride] = args[..] else {
        return Some(D3DERR_INVALIDCALL);
    };
    let id = hr!(this_id(cpu, this));
    let Some(count) = vertex_count(kind, prims) else {
        return Some(D3DERR_INVALIDCALL);
    };
    if at == 0 || stride == 0 {
        return Some(D3DERR_INVALIDCALL);
    }
    reset_stream(cpu, id, false);
    if prims == 0 {
        return Some(D3D_OK);
    }
    let sources = [Some(Source { at, stride, buffer: 0 })];
    Some(draw_vertices(cpu, id, kind, &sources, 0, count, None))
}

/// DrawIndexedPrimitiveUP(this, type, min index, vertices, primitives,
/// indices, index format, vertices, stride).
pub fn draw_indexed_primitive_up(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let [this, kind, _, _, prims, index_at, format, at, stride] = args[..] else {
        return Some(D3DERR_INVALIDCALL);
    };
    let id = hr!(this_id(cpu, this));
    let Some(count) = vertex_count(kind, prims) else {
        return Some(D3DERR_INVALIDCALL);
    };
    if at == 0 || stride == 0 || index_at == 0 {
        return Some(D3DERR_INVALIDCALL);
    }
    reset_stream(cpu, id, true);
    if prims == 0 {
        return Some(D3D_OK);
    }
    let size = index_size(format);
    let Some(indices) = read_indices(cpu, index_at, size, count, 0) else {
        return Some(D3DERR_INVALIDCALL);
    };
    let sources = [Some(Source { at, stride, buffer: 0 })];
    Some(draw_indexed(cpu, id, kind, &sources, &indices))
}

/// ProcessVertices(this, source start, dest index, count, dest buffer,
/// flags): the vertices of stream 0 transformed and lit as an FVF code
/// says, written into a buffer of transformed vertices.
pub fn process_vertices(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let [this, start, dest_index, count, dest, flags] = args[..] else {
        return Some(D3DERR_INVALIDCALL);
    };
    let id = hr!(this_id(cpu, this));
    let Some((Some(Shading::Fixed(layout)), inner, d3d8)) =
        get(cpu, id).map(|d| (shading(d), d.inner, d.nine.0.is_none()))
    else {
        return Some(D3DERR_INVALIDCALL);
    };
    let Ok((out_id, out)) = super::resource::buffer_of(cpu, dest) else {
        return Some(D3DERR_INVALIDCALL);
    };
    let Some(out_layout) = Layout::of(out.format).filter(|l| l.rhw) else {
        return Some(D3DERR_INVALIDCALL);
    };
    let end = (dest_index as u64 + count as u64) * out_layout.size as u64;
    if out.index || end > out.size as u64 {
        return Some(D3DERR_INVALIDCALL);
    }
    let memory = out.memory;
    drop(out);
    let sources = sources(cpu, id);
    let Some(src) = sources.first().copied().flatten() else {
        return Some(D3DERR_INVALIDCALL);
    };
    let len = layout.size.min(src.stride.max(1));
    let Some(bytes) = stream_bytes(cpu, src, start, count, len) else {
        return Some(D3DERR_INVALIDCALL);
    };
    let vertices: Vec<Vertex> = (0..count)
        .map(|k| layout.read(vertex_bytes(&bytes, src.stride, k, len)))
        .collect();
    // The vertices written keep their sets, as Direct3D 7's do.
    let Some(mut setup) = inner_draw::setup(cpu, Pass::Process, inner, 8, &layout, 0)
        .map(|setup| Arc::unwrap_or_clone(setup).for_sets())
    else {
        return Some(D3DERR_INVALIDCALL);
    };
    setup.blend = blend(cpu, id, &layout);
    if d3d8 && setup.clip {
        setup.view_map.set_clip_band(super::caps::guard_band(cpu));
    }
    let processed = pipeline::process(&setup, &vertices, &layout);
    // D3DPV_DONOTCOPYDATA: only the position.
    let position_only = flags & 1 != 0;
    let mut clipped = Vec::new();
    for (k, p) in processed.iter().enumerate() {
        let offset = (dest_index + k as u32) * out_layout.size;
        let s = if p.tl {
            [p.clip[0], p.clip[1], p.clip[2], p.rhw]
        } else if d3d8 && setup.clip && p.code != 0 {
            clipped.push((
                offset,
                Clipped {
                    clip: p.clip,
                    planes: p.planes,
                },
            ));
            clipped_position(p.clip)
        } else {
            setup.view_map.screen(p.clip)
        };
        let at = memory + offset;
        for (i, v) in s.iter().enumerate() {
            cpu.bus.guest_write_32(at + 4 * i as u32, v.to_bits());
        }
        if position_only {
            continue;
        }
        if let Some(o) = out_layout.diffuse {
            cpu.bus.guest_write_32(at + o, pipeline::color(p.diffuse));
        }
        if let Some(o) = out_layout.specular {
            cpu.bus.guest_write_32(at + o, pipeline::color(p.specular));
        }
        for t in 0..out_layout.textures {
            let (o, dims) = out_layout.tex[t];
            for c in 0..dims {
                let v = p.tex[t][c as usize];
                cpu.bus.guest_write_32(at + o + 4 * c, v.to_bits());
            }
        }
    }
    // Only the entries of the vertices written are replaced: a program
    // may process a large buffer in many small calls, and a scan of the
    // whole map on each would grow with the buffer.
    if d3d8
        && count != 0
        && let Some(buffer) = super::object(cpu, out_id).and_then(|o| o.buffer.as_mut())
    {
        let written = dest_index * out_layout.size..end as u32;
        let stale: Vec<u32> = buffer.clipped.0.range(written).map(|(&o, _)| o).collect();
        if !stale.is_empty() || !clipped.is_empty() {
            let positions = Arc::make_mut(&mut buffer.clipped.0);
            for offset in stale {
                positions.remove(&offset);
            }
            positions.extend(clipped);
        }
    }
    Some(D3D_OK)
}

/// Which of a vertex shader's outputs a part of a vertex that
/// ProcessVertices writes holds.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Written {
    /// oPos as the viewport maps it to the screen: x, y, z and 1/w, for
    /// a transformed position (D3DDECLUSAGE_POSITIONT, D3DFVF_XYZRHW).
    Position,
    /// oPos as the shader wrote it, for an untransformed position
    /// (D3DDECLUSAGE_POSITION), which a later draw transforms.
    ShaderPosition,
    /// oD0 or oD1.
    Color(u8),
    /// oD1 with oFog as its alpha: an FVF code's specular colour.
    SpecularFog,
    /// oT0 to oT7.
    Tex(u8),
    /// oFog.
    Fog,
    /// oPts.
    PointSize,
    /// The vs_3_0 output register declared with this usage
    /// (D3DDECLUSAGE) and index, for the usages no fixed-function
    /// output has, such as a normal.
    Declared(u8, u8),
}

/// D3DFVF_PSIZE: a point size after the position and the normal.
const FVF_PSIZE: u32 = 0x20;

/// A part of a vertex that ProcessVertices writes: where it is, what
/// it holds, and how: that many floats of it, or with 0 a D3DCOLOR.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct OutElement {
    pub offset: u32,
    pub what: Written,
    pub floats: u32,
}

/// The vertices that ProcessVertices writes with a vertex shader: the
/// size of one, and its parts.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OutLayout {
    pub size: u32,
    pub elements: Vec<OutElement>,
}

impl OutLayout {
    /// The layout of the FVF code `fvf`, if it is one of transformed
    /// vertices.
    pub fn of_fvf(fvf: u32) -> Option<OutLayout> {
        let l = Layout::of(fvf).filter(|l| l.rhw)?;
        let part = |offset, what, floats| OutElement {
            offset,
            what,
            floats,
        };
        let mut elements = vec![part(0, Written::Position, 4)];
        if fvf & FVF_PSIZE != 0 {
            let o = l.normal.map_or(16, |n| n + 12);
            elements.push(part(o, Written::PointSize, 1));
        }
        if let Some(o) = l.diffuse {
            elements.push(part(o, Written::Color(0), 0));
        }
        if let Some(o) = l.specular {
            elements.push(part(o, Written::SpecularFog, 0));
        }
        for (t, &(o, n)) in l.tex[..l.textures].iter().enumerate() {
            elements.push(part(o, Written::Tex(t as u8), n));
        }
        Some(OutLayout {
            size: l.size,
            elements,
        })
    }
}

/// Direct3D 9's ProcessVertices with a vertex shader set, with Direct3D
/// 8's arguments (this, start, dest index, count, dest, flags): the
/// shader runs on `count` vertices from `start`, as a draw runs it, and
/// what it writes goes into `dest` from the dest index. `out` is the
/// layout of the declaration the call gives, None if it gives none,
/// for the buffer's FVF code, or Err if it gives one that isn't a
/// declaration or has an element that `decl::out_layout` can't lay
/// out, which fails the call, as does an element of a usage that the
/// shader declares no output register for. None if the device has no
/// vertex shader, for the fixed-function path, which doesn't read the
/// declaration.
pub fn process_vertices_shader(
    cpu: &mut Cpu,
    args: &[u32],
    out: Result<Option<OutLayout>, ()>,
) -> Option<u32> {
    let [this, start, dest_index, count, dest, flags] = args[..] else {
        return Some(D3DERR_INVALIDCALL);
    };
    let id = hr!(this_id(cpu, this));
    let Some((shading, inner, inputs)) =
        get(cpu, id).map(|d| (shading(d), d.inner, ShaderInputs::of(d)))
    else {
        return Some(D3DERR_INVALIDCALL);
    };
    let Some(Shading::Decl(decl, Some(program))) = shading else {
        return None;
    };
    let Ok((_, buffer)) = super::resource::buffer_of(cpu, dest) else {
        return Some(D3DERR_INVALIDCALL);
    };
    let Ok(out) = out else {
        return Some(D3DERR_INVALIDCALL);
    };
    let Some(out) = out.or_else(|| OutLayout::of_fvf(buffer.format)) else {
        return Some(D3DERR_INVALIDCALL);
    };
    // The output register and mask of each element of a usage that
    // only a vs_3_0 DCL names; a shader that declares none fails the
    // call.
    let mut declared = Vec::with_capacity(out.elements.len());
    for e in &out.elements {
        let slot = match e.what {
            Written::Declared(usage, index) => {
                let found = program.declared_output(usage as u32, index as u32);
                if found.is_none() {
                    return Some(D3DERR_INVALIDCALL);
                }
                found
            }
            _ => None,
        };
        declared.push(slot);
    }
    let end = (dest_index as u64 + count as u64) * out.size as u64;
    if buffer.index || out.size == 0 || end > buffer.size as u64 || count > MAX_VERTICES {
        return Some(D3DERR_INVALIDCALL);
    }
    let sources = sources(cpu, id);
    let Some(streams) = decl_streams(cpu, &decl, &sources, start, count) else {
        return Some(D3DERR_INVALIDCALL);
    };
    let regs = registers(&decl, &streams, count);
    let layout = Layout::default();
    let Some(setup) = inner_draw::setup(cpu, Pass::Process, inner, 8, &layout, 0) else {
        return Some(D3DERR_INVALIDCALL);
    };
    let bindings = inputs.bindings(&program);
    let clamp = |c: [f32; 4]| c.map(|x| x.clamp(0.0, 1.0));
    // D3DPV_DONOTCOPYDATA: only the position.
    let position_only = flags & 1 != 0;
    let ran = program.run_registers(&bindings, &regs);
    for (k, (o, registers)) in ran.iter().enumerate() {
        let at = buffer.memory + (dest_index + k as u32) * out.size;
        for (e, &slot) in out.elements.iter().zip(&declared) {
            let value = match e.what {
                Written::Position => setup.view_map.screen(o.position),
                Written::ShaderPosition => o.position,
                _ if position_only => continue,
                Written::Color(i) => clamp(o.colors[i as usize]),
                Written::SpecularFog => {
                    let mut specular = clamp(o.colors[1]);
                    specular[3] = o.fog.clamp(0.0, 1.0);
                    specular
                }
                Written::Tex(t) => o.tex[t as usize],
                Written::Fog => [o.fog, 0.0, 0.0, 1.0],
                Written::PointSize => [o.point_size, 0.0, 0.0, 1.0],
                Written::Declared(..) => slot.map_or([0.0, 0.0, 0.0, 1.0], |d| d.value(registers)),
            };
            if e.floats == 0 {
                cpu.bus
                    .guest_write_32(at + e.offset, pipeline::color(clamp(value)));
            }
            for (c, v) in value.iter().take(e.floats as usize).enumerate() {
                cpu.bus
                    .guest_write_32(at + e.offset + 4 * c as u32, v.to_bits());
            }
        }
    }
    Some(D3D_OK)
}

/// DrawRectPatch(this, handle, segments, info) and DrawTriPatch: the
/// card has no patches.
pub fn draw_patch(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    hr!(this_id(cpu, args[0]));
    Some(D3DERR_INVALIDCALL)
}

/// DeletePatch(this, handle).
pub fn delete_patch(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    hr!(this_id(cpu, args[0]));
    Some(D3DERR_INVALIDCALL)
}

/// The vertices of a fixed-function declaration in buffers of their own,
/// for the instruction-count benchmark of reading them for a draw
/// (`benches/icount.rs`).
#[doc(hidden)]
pub struct DeclVerticesBench {
    cpu: Box<Cpu>,
    decl: Decl,
    sources: Vec<Option<Source>>,
    /// The vertices of a draw, and the draws.
    count: u32,
    draws: u32,
}

/// A `DeclVerticesBench` on a machine with `root` as its C:, of `draws`
/// draws of `count` vertices. `streams` gives the elements of each
/// stream, one after the other: a type and a register each.
#[doc(hidden)]
pub fn decl_vertices_bench(
    root: std::path::PathBuf,
    streams: &[&[(u32, u32)]],
    count: u32,
    draws: u32,
) -> DeclVerticesBench {
    let mut cpu = Cpu::new(root);
    let mut decl = Decl::default();
    let mut sources = Vec::new();
    for (stream, elements) in (0..).zip(streams) {
        let mut stride = 0;
        for &(kind, reg) in *elements {
            decl.inputs.push(shader::Input {
                stream,
                offset: stride,
                kind,
                reg,
            });
            stride += shader::input_size(kind).expect("a type");
        }
        let at = 0x20_0000 + stream * 0x8_0000;
        for i in 0..count * stride / 4 {
            cpu.bus.guest_write_32(at + 4 * i, (i as f32).to_bits());
        }
        sources.push(Some(Source {
            at,
            stride,
            buffer: 0,
        }));
    }
    DeclVerticesBench {
        cpu,
        decl,
        sources,
        count,
        draws,
    }
}

/// Read `b`'s vertices as its draws do. Gives the sum of their x.
#[doc(hidden)]
pub fn decl_vertices_bench_run(b: &mut DeclVerticesBench) -> f32 {
    let mut sum = 0.0;
    for _ in 0..b.draws {
        let streams =
            decl_streams(&mut b.cpu, &b.decl, &b.sources, 0, b.count).expect("the vertices");
        let (_, vertices) = decl_vertices(&b.decl, &streams, b.count);
        sum += vertices.iter().map(|v| v.position[0]).sum::<f32>();
    }
    sum
}

#[cfg(test)]
mod tests {
    use super::shader::Input;
    use super::*;

    #[test]
    fn process_vertices_writes_an_fvf_codes_point_size() {
        // D3DFVF_XYZRHW, D3DFVF_PSIZE and D3DFVF_DIFFUSE.
        let out = OutLayout::of_fvf(0x4 | FVF_PSIZE | 0x40).unwrap();
        assert_eq!(out.size, 24);
        let parts: Vec<_> = out
            .elements
            .iter()
            .map(|e| (e.offset, e.what, e.floats))
            .collect();
        assert_eq!(
            parts,
            [
                (0, Written::Position, 4),
                (16, Written::PointSize, 1),
                (20, Written::Color(0), 0)
            ]
        );
    }

    #[test]
    fn a_declarations_texture_coordinates_reach_the_pipeline() {
        // A position, and the second set of two coordinates
        // (D3DVSDT_FLOAT2).
        let decl = Decl {
            inputs: vec![
                Input {
                    kind: 2,
                    reg: REG_POSITION,
                    ..Input::default()
                },
                Input {
                    offset: 12,
                    kind: 1,
                    reg: REG_TEXCOORD0 + 1,
                    ..Input::default()
                },
            ],
            ..Decl::default()
        };
        let floats = [0.0f32, 0.0, 0.0, 0.25, 0.75];
        let stream = StreamBytes {
            stream: 0,
            stride: 20,
            len: 20,
            bytes: floats.iter().flat_map(|f| f.to_le_bytes()).collect(),
        };
        let (layout, vertices) = decl_vertices(&decl, &[stream], 1);
        assert_eq!(layout.textures, 2);
        assert_eq!(layout.tex[1].1, 2);
        let setup = pipeline::Setup::default();
        let p = pipeline::process(&setup, &vertices, &layout);
        assert_eq!(p[0].tex[1], [0.25, 0.75, 0.0, 1.0]);
        // The first set, which the declaration doesn't load, is the
        // register's.
        assert_eq!(p[0].tex[0], [0.0, 0.0, 0.0, 1.0]);
    }

    /// The vertices made from the registers, and their layout: what
    /// `decl_vertices` has to give.
    fn from_registers(decl: &Decl, regs: &[[[f32; 4]; REGISTERS]]) -> (Layout, Vec<Vertex>) {
        let input = |r: u32| decl.inputs.iter().find(|i| i.reg == r);
        let has = |r: u32| input(r).is_some();
        // How many values a register of the type `kind` loads.
        let values = |kind: u32| shader::values(kind) as u32;
        let mut layout = Layout {
            normal: has(REG_NORMAL).then_some(0),
            diffuse: has(REG_DIFFUSE).then_some(0),
            specular: has(REG_SPECULAR).then_some(0),
            weights: input(REG_BLENDWEIGHT).map_or(0, |i| values(i.kind)),
            indices: has(REG_BLENDINDICES).then_some(0),
            ..Layout::default()
        };
        // The texture coordinate sets up to the last the declaration loads,
        // each with the values of its register's type: a texture matrix puts
        // its 1 after the last of them. A set it doesn't load has the
        // register's four, 0, 0, 0 and 1.
        layout.textures = (0..8)
            .rev()
            .find(|&t| has(REG_TEXCOORD0 + t))
            .map_or(0, |t| t as usize + 1);
        for t in 0..layout.textures {
            let numbers = input(REG_TEXCOORD0 + t as u32).map_or(4, |i| values(i.kind));
            layout.tex[t] = (0, numbers);
        }
        let (position2, normal2) = (has(REG_POSITION2), has(REG_NORMAL2));
        let xyz = |v: [f32; 4]| [v[0], v[1], v[2]];
        let vertices = regs
            .iter()
            .map(|r| {
                let p = r[REG_POSITION as usize];
                // The indices as D3DVSDT_UBYTE4, which the documentation
                // asks for, loads them: each byte's value.
                let indices = r[REG_BLENDINDICES as usize].map(|x| x.clamp(0.0, 255.0) as u8);
                let mut v = Vertex {
                    position: [p[0], p[1], p[2], 1.0],
                    normal: xyz(r[REG_NORMAL as usize]),
                    diffuse: layout
                        .diffuse
                        .map(|_| pipeline::color(r[REG_DIFFUSE as usize])),
                    specular: layout
                        .specular
                        .map(|_| pipeline::color(r[REG_SPECULAR as usize])),
                    weights: r[REG_BLENDWEIGHT as usize],
                    indices,
                    position2: position2.then(|| xyz(r[REG_POSITION2 as usize])),
                    normal2: normal2.then(|| xyz(r[REG_NORMAL2 as usize])),
                    ..Vertex::default()
                };
                for t in 0..8 {
                    v.tex[t] = r[REG_TEXCOORD0 as usize + t];
                }
                v
            })
            .collect();
        (layout, vertices)
    }

    /// Compare `decl_vertices` with the vertices made from the registers,
    /// bit for bit.
    fn check(decl: &Decl, streams: &[StreamBytes], count: u32) {
        let (layout, vertices) = decl_vertices(decl, streams, count);
        let (old_layout, old) = from_registers(decl, &registers(decl, streams, count));
        assert_eq!(format!("{layout:?}"), format!("{old_layout:?}"), "{decl:?}");
        assert_eq!(vertices.len(), old.len());
        for (k, (new, old)) in vertices.iter().zip(&old).enumerate() {
            assert_eq!(bits(new), bits(old), "vertex {k} of {decl:?}");
        }
    }

    /// A vertex's floats as bits, so that a NaN is equal to itself and 0
    /// isn't to -0.
    fn bits(v: &Vertex) -> impl PartialEq + std::fmt::Debug + use<> {
        let all = |f: &[f32]| f.iter().map(|x| x.to_bits()).collect::<Vec<_>>();
        (
            [
                all(&v.position),
                all(&v.normal),
                all(v.tex.as_flattened()),
                all(&v.weights),
            ],
            (v.diffuse, v.specular, v.indices),
            [v.position2.map(|p| all(&p)), v.normal2.map(|p| all(&p))],
        )
    }

    /// Bytes that hold every value of a byte, floats of all sizes, NaNs
    /// and infinities.
    fn noise(len: usize, seed: u32) -> Vec<u8> {
        let mut x = seed | 1;
        let mut next = || {
            x ^= x << 13;
            x ^= x >> 17;
            x ^= x << 5;
            x
        };
        let special = [
            0.5f32,
            -0.0,
            1.0,
            f32::NAN,
            f32::INFINITY,
            -2.5e-41,
            255.0,
            -3.0,
        ];
        (0..len.div_ceil(4))
            .flat_map(|_| {
                let r = next();
                match r % 4 {
                    0 => special[(r >> 8) as usize % special.len()].to_le_bytes(),
                    _ => next().to_le_bytes(),
                }
            })
            .take(len)
            .collect()
    }

    /// Vertices read straight from the streams are the ones that the
    /// registers gave: a wrong one draws a wrong shape. Every type in
    /// every register, alone.
    #[test]
    fn each_type_in_each_register_gives_what_the_registers_gave() {
        for reg in 0..REGISTERS as u32 {
            for kind in 0..=17 {
                for (offset, extra) in [(0, 0), (12, 4), (5, 3)] {
                    let decl = Decl {
                        inputs: vec![Input {
                            stream: 0,
                            offset,
                            kind,
                            reg,
                        }],
                        ..Decl::default()
                    };
                    let len = offset + shader::input_size(kind).unwrap_or(4);
                    for stride in [0, len, len + extra] {
                        let bytes = noise((299 * stride + len) as usize, kind * 31 + reg);
                        let s = StreamBytes {
                            stream: 0,
                            stride,
                            len,
                            bytes,
                        };
                        check(&decl, &[s], 300);
                    }
                }
            }
        }
    }

    /// Declarations of several streams, with elements that lie over each
    /// other, registers that are loaded twice, strides shorter than what
    /// is read of a vertex, and streams that end early.
    #[test]
    fn declarations_of_many_streams_give_what_the_registers_gave() {
        let mut r = noise(4 * 40_000, 7).into_iter();
        let mut below = |n: u32| {
            let b: [u8; 4] = std::array::from_fn(|_| r.next().unwrap());
            (u32::from_le_bytes(b) >> 3) % n
        };
        for _ in 0..600 {
            let inputs: Vec<Input> = (0..below(9))
                .map(|_| Input {
                    stream: [0, 1, 2, 15][below(4) as usize],
                    offset: below(40),
                    kind: below(17),
                    reg: below(REGISTERS as u32),
                })
                .collect();
            let decl = Decl {
                inputs,
                ..Decl::default()
            };
            let count = below(150);
            let mut numbers: Vec<u32> = decl.inputs.iter().map(|i| i.stream).collect();
            numbers.sort();
            numbers.dedup();
            let streams: Vec<_> = numbers
                .into_iter()
                .map(|stream| {
                    let ends = decl.inputs.iter().filter(|i| i.stream == stream);
                    let len = ends
                        .map(|i| i.offset + shader::input_size(i.kind).unwrap())
                        .max()
                        .unwrap();
                    let stride = below(70);
                    let whole = (count.max(1) - 1) * stride + len;
                    let short = whole - below(2) * below(whole + 1);
                    StreamBytes {
                        stream,
                        stride,
                        len,
                        bytes: noise(short as usize, below(u32::MAX >> 4)),
                    }
                })
                .collect();
            check(&decl, &streams, count);
        }
    }

    /// Every D3DCOLOR's bytes stay in their places.
    #[test]
    fn a_colors_bytes_stay_as_they_are() {
        let bytes: Vec<u8> = (0..=255u8)
            .flat_map(|b| [b, b ^ 0x55, !b, b.wrapping_mul(7)])
            .collect();
        let colors: Vec<u32> = bytes
            .as_chunks()
            .0
            .iter()
            .map(|&b| u32::from_le_bytes(b))
            .collect();
        for reg in [REG_DIFFUSE, REG_SPECULAR] {
            let decl = Decl {
                inputs: vec![Input {
                    kind: 4,
                    reg,
                    ..Input::default()
                }],
                ..Decl::default()
            };
            let s = StreamBytes {
                stream: 0,
                stride: 4,
                len: 4,
                bytes: bytes.clone(),
            };
            let (_, vertices) = decl_vertices(&decl, &[s], 256);
            let got = |v: &Vertex| {
                if reg == REG_DIFFUSE {
                    v.diffuse
                } else {
                    v.specular
                }
            };
            assert!(vertices.iter().map(got).eq(colors.iter().map(|&c| Some(c))));
        }
    }
}
