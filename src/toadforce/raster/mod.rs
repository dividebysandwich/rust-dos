//! The software renderer: level 1's draws into card memory ("The
//! software renderer" in `docs/toadforce.md`). It is the definition of
//! what the card draws, which the OpenGL renderer is tested against.
//!
//! A draw goes through these, in this order:
//!
//! - `vertex`: the vertex layout a draw names, and a vertex in screen
//!   space.
//! - `geometry`, `light` and `clip`: a vertex the card transforms,
//!   from its program's space to the screen, with its colours and its
//!   texture coordinates, and the primitives cut at the planes.
//! - `pipeline`: the lowering of the card's state to the steps a
//!   fragment goes through, with the numbers and textures of the draw
//!   beside them.
//! - `setup`: the pixels a triangle, a line or a point covers and its
//!   vertices' values at each.
//! - `span`: the steps run over the pixels of a row.
//! - `sample` and `texel`: a texture's colour at a coordinate, read
//!   from card memory, in every format of the level.
//! - `combine`: the arithmetic of the stages, the tests and the blend.
//! - `mem` and `pool`: card memory as several threads use it, and the
//!   threads.
//! - `math`: the logarithm, exponential, power and cosine the above
//!   need, the same on every host.
//!
//! `Renderer` here ties them together. The draws of one run of
//! commands are queued and drawn together: every thread takes the
//! primitives in the order they came and draws the rows it owns (row
//! `r` belongs to share `r % n`), so a pixel sees the primitives in the
//! card's order and the picture is the same for any number of threads.
//! The card empties the queue before another command touches memory
//! the queued draws read or draw into (`Renderer::waits`), before a
//! command other than a `FILL` or a `BLT` touches any, and at the end
//! of the run, so nothing is queued when the guest runs, a state is
//! saved, or the screen is shown.
//!
//! With a host renderer attached (`super::gpu`), the primitives of a
//! state the host takes are queued for it as the screen vertices of
//! triangles, a point as its two and a line as the squares of its
//! pixels, and the rest is queued as before. The queue holds one kind
//! at a time: a draw of the other kind empties it first, so the host's
//! draws and the software's reach a target in the card's order.

pub mod clip;
pub mod combine;
pub mod geometry;
pub mod light;
pub mod math;
pub mod mem;
pub mod pipeline;
pub mod pool;
pub mod sample;
pub mod setup;
pub mod span;
pub mod texel;
pub mod vertex;

use super::format::Rect;
use super::gpu::{self, Decline, Gpu};
use super::level1::{Draw, Indices, Level1, Target, Vertices};
use super::regs::Error;
use mem::Mem;
use pipeline::{Bias, DrawState, Lowered};
use pool::Pool;
use setup::Prim;
use std::ops::Range;
use std::sync::Arc;
use vertex::ScreenVertex;

/// Queued primitives that are drawn with one state.
struct Run {
    state: Arc<DrawState>,
    prims: Range<usize>,
}

/// What a draw command queued.
pub struct Drawn {
    /// The triangles, lines and points: those left after the card's
    /// cut and culling, or all of the draw's triangles when a host
    /// transforms them and cuts and culls by itself.
    pub primitives: u64,
    /// The bytes of card memory they may write: from the first to
    /// after the last.
    pub span: (u32, u32),
}

/// Rows of primitives below this are drawn on the calling thread:
/// waking the others costs more than they save.
const SMALL: i64 = 512;

#[derive(Default)]
pub struct Renderer {
    /// Made at the first batch that is worth it.
    pool: Option<Pool>,
    /// The threads beside the caller's: fixed by a test, or the host's
    /// count, looked up at the first batch.
    workers: Option<usize>,
    runs: Vec<Run>,
    prims: Vec<Prim>,
    /// The target of what is queued.
    target: Option<Target>,
    /// The bytes of card memory the queued draws read besides their
    /// target: their textures (`pipeline::reads`), as ranges in order
    /// of their offsets, merged where they overlap or touch
    /// (`note_reads`).
    reads: Vec<(u32, u32)>,
    /// Kept from draw to draw for their room.
    vertices: Vec<ScreenVertex>,
    lit: Vec<geometry::Vertex>,
    /// The vertices of `lit` on the screen with the colours of a
    /// triangle's back, where both sides are lit.
    backs: Vec<ScreenVertex>,
    /// For each vertex of a draw the card transforms, its place in
    /// `lit`, or `u32::MAX` while no index has named it.
    places: Vec<u32>,
    order: Vec<u32>,
    /// The triangles queued for the host renderer. While there are
    /// any, `runs` is empty.
    host_runs: Vec<gpu::Run>,
    host_vertices: Vec<gpu::Vertex>,
    /// The vertices and the triangles of the runs the host transforms
    /// (`gpu::Geometry`).
    host_words: Vec<u32>,
    host_indices: Vec<u32>,
    /// The primitives queued for the host so far, counted as the
    /// software renderer's are: a triangle and a line one, a point
    /// its two triangles.
    host_count: u64,
}

