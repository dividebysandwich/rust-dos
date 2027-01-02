//! Between the card and a host renderer ("Between the card and the
//! host renderer" in `docs/toadforce.md`).
//!
//! The card draws level 1's primitives in software by itself
//! (`raster`). A host renderer, the display's OpenGL one, can be
//! attached to draw them instead (`Host`). The card and the display
//! run on one thread, so the card calls the host directly.
//!
//! - **What the host gets.** The card's renderer hands it the queued
//!   triangles of a run of commands (`Batch`): for each lowered state
//!   the triangles as screen vertices, after the card's transform,
//!   lighting, clipping and culling. A triangle the card culls, or one
//!   with no area, never reaches the host. The clip rectangle stays in
//!   the state (`DrawState::clip`), for the host to cut the pixels by.
//!   Slot `n`'s coordinates are in `tex[n]` of every vertex, whichever
//!   set of the program's vertex they came from.
//! - **Points and lines** reach the host as triangles too, so the
//!   card's rules decide their pixels and the host's own rules for
//!   lines and points are never used. A point is the two triangles
//!   of its square. A line is a square for each run of its pixels in
//!   a row, with the line's values at the square's corners
//!   (`raster::setup::Prim::squares`): a host that fills a triangle
//!   by the pixel centres inside it, with the top and left edges its
//!   own, covers the line's pixels and no other. A triangle drawn as
//!   its edges or its corners (`FILLMODE`) is those lines and points.
//! - **What the host declines.** A state `Host::declines` names and a
//!   draw that reads the surface it writes are drawn by the software
//!   renderer, in the card's order with the host's.
//! - **Who has the newer pixels.** A surface the host drew into is
//!   ahead on the host (`Gpu::ahead`), and card memory is stale there
//!   until `Gpu::settle` reads it back. The card's own work on the
//!   processor (a draw the host declined, a `BLT` it left) settles the
//!   bytes it touches first.
//! - **What the program does with a surface that is ahead.** Nothing
//!   is read back for a program that is given a surface's address, or
//!   for a driver that writes one. The card notes each byte the
//!   processor writes there (`Gpu::writing`): card memory has those,
//!   and the host the rest. Before the host next uses the surface, the
//!   written pixels go to its copy (`Host::write`), as rectangles of
//!   whole pixels. A read by the program of bytes the host has
//!   (`Gpu::read`) is answered from the host's pixels, fetched once
//!   for as long as the host's copy stays as it is. A surface written
//!   in parts of pixels, or in more rectangles than the host takes,
//!   goes in a few larger ones, with the fetched pixels between the
//!   written ones, as a game needs that blends its own display into
//!   each frame. Card memory has those pixels itself in rows that were
//!   read back (below). With neither, the surface is fetched for them
//!   then, or read back and no longer ahead where the host only filled
//!   it and copied into it since the last such fetch (`Ahead::drawn`).
//!   So a program that locks its back buffer and writes all of it, as
//!   one with drawn backgrounds does every frame, costs one upload, and
//!   one that only reads costs the read-back a lock used to.
//! - **A read of some rows.** A driver's read of bytes in some of a
//!   surface's rows (a DirectDraw blit out of it on the processor, which a
//!   game's cursor makes every frame to keep what is under it,
//!   `Gpu::settle_rows`) reads back only those rows
//!   (`Host::read_back_rows`), and the surface stays ahead: a write there
//!   afterwards is noted as any other. GDI, which reads a surface by its
//!   address as the program does, says first which rows it will read
//!   (`Gpu::fetch_rows`), and `Gpu::read` then leaves them to card memory.
//!   The card keeps the rows read (`Ahead::back`) until the host changes its
//!   copy, so a read of them again reads nothing, and one of other rows
//!   reads those. A read of every row, a host without the surface, the
//!   card's own work on the processor (`settle`), which writes card memory
//!   without noting what it writes, and a read past `ROW_READS` reads of
//!   rows or `ROW_SHARE` of the rows since the host last changed the copy
//!   read the surface back whole, after which it isn't ahead. GDI's
//!   reads past those limits go to `Gpu::read`, and it stays ahead. After
//!   a picture that took both reads of rows for GDI and a whole fetch,
//!   GDI's reads go to `Gpu::read` at once for a while (`Ahead::leave`).
//! - **What the processor wrote.** `Pages` counts the writes to each
//!   page of card memory. A host keeps a `Stamp` of the bytes a copy
//!   was made from and makes the copy again when the stamp is stale.
//!   Reading a surface back writes card memory what the host's copy
//!   holds, and isn't counted, and neither are the host's own draws:
//!   a host that draws into a target drops its other copies that share
//!   a byte with it (`Host::draw`). A copy that is ahead is never made
//!   again from card memory, whatever its stamp says: a write to a
//!   neighbour in one of its pages changes the stamp and none of its
//!   pixels.
//! - **Views.** A surface with the offset, the pitch and the format of
//!   another and no more of its width and height is the top left part
//!   of it (`within`), as the depth buffer of a small render target is
//!   of the one the screen's target has. The host keeps one copy for
//!   them, of the largest it was given, and the card keeps that one in
//!   its list of what is ahead.
//! - **`CLEAR`.** The card offers the host each buffer a `CLEAR` writes
//!   (`Host::clear`). A host whose copy of the buffer is what card
//!   memory holds, or newer, writes the copy, and the buffer is ahead
//!   there. So does a host for a `CLEAR` of every pixel of the buffer,
//!   which needs nothing of what card memory holds. Otherwise the
//!   processor writes card memory.
//! - **`FILL` and `BLT`.** The card offers the host those that write a
//!   surface, or copy from one, that is ahead (`Host::fill`,
//!   `Host::blt`), and the destination is ahead after it. The others
//!   are the processor's. `BLT` copies bits, whatever format its
//!   surfaces are named with: one over the bytes of a depth buffer the
//!   host has (`alias`), as a DirectDraw blit between two z-buffers
//!   is, copies the host's depth.
//! - **The picture on the screen.** The screen asks whether the host
//!   has the surface shown (`Gpu::shows`), and draws the window from
//!   the host's copy when it has. The surface stays ahead. A frame
//!   somebody needs in card memory (a screenshot, a recording, the
//!   debugger) is read back as before.
//! - **A texture that is a surface.** A draw may sample a texture one
//!   of whose images is a surface that is ahead (`image_of`): a render
//!   target sampled, or the face of a cube map drawn into. The card
//!   leaves the surface ahead, and the host fills the image from its
//!   copy.
//!
//! With no host attached none of this does anything: the pages aren't
//! counted and nothing is ever ahead.

use super::format::{Format, Rect, Surface};
use super::level1::{Target, Texture};
use super::raster::pipeline::{DrawState, SLOTS};
use super::raster::texel::{A, Rgba};
use super::raster::vertex::ScreenVertex;
// The Voodoo tracker's set of ranges, here of rows.
use crate::voodoo::tracker::Ranges;
use std::cell::{Cell, RefCell};
use std::ops::Range;
use std::sync::Arc;

/// The bytes of a page of card memory, as the writes are counted.
pub const PAGE: u32 = 4096;

/// A vertex of a triangle queued for a host, laid out as a host's
/// vertex buffer has it (`BYTES` bytes with no gaps), so a run's
/// vertices go there in one copy: the position (x, y, z and 1 / w),
/// the two colours, and the coordinates of each slot, where the
/// shader looks for them.
#[derive(Clone, Copy, Debug, PartialEq)]
#[repr(C)]
pub struct Vertex {
    pub place: [f32; 4],
    pub diffuse: Rgba,
    pub specular: Rgba,
    pub tex: [[f32; 4]; SLOTS],
}

impl Vertex {
    /// The bytes of one.
    pub const BYTES: usize = 24 + 16 * SLOTS;

    /// `v`, each slot taking the coordinate set `sets` names for it.
    pub fn of(v: &ScreenVertex, sets: &[u8]) -> Self {
        let mut tex = [[0.0; 4]; SLOTS];
        for (slot, to) in tex.iter_mut().enumerate() {
            *to = v.tex[sets.get(slot).map_or(slot, |&set| set as usize)];
        }
        Vertex {
            place: [v.x, v.y, v.z, v.rhw],
            diffuse: v.diffuse,
            specular: v.specular,
            tex,
        }
    }

    /// `v` as a vertex of a flat-shaded primitive, with the colours of
    /// `colours`, the vertex that gives the primitive them. The
    /// specular colour's alpha, the fog factor, stays `v`'s own: fog
    /// isn't flat (`setup::planes`).
    pub fn flat(v: &ScreenVertex, colours: &ScreenVertex, sets: &[u8]) -> Self {
        let mut specular = colours.specular;
        specular[A] = v.specular[A];
        Vertex {
            diffuse: colours.diffuse,
            specular,
            ..Vertex::of(v, sets)
        }
    }

    /// The vertex with its coordinates in the slots' sets, for a
    /// renderer that takes screen vertices.
    #[cfg(test)]
    pub fn screen(&self) -> ScreenVertex {
        let mut v = ScreenVertex {
            x: self.place[0],
            y: self.place[1],
            z: self.place[2],
            rhw: self.place[3],
            diffuse: self.diffuse,
            specular: self.specular,
            ..ScreenVertex::default()
        };
        v.tex[..SLOTS].copy_from_slice(&self.tex);
        v
    }

    /// The bytes of `vertices`, as a vertex buffer takes them.
    pub fn bytes(vertices: &[Vertex]) -> &[u8] {
        const { assert!(size_of::<Vertex>() == Vertex::BYTES) };
        // SAFETY: a `Vertex` is `repr(C)` of `f32`s and bytes with no
        // padding (the assertion above), so every byte of the slice
        // is initialised, and a byte has no alignment to keep. The
        // bytes are those of `vertices`, borrowed as long.
        unsafe { std::slice::from_raw_parts(vertices.as_ptr().cast(), size_of_val(vertices)) }
    }
}

