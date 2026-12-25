//! The calls that set a frame's place, turn and motion, as
//! fixtures/probe-d3drm-places measured them on Windows 98 SE.
//!
//! Each works out the matrix that takes the frame to its parent's space.
//! What a call gives in the space of a reference frame goes there
//! straight if that is the parent, and through the scene otherwise.

use super::transform::{IDENTITY, Matrix, inverse, moved, product, world};
use super::{Cpu, PARENT, argument, children, object, transform};
use crate::win32::d3drm::{
    BAD_VALUE, Vector, add, com, cross, float, normalize, read_floats, read_quaternion, rotation,
    scale, scene, sub, write_floats,
};

/// The frame that a call names, with the frame its values are relative
/// to: 0 for the scene.
fn frames(cpu: &mut Cpu, args: &[u32]) -> Result<(u32, u32), u32> {
    let Some((_, base)) = object(cpu, args[0]) else {
        return Err(BAD_VALUE);
    };
    let reference = match args[1] {
        0 => 0,
        at => argument(cpu, at)?,
    };
    transform::refresh(cpu, base);
    if reference != 0 {
        transform::refresh(cpu, reference);
    }
    Ok((base, reference))
}

/// A frame's place in the scene, or the scene's own without one.
fn place(cpu: &mut Cpu, base: u32) -> Option<Matrix> {
    match base {
        0 => Some(IDENTITY),
        _ => world(cpu, base),
    }
}

/// From the space of `from` to that of `to`. A frame squeezed flat counts
/// as the scene on the way back.
fn between(cpu: &mut Cpu, from: u32, to: u32) -> Option<Matrix> {
    if from == to {
        return Some(IDENTITY);
    }
    let (from, to) = (place(cpu, from)?, place(cpu, to)?);
    Some(product(from, inverse(to).unwrap_or(IDENTITY)))
}

fn parent(cpu: &mut Cpu, base: u32) -> u32 {
    cpu.bus.guest_read_32(base + PARENT)
}

/// Give the frame another matrix, made from the one it has.
fn change(cpu: &mut Cpu, base: u32, f: impl FnOnce(&mut Matrix)) -> Option<u32> {
    let mut matrix = transform::local(cpu, base)?;
    f(&mut matrix);
    transform::set(cpu, base, &matrix)
}

/// `v` turned and stretched by a matrix, but not moved.
fn turned(v: Vector, m: &Matrix) -> Vector {
    let mut m = *m;
    m[12..15].fill(0.0);
    moved(v, &m)
}

fn vector(args: &[u32]) -> Vector {
    [0, 1, 2].map(|i| float(args[i]))
}

/// SetPosition(reference, x, y, z): the frame keeps its turn and size.
pub(crate) fn set_position(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let (base, reference) = match frames(cpu, args) {
        Ok(frames) => frames,
        Err(error) => return Some(error),
    };
    let above = parent(cpu, base);
    let way = between(cpu, reference, above)?;
    let at = moved(vector(&args[2..]), &way);
    change(cpu, base, |m| m[12..15].copy_from_slice(&at))
}

/// Turn the frame so that its axes in the reference's space are `rows`.
/// It stays where it is, and has the reference's size.
///
/// Windows takes the matrix of a reference that isn't the parent before
/// that of the axes, and not after it. So a turned reference gives other
/// axes than the program asked for (corners-win98se.txt).
fn turn(cpu: &mut Cpu, base: u32, reference: u32, rows: [Vector; 3]) -> Option<u32> {
    let above = parent(cpu, base);
    let mut next = IDENTITY;
    for (row, axis) in rows.into_iter().enumerate() {
        next[4 * row..4 * row + 3].copy_from_slice(&axis);
    }
    if reference != above {
        let back = inverse(place(cpu, above)?).unwrap_or(IDENTITY);
        next = product(product(place(cpu, reference)?, next), back);
    }
    change(cpu, base, |m| {
        for row in [0, 4, 8] {
            m[row..row + 3].copy_from_slice(&next[row..row + 3]);
        }
    })
}