/// Where a draw's primitives are queued.
enum Queue<'a> {
    Software(&'a mut Vec<Prim>),
    /// For the host, which fills triangles and nothing else: the
    /// triangles' vertices, as `gpu::Run::vertices` has them, and the
    /// count of the primitives they came from. A point goes there as
    /// its two triangles and a line as the squares of its pixels
    /// (`Prim::squares`), so the host covers the pixels the card's
    /// rules give, and its own rules for lines and points are never
    /// asked. Each vertex is made the host's as it is queued
    /// (`gpu::Vertex::of`), with its slots' coordinates and, in a
    /// flat-shaded triangle, the colours of the vertex that gives
    /// them: the queue is what the host's vertex buffer takes.
    Host(&'a mut Vec<gpu::Vertex>, &'a mut u64),
}

/// A clockwise triangle of a point or of a line's square, turned
/// round where the state culls clockwise triangles: no triangle the
/// host gets is one the state's `CULLMODE` culls, so a host that
/// applies it again draws them all.
fn kept(t: [ScreenVertex; 3], shape: &pipeline::Shape) -> [ScreenVertex; 3] {
    match shape.cull {
        2 => [t[0], t[2], t[1]],
        _ => t,
    }
}

impl Queue<'_> {
    /// Queue the point at `v`.
    fn point(&mut self, v: &ScreenVertex, state: &DrawState, sets: &[u8]) {
        let shape = &state.shape;
        match self {
            Queue::Software(prims) => {
                prims.extend(
                    Prim::point(v, shape, state.clip, sets)
                        .into_iter()
                        .flatten(),
                );
            }
            Queue::Host(vertices, count) => {
                for t in Prim::point_triangles(v, shape) {
                    // One with no area has no pixels.
                    if Prim::facing([&t[0], &t[1], &t[2]], 1).is_none() {
                        continue;
                    }
                    // The corners have the point's colours.
                    let t = kept(t, shape);
                    vertices.extend(t.iter().map(|c| gpu::Vertex::of(c, sets)));
                    **count += 1;
                }
            }
        }
    }

    /// Queue the line from `a` to `b`.
    fn line(
        &mut self,
        a: &ScreenVertex,
        b: &ScreenVertex,
        provoking: &ScreenVertex,
        state: &DrawState,
        sets: &[u8],
    ) {
        let shape = &state.shape;
        let Some(line) = Prim::line(a, b, provoking, shape, state.clip, sets) else {
            return;
        };
        match self {
            Queue::Software(prims) => prims.push(line),
            Queue::Host(vertices, count) => {
                // The corners have their coordinates in the slots
                // already, and the pixels' colours.
                line.squares(shape, |c| {
                    for t in [[0, 1, 2], [1, 3, 2]] {
                        let t = kept(t.map(|i| c[i]), shape);
                        vertices.extend(t.iter().map(|v| match shape.flat {
                            true => gpu::Vertex::flat(v, &c[0], &[]),
                            false => gpu::Vertex::of(v, &[]),
                        }));
                    }
                });
                **count += 1;
            }
        }
    }
}

/// A texture coordinate of a primitive's vertex as cylindrical
/// wrapping has it (`WRAP0` to `WRAP7`), where `base` is the
/// coordinate of the primitive's base vertex (`wrap_base`): one that
/// is half a turn or more from the base's goes a turn towards it,
/// once, a turn being 1 as Direct3D counts it. So 0.1 beside a base
/// of 0.9 is 1.1, exactly half a turn away moves, and 2.25 beside 0
/// is 1.25 and no nearer. This is what Direct3D 7's software
/// rasteriser and Direct3D 9's reference rasteriser were measured to
/// do.
pub fn wrapped(base: f32, c: f32) -> f32 {
    let d = c - base;
    if d >= 0.5 {
        c - 1.0
    } else if d <= -0.5 {
        c + 1.0
    } else {
        c
    }
}

/// Which of a primitive's vertices wrapping brings the others near:
/// the highest on the screen, and of two that high the one further
/// left, as Direct3D 9's reference rasteriser has it. `at` is each
/// vertex's place there, across and down, or None for one that isn't
/// in front of the eye, which is the base only when none is. Of
/// vertices at one place, and of those whose place is no number, the
/// first is taken.
pub fn wrap_base(at: &[Option<(f32, f32)>]) -> usize {
    let mut base: Option<(usize, (f32, f32))> = None;
    for (i, place) in at.iter().enumerate() {
        let Some((x, y)) = *place else { continue };
        match base {
            Some((_, (bx, by))) if !(y < by || y == by && x < bx) => {}
            _ if x.is_nan() || y.is_nan() => {}
            _ => base = Some((i, (x, y))),
        }
    }
    base.map_or(0, |(i, _)| i)
}

/// The wrapping of `state` done to the coordinates of a primitive's
/// vertices: `tex[k]` is those of vertex `k`, a set for each slot as
/// `slot` numbers them, and vertex `base` is the one the others are
/// brought near. Wrapping comes before the planes cut the primitive
/// and before a projected stage divides, so what is interpolated
/// between two vertices goes the way the wrapped coordinates say.
fn wrap(
    state: &DrawState,
    base: usize,
    slot: impl Fn(usize) -> usize,
    tex: &mut [&mut [[f32; 4]]],
) {
    let mut done = 0u32;
    for (i, &bits) in state.wrap.iter().enumerate() {
        if bits == 0 {
            continue;
        }
        let at = slot(i);
        // Two slots may be of one set of a vertex in screen space.
        if done >> at & 1 != 0 {
            continue;
        }
        done |= 1 << at;
        let first = tex[base][at];
        for (k, tex) in tex.iter_mut().enumerate() {
            if k == base {
                continue;
            }
            for (number, c) in tex[at].iter_mut().enumerate() {
                if bits >> number & 1 != 0 {
                    *c = wrapped(first[number], *c);
                }
            }
        }
    }
}

