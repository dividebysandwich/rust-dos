//! Row-vector transforms measured by fixtures/probe-d3drm-frames.
//! All three frame views share local coordinates. The third view
//! also exposes the frame's position in the scene.

use super::{CHILD, Cpu, NEXT, PARENT, VIEWS, com, object};
use crate::win32::d3drm::{BAD_VALUE, read_floats, scene, write_floats};
use crate::win32::with_process;

pub(super) type Matrix = [f32; 16];
const BYTES: usize = size_of::<Matrix>();
#[rustfmt::skip]
pub(super) const IDENTITY: Matrix = [
    1., 0., 0., 0.,
    0., 1., 0., 0.,
    0., 0., 1., 0.,
    0., 0., 0., 1.,
];

// Windows rounds only the sum of each entry. With that, the detached
// matrices of the probe come out bit for bit but for the sign of one
// zero.
pub(super) fn product(a: Matrix, b: Matrix) -> Matrix {
    std::array::from_fn(|i| {
        let term = |k: usize| f64::from(a[(i & !3) + k]) * f64::from(b[(i & 3) + 4 * k]);
        (term(0) + term(1) + term(2) + term(3)) as f32
    })
}

// Invert the linear part, then undo the translation in that basis.
// The determinant is rounded before the test: a scale of 1e-14 still
// has an inverse, and one of 1e-16 counts as collapsed.
pub(super) fn inverse(m: Matrix) -> Option<Matrix> {
    let m = m.map(f64::from);
    let mut minors = [0.0; 12];
    for r in 0..3 {
        for c in 0..3 {
            let a = 4 * ((c + 1) % 3);
            let b = 4 * ((c + 2) % 3);
            let x = (r + 1) % 3;
            let y = (r + 2) % 3;
            minors[4 * r + c] = m[a + x] * m[b + y] - m[a + y] * m[b + x];
        }
    }
    let det = (m[0] * minors[0] + m[1] * minors[4] + m[2] * minors[8]) as f32;
    if det == 0.0 {
        return None;
    }
    let mut inv = IDENTITY;
    for i in (0..12).filter(|i| i % 4 != 3) {
        inv[i] = (minors[i] / f64::from(det)) as f32;
    }
    for i in 0..3 {
        let term = |k: usize| m[12 + k] * f64::from(inv[4 * k + i]);
        inv[12 + i] = -(term(0) + term(1) + term(2)) as f32;
    }
    Some(inv)
}

// An untouched frame (including a saved one) has its own address
// in the shared object id. As with viewport distances, switch the
// id to a guest heap allocation only when the frame needs storage.
fn storage(cpu: &mut Cpu, base: u32) -> Option<u32> {
    let id = cpu.bus.guest_read_32(base + 4);
    (id != base && id != 0).then_some(id)
}

fn read(cpu: &mut Cpu, base: u32, detached: bool) -> Option<Matrix> {
    let Some(block) = storage(cpu, base) else {
        return (!cpu.bus.guest_faulted()).then_some(IDENTITY);
    };
    read_floats(
        cpu,
        block.wrapping_add(if detached { BYTES as u32 } else { 0 }),
    )
}

// A frame with a block always has blocks throughout its subtree.
// Release cannot report allocation failure, even when the last
// reference to an intermediate frame goes with its parent.
fn reserve(cpu: &mut Cpu, base: u32) -> bool {
    if !cpu
        .bus
        .guest_probe(base, (VIEWS * com::HEADER) as usize, true)
    {
        return false;
    }
    let Some(block) = with_process(cpu, |p, bus| {
        p.heap.alloc(&mut p.memory, bus, (2 * BYTES) as u32)
    }) else {
        return false;
    };
    if !cpu.bus.guest_probe(block, 2 * BYTES, true) {
        with_process(cpu, |p, bus| p.heap.free(&p.memory, bus, block));
        return false;
    }
    write_floats(cpu, block, &IDENTITY);
    write_floats(cpu, block + BYTES as u32, &IDENTITY);
    for i in 0..VIEWS {
        cpu.bus.guest_write_32(base + i * com::HEADER + 4, block);
    }
    true
}