/// What GetOrientation and TransformVectors take for the way from the
/// frame's space to the reference's. Windows has the two matrices in this
/// order, which gives that way only for the parent, the scene and a
/// reference that is neither turned nor stretched.
fn seen_from(cpu: &mut Cpu, base: u32, reference: u32) -> Option<Matrix> {
    if reference != 0 && reference == parent(cpu, base) {
        return transform::local(cpu, base);
    }
    let back = place(cpu, reference).and_then(inverse);
    Some(product(back.unwrap_or(IDENTITY), place(cpu, base)?))
}

/// The vector of length 1 in the direction of `v`, or the x axis for one
/// of length 0. Windows rounds the length and the result to floats, and
/// nothing in between.
fn unit(v: [f64; 3]) -> Vector {
    let length = v.iter().map(|c| c * c).sum::<f64>().sqrt() as f32;
    if length == 0.0 {
        return [1.0, 0.0, 0.0];
    }
    v.map(|c| (c / f64::from(length)) as f32)
}

/// The axes of a frame that looks along `direction` with `up` above it.
/// None if the two are the same. Of two others in line, what rounding
/// leaves decides, so the steps are rounded where Windows does it. They
/// give each orientation of slants-win98se.txt.
fn axes(direction: Vector, up: Vector) -> Option<[Vector; 3]> {
    if direction == up {
        return None;
    }
    let direction = unit(direction.map(f64::from));
    let (d, up) = (direction.map(f64::from), up.map(f64::from));
    let along: f64 = (0..3).map(|i| d[i] * up[i]).sum();
    let up = unit(std::array::from_fn(|i| up[i] - d[i] * along));
    Some([cross(up, direction), up, direction])
}

/// SetOrientation(reference, direction, up). The up vector needn't be
/// square to the direction, and a direction of length 0 counts as the x
/// axis, as does an up vector of which nothing is square to it.
pub(crate) fn set_orientation(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let (base, reference) = match frames(cpu, args) {
        Ok(frames) => frames,
        Err(error) => return Some(error),
    };
    match axes(vector(&args[2..]), vector(&args[5..])) {
        Some(rows) => turn(cpu, base, reference, rows),
        None => Some(BAD_VALUE),
    }
}

/// GetOrientation(reference, direction, up), both of length 1. The frame
/// itself is no reference here.
pub(crate) fn orientation(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let (base, reference) = match frames(cpu, args) {
        Ok(frames) => frames,
        Err(error) => return Some(error),
    };
    if base == reference
        || !cpu.bus.guest_probe(args[2], 12, true)
        || !cpu.bus.guest_probe(args[3], 12, true)
    {
        return Some(BAD_VALUE);
    }
    let m = seen_from(cpu, base, reference)?;
    write_floats(cpu, args[2], &normalize([m[8], m[9], m[10]]));
    write_floats(cpu, args[3], &normalize([m[4], m[5], m[6]]));
    Some(0)
}

/// SetQuaternion(reference, quaternion): SetOrientation with the direction
/// and the up vector of the quaternion's matrix, which differ from its rows
/// for one of another length than 1. Without a quaternion it reports
/// success, and here the frame stays as it is.
pub(crate) fn set_quaternion(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let (base, reference) = match frames(cpu, args) {
        Ok(frames) => frames,
        Err(error) => return Some(error),
    };
    if args[2] == 0 {
        return Some(0);
    }
    if !cpu.bus.guest_probe(args[2], 16, false) {
        return Some(BAD_VALUE);
    }
    let m = rotation(read_quaternion(cpu, args[2])?);
    match axes([m[8], m[9], m[10]], [m[4], m[5], m[6]]) {
        Some(rows) => turn(cpu, base, reference, rows),
        None => Some(BAD_VALUE),
    }
}