/// One primitive of a draw, by its vertices' places in the draw's
/// order.
enum Piece {
    Point(usize),
    Line(usize, usize),
    /// The triangle's vertices, and which of the three are its first
    /// and last in the draw's order, which a strip and a fan turn
    /// round.
    Triangle([usize; 3], (usize, usize)),
}

/// The primitives `n` vertices make of the kind `primitive`.
fn pieces(primitive: u32, n: usize, mut f: impl FnMut(Piece)) {
    match primitive {
        1 => (0..n).for_each(|i| f(Piece::Point(i))),
        2 => (0..n / 2).for_each(|i| f(Piece::Line(2 * i, 2 * i + 1))),
        3 => (1..n).for_each(|i| f(Piece::Line(i - 1, i))),
        4 => (0..n / 3).for_each(|i| f(Piece::Triangle([3 * i, 3 * i + 1, 3 * i + 2], (0, 2)))),
        5 => (2..n).for_each(|i| {
            // Every other triangle of a strip has its first two
            // vertices the other way round, to wind as the rest.
            if i % 2 == 0 {
                f(Piece::Triangle([i - 2, i - 1, i], (0, 2)));
            } else {
                f(Piece::Triangle([i - 1, i - 2, i], (1, 2)));
            }
        }),
        _ => (2..n).for_each(|i| f(Piece::Triangle([i - 1, i, 0], (0, 1)))),
    }
}

/// Whether each triangle of `draw`, whose vertices are in `order`, has
/// one colour at its corners in the program's own colours, which `word`
/// reads: flat shading then looks as smooth shading does. A game that
/// draws its walls flat gives them one colour. The specular colour's
/// alpha is the fog, which is never flat (`gpu::Vertex::flat`).
fn even(draw: &Draw, order: &[u32], word: impl Fn(usize, usize) -> u32) -> bool {
    let of = |at: Option<u8>, i: u32| at.map_or(0, |at| word(i as usize, at as usize));
    let same = |a: u32, b: u32| {
        of(draw.fvf.diffuse, a) == of(draw.fvf.diffuse, b)
            && (of(draw.fvf.specular, a) ^ of(draw.fvf.specular, b)) & 0xFF_FFFF == 0
    };
    match draw.primitive {
        4 => order
            .as_chunks::<3>()
            .0
            .iter()
            .all(|&[a, b, c]| same(a, b) && same(a, c)),
        // The triangles of a strip or a fan share corners.
        _ => order.iter().all(|&i| same(order[0], i)),
    }
}

/// Queue the convex polygon of `corners`: a triangle, or what the
/// planes left of one. `provoking` gives it its colours where it is
/// flat-shaded. The corners are taken by reference or by value, so a
/// triangle of a draw's own vertices isn't copied. `outline` has a
/// bit for each corner that is the triangle's own and one for each
/// edge, from a corner to the next, that is on one of the triangle's:
/// those are the points and the lines of a triangle that isn't filled
/// (`clip::Polygon::outline`).
fn polygon<V: std::borrow::Borrow<ScreenVertex>>(
    queue: &mut Queue,
    corners: &[V],
    outline: (u32, u32),
    provoking: &ScreenVertex,
    state: &DrawState,
    sets: &[u8],
) {
    let (shape, clip) = (&state.shape, state.clip);
    let n = corners.len();
    let queued = match queue {
        Queue::Software(prims) => prims.len(),
        Queue::Host(vertices, _) => vertices.len(),
    };
    let at = |i: usize| corners[i].borrow();
    let fan = |i: usize| [at(0), at(i), at(i + 1)];
    match shape.fill {
        // Points and lines go by the winding only: their pixels
        // needn't be in the rows the triangle's are.
        1 | 2 if !(1..n - 1).any(|i| Prim::facing(fan(i), shape.cull).is_some()) => {}
        1 => {
            for i in (0..n).filter(|i| outline.0 >> i & 1 != 0) {
                // A flat triangle's points have its colours, and each
                // its own fog.
                if shape.flat {
                    let mut corner = *at(i);
                    let fog = corner.specular[texel::A];
                    corner.diffuse = provoking.diffuse;
                    corner.specular = provoking.specular;
                    corner.specular[texel::A] = fog;
                    queue.point(&corner, state, sets);
                    continue;
                }
                queue.point(at(i), state, sets);
            }
        }
        2 => {
            for i in (0..n).filter(|i| outline.1 >> i & 1 != 0) {
                queue.line(at(i), at((i + 1) % n), provoking, state, sets);
            }
        }
        _ => match queue {
            Queue::Software(prims) => {
                for i in 1..n - 1 {
                    prims.extend(Prim::triangle(fan(i), provoking, shape, clip, sets));
                }
            }
            // The triangles the card doesn't cull.
            Queue::Host(vertices, count) => {
                for i in 1..n - 1 {
                    if Prim::facing(fan(i), shape.cull).is_some() {
                        vertices.extend(fan(i).map(|v| match shape.flat {
                            true => gpu::Vertex::flat(v, provoking, sets),
                            false => gpu::Vertex::of(v, sets),
                        }));
                        **count += 1;
                    }
                }
            }
        },
    }
    if state.values.bias.none() {
        return;
    }
    // The bias is the triangle's own, also for its edges and corners. A
    // triangle that queued nothing needs none.
    match queue {
        Queue::Software(prims) if prims.len() > queued => {
            let bias = state.bias(Prim::slope(corners));
            let round = 0.5 - bias;
            prims[queued..].iter_mut().for_each(|p| p.round = round);
        }
        // The host takes the part of the slope from what it fills by
        // itself, and would take that of a line's squares here.
        Queue::Host(vertices, _) if matches!(shape.fill, 1 | 2) && vertices.len() > queued => {
            let share = (state.values.bias.slopes as f64 * Prim::slope(corners)) as f32;
            if shape.fill == 1 {
                // A point has one depth.
                for v in &mut vertices[queued..] {
                    v.place[2] = nearer(v.place[2], share);
                }
                return;
            }
            let squares = vertices[queued..].as_chunks_mut::<6>().0;
            for square in squares {
                square_nearer(square, shape.cull, share);
            }
        }
        _ => {}
    }
}