/// Where a vertex the host transforms has its values, in words from
/// the vertex's first. The position is its first three words.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Layout {
    /// Words of a vertex.
    pub words: u8,
    pub normal: Option<u8>,
    pub diffuse: Option<u8>,
    pub specular: Option<u8>,
    /// For each slot of the draw, where its coordinate set is and how
    /// many numbers it has, 0 for a slot the draw doesn't have.
    pub sets: [(u8, u8); SLOTS],
}

/// Fog worked out at the vertices of a run the host transforms, from
/// a vertex's place in camera space (`raster::geometry`'s `Fog`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct VertexFog {
    /// `FOGVERTEXMODE`: 1 and 2 the exponential ones, 3 linear.
    pub mode: u32,
    pub start: f32,
    pub end: f32,
    pub density: f32,
    /// By the distance from the eye, and not by the depth.
    pub range: bool,
}

/// A light that is on, in camera space, for a run the host lights
/// (`raster::light`'s `Lamp`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Lamp {
    /// `LIGHT_POINT`, `LIGHT_SPOT` or `LIGHT_DIRECTIONAL`.
    pub kind: u32,
    pub position: [f32; 3],
    /// The way a directional light or a spot points, of length 1.
    pub axis: [f32; 3],
    pub diffuse: [f32; 3],
    pub specular: [f32; 3],
    pub ambient: [f32; 3],
    pub range: f32,
    pub attenuation: [f32; 3],
    /// The cosines of half a spot's inner and outer angles.
    pub inner: f32,
    pub outer: f32,
    pub falloff: f32,
    pub spot_model: u32,
    /// The light's model (`level1::MODEL_SEVEN` and so on). One of model
    /// 1 or 2 has its place and axis where the object is (`light::Old`),
    /// and comes after those of model 0.
    pub model: u32,
    /// Model 1's half-way vector for the whole object.
    pub half: [f32; 3],
}

/// The lighting of a run the host lights, as `raster::light` has it
/// for the front of a triangle.
#[derive(Clone, Debug, PartialEq)]
pub struct Lights {
    pub lamps: Vec<Lamp>,
    /// For the lights of models 1 and 2: what a vertex's place as its
    /// layout has it is multiplied by, number by number, to be where model
    /// 2's lamps have theirs, and the eye there.
    pub object: [f32; 3],
    pub object_eye: [f32; 3],
    /// Whether any of `lamps` is of model 1 or 2: such a run's program
    /// has more to its vertex shader.
    pub old: bool,
    /// The material's diffuse, specular, ambient and emissive colours.
    pub material: [[f32; 4]; 4],
    pub power: f32,
    pub ambient: [f32; 3],
    pub specular: bool,
    /// The specular light goes into the diffuse colour.
    pub single: bool,
    pub local_viewer: bool,
    /// Where the four colours of `material` come from: 0 the material,
    /// 1 the vertex's diffuse colour, 2 its specular one.
    pub sources: [u8; 4],
    /// What takes a normal to camera space, row by row, and whether
    /// the result is made of length 1.
    pub normals: [f32; 9],
    pub normalize: bool,
}

/// The transform of a run whose vertices the host takes to the screen
/// itself, as `raster::geometry` does: a row vector times `all`, then
/// to the viewport.
#[derive(Clone, Debug, PartialEq)]
pub struct Transform {
    /// World, view and projection in one, row by row.
    pub all: [f32; 16],
    /// Screen x = `x[0]` + (clip x / w + 1) * `x[1]`, screen y =
    /// `y[0]` + (1 - clip y / w) * `y[1]` and depth = `z[0]` + clip z /
    /// w * `z[1]`.
    pub x: [f32; 2],
    pub y: [f32; 2],
    pub z: [f32; 2],
    /// Whether triangles are cut at the far plane.
    pub far: bool,
    /// The fog that goes into the specular colour's alpha, and world
    /// and view in one, which take a vertex to camera space for it.
    pub fog: Option<VertexFog>,
    pub eye: [f32; 16],
    /// The lights the vertices' colours come from, or None for the
    /// colours the vertices have.
    pub lights: Option<Box<Lights>>,
    /// The texture coordinates the host makes, or None for a draw
    /// whose slots all take their sets as they are.
    pub coords: Option<Box<Coords>>,
    pub layout: Layout,
}

/// How a run the host transforms makes the coordinates of its slots
/// (`raster::geometry::coordinates`).
#[derive(Clone, Debug, PartialEq)]
pub struct Coords {
    /// For each slot, `TEXCOORDINDEX`'s upper half: 0 for the set, or
    /// what the coordinates are made from.
    pub generate: [u8; SLOTS],
    /// For each slot, its texture matrix, row by row, and how many
    /// coordinates it gives, or None.
    pub matrices: [Option<([f32; 16], u8)>; SLOTS],
    /// What takes a normal to camera space, row by row, and whether
    /// the result is made of length 1.
    pub normals: [f32; 9],
    pub normalize: bool,
    /// `LOCALVIEWER`: reflections are of the line of sight to the
    /// vertex, and not of one straight ahead.
    pub local_viewer: bool,
}

/// The vertices of a run the host transforms.
#[derive(Clone, Debug, PartialEq)]
pub struct Geometry {
    pub transform: Transform,
    /// The vertices' words in `Batch::words`, as the program gave
    /// them.
    pub words: Range<usize>,
    /// The triangles in `Batch::indices`, three vertices each,
    /// counted from the first vertex of `words`.
    pub indices: Range<usize>,
}

/// The triangles queued with one state.
pub struct Run {
    pub state: Arc<DrawState>,
    /// Their vertices in `Batch::vertices`, three a triangle. Those of
    /// a flat-shaded triangle (`Shape::flat`) all have the colours of
    /// the vertex that gives it them, but for the specular colour's
    /// alpha, which is each vertex's own fog factor. Empty for a run
    /// with `geometry`.
    pub vertices: Range<usize>,
    /// The vertices the host transforms, for a run the card didn't
    /// take to the screen (`Host::transforms`). The host cuts its
    /// triangles at the planes the card cuts at, and leaves out those
    /// `Shape::cull` names.
    pub geometry: Option<Geometry>,
}

/// What a host draws at once: runs for one render target, in the
/// card's order.
pub struct Batch<'a> {
    pub target: Target,
    pub runs: &'a [Run],
    pub vertices: &'a [Vertex],
    /// The vertices of the runs with a `geometry`.
    pub words: &'a [u32],
    pub indices: &'a [u32],
}

/// What a `CLEAR` writes to one buffer of the render target.
#[derive(Clone, Copy)]
pub struct Clear<'a> {
    /// The colour buffer or the depth buffer.
    pub surface: Surface,
    pub rects: &'a [Rect],
    /// The pixel value, and the bits of a pixel it replaces: all of
    /// them, or the depth or the stencil alone of a `D24S8` pixel.
    pub value: u32,
    pub mask: u32,
    /// The render target's other buffer, if it has one: the draws after
    /// the clear go into both. A host may clear with both in place, so
    /// that a GPU that draws in tiles clears them and draws in one pass,
    /// where it would store and load them again between several.
    pub beside: Option<Surface>,
}

impl Clear<'_> {
    /// Whether every bit of a pixel is replaced.
    pub fn whole(&self) -> bool {
        self.mask == self.surface.format.defined_bits() || self.mask == 0xFFFF_FFFF
    }

    /// Write it to `memory`, where the surface is.
    pub fn write(&self, memory: &mut [u8]) {
        let s = &self.surface;
        for rect in self.rects {
            if self.whole() {
                super::blit::fill(memory, s, rect, self.value);
                continue;
            }
            // A part of a pixel's bits is of a 32-bit depth format.
            let len = rect.width as usize * 4;
            for y in rect.top..rect.top + rect.height {
                let at = s.at(rect.left, y);
                for pixel in memory[at..at + len].as_chunks_mut::<4>().0 {
                    let old = u32::from_le_bytes(*pixel);
                    *pixel = (old & !self.mask | self.value & self.mask).to_le_bytes();
                }
            }
        }
    }
}

/// A renderer on the host that draws the card's triangles.
pub trait Host {
    /// What the debugger's status calls it.
    fn name(&self) -> &str;

    /// Why it doesn't draw triangles with `state`, in the words the
    /// status counts such draws under, or None for a state it draws.
    /// A draw it refuses goes to the software renderer.
    fn declines(&self, state: &DrawState) -> Option<Decline>;

    /// Whether it has what draws triangles with `state`, which it doesn't
    /// decline, from vertices the card took to the screen. Asked only for
    /// such a draw, as it may compile a program.
    fn draws(&self, _state: &DrawState) -> bool {
        true
    }

    /// Whether it takes the vertices of a draw with `state`, which it
    /// doesn't decline, to the screen itself (`Run::geometry`), and lights
    /// them with lights of the light models 1 and 2 if `old`.
    fn transforms(&self, _state: &DrawState, _old: bool) -> bool {
        false
    }

    /// Draw `batch`. `memory` is card memory, for the textures and for
    /// a target the host has no copy of or a stale one, by `pages`.
    /// The card has read back whatever of it was ahead on the host,
    /// apart from the batch's own target, the surfaces the target's
    /// are views of or that are views of them (`within`), and the
    /// surfaces that are images of the batch's textures (`image_of`).
    ///
    /// The host's copy of a target's surface is the one of the largest
    /// surface it was given there: a copy of a smaller one is made
    /// larger, with its pixels kept if it was ahead. A copy that is
    /// ahead is drawn into as it is, and one that isn't is made again
    /// from `memory` when its stamp is stale. An image of a texture
    /// that is a surface ahead on the host is filled from the host's
    /// copy, with what a read-back and a decode of card memory would
    /// give.
    ///
    /// The host's draws aren't counted in `pages`, and neither is a
    /// read-back. So the host drops every copy it has of other bytes
    /// that share one with the target's colour or depth buffer: a
    /// surface over the same memory with another size or format, or a
    /// texture there that isn't the target exactly. The card reads the
    /// target back before anything uses those bytes again, and the
    /// host copies them anew.
    ///
    /// Gives the surfaces of the copies drawn into, which are ahead
    /// after it: the target's, or larger ones they are views of. The
    /// card reads back all of such a copy, not the part a batch drew.
    fn draw(&mut self, batch: &Batch, memory: &[u8], pages: &Pages) -> Vec<Surface>;