/// LookAt(target, reference, constraint): the frame turns to the target,
/// with the axis up that the constraint names: D3DRMCONSTRAIN_Z (0) has
/// the reference's y axis up, D3DRMCONSTRAIN_Y (1) its z axis down, and
/// D3DRMCONSTRAIN_X (2) that to the right. Neither the frame nor the
/// target can be the reference.
pub(crate) fn look_at(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let target = match argument(cpu, args[1]) {
        Ok(target) => target,
        Err(error) => return Some(error),
    };
    let (base, reference) = match frames(cpu, &[args[0], args[2]]) {
        Ok(frames) => frames,
        Err(error) => return Some(error),
    };
    if reference == base || reference == target {
        return Some(BAD_VALUE);
    }
    transform::refresh(cpu, target);
    let at = between(cpu, base, reference)?;
    let to = between(cpu, target, reference)?;
    let direction = sub([to[12], to[13], to[14]], [at[12], at[13], at[14]]);
    let direction = unit(direction.map(f64::from));
    // Another axis is up where the first is in line with the direction, as
    // far as floats can tell (slants-win98se.txt).
    let along = |axis: usize| direction[axis].abs() == 1.0;
    let up = match args[3] {
        0 if !along(1) => [0.0, 1.0, 0.0],
        // The direction x the x axis.
        1 if along(2) => [0.0, direction[2], -direction[1]],
        1 => [0.0, 0.0, -1.0],
        2 if along(2) => [0.0, 1.0, 0.0],
        // The z axis x the direction.
        0 | 2 => [-direction[1], direction[0], 0.0],
        _ => return Some(BAD_VALUE),
    };
    turn(cpu, base, reference, below(direction, up))
}

/// The axes of a frame that LookAt turns to `direction`, of length 1. The
/// right one is square to both vectors, and the up one to that, which near
/// an axis isn't what `axes` gives.
fn below(direction: Vector, up: Vector) -> [Vector; 3] {
    let wide = |v: Vector| v.map(f64::from);
    let cross = |a: [f64; 3], b: [f64; 3]| -> [f64; 3] {
        std::array::from_fn(|i| {
            let (j, k) = ((i + 1) % 3, (i + 2) % 3);
            a[j] * b[k] - a[k] * b[j]
        })
    };
    let d = wide(direction);
    let right = unit(cross(wide(up), d));
    let up = cross(d, wide(right)).map(|c| c as f32);
    [right, up, direction]
}

/// The matrix that turns by `angle` about the axis.
fn about(axis: Vector, angle: f32) -> Matrix {
    let (sin, cos) = (angle * 0.5).sin_cos();
    // A quaternion's matrix turns the other way for rows.
    rotation((cos, scale(normalize(axis), -sin)))
}

/// AddTranslation(combine, x, y, z).
pub(crate) fn add_translation(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let mut m = IDENTITY;
    m[12..15].copy_from_slice(&vector(&args[2..]));
    combine(cpu, args, m)
}

/// AddScale(combine, x, y, z).
pub(crate) fn add_scale(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let mut m = IDENTITY;
    [m[0], m[5], m[10]] = vector(&args[2..]);
    combine(cpu, args, m)
}

/// AddRotation(combine, x, y, z, angle).
pub(crate) fn add_rotation(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let m = about(vector(&args[2..]), float(args[5]));
    combine(cpu, args, m)
}

fn combine(cpu: &mut Cpu, args: &[u32], m: Matrix) -> Option<u32> {
    let Some((_, base)) = object(cpu, args[0]) else {
        return Some(BAD_VALUE);
    };
    transform::combine(cpu, base, args[1], m)
}

/// How a frame moves with each Move, in its parent's space.
#[derive(Clone, Debug)]
pub(in crate::win32::d3drm) struct Motion {
    velocity: Vector,
    /// As the program gave it, until the frame's place is worked out again
    /// (`settle`).
    axis: Vector,
    angle: f32,
    /// The velocity was set while the frame had no parent. Move doesn't
    /// go by it then, though the frames below move along with it as far as
    /// GetVelocity is concerned.
    rests: bool,
}

impl Default for Motion {
    fn default() -> Self {
        Motion {
            velocity: [0.0; 3],
            axis: [0.0, 1.0, 0.0],
            angle: 0.0,
            rests: false,
        }
    }
}

crate::state_fields!(Motion {
    velocity,
    axis,
    angle,
    rests
});