/// Bring a square of `Prim::squares`, its two triangles as `Queue::line`
/// queues them with `cull` (`kept`), nearer by `by`. Its corners are half
/// a pixel past the centres of the pixels it covers, so where a line ends
/// at the end of the depth range they lie past it. As long as the pixels'
/// centres don't, but for a rounding, all four corners go by the same, and
/// so does every pixel. Only a line that the bias takes past the near end
/// loses some of it along its length, as a corner stops there.
fn square_nearer(square: &mut [gpu::Vertex; 6], cull: u32, by: f32) {
    // The corners: top left, top right, bottom left, bottom right.
    let corners = match cull {
        2 => [0, 2, 1, 5],
        _ => [0, 1, 2, 4],
    };
    let [tl, tr, bl, br] = corners.map(|i| square[i].place);
    let row = |left: f32, right: f32| (left + right) / 2.0;
    let (left, right) = (row(tl[2], bl[2]), row(tr[2], br[2]));
    let half = (right - left) / (tr[0] - tl[0]).max(1.0) / 2.0;
    let centres = [left + half, right - half];
    let within = centres.iter().all(|z| (-1e-6..=1.0 + 1e-6).contains(z));
    for v in square {
        v.place[2] = match within {
            true => (v.place[2] - by).max(0.0),
            false => nearer(v.place[2], by),
        };
    }
}

/// The depth `z` of a triangle's corner brought nearer by `by`, or taken
/// away by what is below 0, inside the range. One outside the range stays:
/// its pixels are dropped by the depth without a bias.
pub fn nearer(z: f32, by: f32) -> f32 {
    match (0.0..=1.0).contains(&z) {
        true => (z - by).clamp(0.0, 1.0),
        false => z,
    }
}

/// Add the bytes a draw with `state` reads besides its target to
/// `reads` (`Renderer::reads`). A batch of many draws keeps one range
/// for the textures they share, and one for a texture's levels laid
/// out one after the other, so adding to it and asking it
/// (`overlaps_any`) take a binary search however long the batch is.
fn note_reads(reads: &mut Vec<(u32, u32)>, state: &DrawState) {
    let clamp = |at: u64| at.min(u32::MAX as u64) as u32;
    for t in state.tex.iter().flatten() {
        pipeline::texture_reads(&t.texture, |(first, end)| {
            add_range(reads, (clamp(first), clamp(end)));
        });
    }
}

/// Add `(first, end)` to `ranges`, which are in order of their
/// offsets and neither overlap nor touch, keeping them so.
fn add_range(ranges: &mut Vec<(u32, u32)>, (first, end): (u32, u32)) {
    if first >= end {
        return;
    }
    // The ranges it overlaps or touches: from the first that ends at
    // or after its start to the last that starts at or before its end.
    let from = ranges.partition_point(|r| r.1 < first);
    let to = ranges.partition_point(|r| r.0 <= end);
    if from == to {
        ranges.insert(from, (first, end));
    } else {
        let merged = (ranges[from].0.min(first), ranges[to - 1].1.max(end));
        ranges.splice(from..to, [merged]);
    }
}

/// Whether one of `ranges`, kept by `add_range`, shares a byte with
/// `(first, end)`.
fn overlaps_any(ranges: &[(u32, u32)], (first, end): (u32, u32)) -> bool {
    let at = ranges.partition_point(|r| r.1 <= first);
    ranges.get(at).is_some_and(|r| r.0 < end && first < end)
}

// A copy of a card draws as the card does, and has nothing queued.
impl Clone for Renderer {
    fn clone(&self) -> Self {
        Renderer {
            workers: self.workers,
            ..Renderer::default()
        }
    }
}

impl std::fmt::Debug for Renderer {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Renderer({} queued)", self.prims.len())
    }
}

impl Renderer {
    /// A renderer with `workers` threads beside the caller's, whatever
    /// the host has.
    pub fn with_workers(workers: usize) -> Self {
        Renderer {
            workers: Some(workers),
            ..Renderer::default()
        }
    }

    /// Draw with `workers` threads beside the caller's from now on.
    #[cfg(test)]
    pub(crate) fn fix_workers(&mut self, workers: usize) {
        self.workers = Some(workers);
        self.pool = None;
    }