pub(super) fn prepare_child(cpu: &mut Cpu, parent: u32, child: u32) -> bool {
    let needs_block = storage(cpu, parent).is_some();
    !cpu.bus.guest_faulted() && (!needs_block || reserve(cpu, child))
}

// This also covers a tree created in an older saved process. Publish
// identity blocks from the leaves up, so a failed setter changes no
// matrix and completed subtrees can be reused on the next attempt.
pub(super) fn prepare(cpu: &mut Cpu, base: u32) -> bool {
    if let Some(block) = storage(cpu, base) {
        return cpu.bus.guest_probe(block, 2 * BYTES, true);
    }
    let mut order = vec![base];
    let mut seen = std::collections::HashSet::from([base]);
    let mut i = 0;
    while i < order.len() {
        let parent = order[i];
        let mut child = cpu.bus.guest_read_32(parent + CHILD);
        while child != 0 {
            if !seen.insert(child)
                || object(cpu, child).map(|p| p.1) != Some(child)
                || cpu.bus.guest_read_32(child + PARENT) != parent
            {
                return false;
            }
            if storage(cpu, child).is_none() {
                order.push(child);
            }
            child = cpu.bus.guest_read_32(child + NEXT);
        }
        i += 1;
    }
    !cpu.bus.guest_faulted() && order.into_iter().rev().all(|node| reserve(cpu, node))
}

/// Bring in a frame's matrices (`frame::reach`).
pub(super) fn reach(cpu: &mut Cpu, base: u32) {
    if let Some(block) = storage(cpu, base) {
        cpu.bus.guest_probe(block, 2 * BYTES, true);
    }
}

pub(super) fn free(cpu: &mut Cpu, base: u32) {
    if let Some(block) = storage(cpu, base) {
        with_process(cpu, |p, bus| p.heap.free(&p.memory, bus, block));
    }
}

/// The place in the scene of a frame that is under the place `above`.
pub(in crate::win32::d3drm) fn under(cpu: &mut Cpu, base: u32, above: &Matrix) -> Option<Matrix> {
    let top = cpu.bus.guest_read_32(base + PARENT) == 0;
    let local = read(cpu, base, top)?;
    Some(product(local, *above))
}

// A surviving child keeps its place in the scene. Windows then works
// out its local matrix from that and the parent's last place, so a
// collapsed parent leaves the child flattened too.
pub(super) fn detach(cpu: &mut Cpu, child: u32, parent: u32) {
    refresh(cpu, child);
    super::place::keep_motion(cpu, child, 0);
    let Some(block) = storage(cpu, child) else {
        return;
    };
    if let (Some(local), Some(above)) = (read(cpu, child, false), world(cpu, parent)) {
        let world = product(local, above);
        let local = relative(world, above);
        write_floats(cpu, block, &local);
        write_floats(cpu, block + BYTES as u32, &world);
    }
}

// A frame's local matrix under a parent, from the places of both in
// the scene. A collapsed parent gives the place in the scene.
fn relative(world: Matrix, parent: Matrix) -> Matrix {
    inverse(parent).map_or(world, |inv| product(world, inv))
}

/// Keep a frame where it is in the scene while it moves under `parent`.
/// False, with nothing changed, if there is no memory for its matrices.
pub(super) fn adopt(cpu: &mut Cpu, parent: u32, child: u32) -> bool {
    let (Some(place), Some(above)) = (world(cpu, child), world(cpu, parent)) else {
        return false;
    };
    if !prepare(cpu, child) {
        return false;
    }
    let Some(block) = storage(cpu, child) else {
        return false;
    };
    write_floats(cpu, block, &relative(place, above));
    true
}