fn motion_of(cpu: &mut Cpu, base: u32) -> Motion {
    scene::with(cpu, base, |frame| frame.motion.0.clone())
}

/// A rotation's axis gets the length 1 when the frame's place is worked
/// out again after a change.
pub(super) fn settle(cpu: &mut Cpu, base: u32) {
    scene::with(cpu, base, |frame| {
        frame.motion.axis = normalize(frame.motion.axis);
    });
}

/// A frame's place as it was last worked out, which one that moved since
/// has left (corners-win98se.txt, "motion after change"). Motion goes by
/// it, but for Move.
fn last_place(cpu: &mut Cpu, base: u32) -> Matrix {
    match base {
        0 => IDENTITY,
        _ => scene::place(cpu, base).unwrap_or(IDENTITY),
    }
}

/// What the turning of the frame above adds to the velocity of one off its
/// axis. Windows takes that axis as it is kept, in the space of the frame
/// above that, for one in the parent's own space.
fn swing(cpu: &mut Cpu, base: u32, above: u32) -> Option<Vector> {
    if above == 0 {
        return Some([0.0; 3]);
    }
    let motion = motion_of(cpu, above);
    let m = transform::local(cpu, base)?;
    let turn = scale(normalize(motion.axis), motion.angle);
    Some(cross(turn, [m[12], m[13], m[14]]))
}

/// A frame's velocity in the scene, where the frames above it take it
/// along: with their turns too (`swing`), if `whole`.
fn speed(cpu: &mut Cpu, mut base: u32, whole: bool) -> Option<Vector> {
    let mut sum = [0.0; 3];
    let mut seen = std::collections::HashSet::new();
    while base != 0 && seen.insert(base) {
        let above = parent(cpu, base);
        let mut v = motion_of(cpu, base).velocity;
        if whole {
            v = add(v, swing(cpu, base, above)?);
        }
        sum = add(sum, turned(v, &last_place(cpu, above)));
        base = above;
    }
    Some(sum)
}

/// SetVelocity(reference, x, y, z, with rotation): the velocity is that
/// beside the reference, which can be moving itself, as can the parent.
pub(crate) fn set_velocity(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let (base, reference) = match frames(cpu, args) {
        Ok(frames) => frames,
        Err(error) => return Some(error),
    };
    let above = parent(cpu, base);
    let whole = args[5] != 0;
    let mut v = vector(&args[2..]);
    if reference != above {
        let there = turned(v, &place(cpu, reference)?);
        let there = add(there, speed(cpu, reference, whole)?);
        let own = sub(there, speed(cpu, above, whole)?);
        v = turned(own, &inverse(place(cpu, above)?).unwrap_or(IDENTITY));
    }
    if whole {
        v = sub(v, swing(cpu, base, above)?);
    }
    scene::with(cpu, base, |frame| {
        frame.motion.velocity = v;
        frame.motion.rests = above == 0;
    });
    Some(0)
}

/// SetRotation(reference, x, y, z, angle).
pub(crate) fn set_rotation(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let (base, reference) = match frames(cpu, args) {
        Ok(frames) => frames,
        Err(error) => return Some(error),
    };
    let above = parent(cpu, base);
    let way = between(cpu, reference, above)?;
    let axis = turned(vector(&args[2..]), &way);
    scene::with(cpu, base, |frame| {
        (frame.motion.axis, frame.motion.angle) = (axis, float(args[5]));
    });
    Some(0)
}

/// The frame moves on through the scene as before when it goes from under
/// one frame to under another, or to none (0). The turn's axis stays as it
/// is kept in the second case.
///
/// The logs have no parent that moves itself. That its motion counts here,
/// as for SetVelocity, is a choice.
pub(super) fn keep_motion(cpu: &mut Cpu, base: u32, to: u32) -> Option<()> {
    let motion = motion_of(cpu, base);
    let from = parent(cpu, base);
    let mut next = motion.clone();
    let own = sub(speed(cpu, base, false)?, speed(cpu, to, false)?);
    let back = inverse(place(cpu, to)?).unwrap_or(IDENTITY);
    next.velocity = turned(own, &back);
    if to != 0 {
        next.axis = turned(turned(motion.axis, &place(cpu, from)?), &back);
        next.rests = false;
    }
    scene::with(cpu, base, |frame| *frame.motion = next);
    Some(())
}