    /// Queue the primitives of `draw`, with the state `l`: for the
    /// host of `gpu` where it draws them, and for the software
    /// renderer otherwise. Gives how many there are and the bytes of
    /// card memory they may write, or None when there are none.
    pub fn draw(
        &mut self,
        l: &mut Level1,
        draw: &Draw,
        memory: &mut [u8],
        gpu: &mut Gpu,
    ) -> Result<Option<Drawn>, Error> {
        // Vertices and indices in card memory are read now, so what the
        // queue writes there is drawn first.
        let buffers = [
            match draw.vertices {
                Vertices::Buffer {
                    offset,
                    stride,
                    count,
                } if count > 0 => {
                    let last = (count as u64 - 1) * stride as u64;
                    let end = offset as u64 + last + 4 * draw.fvf.words as u64;
                    Some((offset as u64, end))
                }
                _ => None,
            },
            match draw.indices {
                Indices::Buffer { offset, count } => {
                    Some((offset as u64, offset as u64 + 2 * count as u64))
                }
                _ => None,
            },
        ];
        if let Some(target) = &self.target
            && buffers
                .iter()
                .flatten()
                .any(|&r| pipeline::writes(target, r))
        {
            self.flush(memory, gpu);
        }
        // And what the host drew there is read back.
        if gpu.ahead() {
            for (first, end) in buffers.into_iter().flatten() {
                let range = (first as u32, end.min(u32::MAX as u64) as u32);
                gpu.settle(memory, Some(range), gpu::Cause::Buffers);
            }
        }

        // The order of the vertices, each one of the draw's.
        let count = draw.vertex_count();
        self.order.clear();
        match draw.indices {
            Indices::None => self.order.extend(0..count as u32),
            Indices::Inline { words, count } => self
                .order
                .extend((0..count as usize).map(|i| words[i / 2] >> (16 * (i % 2)) & 0xFFFF)),
            Indices::Buffer { offset, count } => {
                let bytes = &memory[offset as usize..][..2 * count as usize];
                self.order.extend(
                    bytes
                        .as_chunks::<2>()
                        .0
                        .iter()
                        .map(|b| u16::from_le_bytes(*b) as u32),
                );
            }
        }
        if self.order.iter().any(|&i| i as usize >= count) {
            return Err(Error::BadRange);
        }
        let mut state = Lowered::of(l)?;
        // A depth bias moves triangles, however they are filled, and no
        // lines or points.
        if draw.primitive < 4 && !state.values.bias.none() {
            Arc::make_mut(&mut state).values.bias = Bias::default();
        }

        // A vertex in screen space goes to the rasteriser as it is,
        // and the others through transform and lighting first.
        let geometry =
            (!draw.fvf.transformed).then(|| geometry::Setup::new(l, &state.coords, &draw.fvf));
        // The host draws the primitives of the states it takes. A
        // draw that reads what it writes stays with the software
        // renderer, which draws it pixel by pixel in order. `declined`
        // is why a host doesn't draw it, and None with no host.
        let attached = gpu.attached();
        let declined = if !attached {
            None
        } else if state.serial {
            Some(Decline::Serial)
        } else {
            gpu.declines(&state)
        };
        // A host that transforms takes the vertices of filled triangles as
        // the program gave them, smooth ones and flat ones whose corners
        // have one colour (`even`): the card neither transforms them nor
        // puts the triangles together, so it keeps those whose coordinates
        // wrap towards a triangle's base vertex. The host is asked last,
        // since it compiles a program for a state it hasn't seen.
        let shape = &state.shape;
        let plain = (4..=6).contains(&draw.primitive) && !matches!(shape.fill, 1 | 2);
        // Word `i` of vertex `n`.
        let word = |n: usize, i: usize| match draw.vertices {
            Vertices::Inline(words) => words[n * draw.fvf.words + i],
            Vertices::Buffer { offset, stride, .. } => {
                let at = offset as usize + n * stride as usize + 4 * i;
                u32::from_le_bytes(memory[at..at + 4].try_into().unwrap())
            }
        };
        if let Some(setup) = &geometry
            && attached
            && declined.is_none()
            && plain
            && state.wrap == [0; pipeline::SLOTS]
            && setup.hostable()
            && (!shape.flat || !setup.lit() && even(draw, &self.order, word))
            && gpu.transforms(&state, setup.old_lights())
            && let Some(transform) = setup.hosted()
        {
            return Ok(self.host_geometry(draw, state, transform, memory, gpu));
        }
        // The host's program for vertices on the screen, which takes long
        // to compile on some, isn't asked for by a state it transforms.
        let declined = match declined {
            None if attached && !gpu.draws(&state) => Some(Decline::ProgramFailed),
            declined => declined,
        };
        let hosted = attached && declined.is_none();
        self.vertices.clear();
        self.lit.clear();
        match &geometry {
            None => self.vertices.extend(
                (0..count).map(|n| ScreenVertex::read(&draw.fvf, |i| word(n, i))),
            ),
            // Only the vertices the indices name go through transform
            // and lighting, each once, however many the draw has: an
            // indexed draw often names a few of a large buffer. The
            // order then counts in `lit`.
            Some(setup) => {
                self.places.clear();
                self.places.resize(count, u32::MAX);
                for i in self.order.iter_mut() {
                    let place = &mut self.places[*i as usize];
                    if *place == u32::MAX {
                        *place = self.lit.len() as u32;
                        let n = *i as usize;
                        self.lit.push(setup.vertex(|w| word(n, w)));
                    }
                    *i = *place;
                }
                // Each vertex goes to the screen once, however many
                // primitives have it. One outside a plane has no place
                // there: what is left of its primitives after the cut
                // does (`assemble_lit`).
                let on_screen = |v: &geometry::Vertex, turned: bool| match (v.out, turned) {
                    (0, false) => setup.project(v),
                    (0, true) => setup.project(&v.turned()),
                    _ => ScreenVertex::default(),
                };
                self.vertices
                    .extend(self.lit.iter().map(|v| on_screen(v, false)));
                self.backs.clear();
                if setup.two_sided() {
                    self.backs
                        .extend(self.lit.iter().map(|v| on_screen(v, true)));
                }
            }
        }

        // What is queued is for one target and one renderer, and a
        // draw that reads what it writes is alone in the queue.
        let other = match hosted {
            true => !self.runs.is_empty(),
            false => !self.host_runs.is_empty(),
        };
        if self.target != Some(state.target) || state.serial || other {
            self.flush(memory, gpu);
        }
        if let Some(why) = declined {
            gpu.decline(why);
            // The software renderer draws over the pixels the host
            // left, and samples those it drew.
            if gpu.ahead() {
                let colour = state.target.colour;
                gpu.settle(memory, Some(gpu::range(&colour)), gpu::Cause::Declined);
                if let Some(depth) = state.target.depth_surface() {
                    gpu.settle(memory, Some(gpu::range(&depth)), gpu::Cause::Declined);
                }
                let mut reads = Vec::new();
                pipeline::reads(&state, &mut reads);
                for read in reads {
                    gpu.settle(memory, Some(read), gpu::Cause::Declined);
                }
            }
        }
        self.target = Some(state.target);
        let first = match hosted {
            true => self.host_vertices.len(),
            false => self.prims.len(),
        };
        let counted = self.host_count;
        match &geometry {
            Some(setup) => self.assemble_lit(draw.primitive, &state, setup, hosted),
            None => self.assemble(draw.primitive, &state, hosted),
        }
        let colour = state.target.colour;
        if hosted {
            let vertices = first..self.host_vertices.len();
            let run = gpu::Run {
                state,
                vertices,
                geometry: None,
            };
            if run.vertices.is_empty() {
                return Ok(None);
            }
            let primitives = self.host_count - counted;
            // A draw with the state of the one before it is one run
            // with it: the host sets its state up once for both.
            match self.host_runs.last_mut() {
                Some(last)
                    if last.geometry.is_none()
                        && (Arc::ptr_eq(&last.state, &run.state) || *last.state == *run.state) =>
                {
                    last.vertices.end = run.vertices.end;
                }
                _ => {
                    note_reads(&mut self.reads, &run.state);
                    self.host_runs.push(run);
                }
            }
            return Ok(Some(Drawn {
                primitives,
                span: gpu::range(&colour),
            }));
        }
        let primitives = (self.prims.len() - first) as u64;
        if primitives == 0 {
            return Ok(None);
        }
        let serial = state.serial;
        note_reads(&mut self.reads, &state);
        self.runs.push(Run {
            state,
            prims: first..self.prims.len(),
        });
        if serial {
            self.flush(memory, gpu);
        }
        let whole = Rect {
            left: 0,
            top: 0,
            width: colour.width,
            height: colour.height,
        };
        Ok(Some(Drawn {
            primitives,
            span: colour.span(&whole),
        }))
    }