/// Bring the places in the scene of a frame and the frames above it up
/// to date, for the viewports that look through them (`place`). The
/// topmost one whose place isn't right any more takes everything under
/// it along.
pub(in crate::win32::d3drm) fn refresh(cpu: &mut Cpu, base: u32) {
    let mut above = Vec::new();
    let mut seen = std::collections::HashSet::new();
    let mut at = base;
    while at != 0 && seen.insert(at) {
        above.push(at);
        at = cpu.bus.guest_read_32(at + PARENT);
    }
    for &top in above.iter().rev() {
        let Some(matrix) = world(cpu, top) else {
            return;
        };
        if scene::place(cpu, top).unwrap_or(IDENTITY) == matrix {
            continue;
        }
        let mut places = Vec::new();
        let mut under = vec![top];
        let mut done = std::collections::HashSet::new();
        while let Some(node) = under.pop() {
            if !done.insert(node) {
                continue;
            }
            let Some(matrix) = world(cpu, node) else {
                return;
            };
            places.push((node, matrix));
            under.extend(super::children(cpu, node));
        }
        // The call runs again after a missing page, and has to find the
        // old places then.
        if !cpu.bus.guest_faulted() {
            for (node, matrix) in places {
                scene::set_place(cpu, node, matrix);
                super::place::settle(cpu, node);
            }
        }
        return;
    }
}

/// The place in the scene that a viewport sees a camera at, and what
/// undoes it. Windows doesn't work it out again when the frame changes,
/// nor when a frame is made under one that moved: until something needs
/// the place (`refresh`), a new frame is at the scene's origin.
pub(in crate::win32::d3drm) fn camera(cpu: &mut Cpu, base: u32) -> (Matrix, Matrix) {
    let place = scene::place(cpu, base).unwrap_or(IDENTITY);
    (place, inverse(place).unwrap_or(IDENTITY))
}

/// `point` moved by an affine matrix.
pub(in crate::win32::d3drm) fn moved(point: [f32; 3], m: &Matrix) -> [f32; 3] {
    let p = point.map(f64::from);
    std::array::from_fn(|c| {
        let term = |r: usize| p[r] * f64::from(m[4 * r + c]);
        (term(0) + term(1) + term(2) + f64::from(m[12 + c])) as f32
    })
}

// Frame_GetPosition(reference, out): where the frame's own origin is, in
// the scene without a reference.
pub(crate) fn position(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let Some((_, base)) = object(cpu, args[0]) else {
        return Some(BAD_VALUE);
    };
    let other = match args[1] {
        0 => 0,
        at => match super::argument(cpu, at) {
            Ok(other) => other,
            Err(error) => return Some(error),
        },
    };
    if other == base || !cpu.bus.guest_probe(args[2], 12, true) {
        return Some(BAD_VALUE);
    }
    refresh(cpu, base);
    let mut place = world(cpu, base)?;
    if other != 0 {
        refresh(cpu, other);
        let above = world(cpu, other)?;
        place = relative(place, above);
    }
    write_floats(cpu, args[2], &place[12..15]);
    Some(0)
}

// Frame_Transform(dst, src) and Frame_InverseTransform(dst, src): from
// the frame to the scene, and back. A collapsed frame leaves the point
// as it is on the way back.
pub(crate) fn point<const BACK: bool>(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let Some((_, base)) = object(cpu, args[0]) else {
        return Some(BAD_VALUE);
    };
    if !cpu.bus.guest_probe(args[2], 12, false) || !cpu.bus.guest_probe(args[1], 12, true) {
        return Some(BAD_VALUE);
    }
    let from = read_floats(cpu, args[2])?;
    refresh(cpu, base);
    let (place, back) = camera(cpu, base);
    let to = moved(from, if BACK { &back } else { &place });
    write_floats(cpu, args[1], &to);
    Some(0)
}

pub(super) fn world(cpu: &mut Cpu, mut at: u32) -> Option<Matrix> {
    let mut chain = Vec::new();
    let mut seen = std::collections::HashSet::new();
    loop {
        if !seen.insert(at) {
            return None;
        }
        let parent = cpu.bus.guest_read_32(at + PARENT);
        if parent == 0 {
            break;
        }
        chain.push(read(cpu, at, false)?);
        at = object(cpu, parent)?.1;
    }
    let root = read(cpu, at, true)?;
    Some(
        chain
            .into_iter()
            .rev()
            .fold(root, |above, local| product(local, above)),
    )
}

