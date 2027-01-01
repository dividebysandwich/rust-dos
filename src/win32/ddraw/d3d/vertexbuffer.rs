//! Vertex buffers: IDirect3DVertexBuffer and 7. A vertex buffer is an
//! array of vertices of one FVF code in the process's memory, which the
//! program fills between Lock and Unlock and draws with
//! DrawPrimitiveVB. ProcessVertices puts vertices of another buffer
//! through a device's transform and lighting into it, as screen
//! vertices.
//!
//! With D3DVOP_CLIP, into a buffer made without D3DVBCAPS_DONOTCLIP, the
//! buffer also keeps each vertex's clip coordinates, as DirectX 7 keeps
//! them beside a buffer that can be clipped, and drawing it clips its
//! primitives at the view volume as if the vertices had come through
//! the pipeline then. A vertex behind the eye has no screen position a
//! triangle could be clipped from: without them, a triangle through the
//! near plane would be drawn across the screen.

use super::super::{DDERR_INVALIDOBJECT, DDERR_INVALIDPARAMS};
use super::device::RS_SPECULARENABLE;
use super::draw::{device_setup, device_version, read_vertices};
use super::pipeline::{self, Layout, Processed, Vertex};
use super::{D3D_OK, D3DERR_VERTEXBUFFEROPTIMIZED, probe, write_dwords};
use crate::cpu::Cpu;
use crate::win32::{com, kernel32};
use std::sync::Arc;

/// A vertex buffer.
#[derive(Clone, Debug, Default)]
pub struct VertexBuffer {
    /// D3DVERTEXBUFFERDESC's caps, FVF code and number of vertices.
    pub caps: u32,
    pub fvf: u32,
    pub count: u32,
    /// Where its vertices are.
    pub memory: u32,
    pub locked: bool,
    pub optimized: bool,
    /// For each vertex ProcessVertices put here with D3DVOP_CLIP: what it
    /// kept of it. A draw takes them only for a vertex still at the
    /// screen position they map to, so a vertex the program wrote over
    /// since isn't taken for them. Shared, so the copies of the buffer
    /// that Lock and the draws make don't copy them. In save states: a
    /// program may process a buffer once and draw it for as long as its
    /// view stays, or be saved between the two.
    pub clipped: Arc<Vec<Option<Clipped>>>,
}

/// What ProcessVertices keeps of a vertex it clipped.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Clipped {
    /// Its clip coordinates.
    pub clip: [f32; 4],
    /// Its distances from the user's clip planes.
    pub planes: [f32; 6],
}

crate::state_fields!(VertexBuffer {
    caps,
    fvf,
    count,
    memory,
    locked,
    optimized,
    clipped
});

crate::state_fields!(Clipped { clip, planes });

/// The most vertices a buffer has.
const MAX_VERTICES: u32 = 0x1_0000;

/// D3DVBCAPS_OPTIMIZED.
const OPTIMIZED: u32 = 0x8000_0000;

/// D3DVBCAPS_DONOTCLIP: a buffer without room for clip coordinates.
const DONOTCLIP: u32 = 0x1;

/// A new vertex buffer of `count` vertices of the FVF code `fvf`.
pub fn make(cpu: &mut Cpu, caps: u32, fvf: u32, count: u32) -> Result<VertexBuffer, u32> {
    let layout = Layout::of(fvf).ok_or(DDERR_INVALIDPARAMS)?;
    if count == 0 || count > MAX_VERTICES {
        return Err(DDERR_INVALIDPARAMS);
    }
    let memory = kernel32::alloc_pages(cpu, layout.size * count).ok_or(com::E_OUTOFMEMORY)?;
    Ok(VertexBuffer {
        caps,
        fvf,
        count,
        memory,
        ..VertexBuffer::default()
    })
}

/// The vertex buffer `b` goes: its memory with it.
pub fn destroyed(cpu: &mut Cpu, b: VertexBuffer) {
    if b.memory != 0 {
        kernel32::free_pages(cpu, b.memory);
    }
}

/// The vertex buffer of the interface `this`: its vtable and id.
pub fn buffer_of(cpu: &mut Cpu, this: u32) -> Result<(usize, u32), u32> {
    let (vtable, id) = super::of(cpu, this).ok_or(DDERR_INVALIDOBJECT)?;
    get(cpu, id).ok_or(DDERR_INVALIDOBJECT)?;
    Ok((vtable, id))
}

fn get(cpu: &mut Cpu, id: u32) -> Option<&mut VertexBuffer> {
    super::object(cpu, id)?.buffer.as_mut()
}