    /// Queue the triangles of `draw`, whose vertices are in
    /// `self.order`, for a host that takes them through `transform`.
    /// Gives how many there are, counting those the host then cuts
    /// away or leaves out for their winding.
    fn host_geometry(
        &mut self,
        draw: &Draw,
        state: Arc<DrawState>,
        transform: gpu::Transform,
        memory: &mut [u8],
        gpu: &mut Gpu,
    ) -> Option<Drawn> {
        if self.target != Some(state.target) || !self.runs.is_empty() {
            self.flush(memory, gpu);
        }
        self.target = Some(state.target);
        let n = self.order.len();
        let triangles = match draw.primitive {
            4 => n / 3,
            _ => n.saturating_sub(2),
        };
        if triangles == 0 {
            return None;
        }
        // The vertices the indices name, from the first to the last.
        let low = *self.order.iter().min().unwrap() as usize;
        let high = *self.order.iter().max().unwrap() as usize;
        let words = draw.fvf.words;
        let start = self.host_words.len();
        match draw.vertices {
            Vertices::Inline(all) => {
                self.host_words
                    .extend_from_slice(&all[low * words..(high + 1) * words]);
            }
            Vertices::Buffer { offset, stride, .. } => {
                for n in low..=high {
                    let at = offset as usize + n * stride as usize;
                    let bytes = &memory[at..at + 4 * words];
                    self.host_words
                        .extend(bytes.as_chunks::<4>().0.iter().map(|b| u32::from_le_bytes(*b)));
                }
            }
        }
        let end = self.host_words.len();
        let colour = state.target.colour;
        // A draw with the state and the transform of the one before
        // it is one run with it, its vertices after that one's.
        let first = self.host_indices.len();
        let base = match self.host_runs.last_mut() {
            Some(gpu::Run {
                state: last,
                geometry: Some(geometry),
                ..
            }) if geometry.transform == transform
                && (Arc::ptr_eq(last, &state) || **last == *state) =>
            {
                geometry.words.end = end;
                (start - geometry.words.start) / words
            }
            _ => {
                note_reads(&mut self.reads, &state);
                self.host_runs.push(gpu::Run {
                    state,
                    vertices: 0..0,
                    geometry: Some(gpu::Geometry {
                        transform,
                        words: start..end,
                        indices: first..first,
                    }),
                });
                0
            }
        };
        let (order, indices) = (&self.order, &mut self.host_indices);
        pieces(draw.primitive, n, |piece| {
            if let Piece::Triangle(t, _) = piece {
                indices.extend(t.map(|i| (base + order[i] as usize - low) as u32));
            }
        });
        let run = self.host_runs.last_mut().and_then(|run| run.geometry.as_mut());
        run.expect("the run was just queued").indices.end = self.host_indices.len();
        Some(Drawn {
            primitives: triangles as u64,
            span: gpu::range(&colour),
        })
    }