pub(crate) fn add(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let Some((_, base)) = object(cpu, args[0]) else {
        return Some(BAD_VALUE);
    };
    if args[2] == 0 {
        return Some(BAD_VALUE);
    }
    // Windows checks this pointer. It uses the module's others as they
    // are, so a bad one raises an access violation in the program.
    if !cpu.bus.guest_probe(args[2], BYTES, false) {
        cpu.bus.take_access_violation();
        return Some(BAD_VALUE);
    }
    let mut matrix: Matrix = read_floats(cpu, args[2])?;
    // Only an affine matrix is taken, whatever the combine value.
    if (0..4).any(|i| matrix[4 * i + 3] != IDENTITY[4 * i + 3]) {
        return Some(BAD_VALUE);
    }
    // Windows gives a negative zero in the third row back as a positive
    // one. The other rows weren't read back.
    for i in 0..4 {
        matrix[4 * i + 3] = IDENTITY[4 * i + 3];
    }
    combine(cpu, base, args[1], matrix)
}

/// A frame's matrix to its parent's space. One that lost its parent keeps
/// the matrix it had there, and any change makes that its place in the
/// scene.
pub(super) fn local(cpu: &mut Cpu, base: u32) -> Option<Matrix> {
    read(cpu, base, false)
}

/// Give a frame that matrix (`local`).
pub(super) fn set(cpu: &mut Cpu, base: u32, matrix: &Matrix) -> Option<u32> {
    if !prepare(cpu, base) {
        return Some(com::E_OUTOFMEMORY);
    }
    let block = storage(cpu, base)?;
    write_floats(cpu, block, matrix);
    write_floats(cpu, block + BYTES as u32, matrix);
    Some(0)
}

/// Put `matrix` in the place of the frame's own (0), before it (1) or
/// after it (2).
pub(super) fn combine(cpu: &mut Cpu, base: u32, how: u32, matrix: Matrix) -> Option<u32> {
    refresh(cpu, base);
    let next = match how {
        0 => matrix,
        1 => product(matrix, read(cpu, base, false)?),
        2 => product(read(cpu, base, false)?, matrix),
        // Windows takes any other value and keeps the local matrix. With
        // 3, the value tried, a child that outlived its parent does move
        // there, though.
        _ => read(cpu, base, false)?,
    };
    set(cpu, base, &next)
}

pub(crate) fn get(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let Some((_, base)) = object(cpu, args[0]) else {
        return Some(BAD_VALUE);
    };
    let out = *args.last()?;
    if out == 0 {
        // Frame and Frame2 report success, Frame3 doesn't.
        return Some(if args.len() == 2 {
            0
        } else {
            com::E_INVALIDARG
        });
    }
    if !cpu.bus.guest_probe(out, BYTES, true) {
        return Some(BAD_VALUE);
    }
    refresh(cpu, base);
    let result = match args {
        [_, _] => read(cpu, base, false),
        [_, 0, _] => world(cpu, base),
        [_, reference, _] => {
            let other = match super::argument(cpu, *reference) {
                Ok(other) => other,
                Err(error) => return Some(error),
            };
            if other == base {
                return Some(BAD_VALUE);
            }
            if other == cpu.bus.guest_read_32(base + PARENT) {
                read(cpu, base, false)
            } else {
                refresh(cpu, other);
                let Some(reference) = world(cpu, other) else {
                    return Some(BAD_VALUE);
                };
                // A reference with a collapsed axis gives the same
                // result as a null reference on Windows 98 SE.
                match inverse(reference) {
                    Some(inv) => world(cpu, base).map(|m| product(inv, m)),
                    None => world(cpu, base),
                }
            }
        }
        _ => None,
    };
    let Some(matrix) = result else {
        return Some(BAD_VALUE);
    };
    write_floats(cpu, out, &matrix);
    Some(0)
}