/// GetVelocity(reference, velocity, with rotation). It brings the place of
/// a reference other than the parent up to date, but not that of the frame.
pub(crate) fn velocity(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let (base, reference) = match asked(cpu, args) {
        Ok(frames) => frames,
        Err(error) => return Some(error),
    };
    let above = parent(cpu, base);
    if reference != 0 && reference != above {
        transform::refresh(cpu, reference);
    }
    let whole = args[3] != 0;
    let v = if reference == base {
        [0.0; 3]
    } else if reference == above {
        let v = motion_of(cpu, base).velocity;
        match whole {
            true => add(v, swing(cpu, base, above)?),
            false => v,
        }
    } else {
        let own = speed(cpu, base, whole)?;
        let apart = sub(own, speed(cpu, reference, whole)?);
        let back = inverse(place(cpu, reference)?);
        turned(apart, &back.unwrap_or(IDENTITY))
    };
    write_floats(cpu, args[2], &v);
    Some(0)
}

/// GetRotation(reference, axis, angle). It reads the axis before it brings
/// the frame's place up to date (`settle`).
pub(crate) fn rotation_of(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    if !cpu.bus.guest_probe(args[3], 4, true) {
        return Some(BAD_VALUE);
    }
    let (base, reference) = match asked(cpu, args) {
        Ok(frames) => frames,
        Err(error) => return Some(error),
    };
    let motion = motion_of(cpu, base);
    for frame in [base, reference] {
        if frame != 0 {
            transform::refresh(cpu, frame);
        }
    }
    let above = parent(cpu, base);
    let axis = turned(motion.axis, &between(cpu, above, reference)?);
    write_floats(cpu, args[2], &axis);
    write_floats(cpu, args[3], &[motion.angle]);
    Some(0)
}

/// The frame whose motion a call reads and the reference, with nothing
/// brought up to date yet, once the vector can be written.
fn asked(cpu: &mut Cpu, args: &[u32]) -> Result<(u32, u32), u32> {
    let Some((_, base)) = object(cpu, args[0]) else {
        return Err(BAD_VALUE);
    };
    let reference = match args[1] {
        0 => 0,
        at => argument(cpu, at)?,
    };
    match cpu.bus.guest_probe(args[2], 12, true) {
        true => Ok((base, reference)),
        false => Err(BAD_VALUE),
    }
}

/// Move(delta): the frame and all under it move on by so many steps. A
/// turn doesn't move the frame's own origin.
pub(crate) fn step(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let Some((_, base)) = object(cpu, args[0]) else {
        return Some(BAD_VALUE);
    };
    let delta = float(args[1]);
    // Every matrix is worked out before one changes, as the call runs
    // again after a missing page.
    let mut next = Vec::new();
    let mut under = vec![base];
    let mut seen = std::collections::HashSet::new();
    while let Some(node) = under.pop() {
        if !seen.insert(node) {
            continue;
        }
        under.extend(children(cpu, node));
        let mut motion = motion_of(cpu, node);
        if motion.rests {
            motion.velocity = [0.0; 3];
        }
        if motion.angle == 0.0 && motion.velocity == [0.0; 3] {
            continue;
        }
        transform::refresh(cpu, node);
        let mut m = transform::local(cpu, node)?;
        let at = [m[12], m[13], m[14]];
        if motion.angle != 0.0 {
            m = product(m, about(motion.axis, motion.angle * delta));
        }
        m[12..15].copy_from_slice(&add(at, scale(motion.velocity, delta)));
        next.push((node, m));
    }
    if !next.iter().all(|&(node, _)| transform::prepare(cpu, node)) {
        return Some(com::E_OUTOFMEMORY);
    }
    if cpu.bus.guest_faulted() {
        return None;
    }
    for (node, m) in next {
        transform::set(cpu, node, &m)?;
    }
    Some(0)
}