    /// Write `clear` to the host's copy of its surface: the surface is
    /// then ahead on the host, and the host drops its other copies
    /// that share a byte with it, as for a draw. The host takes a
    /// `CLEAR` when its copy is ahead or is what card memory holds (by
    /// `pages`), and one of every bit of every pixel of the copy
    /// whatever the copy holds, or with no copy yet. The surface of
    /// the copy written, which is ahead after it. None otherwise, or
    /// when the host can't write those bits exactly; nothing is
    /// changed, and the processor writes card memory.
    fn clear(&mut self, clear: &Clear, memory: &[u8], pages: &Pages) -> Option<Surface>;

    /// `FILL`: write the low bytes of `value` to each pixel of `rect`
    /// of `dst`, when the host's copy that the fill writes (`fills`)
    /// is ahead: a colour buffer, or a depth buffer, whose format says
    /// what the bits are. The surface of that copy, which is ahead
    /// after it. None when the host leaves the fill to the processor,
    /// with nothing changed.
    fn fill(
        &mut self,
        dst: &Surface,
        rect: &Rect,
        value: u32,
        memory: &[u8],
        pages: &Pages,
    ) -> Option<Surface>;

    /// `BLT`: copy `src_rect` of `src` to `dst_rect` of `dst`, when
    /// the host's copy of either is ahead. The command copies bits,
    /// and the formats it names say only how many a pixel has: the
    /// copies are the ones of the bytes the two name (`alias`), and
    /// their formats say what the bits are, so a copy between two
    /// depth buffers named as colour is one of the host's depths. A
    /// depth source card memory holds gets a copy of its own. The
    /// surface of the host's copy of `dst`, which is ahead after it.
    /// None when the host leaves the copy to the processor, with
    /// nothing changed: for a stretch, a format the host draws into no
    /// target of, pixels of two sizes, copies of two kinds (colour
    /// and depth, or depths of two layouts), a colour key on depths,
    /// a colour key with a source the host has ahead or
    /// with more runs of pixels to copy than it writes one by one
    /// (`KEYED_RUNS`), and a source the host has ahead that
    /// shares a byte with `dst` without being a view of it or it of
    /// the source (`related`), or that is such a view, with the two
    /// rectangles sharing a pixel.
    #[allow(clippy::too_many_arguments)]
    fn blt(
        &mut self,
        dst: &Surface,
        dst_rect: &Rect,
        src: &Surface,
        src_rect: &Rect,
        key: Option<u32>,
        memory: &[u8],
        pages: &Pages,
    ) -> Option<Surface>;

    /// Copy `rects` of `surface` from `memory`, card memory, to the
    /// host's copy of it, which is ahead and stays so: the processor
    /// wrote those pixels, and the copy has the others. False when the
    /// host has no such copy or can't write it, with nothing changed:
    /// the card then reads the surface back around what was written.
    fn write(&mut self, surface: &Surface, rects: &[Rect], memory: &[u8]) -> bool;

    /// Write the pixels of `surface`, a colour or a depth buffer the
    /// host drew into, to `memory`. False when the host has no such
    /// surface, and `memory` is as it was. With `pages`, `memory` is
    /// card memory, which then holds what the copy does: the copy is
    /// no longer ahead. Without, it is a copy of card memory for a
    /// saved state, and the host's copy stays ahead.
    fn read_back(&mut self, surface: &Surface, memory: &mut [u8], pages: Option<&Pages>) -> bool;

    /// Write the pixels of rows `rows` of `surface` (first to after
    /// last), a colour or a depth buffer the host drew into, to
    /// `memory`, card memory. The copy stays ahead: card memory has
    /// those rows of it, and the host the others. False when the host
    /// has no such surface, and `memory` is as it was: the card then
    /// reads the surface back whole. It has no default, so a host that
    /// passes the calls on to another (the window's link to its
    /// renderer) passes this one on too.
    ///
    /// With `more`, other rows of the surface are likely to be read
    /// before the host changes it: a host may do at once what those
    /// reads would each do again. What they give is the same either way.
    fn read_back_rows(
        &mut self,
        surface: &Surface,
        rows: (u32, u32),
        memory: &mut [u8],
        more: bool,
    ) -> bool;

    /// Whether the host's copy has every pixel of `surface` as it is
    /// now: it is ahead, or what card memory holds (by `pages`), or it
    /// is made that from `memory`, card memory, now. The screen then
    /// shows the surface from the copy, with nothing read back. A host
    /// that can't show its copies has none.
    fn shows(&mut self, surface: &Surface, memory: &[u8], pages: &Pages) -> bool {
        let _ = (surface, memory, pages);
        false
    }

    /// The size of the picture the card shows in a mode of its own from
    /// now on, or None when it shows none. The host may draw surfaces
    /// of that size with more pixels than the card has. Told again when
    /// the host is attached and after a saved state was loaded. It has
    /// no default, so a host that passes the calls on to another passes
    /// this one on too.
    fn screen(&mut self, size: Option<(u32, u32)>);

    /// The end of a run of the card's commands: hand the GPU what the
    /// host has queued for it since the last time, so it draws while
    /// the emulator runs on. A read of the host's pixels (`read_back`,
    /// `read_back_rows`) waits for what is queued before it to be
    /// drawn, and waits less when the GPU began that earlier. It has
    /// no default, so a host that passes the calls on to another (the
    /// window's link to its renderer) passes this one on too.
    fn submit(&mut self);

    /// Drop every copy: card memory is all there is, as after a saved
    /// state was loaded.
    fn forget(&mut self);

    /// Counts of its own work for the debugger's status, if it keeps
    /// any.
    fn status(&self) -> serde_json::Value {
        serde_json::Value::Null
    }
}

/// The writes the processor made to each page of card memory, while a
/// host is attached.
#[derive(Debug, Default)]
pub struct Pages {
    /// Counted up with every write.
    generation: u64,
    counts: Vec<u64>,
}

/// What `Pages` held for a range of bytes when a copy was made of them.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Stamp {
    generation: u64,
    sum: u64,
}

impl Pages {
    /// Counters for `memory` bytes of card memory.
    fn new(memory: u32) -> Self {
        Pages {
            generation: 1,
            counts: vec![0; memory.div_ceil(PAGE) as usize],
        }
    }

    /// The pages of the bytes `range`, first to after last.
    fn pages(&self, range: (u32, u32)) -> Range<usize> {
        let first = (range.0 / PAGE) as usize;
        let end = (range.1.div_ceil(PAGE) as usize).min(self.counts.len());
        first.min(end)..end
    }

    /// The processor wrote `len` bytes at `offset`.
    #[inline]
    pub fn wrote(&mut self, offset: u32, len: u32) {
        if self.counts.is_empty() || len == 0 {
            return;
        }
        self.generation += 1;
        let pages = self.pages((offset, offset.saturating_add(len)));
        for count in &mut self.counts[pages] {
            *count += 1;
        }
    }

    /// Where `wrote` counts, for translated code that writes card memory
    /// by itself and counts its writes as `wrote` does, one page at a
    /// time (`Bus::lfb_direct`): the generation and the first page's
    /// count, each a u64 on the host. None while no host is attached,
    /// where `wrote` counts nothing.
    pub fn counters(&mut self) -> Option<(*mut u64, *mut u64)> {
        (!self.counts.is_empty()).then_some((&raw mut self.generation, self.counts.as_mut_ptr()))
    }

    /// The stamp of the bytes `range` as they are now.
    pub fn stamp(&self, range: (u32, u32)) -> Stamp {
        Stamp {
            generation: self.generation,
            sum: self.counts[self.pages(range)].iter().sum(),
        }
    }

    /// Whether the bytes `range` were written since `stamp` was taken
    /// of them. A stamp that is still good is brought up to now, so
    /// the next look at an unchanged memory is one comparison.
    pub fn changed(&self, range: (u32, u32), stamp: &mut Stamp) -> bool {
        if stamp.generation == self.generation {
            return false;
        }
        let now = self.stamp(range);
        if now.sum != stamp.sum {
            return true;
        }
        *stamp = now;
        false
    }
}

/// The bytes of `surface` in card memory, first to after last.
pub fn range(surface: &Surface) -> (u32, u32) {
    (surface.offset, surface.end().min(u32::MAX as u64) as u32)
}

fn overlap(a: (u32, u32), b: (u32, u32)) -> bool {
    a.0 < b.1 && b.0 < a.1
}

/// A format as its pixels are kept: `X8R8G8B8` and `A8R8G8B8` name the
/// same four bytes, and a host keeps all four for either.
fn kept(format: Format) -> Format {
    match format {
        Format::X8R8G8B8 => Format::A8R8G8B8,
        format => format,
    }
}

/// Whether `view` is the top left part of `whole`, or all of it: they
/// start at one byte with one pitch, their pixels are kept the same
/// way, and `view` is no wider and no higher.
pub fn within(view: &Surface, whole: &Surface) -> bool {
    view.offset == whole.offset
        && view.pitch == whole.pitch
        && kept(view.format) == kept(whole.format)
        && view.width <= whole.width
        && view.height <= whole.height
}

/// Whether one of the two is the other's bytes (`alias`).
fn same_bytes(a: &Surface, b: &Surface) -> bool {
    alias(a, b) || alias(b, a)
}

/// Whether one of the two is a view of the other.
pub fn related(a: &Surface, b: &Surface) -> bool {
    within(a, b) || within(b, a)
}

/// Whether `named` is the bytes of the top left part of `whole`, or of
/// all of it, whatever format either names them with: `within`, for
/// pixels of one size. A `BLT` copies bits, so one that names a depth
/// buffer's bytes as colour copies depth.
pub fn alias(named: &Surface, whole: &Surface) -> bool {
    named.offset == whole.offset
        && named.pitch == whole.pitch
        && named.format.bytes() == whole.format.bytes()
        && named.width <= whole.width
        && named.height <= whole.height
}