/// Lock(this, flags, out, size): where its vertices are, and how many
/// bytes they take. The flags don't matter.
pub fn lock(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let [this, _, out, size] = args[..] else {
        return Some(DDERR_INVALIDPARAMS);
    };
    let (_, id) = hr!(buffer_of(cpu, this));
    let Some(b) = get(cpu, id).cloned() else {
        return Some(DDERR_INVALIDOBJECT);
    };
    if b.optimized {
        return Some(D3DERR_VERTEXBUFFEROPTIMIZED);
    }
    if !com::write_out(cpu, out, b.memory) {
        return Some(DDERR_INVALIDPARAMS);
    }
    if size != 0 {
        let bytes = Layout::of(b.fvf).map_or(0, |l| l.size) * b.count;
        com::write_out(cpu, size, bytes);
    }
    if let Some(b) = get(cpu, id) {
        b.locked = true;
    }
    Some(D3D_OK)
}

/// Unlock(this).
pub fn unlock(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let (_, id) = hr!(buffer_of(cpu, args[0]));
    if let Some(b) = get(cpu, id) {
        b.locked = false;
    }
    Some(D3D_OK)
}

/// GetVertexBufferDesc(this, desc): the caps, FVF code and number of
/// vertices, after the size the program put there, which stays.
pub fn get_vertex_buffer_desc(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let [this, at] = args[..] else {
        return Some(DDERR_INVALIDPARAMS);
    };
    let (_, id) = hr!(buffer_of(cpu, this));
    if !probe(cpu, at, 16, true) {
        return Some(DDERR_INVALIDPARAMS);
    }
    let b = get(cpu, id).cloned().unwrap_or_default();
    write_dwords(cpu, at + 4, &[b.caps, b.fvf, b.count]);
    Some(D3D_OK)
}

/// Optimize(this, device, flags): it can't be locked any more.
pub fn optimize(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let (_, id) = hr!(buffer_of(cpu, args[0]));
    if let Some(b) = get(cpu, id) {
        b.optimized = true;
        b.caps |= OPTIMIZED;
    }
    Some(D3D_OK)
}

// D3DVOP_ and D3DPV_ flags.
const D3DVOP_LIGHT: u32 = 0x400;
const D3DVOP_CLIP: u32 = 0x4;
const D3DVOP_EXTENTS: u32 = 0x8;
const D3DPV_DONOTCOPYDATA: u32 = 0x1;

/// ProcessVertices(this, operations, index, count, source, source
/// index, device, flags).
pub fn process_vertices(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let [this, op, index, count, src, src_index, device, flags] = args[..] else {
        return Some(DDERR_INVALIDPARAMS);
    };
    let Ok((_, sid)) = buffer_of(cpu, src) else {
        return Some(DDERR_INVALIDPARAMS);
    };
    let Some(s) = get(cpu, sid).cloned() else {
        return Some(DDERR_INVALIDPARAMS);
    };
    let Some(mut layout) = Layout::of(s.fvf) else {
        return Some(DDERR_INVALIDPARAMS);
    };
    // Direct3D 6 takes a vertex with an rhw as one without: its rhw is
    // read as the color or the coordinates that come first, and each part
    // after it as the next one (fixtures/probe-d3d6-process-vertices).
    if layout.rhw && hr!(device_version(cpu, device)) != 7 {
        let size = layout.size;
        let fvf = s.fvf & !pipeline::FVF_XYZRHW | pipeline::FVF_XYZ;
        layout = Layout {
            size,
            ..Layout::of(fvf).unwrap_or(layout)
        };
    }
    if src_index.checked_add(count).is_none_or(|end| end > s.count) {
        return Some(DDERR_INVALIDPARAMS);
    }
    let at = s.memory + src_index * layout.size;
    let vertices = hr!(read_vertices(cpu, at, &layout, count));
    process(cpu, this, op, index, &layout, &vertices, device, flags)
}

/// ProcessVerticesStrided(this, operations, index, count, data, fvf,
/// device, flags) of IDirect3DVertexBuffer7.
pub fn process_vertices_strided(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let [this, op, index, count, data, fvf, device, flags] = args[..] else {
        return Some(DDERR_INVALIDPARAMS);
    };
    let Some(layout) = Layout::of(fvf) else {
        return Some(DDERR_INVALIDPARAMS);
    };
    let vertices = hr!(super::draw::read_strided_vertices(
        cpu, data, &layout, count
    ));
    process(cpu, this, op, index, &layout, &vertices, device, flags)
}