    /// The primitives of the vertices in `self.order`, queued: for
    /// the host if `hosted`.
    fn assemble(&mut self, primitive: u32, state: &DrawState, hosted: bool) {
        let Renderer {
            vertices,
            order,
            prims,
            host_vertices,
            host_count,
            ..
        } = self;
        let mut queue = match hosted {
            true => Queue::Host(host_vertices, host_count),
            false => Queue::Software(prims),
        };
        let (shape, sets) = (&state.shape, &state.sets[..]);
        let v = |i: usize| &vertices[order[i] as usize];
        // A state that wraps coordinates, which few draws have, copies
        // each primitive's vertices to move them. The others go as
        // they are.
        if state.wrap != [0; pipeline::SLOTS] {
            let set = |slot: usize| sets[slot] as usize;
            pieces(primitive, order.len(), |piece| match piece {
                Piece::Point(a) => queue.point(v(a), state, sets),
                Piece::Line(a, b) => {
                    let provoking = if shape.flat_last { v(b) } else { v(a) };
                    let (mut a, mut b) = (*v(a), *v(b));
                    let base = wrap_base(&[Some((a.x, a.y)), Some((b.x, b.y))]);
                    wrap(state, base, set, &mut [&mut a.tex[..], &mut b.tex[..]]);
                    queue.line(&a, &b, provoking, state, sets);
                }
                Piece::Triangle(t, ends) => {
                    let provoking = v(t[if shape.flat_last { ends.1 } else { ends.0 }]);
                    let mut corners = t.map(|i| *v(i));
                    let base = wrap_base(&corners.map(|c| Some((c.x, c.y))));
                    let [a, b, c] = &mut corners;
                    let tex = &mut [&mut a.tex[..], &mut b.tex[..], &mut c.tex[..]];
                    wrap(state, base, set, tex);
                    polygon(&mut queue, &corners, (7, 7), provoking, state, sets);
                }
            });
            return;
        }
        pieces(primitive, order.len(), |piece| match piece {
            Piece::Point(a) => queue.point(v(a), state, sets),
            Piece::Line(a, b) => {
                let provoking = if shape.flat_last { v(b) } else { v(a) };
                queue.line(v(a), v(b), provoking, state, sets);
            }
            Piece::Triangle(t, ends) => {
                let provoking = v(t[if shape.flat_last { ends.1 } else { ends.0 }]);
                polygon(&mut queue, &t.map(v), (7, 7), provoking, state, sets);
            }
        });
    }