/// Whether a `FILL` of `dst` writes the pixels of the host's copy
/// `copy`: `dst` is a view of it, or names a depth buffer's bytes as
/// colour. DirectDraw's depth fill (`DDBLT_DEPTHFILL`) comes to the
/// card as a `FILL` of the depth buffer under a colour format of its
/// pixel size, and writes the bits the depth buffer's format reads.
pub fn fills(dst: &Surface, copy: &Surface) -> bool {
    within(dst, copy) || copy.format.in_mask(super::caps::DEPTH_FORMATS) && alias(dst, copy)
}

/// The level and the face of `texture` that `surface` is, when it is
/// one exactly: the image starts where the surface does, with its
/// pitch and size, in a format a host has colour buffers of, and the
/// texture has no colour key, whose test is of card memory's bits.
pub fn image_of(texture: &Texture, surface: &Surface) -> Option<(u32, u32)> {
    let colour = matches!(
        texture.format,
        Format::R5G6B5 | Format::X8R8G8B8 | Format::A8R8G8B8
    );
    if !colour || texture.key.is_some() || kept(texture.format) != kept(surface.format) {
        return None;
    }
    (0..texture.levels)
        .filter(|&level| texture.level_size(level) == (surface.width, surface.height))
        .flat_map(|level| (0..texture.faces()).map(move |face| (level, face)))
        .find(|&(level, face)| texture.image(level, face) == (surface.offset, surface.pitch))
}

/// Whether `texture` has a byte of `bytes`.
fn samples(texture: &Texture, bytes: (u32, u32)) -> bool {
    let mut shares = false;
    super::raster::pipeline::texture_reads(texture, |r| {
        shares |= r.0 < bytes.1 as u64 && (bytes.0 as u64) < r.1;
    });
    shares
}

/// What a surface was read back for, for the status: each read-back
/// stalls the host's GPU, and which kind a game has many of says what
/// to move to the host next.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Cause {
    /// What the program wrote of a surface the host couldn't take
    /// (`Host::write`), and whatever names nothing else.
    Program,
    /// The program read a surface it has the address of (`Lock`,
    /// `GetDC`): the host's pixels were fetched for it (`Gpu::read`).
    Lock,
    /// A driver read or wrote the bytes itself (GDI, a DirectDraw blit
    /// on the processor).
    Driver,
    /// The screen shows the surface.
    Show,
    /// `FILL` or `BLT` on the processor reads or writes it.
    Blit,
    /// `CLEAR` writes bytes it shares: on the processor, which the
    /// host declined, or on the host into another surface.
    Clear,
    /// A draw of the host's samples it, or draws into bytes it shares.
    Sampled,
    /// A draw the host declined draws into it or samples it.
    Declined,
    /// A draw's vertices or indices are in it.
    Buffers,
    /// A guest driver's write of `RING_PUT`, after which card memory
    /// holds everything.
    Ring,
    /// The renderer changed, or a recording (`capture`) takes card
    /// memory before and after a run.
    Other,
}

impl Cause {
    const NAMES: [&str; 11] = [
        "program", "lock", "driver", "show", "blit", "clear", "sampled", "declined", "buffers",
        "ring", "other",
    ];
}

/// Why a draw went to the software renderer with a host attached, for
/// the status (`declined_for`): the rasteriser's reason, then the
/// host's (`Host::declines`). The names are the debugger's API, listed
/// in `docs/llm-debugging.md`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Decline {
    /// A draw that reads what it writes, drawn pixel by pixel in order.
    Serial,
    /// The host is gone, as its window and context are.
    NoHost,
    /// The host has no framebuffer the card's surfaces fit.
    HostBroken,
    /// The target's colour format isn't one the host draws into.
    TargetFormat,
    /// A stage samples a texture that isn't bound.
    NoTexture,
    /// A bump-mapped stage samples a cube map.
    BumpedCube,
    /// A colour key on a block-compressed texture.
    KeyOnBlock,
    /// One texture read by the shader on one stage and sampled by the
    /// host's filter on another.
    SampledBothWays,
    /// A first level above 0 with one filter to magnify and another to
    /// minify.
    FirstLevelTwoFilters,
    /// A mipmapped texture magnified linearly and minified by point.
    LinearMagPointMin,
    /// A colour key with linear mipmapping.
    KeyLinearMip,
    /// One texture with different sampling states on two stages.
    TwoSamplings,
    /// `SRCALPHASAT` as the destination's blend factor.
    SrcAlphaSatDestination,
    /// The state's shader didn't compile.
    ProgramFailed,
    /// A cube map with a border colour, which OpenGL ES never samples.
    CubeBorder,
}

impl Decline {
    pub const NAMES: [&str; 15] = [
        "serial state",
        "no host",
        "host broken",
        "target format",
        "no texture",
        "bumped cube map",
        "key on a block format",
        "texture sampled both ways",
        "first level with two filters",
        "linear magnify, point minify, mipped",
        "key with linear mip",
        "texture with two samplings",
        "SRCALPHASAT destination",
        "program failed",
        "cube map with a border",
    ];

    /// The name the status counts it under.
    pub fn name(self) -> &'static str {
        Self::NAMES[self as usize]
    }
}

/// The most rectangles of written pixels the card hands a host for one
/// surface (`Host::write`). A surface written in more goes in a few
/// larger ones when its pixels were fetched (`Written::around`), and is
/// read back around what was written otherwise.
const WRITTEN_RECTS: usize = 1024;

/// A surface that is ahead on the host, for translated code that writes
/// card memory by itself (`Gpu::notes`): its bytes, `start` to before
/// `end`, and where its `Written` keeps them. A write of bytes all in
/// it sets their bits from the surface's first byte on and `any`, as
/// `Written::note` does. `bits` is null before the first write.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Note {
    pub start: u32,
    pub end: u32,
    pub bits: *mut u64,
    pub any: *mut bool,
}

/// The bytes of a surface the processor wrote while the surface was
/// ahead on the host: a bit for each byte, from the surface's first.
#[derive(Default)]
struct Written {
    /// Empty until the first write.
    bits: Vec<u64>,
    any: bool,
}

impl Written {
    /// The bytes `from` to before `to` of the surface, of `len` bytes,
    /// were written.
    fn note(&mut self, from: u32, to: u32, len: u32) {
        let (from, to) = (from as usize, to.min(len) as usize);
        if from >= to {
            return;
        }
        if self.bits.is_empty() {
            self.bits = vec![0; len.div_ceil(64) as usize];
        }
        self.any = true;
        let (first, last) = (from / 64, (to - 1) / 64);
        let low = !0u64 << (from % 64);
        let high = !0u64 >> (63 - (to - 1) % 64);
        if first == last {
            self.bits[first] |= low & high;
            return;
        }
        self.bits[first] |= low;
        self.bits[first + 1..last].fill(!0);
        self.bits[last] |= high;
    }

    #[inline]
    fn has(&self, byte: u32) -> bool {
        let word = self.bits.get(byte as usize / 64);
        word.is_some_and(|w| w >> (byte % 64) & 1 != 0)
    }

    /// Whether `byte` and each of the 31 after it are written, `byte`
    /// in bit 0.
    fn bits_at(&self, byte: u32) -> u32 {
        let (at, shift) = (byte as usize / 64, byte % 64);
        let word = |at: usize| self.bits.get(at).copied().unwrap_or(0);
        let mut bits = word(at) >> shift;
        if shift > 32 {
            bits |= word(at + 1) << (64 - shift);
        }
        bits as u32
    }

    fn clear(&mut self) {
        self.bits.fill(0);
        self.any = false;
    }

    /// The runs of written bytes from `from` to before `to`, first to
    /// after last, in order.
    fn runs(&self, from: u32, to: u32, mut each: impl FnMut(u32, u32)) {
        let mut at = from;
        while at < to {
            let word = self.bits.get(at as usize / 64).copied().unwrap_or(0) >> (at % 64);
            let left = 64 - at % 64;
            if word == 0 {
                at += left;
                continue;
            }
            let start = at + word.trailing_zeros();
            if start >= to {
                break;
            }
            // The run goes on while the words are all ones.
            let mut end = start;
            loop {
                let word = self.bits.get(end as usize / 64).copied().unwrap_or(0) >> (end % 64);
                let ones = (!word).trailing_zeros().min(64 - end % 64);
                end += ones;
                if ones == 0 || !end.is_multiple_of(64) || end >= to {
                    break;
                }
            }
            let end = end.min(to);
            each(start, end);
            at = end;
        }
    }

    /// The written pixels of `surface` as rectangles, the runs of a row
    /// that the rows below repeat joined. None when a pixel was written
    /// in part, or there are more than `WRITTEN_RECTS`.
    fn rects(&self, surface: &Surface) -> Option<Vec<Rect>> {
        let bytes = surface.format.bytes();
        let row_len = surface.width * bytes;
        let mut rects: Vec<Rect> = Vec::new();
        // The rectangles the row above ended with: where in `rects`.
        let mut open = 0;
        let mut whole = true;
        for y in 0..surface.height {
            let row = y * surface.pitch;
            let start = rects.len();
            self.runs(row, row + row_len, |from, to| {
                let (from, to) = (from - row, to - row);
                whole &= from % bytes == 0 && to % bytes == 0;
                rects.push(Rect {
                    left: from / bytes,
                    top: y,
                    width: (to - from) / bytes,
                    height: 1,
                });
            });
            if !whole || rects.len() > 2 * WRITTEN_RECTS {
                return None;
            }
            // A row with the runs of the one above makes its rectangles
            // one higher.
            let above = &rects[open..start];
            let same = above.len() == rects.len() - start
                && above
                    .iter()
                    .zip(&rects[start..])
                    .all(|(a, b)| (a.left, a.width) == (b.left, b.width) && a.top + a.height == y);
            if same && start > open {
                rects.truncate(start);
                rects[open..].iter_mut().for_each(|r| r.height += 1);
            } else {
                open = start;
            }
        }
        (rects.len() <= WRITTEN_RECTS).then_some(rects)
    }