/// Put `vertices` of `layout` through the device's pipeline into the
/// buffer `this` from its vertex `index` on: each gets x, y, z and rhw
/// on the screen (four floats, whatever the buffer's position has room
/// for), and the colors and texture coordinates the buffer has. With
/// D3DVOP_CLIP the buffer keeps their clip coordinates too.
#[allow(clippy::too_many_arguments)]
fn process(
    cpu: &mut Cpu,
    this: u32,
    op: u32,
    index: u32,
    layout: &Layout,
    vertices: &[Vertex],
    device: u32,
    flags: u32,
) -> Option<u32> {
    let (_, id) = hr!(buffer_of(cpu, this));
    let Some(d) = get(cpu, id).cloned() else {
        return Some(DDERR_INVALIDOBJECT);
    };
    let Some(dl) = Layout::of(d.fvf) else {
        return Some(DDERR_INVALIDPARAMS);
    };
    if index > d.count || vertices.len() as u32 > d.count - index {
        return Some(DDERR_INVALIDPARAMS);
    }
    let version = hr!(device_version(cpu, device));
    let light = op & D3DVOP_LIGHT != 0;
    let (did, setup) = hr!(device_setup(cpu, device, layout, light));
    // Direct3D 6 and 7 transform the x, y and z of a vertex that has an rhw
    // too (fixtures/probe-d3d7-process-vertices).
    let layout = &Layout {
        rhw: false,
        ..*layout
    };
    let shines = super::device::get(cpu, did).is_some_and(|d| d.state(RS_SPECULARENABLE) != 0);
    let processed = pipeline::process(&setup, vertices, layout);
    let end = d.memory + d.count * dl.size;
    // The vertices are transformed without D3DVOP_TRANSFORM too.
    let clip = op & D3DVOP_CLIP != 0 && d.caps & DONOTCLIP == 0 && dl.rhw;
    let copy = flags & D3DPV_DONOTCOPYDATA == 0;
    for (i, (p, v)) in processed.iter().zip(vertices).enumerate() {
        let base = d.memory + (index + i as u32) * dl.size;
        let screen = setup.view_map.screen(p.clip);
        let room = (end - base).min(16) / 4;
        write_dwords(cpu, base, &screen.map(f32::to_bits)[..room as usize]);
        let (diffuse, specular) = if version == 7 {
            colors7(&setup, p, v, shines, copy)
        } else {
            colors6(&setup, p, v, shines && layout.normal.is_some())
        };
        for (at, c) in [(dl.diffuse, diffuse), (dl.specular, specular)] {
            if let (Some(at), Some(c)) = (at, c) {
                cpu.bus.guest_write_32(base + at, c);
            }
        }
        // Direct3D 6 writes the coordinates with D3DPV_DONOTCOPYDATA too
        // (fixtures/probe-d3d6-process-vertices).
        if copy || version < 7 {
            for t in 0..dl.textures {
                let (at, dims) = dl.tex[t];
                let words = p.tex[t].map(f32::to_bits);
                write_dwords(cpu, base + at, &words[..dims as usize]);
            }
        }
    }
    // The copy `d` goes first, so the buffer's clip coordinates aren't
    // shared and change in place.
    drop(d);
    if let Some(b) = get(cpu, id) {
        let at = index as usize;
        if clip {
            let kept = Arc::make_mut(&mut b.clipped);
            kept.resize(b.count as usize, None);
            for (k, p) in kept[at..].iter_mut().zip(&processed) {
                *k = Some(Clipped {
                    clip: p.clip,
                    planes: p.planes,
                });
            }
        } else if b.clipped.len() >= at + processed.len() {
            Arc::make_mut(&mut b.clipped)[at..at + processed.len()].fill(None);
        }
    }
    // Into a buffer with D3DVBCAPS_DONOTCLIP too, and with
    // D3DRENDERSTATE_CLIPPING off (fixtures/probe-d3d-clip-status).
    let counted = super::draw::Counted::Processed {
        status: op & D3DVOP_CLIP != 0,
        extents: op & D3DVOP_EXTENTS != 0,
    };
    super::draw::account_processed(cpu, did, &setup, &processed, counted);
    Some(D3D_OK)
}