/// Frame3's TransformVectors(reference, count, to, from) and
/// InverseTransformVectors: points from the frame's space to the
/// reference's, and back. The frame itself is no reference here.
pub(crate) fn points<const BACK: bool>(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let (base, reference) = match frames(cpu, args) {
        Ok(frames) => frames,
        Err(error) => return Some(error),
    };
    if base == reference {
        return Some(BAD_VALUE);
    }
    let (count, to, from) = (args[2], args[3], args[4]);
    // Without points to read it reports success, and here it writes none.
    if count == 0 || from == 0 && cpu.bus.guest_probe(to, 12, true) {
        return Some(0);
    }
    let Some(size) = count.checked_mul(12).filter(|&size| size < 1 << 28) else {
        return Some(BAD_VALUE);
    };
    if !cpu.bus.guest_probe(from, size as usize, false)
        || !cpu.bus.guest_probe(to, size as usize, true)
    {
        return Some(BAD_VALUE);
    }
    let from_base = seen_from(cpu, base, reference)?;
    let way = match BACK {
        true => inverse(from_base).unwrap_or(IDENTITY),
        false => from_base,
    };
    for i in 0..count {
        let v = read_floats(cpu, from.wrapping_add(12 * i))?;
        write_floats(cpu, to.wrapping_add(12 * i), &moved(v, &way));
    }
    Some(0)
}

#[cfg(test)]
mod tests {
    use super::{axes, below, unit};

    // Windows 98 SE, fixtures/probe-d3drm-places/slants-win98se.txt. An up
    // vector in line with the direction only fails if it is the same one.
    // Of another, the rounding that is left decides.
    #[test]
    fn an_up_vector_in_line_with_the_direction_gives_windows_axes() {
        let slope = [1.0, 2.0, 3.0];
        assert_eq!(axes(slope, slope), None);
        let left = [0.1883, 0.3766, 0.907];
        let cases = [
            ([0.0, 1.0, 0.0], [0.0, 2.0, 0.0], [1.0, 0.0, 0.0]),
            (slope, [2.0, 4.0, 6.0], left),
            (slope, [-1.0, -2.0, -3.0], left.map(|v: f32| -v)),
            ([3.0, 4.0, 0.0], [6.0, 8.0, 0.0], [-0.7761, -0.6306, 0.0]),
        ];
        for (direction, up, expected) in cases {
            let [_, got, _] = axes(direction, up).expect("axes");
            let near = |i: usize| (got[i] - expected[i]).abs() < 1e-3;
            assert!((0..3).all(near), "{direction:?}, {up:?}: {got:?}");
        }
    }

    // corners-win98se.txt: the quaternion (1, 1, 1, 1), whose matrix has the
    // rows (4, -3, 0) and (0, 4, -3) for up and the direction.
    #[test]
    fn a_long_quaternions_matrix_gives_axes_of_length_one() {
        let rows = axes([0.0, 4.0, -3.0], [4.0, -3.0, 0.0]).expect("axes");
        let expected = [
            [0.4104, 0.5472, 0.7295],
            [0.9119, -0.2462, -0.3283],
            [0.0, 0.8, -0.6],
        ];
        for (got, expected) in rows.iter().zip(&expected) {
            let near = |i: usize| (got[i] - expected[i]).abs() < 1e-3;
            assert!((0..3).all(near), "{rows:?}");
        }
    }

    // From slants-win98se.txt: a target at (0, 5, 0.01), and y up. The up axis is
    // square to the direction, where `axes` is off by 3e-5.
    #[test]
    fn a_look_beside_the_axis_up_stays_square() {
        let [right, up, _] = below(unit([0.0, 5.0, 0.01]), [0.0, 1.0, 0.0]);
        let expected = [0.0, 0.002, -0.999_998];
        assert!((0..3).all(|i| (up[i] - expected[i]).abs() < 1e-6), "{up:?}");
        assert_eq!(right, [1.0, 0.0, 0.0]);
    }
}