    /// The pixels of `surface` around the written ones: for each group
    /// of rows with written bytes, down to the next row with none, a
    /// rectangle from the leftmost written pixel of them to the
    /// rightmost.
    fn around(&self, surface: &Surface) -> Vec<Rect> {
        let bytes = surface.format.bytes();
        let mut rects: Vec<Rect> = Vec::new();
        for y in 0..surface.height {
            let row = y * surface.pitch;
            let (mut from, mut to) = (u32::MAX, 0);
            self.runs(row, row + surface.width * bytes, |first, end| {
                from = from.min(first);
                to = end;
            });
            if to == 0 {
                continue;
            }
            let (left, right) = ((from - row) / bytes, (to - row).div_ceil(bytes));
            match rects.last_mut().filter(|r| r.top + r.height == y) {
                Some(rect) => {
                    let right = right.max(rect.left + rect.width);
                    rect.left = rect.left.min(left);
                    rect.width = right - rect.left;
                    rect.height += 1;
                }
                None => rects.push(Rect {
                    left,
                    top: y,
                    width: right - left,
                    height: 1,
                }),
            }
        }
        rects
    }

    /// Fill the bytes of `rects` of `surface` that weren't written in
    /// `memory`, card memory, with those of `fetched`, which has the
    /// host's pixels of the surface at the same offsets.
    fn fill(&self, surface: &Surface, rects: &[Rect], fetched: &[u8], memory: &mut [u8]) {
        let bytes = surface.format.bytes();
        for rect in rects {
            for y in rect.top..rect.top + rect.height {
                let row = y * surface.pitch;
                let mut at = row + rect.left * bytes;
                let end = at + rect.width * bytes;
                let mut copy = |from: u32, to: u32| {
                    let from = (surface.offset + from) as usize;
                    let to = (surface.offset + to) as usize;
                    memory[from..to].copy_from_slice(&fetched[from..to]);
                };
                self.runs(at, end, |first, after| {
                    copy(at, first);
                    at = after;
                });
                copy(at, end);
            }
        }
    }
}

/// A surface that is ahead on the host.
struct Ahead {
    surface: Surface,
    /// What the processor wrote of it since: card memory has those
    /// bytes, and the host the others.
    written: Written,
    /// The rows read back since the host last changed it (`Host::
    /// read_back_rows`), first to after last: card memory has the
    /// host's pixels of them, and the processor's where it wrote since.
    /// A read of these rows reads nothing back.
    back: Ranges,
    /// The reads of rows (`Host::read_back_rows`) since the host last
    /// changed it, each band read on its own counted.
    row_reads: u32,
    /// `row_reads` of the last time there were any between two changes:
    /// a program that reads several rows out of a picture mostly does so
    /// in the next one too (Oni compares four points' depths with its
    /// own in each).
    series: u32,
    /// The reads of rows made for the program's own (`Gpu::fetch_rows`)
    /// since the host last changed it.
    asked: u32,
    /// The host drew into it or cleared it since `Gpu::push_written` last
    /// fetched its pixels to go around written ones. Without that the
    /// program draws its pictures itself, over a `FILL` or a `BLT`, and
    /// each of them would need the fetch again: the surface is read back
    /// instead, and its fills and copies are the processor's from then on.
    drawn: bool,
    /// How many more pictures `Gpu::fetch_rows` leaves to `Gpu::read`,
    /// which fetches the surface whole in one read: `LEAVE` for each of
    /// the reads `asked` that such a fetch came after.
    leave: Cell<u32>,
}

/// The pictures fetched whole for each read of rows that was for nothing.
/// One is where the same picture needs the whole surface as well: the
/// program looks up a column of pixels, past `ROW_READS`, or it copies a
/// few rows with GDI and then writes text elsewhere on the surface or
/// reads it through a lock. The next picture mostly goes the same way,
/// and one whole fetch waits for the GPU once. So such a program has at
/// most one read in `LEAVE` pictures more than with whole fetches alone,
/// and one that did it once goes back to reads of rows after at most
/// `LEAVE * ROW_READS` pictures.
const LEAVE: u32 = 8;

/// The most reads of rows of one surface between two changes of the
/// host's copy: the read after them reads the rest of the surface back
/// whole. Code that reads a rectangle a row at a time without asking
/// for its rows first (`win32::screen::will_read`) then costs eight
/// small reads and one whole one, where it would cost one read a row.
/// Chosen on Evil Islands, the case the reads of rows are for: its
/// cursor reads about 3.4 bands of 32 rows a frame, out of the back
/// buffer and the screen, and the host draws into each between, so a
/// surface sees three reads at most, with room left.
const ROW_READS: u32 = 8;

/// The rows of a surface read back between two changes of the host's
/// copy past which the read reads the rest back whole: more than its
/// height divided by this. A read of most of the rows costs about what
/// the whole read-back does, and reading the rest as well takes the
/// surface off the host. Evil Islands' cursor reads about 109 rows of
/// 600 a frame over both surfaces, far below half of either.
const ROW_SHARE: u32 = 2;

/// The rows of `surface` that the bytes `bytes`, which share one with
/// it, lie in: first to after last. None when they are all its rows.
fn rows_of(surface: &Surface, bytes: (u32, u32)) -> Option<(u32, u32)> {
    let own = range(surface);
    let pitch = surface.pitch.max(1);
    let first = (bytes.0.max(own.0) - own.0) / pitch;
    let end = ((bytes.1.min(own.1) - own.0 - 1) / pitch + 1).min(surface.height);
    (first > 0 || end < surface.height).then_some((first, end))
}

/// What the processor wrote of `a` from byte `span.0` to before
/// `span.1` of it, the runs as card memory has them, each with the
/// offset it is at in card memory: a read-back puts them back over the
/// host's pixels.
fn written_runs(a: &Ahead, span: (u32, u32), memory: &[u8]) -> Vec<(u32, Vec<u8>)> {
    let mut kept = Vec::new();
    if a.written.any {
        let start = a.surface.offset;
        a.written.runs(span.0, span.1, |from, to| {
            let (from, to) = ((start + from) as usize, (start + to) as usize);
            kept.push((from as u32, memory[from..to].to_vec()));
        });
    }
    kept
}

/// The counts of what was read back, for the status.
#[derive(Clone, Copy, Debug, Default)]
struct ReadBacks {
    /// Whole surfaces.
    surfaces: u64,
    /// Reads of some rows of a surface, which stayed ahead.
    partial: u64,
    /// The rows those read.
    rows: u64,
    /// The bytes of pixels read, whole surfaces and rows.
    bytes: u64,
}

/// Copy the pixels of `rects` of `surface` from `from` to `to`, which
/// both have them where card memory does.
fn put_rects<'a>(
    surface: &Surface,
    rects: impl Iterator<Item = &'a Rect>,
    from: &[u8],
    to: &mut [u8],
) {
    for rect in rects {
        let len = (rect.width * surface.format.bytes()) as usize;
        for y in rect.top..rect.top + rect.height {
            let at = surface.at(rect.left, y);
            to[at..at + len].copy_from_slice(&from[at..at + len]);
        }
    }
}

/// The host's pixels of surfaces that are ahead, fetched for the
/// program's reads of them (`Gpu::read`).
#[derive(Default)]
struct Fetched {
    /// As large as card memory once used: each surface's pixels are
    /// where card memory has the surface.
    bytes: Vec<u8>,
    /// The surfaces whose pixels are there, as the host has them now.
    of: Vec<Surface>,
}

/// The card's side of a host renderer: the host, the pages, and the
/// surfaces that are ahead on the host.
#[derive(Default)]
pub struct Gpu {
    /// Behind a cell, for a saved state, which reads the surfaces back
    /// into a copy of card memory without changing the card, and for
    /// the program's reads, which have the bus shared.
    host: RefCell<Option<Box<dyn Host>>>,
    pub pages: Pages,
    /// The surfaces whose pixels the host has and card memory hasn't.
    ahead: Vec<Ahead>,
    fetched: RefCell<Fetched>,
    /// The screen shows the picture from the host's copy this frame
    /// (`shows`): the next `shown` reads nothing back.
    presents: bool,
    /// What was read back.
    read_backs: ReadBacks,
    /// The draws that went to the software renderer with a host
    /// attached, by reason: the rasteriser's (`Renderer::draw`) and the
    /// host's (`Host::declines`).
    declined_for: [u64; Decline::NAMES.len()],
    /// The read-backs by what asked for them (`Cause`).
    by_cause: [u64; Cause::NAMES.len()],
    /// The surfaces fetched for the program's reads (`read`), which
    /// are read-backs for `Cause::Lock`.
    fetches: Cell<u64>,
    /// The bytes of pixels those fetched.
    fetched_bytes: Cell<u64>,
    /// The times written pixels went to the host's copy (`Host::
    /// write`).
    writes: u64,
}

// A copy of a card has no host: it draws in software, from what card
// memory holds.
impl Clone for Gpu {
    fn clone(&self) -> Self {
        Gpu::default()
    }
}

impl std::fmt::Debug for Gpu {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Gpu({}, {} ahead)", self.name(), self.ahead.len())
    }
}

impl Gpu {
    /// Attach `host`, or with None go back to the software renderer.
    /// The caller has settled everything first. The host drops the
    /// copies it has: they were stamped by other pages, maybe another
    /// card's, and card memory now has every pixel.
    pub fn set_host(&mut self, mut host: Option<Box<dyn Host>>, memory: u32) {
        debug_assert!(self.ahead.is_empty());
        if let Some(host) = &mut host {
            host.forget();
        }
        self.pages = match host {
            Some(_) => Pages::new(memory),
            None => Pages::default(),
        };
        *self.fetched.get_mut() = Fetched::default();
        *self.host.get_mut() = host;
    }