/// The diffuse and the specular color Direct3D 7's ProcessVertices writes
/// for the source vertex `v`, processed to `p`, or None where the buffer
/// keeps its own. A lit vertex gets the lit diffuse color. The specular
/// one's red, green and blue are the highlight of a lit vertex while
/// D3DRENDERSTATE_SPECULARENABLE is on (`shines`), else the source's, or
/// 0. Its alpha is the vertex fog's factor while vertex fog is on, lit or
/// not, and without it a highlight's is that of the specular color it is
/// made from. These are written with D3DPV_DONOTCOPYDATA too, unlike the
/// source's (`copy`) (Windows 98 SE, fixtures/probe-d3d7-process-vertices).
/// Flying Heroes draws such a buffer with fog on: an alpha of 0 is all fog.
fn colors7(
    setup: &pipeline::Setup,
    p: &Processed,
    v: &Vertex,
    shines: bool,
    copy: bool,
) -> (Option<u32>, Option<u32>) {
    let diffuse = match setup.lighting {
        Some(_) => Some(pipeline::color(p.diffuse)),
        None => copy.then(|| v.diffuse.unwrap_or(0xFFFF_FFFF)),
    };
    let shining = setup.lighting.as_ref().filter(|_| shines);
    if shining.is_none() && setup.fog.is_none() && !copy {
        return (diffuse, None);
    }
    // Without a highlight only the fog's factor, its alpha, counts.
    let made = match shining {
        Some(_) => pipeline::color(p.specular),
        None => pipeline::alpha(p.specular[3]),
    };
    let own = v.specular.unwrap_or(0);
    let (rgb, alpha) = match shining {
        Some(l) => (made, specular_source(l, v)),
        None => (own, own),
    };
    let alpha = if setup.fog.is_some() { made } else { alpha };
    (diffuse, Some(alpha & 0xFF00_0000 | rgb & 0x00FF_FFFF))
}

/// The specular color the vertex `v` is lit with: its own color that
/// D3DRENDERSTATE_SPECULARMATERIALSOURCE names, where it has it and
/// D3DRENDERSTATE_COLORVERTEX is on, else the material's.
fn specular_source(l: &pipeline::Lighting, v: &Vertex) -> u32 {
    let own = match l.sources[1] {
        1 if l.color_vertex => v.diffuse,
        2 if l.color_vertex => v.specular,
        _ => None,
    };
    own.unwrap_or_else(|| pipeline::color(l.material.specular))
}