    /// The primitives of the vertices in `self.order`, which went
    /// through `setup`: cut at its planes, put on the screen and
    /// queued, for the host if `hosted`.
    fn assemble_lit(
        &mut self,
        primitive: u32,
        state: &DrawState,
        setup: &geometry::Setup,
        hosted: bool,
    ) {
        let Renderer {
            lit,
            vertices,
            backs,
            order,
            prims,
            host_vertices,
            host_count,
            ..
        } = self;
        let mut queue = match hosted {
            true => Queue::Host(host_vertices, host_count),
            false => Queue::Software(prims),
        };
        let shape = &state.shape;
        // A slot's coordinates are worked out for the slot.
        let slots: [u8; pipeline::SLOTS] = std::array::from_fn(|i| i as u8);
        let sets = &slots[..state.coords.len()];
        let wraps = state.wrap != [0; pipeline::SLOTS];
        let v = |i: usize| &lit[order[i] as usize];
        // What crosses a plane in force is cut there.
        pieces(primitive, order.len(), |piece| match piece {
            Piece::Point(a) => {
                if v(a).out == 0 {
                    queue.point(&vertices[order[a] as usize], state, sets);
                }
            }
            Piece::Line(a, b) => {
                let (a, b) = (v(a), v(b));
                let out = a.out | b.out;
                if a.out & b.out != 0 {
                    return;
                }
                let provoking = setup.project(if shape.flat_last { b } else { a });
                let (mut a, mut b) = (*a, *b);
                if wraps {
                    let base = wrap_base(&[a.seen(), b.seen()]);
                    wrap(state, base, |slot| slot, &mut [&mut a.tex[..], &mut b.tex[..]]);
                }
                if let Some((a, b)) = clip::line(a, b, out) {
                    let (a, b) = (setup.project(&a), setup.project(&b));
                    queue.line(&a, &b, &provoking, state, sets);
                }
            }
            Piece::Triangle(places, ends) => {
                let t = places.map(v);
                let out = t[0].out | t[1].out | t[2].out;
                if t[0].out & t[1].out & t[2].out != 0 {
                    return;
                }
                // The corners with their coordinates wrapped, where
                // the state wraps any.
                let own;
                let t = if wraps {
                    let mut corners = t.map(|v| *v);
                    let base = wrap_base(&corners.map(|c| c.seen()));
                    let [a, b, c] = &mut corners;
                    let tex = &mut [&mut a.tex[..], &mut b.tex[..], &mut c.tex[..]];
                    wrap(state, base, |slot| slot, tex);
                    own = corners;
                    [&own[0], &own[1], &own[2]]
                } else {
                    t
                };
                // The side that shows gives the colours.
                let back = setup.back(t);
                let first = places[if shape.flat_last { ends.1 } else { ends.0 }];
                // Most triangles cross no plane and wrap nothing, and
                // are their vertices as they went to the screen.
                if out == 0 && !wraps {
                    let shown = if back { &*backs } else { &*vertices };
                    let on_screen = |i: usize| &shown[order[i] as usize];
                    let corners = places.map(on_screen);
                    polygon(&mut queue, &corners, (7, 7), on_screen(first), state, sets);
                    return;
                }
                let side = |v: &geometry::Vertex| if back { v.turned() } else { *v };
                let provoking = setup.project(&side(v(first)));
                let mut cut = clip::Polygon::triangle(t.map(side));
                cut.cut(out);
                let mut corners = [ScreenVertex::default(); clip::CORNERS];
                let n = cut.corners().len();
                if n < 3 {
                    return;
                }
                for (corner, v) in corners.iter_mut().zip(cut.corners()) {
                    *corner = setup.project(v);
                }
                polygon(&mut queue, &corners[..n], cut.outline(), &provoking, state, sets);
            }
        });
    }

    /// Whether a command that writes the bytes `writes` of card memory
    /// and reads the bytes `reads` has to wait for the queue to be
    /// drawn: it writes bytes a queued draw reads (a texture or its
    /// palette) or draws into (the target or its depth buffer), or
    /// reads bytes a queued draw draws into. A command that touches
    /// none of them may run before the queue is drawn: each byte
    /// either touches then sees the card's order, and the queue goes
    /// on growing. The host makes its copies of the textures from card
    /// memory when the queue is drawn, after such a command, which
    /// therefore may write a texture that only draws queued after it
    /// sample.
    pub fn waits(&self, writes: (u32, u32), reads: Option<(u32, u32)>) -> bool {
        let Some(target) = &self.target else {
            return false;
        };
        let wide = |r: (u32, u32)| (r.0 as u64, r.1 as u64);
        pipeline::writes(target, wide(writes))
            || reads.is_some_and(|r| pipeline::writes(target, wide(r)))
            || overlaps_any(&self.reads, writes)
    }

    /// Draw what is queued, or have the host of `gpu` draw it.
    pub fn flush(&mut self, memory: &mut [u8], gpu: &mut Gpu) {
        if !self.host_runs.is_empty() {
            let batch = gpu::Batch {
                target: self.target.expect("what is queued has a target"),
                runs: &self.host_runs,
                vertices: &self.host_vertices,
                words: &self.host_words,
                indices: &self.host_indices,
            };
            // `reads` are the textures the host is about to copy from
            // card memory.
            gpu.draw(&batch, &self.reads, memory);
            self.reads.clear();
            self.host_runs.clear();
            self.host_vertices.clear();
            self.host_words.clear();
            self.host_indices.clear();
            self.target = None;
            return;
        }
        if self.runs.is_empty() {
            self.target = None;
            self.reads.clear();
            return;
        }
        let (runs, prims) = (&self.runs, &self.prims);
        let mem = Mem::new(memory);
        let work = |share: usize, shares: usize| {
            let mut chunk = span::Chunk::new();
            for run in runs {
                let ctx = span::Ctx::new(mem, &run.state);
                for prim in &prims[run.prims.clone()] {
                    // The first of the primitive's rows this share
                    // owns.
                    let (top, bottom) = prim.rows;
                    let skip = (share as i32 - top).rem_euclid(shares as i32);
                    for y in (top + skip..bottom).step_by(shares) {
                        ctx.row(prim, y, &mut chunk);
                    }
                }
            }
        };
        let rows: i64 = prims.iter().map(|p| (p.rows.1 - p.rows.0) as i64).sum();
        let serial = runs.iter().any(|run| run.state.serial);
        let workers = *self.workers.get_or_insert_with(Pool::default_workers);
        if serial || rows < SMALL || workers == 0 {
            work(0, 1);
        } else {
            let pool = self.pool.get_or_insert_with(|| Pool::new(workers));
            let shares = pool.shares();
            pool.run(&|share| work(share, shares));
        }
        self.runs.clear();
        self.prims.clear();
        self.reads.clear();
        // The host's copies of what was drawn into are stale.
        if let Some(target) = self.target.take() {
            let (first, end) = gpu::range(&target.colour);
            gpu.pages.wrote(first, end - first);
            if let Some(depth) = target.depth_surface() {
                let (first, end) = gpu::range(&depth);
                gpu.pages.wrote(first, end - first);
            }
        }
    }
}

#[cfg(test)]
mod tests;