    #[inline]
    pub fn attached(&self) -> bool {
        self.host.borrow().is_some()
    }

    /// The host's name, or "software".
    pub fn name(&self) -> String {
        match &*self.host.borrow() {
            Some(host) => host.name().to_string(),
            None => "software".to_string(),
        }
    }

    /// The host's own counts for the status: null without a host, or
    /// with one that keeps none.
    pub fn status(&self) -> serde_json::Value {
        match &*self.host.borrow() {
            Some(host) => host.status(),
            None => serde_json::Value::Null,
        }
    }

    /// Whether the host has pixels card memory hasn't.
    #[inline]
    pub fn ahead(&self) -> bool {
        !self.ahead.is_empty()
    }

    /// Whether the host may have pixels card memory hasn't among the
    /// `len` bytes at `offset`: a surface that is ahead has some of them.
    #[inline]
    pub fn ahead_over(&self, offset: u32, len: u32) -> bool {
        let end = offset.saturating_add(len);
        self.ahead
            .iter()
            .any(|a| overlap((offset, end), range(&a.surface)))
    }

    /// The surfaces that are ahead, as translated code notes its writes
    /// into them itself (`Bus::lfb_direct`, the first `lfb::NOTES` of
    /// them), in the order `writing` goes through them.
    pub fn notes(&mut self) -> impl Iterator<Item = Note> + '_ {
        self.ahead.iter_mut().map(|a| {
            let (start, end) = range(&a.surface);
            let written = &mut a.written;
            Note {
                start,
                end,
                // Before the first write `Written` has no bits for the
                // code to set: `writing` makes them.
                bits: if written.bits.is_empty() {
                    std::ptr::null_mut()
                } else {
                    written.bits.as_mut_ptr()
                },
                any: &raw mut written.any,
            }
        })
    }

    /// How many surfaces were read back whole.
    pub fn read_backs(&self) -> u64 {
        self.read_backs.surfaces + self.fetches.get()
    }

    /// The reads of some rows of a surface, which stayed ahead: how
    /// many, of how many rows, and the bytes of pixels read back in
    /// all, whole surfaces' and rows'.
    pub fn read_back_rows(&self) -> serde_json::Value {
        let r = self.read_backs;
        let bytes = r.bytes + self.fetched_bytes.get();
        serde_json::json!({ "reads": r.partial, "rows": r.rows, "bytes": bytes })
    }

    /// How many times written pixels went to the host's copy of a
    /// surface.
    pub fn writes(&self) -> u64 {
        self.writes
    }

    /// Why the host doesn't draw triangles with `state`: None when it
    /// draws them.
    pub fn declines(&self, state: &DrawState) -> Option<Decline> {
        match &*self.host.borrow() {
            Some(host) => host.declines(state),
            None => Some(Decline::NoHost),
        }
    }

    /// Whether the host can draw triangles with `state`, which it
    /// doesn't decline, from vertices on the screen (`Host::draws`).
    pub fn draws(&self, state: &DrawState) -> bool {
        self.host.borrow().as_ref().is_some_and(|h| h.draws(state))
    }

    /// Whether the host takes the vertices of a draw with `state`
    /// to the screen itself, with lights of the light models 1 and 2 if
    /// `old`.
    pub fn transforms(&self, state: &DrawState, old: bool) -> bool {
        let host = self.host.borrow();
        host.as_ref()
            .is_some_and(|host| host.transforms(state, old))
    }

    /// Count a draw that went to the software renderer for `why`.
    pub fn decline(&mut self, why: Decline) {
        self.declined_for[why as usize] += 1;
    }

    /// How many draws went to the software renderer with a host
    /// attached.
    pub fn declined(&self) -> u64 {
        self.declined_for.iter().sum()
    }

    /// The declined draws by reason, every reason named, for the
    /// status.
    pub fn declined_for(&self) -> serde_json::Value {
        let counts = Decline::NAMES.iter().zip(self.declined_for);
        counts
            .map(|(name, count)| (name.to_string(), serde_json::json!(count)))
            .collect::<serde_json::Map<_, _>>()
            .into()
    }

    /// Read back the surfaces that are ahead on the host and share a
    /// byte with `range` (all of them for None), counted for `why`.
    /// They aren't ahead after it: card memory has all of them, and
    /// the caller may change it with no note of what it changed.
    #[inline]
    pub fn settle(&mut self, memory: &mut [u8], range: Option<(u32, u32)>, why: Cause) {
        if !self.ahead.is_empty() {
            self.read_back(memory, range, false, why);
        }
    }

    /// `settle` for bytes that are only read, by the emulator's own
    /// code (a driver's copy of a rectangle out of a surface): of a
    /// surface they lie in some rows of, only those rows are read
    /// back, when the host can, and the surface stays ahead. What the
    /// processor writes there afterwards goes through `writing`.
    #[inline]
    pub fn settle_rows(&mut self, memory: &mut [u8], range: (u32, u32), why: Cause) {
        if !self.ahead.is_empty() {
            self.read_back(memory, Some(range), true, why);
        }
    }

    /// Before `read`s of the bytes `range`, all of them: of a surface
    /// that is ahead, the rows they are in are read back, and `read`
    /// then finds them in card memory. The surface stays ahead. Nothing
    /// is done where `read` does as well by itself: for a surface whose
    /// pixels are fetched already, for bytes in all its rows, past
    /// `ROW_READS` and `ROW_SHARE`, and for some pictures after one that
    /// needed the whole surface too (`Ahead::leave`).
    pub fn fetch_rows(&mut self, memory: &mut [u8], range: (u32, u32)) {
        let Gpu {
            host,
            ahead,
            read_backs,
            fetched,
            ..
        } = self;
        let of = &fetched.get_mut().of;
        let Some(host) = host.get_mut() else {
            return;
        };
        for a in ahead {
            if !overlap(range, self::range(&a.surface)) || of.contains(&a.surface) {
                continue;
            }
            let Some(rows) = rows_of(&a.surface, range) else {
                continue;
            };
            // `read` fetches the surface next, so this comes here once a
            // picture.
            let leave = a.leave.get();
            if leave > 0 {
                a.leave.set(leave - 1);
                continue;
            }
            let _profile = crate::profile::zone(crate::profile::Zone::ToadForceReadBack);
            let before = a.row_reads;
            Self::read_rows(&mut **host, a, rows, memory, read_backs);
            a.asked += a.row_reads - before;
        }
    }

    /// The read-backs by cause, for the status.
    pub fn causes(&self) -> serde_json::Value {
        let mut by_cause = self.by_cause;
        by_cause[Cause::Lock as usize] += self.fetches.get();
        let counts = Cause::NAMES.iter().zip(by_cause);
        counts
            .map(|(name, count)| (name.to_string(), serde_json::json!(count)))
            .collect::<serde_json::Map<_, _>>()
            .into()
    }

    #[cold]
    fn read_back(&mut self, memory: &mut [u8], range: Option<(u32, u32)>, rows: bool, why: Cause) {
        let _profile = crate::profile::zone(crate::profile::Zone::ToadForceReadBack);
        let Gpu {
            host,
            ahead,
            read_backs,
            by_cause,
            pages,
            fetched,
            ..
        } = self;
        let of = &mut fetched.get_mut().of;
        let Some(host) = host.get_mut() else {
            ahead.clear();
            of.clear();
            return;
        };
        ahead.retain_mut(|a| {
            let bytes = self::range(&a.surface);
            if range.is_some_and(|r| !overlap(r, bytes)) {
                return true;
            }
            // Bytes only read, in some of its rows (a driver's copy of a
            // rectangle, a row at a time), need only those rows, and the
            // surface stays ahead.
            let rows = range.filter(|_| rows).and_then(|r| rows_of(&a.surface, r));
            if rows.is_some_and(|rows| Self::read_rows(&mut **host, a, rows, memory, read_backs)) {
                return true;
            }
            // What the processor wrote of it stays: the host's pixels
            // go around it.
            let kept = written_runs(a, (0, bytes.1 - bytes.0), memory);
            host.read_back(&a.surface, memory, Some(pages));
            for (at, run) in &kept {
                memory[*at as usize..*at as usize + run.len()].copy_from_slice(run);
            }
            if !kept.is_empty() {
                // The host's copy isn't what card memory holds.
                pages.wrote(bytes.0, bytes.1 - bytes.0);
            }
            // What was fetched of the others is still the host's.
            of.retain(|s| !overlap(self::range(s), bytes));
            let s = &a.surface;
            read_backs.surfaces += 1;
            read_backs.bytes += u64::from(s.width * s.height * s.format.bytes());
            by_cause[why as usize] += 1;
            false
        });
    }

    /// Read back the rows `rows` of `a` that card memory doesn't have
    /// the host's pixels of yet, around what the processor wrote of
    /// them, which goes to the host's copy before the host next uses
    /// it (`push`). False when the host hasn't the surface, or when the
    /// reads of rows of it would pass `ROW_READS` or `ROW_SHARE`: the
    /// caller reads the surface back whole.
    fn read_rows(
        host: &mut dyn Host,
        a: &mut Ahead,
        rows: (u32, u32),
        memory: &mut [u8],
        counts: &mut ReadBacks,
    ) -> bool {
        let mut missing = Vec::new();
        let mut at = rows.0;
        for (first, end) in a.back.iter() {
            if end <= at || first >= rows.1 {
                continue;
            }
            if first > at {
                missing.push((at, first));
            }
            at = at.max(end);
        }
        if at < rows.1 {
            missing.push((at, rows.1));
        }
        if missing.is_empty() {
            return true;
        }
        let s = a.surface;
        let rows_of = |bands: &mut dyn Iterator<Item = (u32, u32)>| -> u32 {
            bands.map(|(first, end)| end - first).sum()
        };
        let held = rows_of(&mut a.back.iter());
        let wanted = rows_of(&mut missing.iter().copied());
        let reads = a.row_reads + missing.len() as u32;
        if reads > ROW_READS || (held + wanted) * ROW_SHARE > s.height {
            return false;
        }
        let len = range(&s).1 - s.offset;
        for (first, end) in missing {
            let span = (first * s.pitch, (end * s.pitch).min(len));
            let kept = written_runs(a, span, memory);
            // Whole rows rather than the rectangle asked for: a read of
            // a rectangle waits for the GPU as long as one of its rows,
            // the bytes are few either way, and `back` stays a list of
            // bands of rows.
            let more = a.row_reads == 0 && a.series > 1;
            a.row_reads += 1;
            if !host.read_back_rows(&s, (first, end), memory, more) {
                return false;
            }
            for (at, run) in &kept {
                memory[*at as usize..*at as usize + run.len()].copy_from_slice(run);
            }
            a.back.add(first, end);
            counts.partial += 1;
            counts.rows += u64::from(end - first);
            counts.bytes += u64::from((end - first) * s.width * s.format.bytes());
        }
        true
    }

    /// Card memory as it is with every surface read back, when some
    /// are ahead: for a saved state, which changes nothing.
    pub fn settled(&self, memory: &[u8]) -> Option<Vec<u8>> {
        if self.ahead.is_empty() {
            return None;
        }
        let mut copy = memory.to_vec();
        self.settle_into(memory, &mut copy);
        Some(copy)
    }

    /// `settled` into `copy`, which holds `memory`'s bytes: a save state
    /// writes card memory first and has the host's pixels put in its
    /// own bytes, so no copy of the memory is made for it.
    pub fn settle_into(&self, memory: &[u8], copy: &mut [u8]) {
        if self.ahead.is_empty() {
            return;
        }
        if let Some(host) = self.host.borrow_mut().as_mut() {
            for a in &self.ahead {
                host.read_back(&a.surface, copy, None);
                if !a.written.any {
                    continue;
                }
                let start = a.surface.offset;
                a.written.runs(0, range(&a.surface).1 - start, |from, to| {
                    let run = (start + from) as usize..(start + to) as usize;
                    copy[run.clone()].copy_from_slice(&memory[run]);
                });
            }
        }
    }

    /// `surface` is ahead on the host, which has one copy for it and
    /// its views: the list keeps the largest. Nothing of them is
    /// written: `push` came first. The host changed the copy, so card
    /// memory has none of its rows any more, and what was fetched of it
    /// is old. `drawn` is for a draw or a `CLEAR` (`Ahead::drawn`).
    fn mark(&mut self, surface: Surface, drawn: bool) {
        let bytes = range(&surface);
        let of = &mut self.fetched.get_mut().of;
        of.retain(|s| !overlap(range(s), bytes));
        if let Some(a) = self.ahead.iter_mut().find(|a| within(&surface, &a.surface)) {
            a.back.clear();
            a.asked = 0;
            a.drawn |= drawn;
            if a.row_reads != 0 {
                a.series = std::mem::take(&mut a.row_reads);
            }
            return;
        }
        self.ahead.retain(|a| !within(&a.surface, &surface));
        self.ahead.push(Ahead {
            surface,
            written: Written::default(),
            back: Ranges::default(),
            row_reads: 0,
            series: 0,
            asked: 0,
            drawn,
            leave: Cell::new(0),
        });
    }

    /// The processor is about to write `len` bytes at `offset`: where a
    /// surface that is ahead has them, card memory has those bytes of
    /// it from now on.
    #[cold]
    pub fn writing(&mut self, offset: u32, len: u32) {
        let end = offset.saturating_add(len);
        for a in &mut self.ahead {
            let bytes = range(&a.surface);
            if overlap((offset, end), bytes) {
                let (from, to) = (offset.max(bytes.0), end.min(bytes.1));
                a.written
                    .note(from - bytes.0, to - bytes.0, bytes.1 - bytes.0);
            }
        }
    }

    /// The program reads `len` bytes at `offset` by itself, up to 4:
    /// their value where a surface that is ahead has one of them, the
    /// host's pixels for what the processor didn't write since. None
    /// where card memory has them all. The host's pixels of the
    /// surface are fetched once, and again after the host changed its
    /// copy.
    #[cold]
    pub fn read(&self, offset: u32, len: u32, memory: &[u8]) -> Option<u32> {
        let end = offset.saturating_add(len);
        let a = self
            .ahead
            .iter()
            .find(|a| overlap((offset, end), range(&a.surface)))?;
        let bytes = range(&a.surface);
        // The bytes between a row's last pixel and the next row's first
        // are no pixel's: the host has none of them, and a read-back
        // leaves them as card memory has them. Card memory has the rows
        // that were read back, too.
        let s = &a.surface;
        let (pitch, row) = (s.pitch.max(1), s.width * s.format.bytes());
        let back = |y: u32| !a.back.is_empty() && a.back.any_in(y, y + 1);
        // A bit for each byte read that the host has.
        let mut hosts = 0u32;
        let at = offset.wrapping_sub(bytes.0);
        if offset >= bytes.0 && end <= bytes.1 && at % pitch + len <= row {
            // Within one row's pixels, as nearly every read is.
            if back(at / pitch) {
                return None;
            }
            let written = if a.written.any { a.written.bits_at(at) } else { 0 };
            hosts = ((1 << len) - 1) & !written;
        } else {
            for (i, at) in (offset..end).enumerate() {
                let has = (bytes.0..bytes.1).contains(&at) && {
                    let at = at - bytes.0;
                    at % pitch < row && !a.written.has(at) && !back(at / pitch)
                };
                hosts |= u32::from(has) << i;
            }
        }
        if hosts == 0 {
            return None;
        }
        let mut fetched = self.fetched.borrow_mut();
        if !fetched.of.contains(&a.surface) {
            let _profile = crate::profile::zone(crate::profile::Zone::ToadForceReadBack);
            if fetched.bytes.len() != memory.len() {
                fetched.bytes = vec![0; memory.len()];
            }
            let mut host = self.host.borrow_mut();
            if !host
                .as_mut()?
                .read_back(&a.surface, &mut fetched.bytes, None)
            {
                return None;
            }
            fetched.of.push(a.surface);
            if a.asked > 0 {
                a.leave.set(a.asked * LEAVE);
            }
            self.fetches.set(self.fetches.get() + 1);
            let pixels = a.surface.width * a.surface.height * a.surface.format.bytes();
            self.fetched_bytes
                .set(self.fetched_bytes.get() + u64::from(pixels));
        }
        let word = |from: &[u8]| {
            let from = from.get(offset as usize..).unwrap_or_default();
            match (len, from) {
                (4, &[a, b, c, d, ..]) => u32::from_le_bytes([a, b, c, d]),
                (2, &[a, b, ..]) => u32::from(u16::from_le_bytes([a, b])),
                (1, &[a, ..]) => u32::from(a),
                _ => {
                    let bytes = from.iter().take(len as usize).rev();
                    bytes.fold(0, |word, &byte| (word << 8) | u32::from(byte))
                }
            }
        };
        let host = word(&fetched.bytes);
        if hosts == (1 << len) - 1 {
            return Some(host);
        }
        // The bits of the bytes the host has.
        let mask = (0..len).fold(0, |mask, i| mask | (((hosts >> i) & 1) * 0xFF) << (8 * i));
        Some((host & mask) | (word(memory) & !mask))
    }

    /// Before the host uses its copies: what the processor wrote of
    /// the surfaces that are ahead goes to them (`Host::write`). Where
    /// that needs the pixels around the written ones and nothing fetched
    /// them, they are fetched here, and the surface stays ahead. One the
    /// host doesn't write, or that needs such a fetch again with nothing
    /// drawn into it since the last (`Ahead::drawn`), is read back around
    /// what was written. The host then changes the bytes `changed`:
    /// pixels fetched of them for the program's reads go.
    #[inline]
    fn push(&mut self, memory: &mut [u8], changed: &[(u32, u32)]) {
        if self.ahead.iter().any(|a| a.written.any) {
            self.push_written(memory, changed);
        }
        let of = &mut self.fetched.get_mut().of;
        of.retain(|s| !changed.iter().any(|&c| overlap(range(s), c)));
    }

    #[cold]
    fn push_written(&mut self, memory: &mut [u8], changed: &[(u32, u32)]) {
        let Gpu {
            host,
            ahead,
            fetched,
            writes,
            read_backs,
            by_cause,
            ..
        } = self;
        let Fetched { bytes: pixels, of } = fetched.get_mut();
        let mut left = Vec::new();
        for a in ahead {
            if !a.written.any {
                continue;
            }
            let _profile = crate::profile::zone(crate::profile::Zone::ToadForceHost);
            let rects = a.written.rects(&a.surface);
            // Bytes between rows alone are no pixel's: the host's copy
            // has nothing of them to change.
            if rects.as_ref().is_some_and(Vec::is_empty) {
                a.written.clear();
                continue;
            }
            // Too many rectangles, or parts of pixels: a few larger
            // rectangles have the pixels around the written ones too,
            // where card memory has them, in rows read back, or from the
            // host's pixels: those fetched for the program's reads, or
            // fetched now, where nothing read them before the write (GDI's
            // lines and text, `Bus::guest_in_card_memory`).
            let rects = rects.or_else(|| {
                let rects = a.written.around(&a.surface);
                if !of.contains(&a.surface) {
                    let there = |r: &Rect| a.back.holds(r.top, r.top + r.height);
                    if rects.iter().all(there) {
                        return Some(rects);
                    }
                    if !std::mem::take(&mut a.drawn) {
                        return None;
                    }
                    if pixels.len() != memory.len() {
                        *pixels = vec![0; memory.len()];
                    }
                    let host = host.get_mut().as_mut()?;
                    if !host.read_back(&a.surface, pixels, None) {
                        return None;
                    }
                    let s = &a.surface;
                    read_backs.surfaces += 1;
                    read_backs.bytes += u64::from(s.width * s.height * s.format.bytes());
                    by_cause[Cause::Program as usize] += 1;
                    of.push(*s);
                    // The reads of rows in this picture were for nothing,
                    // as before a whole fetch for a read (`read`).
                    if a.asked > 0 {
                        a.leave.set(a.asked * LEAVE);
                    }
                }
                a.written.fill(&a.surface, &rects, pixels, memory);
                Some(rects)
            });
            let wrote = match (&rects, host.get_mut().as_mut()) {
                (Some(rects), Some(host)) => host.write(&a.surface, rects, memory),
                _ => false,
            };
            // The pixels fetched of it stay the host's with those written
            // put in, unless the host changes them next. Of a view of it
            // that was fetched too, they go.
            let bytes = range(&a.surface);
            let kept = wrote && !changed.iter().any(|&c| overlap(bytes, c));
            of.retain(|s| kept && *s == a.surface || !overlap(range(s), bytes));
            if of.contains(&a.surface) {
                put_rects(&a.surface, rects.iter().flatten(), memory, pixels);
            }
            if wrote {
                a.written.clear();
                *writes += 1;
            } else {
                left.push(range(&a.surface));
            }
        }
        for bytes in left {
            self.settle(memory, Some(bytes), Cause::Program);
        }
    }

    /// Read back, for `why`, the surfaces that are ahead and share a
    /// byte with `surface` without being it, a view of it or what it
    /// is a view of: with `bits`, without being its bytes under
    /// another format's name either (`alias`).
    fn settle_others(&mut self, surface: &Surface, bits: bool, memory: &mut [u8], why: Cause) {
        let bytes = range(surface);
        let own = |s: &Surface| related(s, surface) || bits && same_bytes(s, surface);
        let other: Vec<(u32, u32)> = self
            .ahead
            .iter()
            .filter(|a| !own(&a.surface))
            .map(|a| range(&a.surface))
            .filter(|&r| overlap(r, bytes))
            .collect();
        for r in other {
            self.settle(memory, Some(r), why);
        }
    }

    /// Have the host draw `batch`, whose target is then ahead on it.
    /// Surfaces that are ahead and share bytes with the target's
    /// without being them or views of them are read back first, and so
    /// are those the bytes `reads` lie in: the host makes its copies
    /// from card memory. One that is exactly an image of each texture
    /// that samples its bytes stays ahead, and the host fills the
    /// image from its copy.
    pub fn draw(&mut self, batch: &Batch, reads: &[(u32, u32)], memory: &mut [u8]) {
        let colour = batch.target.colour;
        let depth = batch.target.depth_surface();
        let target = [range(&colour), depth.map_or((0, 0), |d| range(&d))];
        self.push(memory, &target);
        let own = |s: &Surface| related(s, &colour) || depth.is_some_and(|d| related(s, &d));
        let drawn = |r: (u32, u32)| {
            overlap(r, range(&colour)) || depth.is_some_and(|d| overlap(r, range(&d)))
        };
        let textures = || {
            let runs = batch.runs.iter();
            runs.flat_map(|run| run.state.tex.iter().flatten().map(|tex| &tex.texture))
        };
        let other: Vec<(u32, u32)> = self
            .ahead
            .iter()
            .map(|a| &a.surface)
            .filter(|s| !own(s))
            .filter(|s| {
                let r = range(s);
                if drawn(r) {
                    return true;
                }
                reads.iter().any(|&read| overlap(r, read))
                    && textures().any(|t| samples(t, r) && image_of(t, s).is_none())
            })
            .map(range)
            .collect();
        for r in other {
            self.settle(memory, Some(r), Cause::Sampled);
        }
        let Some(host) = self.host.get_mut() else {
            return;
        };
        let _profile = crate::profile::zone(crate::profile::Zone::ToadForceHost);
        // The host's copies, which may be of surfaces the target's are
        // views of: what is ahead is all of such a copy.
        for surface in host.draw(batch, memory, &self.pages) {
            self.mark(surface, true);
        }
    }

    /// Have the host write `clear` to its copy of the surface, which
    /// is then ahead on it. False when the host leaves it to the
    /// processor. Other surfaces that are ahead and share bytes with
    /// this one are read back first.
    pub fn clear(&mut self, clear: &Clear, memory: &mut [u8]) -> bool {
        if !self.attached() {
            return false;
        }
        self.push(memory, &[range(&clear.surface)]);
        self.settle_others(&clear.surface, false, memory, Cause::Clear);
        let Some(host) = self.host.get_mut() else {
            return false;
        };
        let _profile = crate::profile::zone(crate::profile::Zone::ToadForceHost);
        match host.clear(clear, memory, &self.pages) {
            Some(written) => {
                self.mark(written, true);
                true
            }
            None => false,
        }
    }

    /// Whether the host shows `surface`, the picture on the screen,
    /// from its own copy (`Host::shows`). The frame's read-back of the
    /// picture (`take_presents`) is then left out.
    pub fn shows(&mut self, surface: &Surface, memory: &mut [u8]) -> bool {
        self.push(memory, &[]);
        let shows = match self.host.get_mut() {
            Some(host) => host.shows(surface, memory, &self.pages),
            None => false,
        };
        self.presents = shows;
        shows
    }

    /// Whether the host shows this frame's picture, asked once a frame:
    /// false again until the next `shows`.
    pub fn take_presents(&mut self) -> bool {
        std::mem::take(&mut self.presents)
    }

    /// Whether a surface that is ahead has the pixels of `surface`, or
    /// its bytes under any format's name of that pixel size.
    fn has_ahead(&self, surface: &Surface) -> bool {
        let mut ahead = self.ahead.iter().map(|a| &a.surface);
        ahead.any(|s| related(s, surface) || same_bytes(s, surface))
    }

    /// Have the host do a `FILL`, when a surface it writes (`fills`) is
    /// ahead on it and stays so. False when the processor is to write
    /// card memory.
    pub fn fill(&mut self, dst: &Surface, rect: &Rect, value: u32, memory: &mut [u8]) -> bool {
        if !self.ahead.iter().any(|a| fills(dst, &a.surface)) {
            return false;
        }
        self.push(memory, &[range(dst)]);
        self.settle_others(dst, true, memory, Cause::Blit);
        let Some(host) = self.host.get_mut() else {
            return false;
        };
        let _profile = crate::profile::zone(crate::profile::Zone::ToadForceHost);
        match host.fill(dst, rect, value, memory, &self.pages) {
            Some(now) => {
                self.mark(now, false);
                true
            }
            None => false,
        }
    }

    /// Have the host do a `BLT`, when the source or the destination is
    /// ahead on it, under whatever format's name: the destination then
    /// is. False when the processor is to copy in card memory.
    pub fn blt(
        &mut self,
        dst: &Surface,
        dst_rect: &Rect,
        src: &Surface,
        src_rect: &Rect,
        key: Option<u32>,
        memory: &mut [u8],
    ) -> bool {
        if !self.has_ahead(dst) && !self.has_ahead(src) {
            return false;
        }
        self.push(memory, &[range(dst)]);
        self.settle_others(dst, true, memory, Cause::Blit);
        self.settle_others(src, true, memory, Cause::Blit);
        let Some(host) = self.host.get_mut() else {
            return false;
        };
        let _profile = crate::profile::zone(crate::profile::Zone::ToadForceHost);
        match host.blt(dst, dst_rect, src, src_rect, key, memory, &self.pages) {
            Some(now) => {
                self.mark(now, false);
                true
            }
            None => false,
        }
    }

    /// The card shows a picture of `size` from now on (`Host::screen`).
    pub fn screen(&mut self, size: Option<(u32, u32)>) {
        if let Some(host) = self.host.get_mut() {
            host.screen(size);
        }
    }

    /// The end of a run of the card's commands, its draws handed to the
    /// host (`Host::submit`).
    pub fn submit(&mut self) {
        if let Some(host) = self.host.get_mut() {
            host.submit();
        }
    }

    /// Card memory is all there is: a saved state was loaded.
    pub fn forget(&mut self) {
        self.ahead.clear();
        self.fetched.get_mut().of.clear();
        if let Some(host) = self.host.get_mut() {
            host.forget();
        }
        // Every stamp is stale.
        let pages = self.pages.counts.len();
        self.pages.wrote(0, (pages as u32).saturating_mul(PAGE));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The reasons are the debugger's API: each has its own name, and
    /// `docs/llm-debugging.md` lists every one.
    #[test]
    fn the_debugging_guide_lists_every_reason_for_a_declined_draw() {
        let guide = include_str!("../../docs/llm-debugging.md");
        let guide = guide.split_whitespace().collect::<Vec<_>>().join(" ");
        for (i, name) in Decline::NAMES.iter().enumerate() {
            assert!(guide.contains(&format!("`{name}`")), "{name}");
            assert!(!Decline::NAMES[..i].contains(name), "{name} twice");
        }
        assert_eq!(Decline::ProgramFailed.name(), "program failed");
    }

    #[test]
    fn a_stamp_is_stale_once_a_page_of_its_bytes_is_written() {
        let mut pages = Pages::new(1 << 20);
        let range = (PAGE + 100, 3 * PAGE);
        let mut stamp = pages.stamp(range);
        assert!(!pages.changed(range, &mut stamp));
        // A write beside the range leaves it, and the stamp is brought
        // up to the new generation.
        pages.wrote(0, PAGE);
        pages.wrote(3 * PAGE, 8);
        assert!(!pages.changed(range, &mut stamp));
        assert_eq!(stamp, pages.stamp(range));
        // One in its first page, before its first byte, counts: pages
        // are what is counted.
        pages.wrote(PAGE, 1);
        assert!(pages.changed(range, &mut stamp));
        let mut stamp = pages.stamp(range);
        pages.wrote(3 * PAGE - 1, 2);
        assert!(pages.changed(range, &mut stamp));
    }

    #[test]
    fn nothing_is_counted_without_a_host() {
        let mut pages = Pages::default();
        pages.wrote(0, 100);
        let mut stamp = pages.stamp((0, 100));
        assert!(!pages.changed((0, 100), &mut stamp));
    }
}