/// The same as `colors7` for Direct3D 6, which writes both whatever
/// D3DPV_DONOTCOPYDATA says. Where it has no color it writes FFFFFFFE and
/// 00010101, the second for a lit vertex that no light gives a highlight
/// too, though not if the specular color it is lit with is black. A lit
/// vertex without vertex fog has an alpha of 0
/// (fixtures/probe-d3d6-process-vertices). Windows writes 00010101 for a
/// black one too where no light reaches the vertex.
fn colors6(
    setup: &pipeline::Setup,
    p: &Processed,
    v: &Vertex,
    shines: bool,
) -> (Option<u32>, Option<u32>) {
    const NO_SPECULAR: u32 = 0x0001_0101;
    let black = |l: &pipeline::Lighting| specular_source(l, v) & 0x00FF_FFFF == 0;
    // Without a highlight only the fog's factor, its alpha, counts.
    let made = match setup.lighting {
        Some(_) if shines => pipeline::color(p.specular),
        _ => pipeline::alpha(p.specular[3]),
    };
    let (diffuse, specular) = match &setup.lighting {
        Some(l) if shines && (made & 0x00FF_FFFF != 0 || black(l)) => {
            (pipeline::color(p.diffuse), made & 0x00FF_FFFF)
        }
        Some(_) => (pipeline::color(p.diffuse), NO_SPECULAR),
        None => (
            v.diffuse.unwrap_or(0xFFFF_FFFE),
            v.specular.unwrap_or(NO_SPECULAR),
        ),
    };
    let specular = match setup.fog {
        Some(_) => made & 0xFF00_0000 | specular & 0x00FF_FFFF,
        None => specular,
    };
    (Some(diffuse), Some(specular))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::savestate::{Reader, State, Writer};

    #[test]
    fn a_save_state_keeps_the_clip_coordinates() {
        let kept = Clipped {
            clip: [1.0, 2.0, 3.0, -4.0],
            planes: [0.5; 6],
        };
        let buffer = VertexBuffer {
            count: 2,
            clipped: Arc::new(vec![Some(kept), None]),
            ..VertexBuffer::default()
        };
        let mut w = Writer::new();
        buffer.save(&mut w);
        let mut loaded = VertexBuffer::default();
        loaded.load(&mut Reader::new(&w.buf)).unwrap();
        assert_eq!(*loaded.clipped, *buffer.clipped);
    }

    /// A setup that lights with the probes' material, whose specular color
    /// is BF0000FF, as a new device takes the vertex's colors.
    fn lit() -> pipeline::Setup {
        pipeline::Setup {
            lighting: Some(pipeline::Lighting {
                material: pipeline::Material {
                    specular: [0.0, 0.0, 1.0, 0.75],
                    ..Default::default()
                },
                color_vertex: true,
                sources: [1, 2, 0, 0],
                ..Default::default()
            }),
            ..Default::default()
        }
    }

    /// A vertex with the colors `diffuse` and `specular`, and what the
    /// pipeline makes of it: `made`, its diffuse and specular color.
    fn vertex(diffuse: Option<u32>, specular: Option<u32>, made: [u32; 2]) -> (Processed, Vertex) {
        let p = Processed {
            diffuse: pipeline::rgba(made[0]),
            specular: pipeline::rgba(made[1]),
            ..Default::default()
        };
        let v = Vertex {
            diffuse,
            specular,
            ..Default::default()
        };
        (p, v)
    }

    /// A highlight without vertex fog has the alpha of the specular color
    /// it is made from: the material's, or the vertex's own. The pipeline
    /// gives it 255 (fixtures/probe-d3d7-process-vertices, operation 401
    /// from 152 and 1D2). With vertex fog it has the factor.
    #[test]
    fn direct3d_7_gives_a_highlight_the_alpha_of_its_specular_color() {
        let mut setup = lit();
        let (p, v) = vertex(Some(0x8040_6020), None, [0x8040_6020, 0xFF00_00FF]);
        let colors = colors7(&setup, &p, &v, true, false);
        assert_eq!(colors, (Some(0x8040_6020), Some(0xBF00_00FF)));
        let (p, v) = vertex(None, Some(0x4010_2030), [0x4080_8000, 0xFF10_2030]);
        let colors = colors7(&setup, &p, &v, true, false);
        assert_eq!(colors, (Some(0x4080_8000), Some(0x4010_2030)));
        // SPECULARENABLE off: the source's, or the buffer's own stays.
        let (p, v) = vertex(None, Some(0x4010_2030), [0x4080_8000, 0xFF00_0000]);
        let of = |copy| colors7(&setup, &p, &v, false, copy).1;
        assert_eq!((of(true), of(false)), (Some(0x4010_2030), None));
        setup.fog = Some(pipeline::Fog::default());
        let (p, v) = vertex(None, None, [0x4080_8000, 0x8000_00FF]);
        let colors = colors7(&setup, &p, &v, true, false);
        assert_eq!(colors, (Some(0x4080_8000), Some(0x8000_00FF)));
    }

    /// Direct3D 6 writes 00010101 as the specular color where it has none,
    /// for a lit vertex that has no highlight too, and FFFFFFFE as the
    /// diffuse one (fixtures/probe-d3d6-process-vertices).
    #[test]
    fn direct3d_6_marks_the_colors_it_has_none_for() {
        let (p, v) = vertex(None, None, [0xFFFF_FFFF, 0xFF00_0000]);
        let unlit = pipeline::Setup::default();
        let colors = colors6(&unlit, &p, &v, true);
        assert_eq!(colors, (Some(0xFFFF_FFFE), Some(0x0001_0101)));
        // From 1C4, whose rhw and diffuse color are read as the colors.
        let read = (Some(0x3E4C_CCCD), Some(0x8040_6020));
        let (p, v) = vertex(read.0, read.1, [0x3E00_0000, 0x8000_0000]);
        assert_eq!(colors6(&unlit, &p, &v, false), read);
        let mut setup = lit();
        let colors = colors6(&setup, &p, &v, false);
        assert_eq!(colors, (Some(0x3E00_0000), Some(0x0001_0101)));
        setup.fog = Some(pipeline::Fog::default());
        let colors = colors6(&setup, &p, &v, false);
        assert_eq!(colors, (Some(0x3E00_0000), Some(0x8001_0101)));
        let (p, v) = vertex(None, None, [0x4080_8000, 0xFF00_00FF]);
        let colors = colors6(&lit(), &p, &v, true);
        assert_eq!(colors, (Some(0x4080_8000), Some(0x0000_00FF)));
        // No light reaches the vertex ("normal turned away"), and one lit
        // with a black specular color ("no specular color").
        let (p, v) = vertex(None, None, [0x4000_0000, 0xFF00_0000]);
        let mut setup = lit();
        let colors = colors6(&setup, &p, &v, true);
        assert_eq!(colors, (Some(0x4000_0000), Some(0x0001_0101)));
        setup.lighting.as_mut().unwrap().material.specular = [0.0; 4];
        let (p, v) = vertex(None, None, [0x4080_8000, 0xFF00_0000]);
        let colors = colors6(&setup, &p, &v, true);
        assert_eq!(colors, (Some(0x4080_8000), Some(0)));
    }
}
