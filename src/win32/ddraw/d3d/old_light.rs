//! The lighting of the devices before Direct3D 7, as Windows 98 SE does it
//! (fixtures/probe-d3d-old-lights). A normal is taken as it is in the
//! object's space, so a world matrix that scales leaves it its length. The
//! lights are of two kinds, by the structure SetLight was given:
//!
//! - Direct3D 3's D3DLIGHT is taken into the object's space: its place
//!   with the world matrix's inverse, and its direction with the
//!   transpose. It has no range. With d the distance in that space, it
//!   fades by `1 / (a0 + a1 * d + a2 * d * d)`, or not at all where that
//!   sum is 1 or less. A spot fades evenly from its inner angle to its
//!   outer one, whatever its falloff. Its highlight is of one half-way
//!   vector for the whole object, made of the ways from the object's
//!   origin to the light and to the eye, and that of a point or spot light
//!   is divided by d. A type that isn't one of the other three's is a point
//!   light. An object that the world matrix flattens gets light from a
//!   directional one only.
//! - Direct3D 5's D3DLIGHT2 shines on the vertex where it is in the world,
//!   and the ways to the light and the eye are turned back by the world
//!   matrix's rows, brought to a length of 1. With n the share of its range
//!   left, `(range - d) / range`, it fades by `a0 + a1 * n + a2 * n * n`,
//!   which takes light away where it is below 0. A range of 0 leaves it no
//!   light. Its highlight has a half-way vector for each vertex.
//!
//! The eye's place comes from the transpose of the matrix to camera space,
//! where the inverse would be right for one that scales too.

use super::pipeline::{
    LIGHT_DIRECTIONAL, LIGHT_PARALLELPOINT, LIGHT_SPOT, Law, Light, Lighting, Matrix, multiply,
};
use crate::toadforce::raster::geometry::{dot, length, normal_matrix, normalize, times};
use crate::toadforce::raster::math;

/// A light: a D3DLIGHT in the object's space, a D3DLIGHT2 in the world but
/// for its axis.
#[derive(Clone, Copy, Debug)]
struct Lamp {
    law: Law,
    kind: u32,
    diffuse: [f32; 4],
    specular: [f32; 4],
    position: [f32; 3],
    /// The way it points, in the object's space, of length 1.
    axis: [f32; 3],
    /// The way to it from the object's origin, or against its direction,
    /// there.
    from_origin: [f32; 3],
    range: f32,
    attenuation: [f32; 3],
    falloff: f32,
    /// The cosines of half a spot's inner and outer angles.
    inner: f32,
    outer: f32,
    /// A D3DLIGHT's half-way vector for the whole object.
    half: [f32; 3],
}

/// The lights of a draw, in its object's space.
#[derive(Clone, Debug)]
pub struct Lamps {
    lamps: Vec<Lamp>,
    /// The eye in the world, for the D3DLIGHT2s.
    eye: [f32; 3],
    world: Matrix,
    /// The rows of `world` with a length of 1, which turn a vector of the
    /// world back.
    turn: [[f32; 3]; 3],
    power: f32,
    specular: bool,
}

/// A point of the space `m` leads to, in the space it leads from.
fn back(p: [f32; 3], m: &Matrix, inverse: &[[f32; 3]; 3]) -> [f32; 3] {
    let from = [p[0] - m[12], p[1] - m[13], p[2] - m[14]];
    std::array::from_fn(|i| dot(from, inverse[i]))
}

fn sub(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    std::array::from_fn(|i| a[i] - b[i])
}

fn sum(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    std::array::from_fn(|i| a[i] + b[i])
}

/// The rows of `m`'s upper left three by three.
fn rows(m: &Matrix) -> [[f32; 3]; 3] {
    [0, 4, 8].map(|r| [m[r], m[r + 1], m[r + 2]])
}

/// The eye's place in the space `m` leads to camera space from, by its
/// transpose.
fn eye_by(m: &Matrix) -> [f32; 3] {
    rows(m).map(|row| -dot(row, [m[12], m[13], m[14]]))
}

impl Lamps {
    /// The lights of `l` for an object placed by `world`, seen by `view`.
    pub fn of(l: &Lighting, world: &Matrix, view: &Matrix) -> Lamps {
        // The rows of the inverse's transpose, so that a dot product with
        // one is a step back through the matrix.
        let inverse = normal_matrix(world);
        let flat = inverse == [[0.0; 3]; 3];
        let turn = rows(world).map(normalize);
        let eye = eye_by(view);
        // Only its way from the object's origin counts.
        let eye_there = normalize(eye_by(&multiply(world, view)));
        let origin = [world[12], world[13], world[14]];
        let lights = l.lights.iter();
        let lamps = lights
            .filter(|light| {
                !flat || light.law != Law::Light1 || light.kind == LIGHT_DIRECTIONAL
            })
            .map(|light| {
                let first = light.law == Law::Light1;
                let (position, axis) = if first {
                    let axis = rows(world).map(|row| dot(light.direction, row));
                    (back(light.position, world, &inverse), axis)
                } else {
                    let axis = turn.map(|row| dot(light.direction, row));
                    (light.position, axis)
                };
                let axis = normalize(axis);
                let from_origin = match light.kind {
                    LIGHT_DIRECTIONAL => axis.map(|c| -c),
                    _ if first => normalize(position),
                    _ => {
                        let way = sub(position, origin);
                        normalize(turn.map(|row| dot(way, row)))
                    }
                };
                Lamp {
                    law: light.law,
                    kind: light.kind,
                    diffuse: light.diffuse,
                    specular: light.specular,
                    position,
                    axis,
                    from_origin,
                    range: light.range,
                    attenuation: light.attenuation,
                    falloff: if first { 1.0 } else { light.falloff },
                    inner: math::cos(light.theta / 2.0),
                    outer: math::cos(light.phi / 2.0),
                    half: normalize(sum(from_origin, eye_there)),
                }
            });
        Lamps {
            lamps: lamps.collect(),
            eye,
            world: *world,
            turn,
            power: l.material.power,
            specular: l.specular,
        }
    }

    /// The light and the highlights that a vertex at `p` with the normal
    /// `n`, both in the object's space, gets.
    pub fn light(&self, p: [f32; 3], n: [f32; 3]) -> ([f32; 3], [f32; 3]) {
        let mut lit = [0.0f32; 3];
        let mut shine = [0.0f32; 3];
        let moved = times(p, &rows(&self.world));
        let there: [f32; 3] = std::array::from_fn(|i| moved[i] + self.world[12 + i]);
        let turned = |way: [f32; 3]| self.turn.map(|row| dot(way, row));
        for lamp in &self.lamps {
            // The way to the light, what the distance leaves of it, and
            // what a D3DLIGHT's highlight is divided by.
            let (to, reach, far) = match lamp.kind {
                LIGHT_DIRECTIONAL | LIGHT_PARALLELPOINT => (lamp.from_origin, 1.0, 1.0),
                _ => {
                    let to = if lamp.law == Law::Light1 {
                        sub(lamp.position, p)
                    } else {
                        turned(sub(lamp.position, there))
                    };
                    let d = length(to);
                    let [a0, a1, a2] = lamp.attenuation;
                    let reach = if lamp.law == Law::Light1 {
                        let under = a0 + a1 * d + a2 * d * d;
                        if under > 1.0 { 1.0 / under } else { 1.0 }
                    } else {
                        // All of an infinite range is left.
                        let left = 1.0 - d / lamp.range;
                        if left.is_nan() || left <= 0.0 {
                            continue;
                        }
                        a0 + a1 * left + a2 * left * left
                    };
                    (normalize(to), reach, d)
                }
            };
            let cone = if lamp.kind == LIGHT_SPOT {
                let rho = -dot(to, lamp.axis);
                if rho <= lamp.outer {
                    0.0
                } else if rho > lamp.inner || lamp.inner <= lamp.outer {
                    1.0
                } else {
                    let share = (rho - lamp.outer) / (lamp.inner - lamp.outer);
                    math::pow_unit(share, lamp.falloff)
                }
            } else {
                1.0
            };
            let factor = reach * cone;
            let facing = dot(n, to);
            if factor == 0.0 || factor.is_nan() || facing.is_nan() || facing <= 0.0 {
                continue;
            }
            let factor = factor.clamp(-math::POW_MAX, math::POW_MAX);
            for (sum, c) in lit.iter_mut().zip(lamp.diffuse) {
                *sum += c * facing * factor;
            }
            if !self.specular {
                continue;
            }
            let (half, share) = if lamp.law == Law::Light1 {
                (lamp.half, factor / far)
            } else {
                let eye = normalize(turned(sub(self.eye, there)));
                (normalize(sum(to, eye)), factor)
            };
            let glint = dot(n, half);
            if glint > 0.0 && share.is_finite() {
                let bright = math::pow_unit(glint, self.power) * share;
                for (sum, c) in shine.iter_mut().zip(lamp.specular) {
                    *sum += c * bright;
                }
            }
        }
        (lit, shine)
    }
}

/// `lights` as Direct3D 7 would have them, where they light an object
/// placed by `world` and seen by `view` the same, so that a card can light
/// it: None where the two differ. A D3DLIGHT's highlights differ. It gives
/// None for a draw that shows no highlights too, since the answer goes by
/// nothing that two passes over one surface can differ in, such as the
/// material: both then go the same way (`Setup::own_lights`).
pub fn as_seven(lights: &[Light], world: &Matrix, view: &Matrix) -> Option<Vec<Light>> {
    // A light without a colour, which has no highlights either, adds
    // nothing.
    let mut shining = lights
        .iter()
        .filter(|light| light.diffuse[..3] != [0.0; 3])
        .peekable();
    if shining.peek().is_none() {
        return Some(Vec::new());
    }
    // A matrix that turns and moves only keeps lengths and angles.
    let rigid = |m: &Matrix| {
        let row = |r: usize| [m[r * 4], m[r * 4 + 1], m[r * 4 + 2]];
        (0..3).all(|i| (0..=i).all(|j| (dot(row(i), row(j)) - (i == j) as u32 as f32).abs() < 1e-3))
    };
    if !rigid(world) || !rigid(view) {
        return None;
    }
    shining
        .map(|light| {
            let mut seven = Light {
                law: Law::Light7,
                ..*light
            };
            match (light.law, light.kind) {
                (Law::Light7, _) => {}
                (Law::Light1, _) => return None,
                // They have no range. What is there needn't be a number,
                // which a card doesn't take.
                (Law::Light2, LIGHT_DIRECTIONAL | LIGHT_PARALLELPOINT) => seven.range = f32::MAX,
                (Law::Light2, _) => {
                    let [a0, a1, a2] = light.attenuation;
                    let even = a0 > 0.0 && a1 == 0.0 && a2 == 0.0;
                    // SetLight takes no such range. The two would light by it
                    // in ways of their own.
                    if !even || light.range < 0.0 || light.range.is_nan() {
                        return None;
                    }
                    seven.range = light.range.min(f32::MAX);
                    seven.attenuation = [1.0 / a0, 0.0, 0.0];
                }
            }
            Some(seven)
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::super::light;
    use super::super::pipeline::{
        FVF_NORMAL, FVF_XYZ, IDENTITY, LIGHT_POINT, Layout, Material, Setup, Vertex, color, process,
    };
    use super::*;

    const WORLDS: [Matrix; 4] = [
        IDENTITY,
        [
            1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 3.0, 1.0, 2.0, 1.0,
        ],
        [
            0.8, 0.0, 0.6, 0.0, 0.0, 1.0, 0.0, 0.0, -0.6, 0.0, 0.8, 0.0, 0.0, 0.0, 4.0, 1.0,
        ],
        [
            2.0, 0.0, 0.0, 0.0, 0.0, 2.0, 0.0, 0.0, 0.0, 0.0, 2.0, 0.0, 0.0, 0.0, 4.0, 1.0,
        ],
    ];

    /// The numbers in `text`, whatever is between them.
    fn numbers(text: &str) -> Vec<f32> {
        text.split([' ', ',', ':'])
            .filter_map(|w| w.parse().ok())
            .collect()
    }

    /// The pipeline lights as Windows 98 SE does in the probe's lines of
    /// lights: D3DLIGHT's and D3DLIGHT2's of every type, attenuation and
    /// range, on objects that are moved, turned and scaled, with those
    /// that go the way of Direct3D 7's lights (`as_seven`) among them.
    /// SetLight refuses those it did there, which leaves the light before.
    /// Without highlights the diffuse colours stay the same.
    #[test]
    fn old_lights_light_as_windows_98_does() {
        let results = include_str!(
            "../../../../fixtures/probe-d3d-old-lights/results-voodoo3-win98se-86box.txt"
        );
        let (mut checked, mut refused, mut sevens) = (0, 0, 0);
        let mut before = Light::default();
        for line in results.lines() {
            let line = line.trim();
            let (word, rest) = line.split_once(' ').unwrap_or((line, ""));
            // The second round has tests of its own.
            let second = [
                "view", "tilted,", "facing,", "lights", "cone,", "under,", "set", "version",
            ];
            if second.contains(&word) {
                continue;
            }
            let (what, colours) = match rest.split_once(": ") {
                Some(two) if line.contains("D3DLIGHT") && line.contains(" type ") => two,
                _ => continue,
            };
            let n = numbers(what);
            let old = !line.contains("D3DLIGHT2 ");
            let base = Light {
                kind: n[0] as u32,
                law: if old { Law::Light1 } else { Law::Light2 },
                attenuation: [1.0, 0.0, 0.0],
                range: 1000.0,
                theta: 3.0,
                phi: 3.1,
                direction: [-0.6, 0.0, 0.8],
                ..Light::default()
            };
            let three = |i: usize| [n[i], n[i + 1], n[i + 2]];
            let away = [0.0, 0.0, -1.0];
            let places = [[0.0, 0.0, 0.0], [2.0, 0.0, 0.0], [0.0, 2.0, 3.0]];
            let mut world = 3;
            let mut vertices: Vec<([f32; 3], [f32; 3])> = Vec::new();
            let (light, strength, power) = match word {
                "way" => {
                    world = n[1] as usize;
                    let s = 0.866025;
                    for p in places {
                        for n in [away, [0.5, 0.0, -s], [0.0, 0.5, -s], [-0.5, 0.0, -s]] {
                            vertices.push((p, n));
                        }
                    }
                    let light = Light {
                        position: three(2),
                        direction: three(5),
                        ..base
                    };
                    (light, 1.0, 3.0)
                }
                "scaled" => {
                    vertices.extend(places.map(|p| (p, away)));
                    let light = Light {
                        position: three(1),
                        attenuation: three(4),
                        range: n[7],
                        ..base
                    };
                    (light, 1.0, 3.0)
                }
                _ => {
                    world = 0;
                    for p in [
                        [0.0, 0.0, 0.5],
                        [1.0, 1.0, 0.5],
                        [-1.0, 0.5, 0.5],
                        [0.0, 0.0, 5.5],
                        [3.0, 0.0, 15.5],
                    ] {
                        vertices.push((p, away));
                        vertices.push((p, [0.173648, 0.0, -0.984808]));
                    }
                    let light = Light {
                        position: [0.0, 0.0, -4.5],
                        direction: [0.0, 0.0, 1.0],
                        attenuation: three(1),
                        range: n[4],
                        falloff: 1.0,
                        theta: 0.5,
                        phi: 1.0,
                        ..base
                    };
                    (light, 0.9, 5.0)
                }
            };
            // What SetLight gave, which the lines of the scaled object leave
            // out: they start with what ProcessVertices gave.
            let taken = !colours.starts_with("80070057 ");
            let size = if old { 76 } else { 80 };
            assert_eq!(light::takes(size, light.kind, light.range), taken, "{line}");
            let light = if taken { light } else { before };
            refused += !taken as u32;
            before = light;
            let grey = [strength; 4];
            let lights = vec![Light {
                diffuse: grey,
                specular: grey,
                ..light
            }];
            let (lights, own) = match as_seven(&lights, &WORLDS[world], &IDENTITY) {
                Some(lights) => (lights, false),
                None => (lights, true),
            };
            sevens += !own as u32;
            let lit = |specular: bool| Setup {
                world: WORLDS[world],
                lighting: Some(Lighting {
                    lights: lights.clone(),
                    material: Material {
                        diffuse: grey,
                        specular: grey,
                        power,
                        ..Material::default()
                    },
                    specular,
                    local_viewer: true,
                    old: own,
                    ..Lighting::default()
                }),
                ..Setup::default()
            };
            let input: Vec<Vertex> = vertices
                .iter()
                .map(|(p, n)| Vertex {
                    position: [p[0], p[1], p[2], 1.0],
                    normal: *n,
                    ..Vertex::default()
                })
                .collect();
            let layout = Layout::of(FVF_XYZ | FVF_NORMAL).unwrap();
            let pairs: Vec<&str> = colours.split(' ').filter(|w| w.contains('/')).collect();
            assert_eq!(pairs.len(), input.len(), "{line}");
            let check = |i: usize, got: [f32; 4], want: &str| {
                let got = (color(got) & 0xFF) as i32;
                let want = i32::from_str_radix(want, 16).unwrap();
                assert!((got - want).abs() <= 1, "vertex {i} {got:02X}: {line}");
            };
            let shiny = process(&lit(true), &input, &layout);
            let dull = process(&lit(false), &input, &layout);
            for (i, (shiny, dull)) in shiny.iter().zip(&dull).enumerate() {
                let (diffuse, specular) = pairs[i].split_once('/').unwrap();
                check(i, shiny.diffuse, diffuse);
                check(i, dull.diffuse, diffuse);
                check(i, dull.specular, "00");
                // At the eye, where nothing is seen, a point or spot light
                // of D3DLIGHT2 gives no highlight. The emulator gives one
                // there.
                let at_eye = world == 0 && vertices[i].0 == [0.0; 3];
                if !(at_eye && !old && matches!(light.kind, LIGHT_POINT | LIGHT_SPOT)) {
                    check(i, shiny.specular, specular);
                }
            }
            checked += 1;
        }
        assert_eq!((checked, refused), (760, 20));
        assert!(sevens > 0);
    }

    /// Normals of other lengths than 1 light by as much more, and the
    /// cosine of a highlight stops at 1, in the lines whose normals turn
    /// away from the light ("directional" and "point").
    #[test]
    fn a_normals_length_counts_as_on_windows_98() {
        let results = include_str!(
            "../../../../fixtures/probe-d3d-old-lights/results-voodoo3-win98se-86box.txt"
        );
        let mut checked = 0;
        for line in results.lines() {
            if !(line.starts_with("  directional ") || line.starts_with("  point")) {
                continue;
            }
            let (what, colours) = line.split_once(": ").unwrap();
            let after = |word: &str| -> f32 {
                let rest = what.split_once(word).unwrap().1.trim_start();
                rest.split(',').next().unwrap().parse().unwrap()
            };
            let grey = [0.5; 4];
            let light = Light {
                law: if what.contains("D3DLIGHT2") {
                    Law::Light2
                } else {
                    Law::Light1
                },
                diffuse: grey,
                specular: grey,
                attenuation: [1.0, 0.0, 0.0],
                ..Light::default()
            };
            let light = if what.contains("point") {
                Light {
                    kind: LIGHT_POINT,
                    position: [0.0, 0.0, -9.5],
                    range: after("range"),
                    ..light
                }
            } else {
                Light {
                    kind: LIGHT_DIRECTIONAL,
                    direction: [0.0, 0.0, 1.0],
                    ..light
                }
            };
            let length = after("length");
            let setup = Setup {
                lighting: Some(Lighting {
                    lights: vec![light],
                    material: Material {
                        diffuse: grey,
                        specular: grey,
                        power: after("power"),
                        ..Material::default()
                    },
                    specular: true,
                    local_viewer: true,
                    old: true,
                    ..Lighting::default()
                }),
                ..Setup::default()
            };
            let layout = Layout::of(FVF_XYZ | FVF_NORMAL).unwrap();
            let (colours, _) = colours.split_once(" | drawn").unwrap();
            for entry in colours.split(" | ").skip(1) {
                let words: Vec<&str> = entry.split(' ').collect();
                let angle = words[0].parse::<f32>().unwrap().to_radians();
                let vertex = Vertex {
                    position: [0.0, 0.0, 0.5, 1.0],
                    normal: [angle.sin() * length, 0.0, -angle.cos() * length],
                    ..Vertex::default()
                };
                let out = process(&setup, &[vertex], &layout);
                for (got, want) in [(out[0].diffuse, words[1]), (out[0].specular, words[2])] {
                    let got = color(got) & 0xFF;
                    let want = u32::from_str_radix(want, 16).unwrap() & 0xFF;
                    assert!(got.abs_diff(want) <= 1, "{angle} {got:02X}: {line}");
                }
                checked += 1;
            }
        }
        assert_eq!(checked, 84 * 11);
    }

    /// SetLight takes what it does there in the lines of the second round
    /// that try structures, types and ranges ("set").
    #[test]
    fn set_light_takes_what_windows_98_takes() {
        let results = include_str!(
            "../../../../fixtures/probe-d3d-old-lights/results-voodoo3-win98se-86box.txt"
        );
        let mut taken = [0; 2];
        for line in results.lines().filter(|l| l.starts_with("  set ")) {
            let (what, result) = line.split_once(": ").unwrap();
            let n = numbers(what);
            // SetLight itself looks at the size.
            if ![76.0, 80.0].contains(&n[0]) {
                continue;
            }
            let takes = light::takes(n[0] as u32, n[1] as u32, n[2]);
            assert_eq!(takes, result.starts_with("00000000,"), "{line}");
            taken[takes as usize] += 1;
        }
        assert_eq!(taken, [15, 16]);
    }

    /// A light at 0, 0, -5.
    fn lamp(law: Law, kind: u32) -> Light {
        Light {
            kind,
            law,
            diffuse: [1.0; 4],
            specular: [1.0; 4],
            position: [0.0, 0.0, -5.0],
            direction: [0.0, 0.0, 1.0],
            attenuation: [1.0, 0.0, 0.0],
            range: 100.0,
            ..Light::default()
        }
    }

    /// An object that its world matrix flattens gets no light of a D3DLIGHT
    /// that shines from a place, which can't be told in the object's space.
    /// It gets a directional one's, and a D3DLIGHT2's ("view 0, world 4").
    #[test]
    fn a_flattened_object_gets_no_light_of_a_d3dlight_with_a_place() {
        let lit_by = |law: Law, kind: u32, world: &Matrix| {
            let l = Lighting {
                lights: vec![lamp(law, kind)],
                ..Lighting::default()
            };
            Lamps::of(&l, world, &IDENTITY).light([0.0, 0.0, 1.0], [0.0, 0.0, -1.0])
        };
        let lit = |law: Law, world: &Matrix| lit_by(law, LIGHT_POINT, world);
        let mut flat = IDENTITY;
        flat[5] = 0.0;
        assert_eq!(lit(Law::Light1, &flat).0, [0.0; 3]);
        assert_eq!(lit_by(Law::Light1, LIGHT_DIRECTIONAL, &flat).0, [1.0; 3]);
        assert_eq!(lit(Law::Light1, &IDENTITY).0, [1.0; 3]);
        assert_eq!(lit(Law::Light2, &flat).0, [1.0; 3]);
    }

    /// The same for the probe's second round: cameras that turn, move and
    /// scale, objects that are stretched and flattened ("view", "tilted"),
    /// normals that turn away from the light but not from the half-way
    /// vector ("facing"), and up to three lights of both structures with an
    /// ambient light and a material that glows ("lights"). Then narrow
    /// cones of several falloffs ("cone"), and attenuations that give less
    /// than 0, over an ambient light ("under").
    #[test]
    fn old_lights_light_through_cameras_and_together_as_windows_98_does() {
        let results = include_str!(
            "../../../../fixtures/probe-d3d-old-lights/results-voodoo3-win98se-86box.txt"
        );
        let turned = [
            0.8, 0.0, 0.6, 0.0, 0.0, 1.0, 0.0, 0.0, -0.6, 0.0, 0.8, 0.0, 1.0, -2.0, 6.0, 1.0,
        ];
        let views = [IDENTITY, turned, WORLDS[3]];
        let stretched = |y: f32| {
            let mut m = IDENTITY;
            (m[5], m[14]) = (y, 4.0);
            m
        };
        let worlds = [
            IDENTITY,
            WORLDS[2],
            WORLDS[3],
            stretched(2.0),
            stretched(0.0),
        ];
        let s = 0.866025;
        let mut figure = Vec::new();
        for p in [[0.0, 0.0, 0.0], [2.0, 0.0, 0.0], [0.0, 2.0, 3.0]] {
            for n in [
                [0.0, 0.0, -1.0],
                [0.5, 0.0, -s],
                [0.0, 0.5, -s],
                [-0.5, 0.0, -s],
            ] {
                figure.push((p, n));
            }
        }
        let side: Vec<_> = [0.2f32, 0.05, 0.0, -0.05, -0.1, -0.3, -0.6]
            .map(|c| ([0.0; 3], [c, 0.0, -(1.0 - c * c).sqrt()]))
            .to_vec();
        let grid: Vec<_> = (0..12)
            .map(|i| ((i % 4 * 2 - 3) as f32, (i / 4 * 2 - 2) as f32))
            .map(|(x, y)| ([x, y, 0.0], [0.0, 0.0, -1.0]))
            .collect();
        let base = Light {
            attenuation: [1.0, 0.0, 0.0],
            range: 1000.0,
            theta: 3.0,
            phi: 3.1,
            direction: [0.0, 0.0, 1.0],
            ..Light::default()
        };
        let law = |second: bool| if second { Law::Light2 } else { Law::Light1 };
        let coloured = |c: [f32; 3], light: Light| Light {
            diffuse: [c[0], c[1], c[2], 0.0],
            specular: [c[0], c[1], c[2], 0.0],
            ..light
        };
        let mut checked = [0; 6];
        for line in results.lines() {
            let line = line.trim();
            let Some((what, colours)) = line.split_once(": ") else {
                continue;
            };
            let n = numbers(what);
            let (mut world, mut view) = (IDENTITY, IDENTITY);
            let mut vertices = &figure;
            let mut material = Material {
                diffuse: [1.0; 4],
                specular: [1.0; 4],
                power: 3.0,
                ..Material::default()
            };
            let mut ambient = [0.0; 4];
            let second = what.contains("D3DLIGHT2 ");
            let (kind, lights) = if what.starts_with("view ") {
                (view, world) = (views[n[0] as usize], worlds[n[1] as usize]);
                let light = Light {
                    law: law(second),
                    kind: n[2] as u32,
                    position: [n[3], n[4], n[5]],
                    direction: [-0.6, 0.0, 0.8],
                    attenuation: [n[6], n[7], n[8]],
                    range: 20.0,
                    ..base
                };
                (0, vec![coloured([1.0; 3], light)])
            } else if what.starts_with("cone, ") {
                world = worlds[n[0] as usize];
                vertices = &grid;
                let light = Light {
                    law: law(second),
                    kind: n[1] as u32,
                    position: [0.5, -1.0, -5.0],
                    direction: [0.1, 0.3, 1.0],
                    theta: 0.5,
                    phi: 1.0,
                    falloff: n[2],
                    ..base
                };
                (4, vec![coloured([1.0; 3], light)])
            } else if what.starts_with("under, ") {
                material.ambient = [1.0, 1.0, 1.0, 0.0];
                ambient = [128.0 / 255.0; 4];
                let light = Light {
                    law: law(second),
                    kind: n[0] as u32,
                    position: [4.0, 0.0, -3.0],
                    attenuation: [n[1], n[2], n[3]],
                    range: 20.0,
                    ..base
                };
                (5, vec![coloured([1.0; 3], light)])
            } else if what.starts_with("tilted, ") {
                (view, world) = (views[n[0] as usize], worlds[n[1] as usize]);
                let light = Light {
                    law: law(second),
                    kind: n[2] as u32,
                    direction: [-0.48, 0.6, 0.64],
                    ..base
                };
                (3, vec![coloured([1.0; 3], light)])
            } else if what.starts_with("facing, ") {
                world[14] = 10.0;
                vertices = &side;
                material.power = n[0];
                let light = Light {
                    law: law(second),
                    kind: n[1] as u32,
                    position: [10.0, 0.0, 10.0],
                    direction: [-1.0, 0.0, 0.0],
                    ..base
                };
                (1, vec![coloured([1.0; 3], light)])
            } else if let Some(rest) = what.strip_prefix("lights ") {
                let (bright, glow) = (n[1], n[2] != 0.0);
                material.diffuse = [bright; 4];
                material.specular = [bright; 4];
                material.ambient = [0.5, 1.0, 0.25, 0.0];
                if glow {
                    material.emissive = [0.1, 0.2, 0.3, 0.0];
                    ambient = [32.0 / 255.0, 64.0 / 255.0, 96.0 / 255.0, 0.0];
                }
                let all = [
                    ([0.9, 0.3, 0.1], [4.0, 0.0, -3.0]),
                    ([0.8, 0.6, 0.2], [-3.0, 5.0, -6.0]),
                    ([0.3, 0.5, 1.0], [0.0, -4.0, -5.0]),
                ];
                let set = rest.split(',').next().unwrap();
                let lights = set.chars().zip(all).map(|(which, (colour, position))| {
                    let light = Light {
                        law: law(which == '2'),
                        kind: LIGHT_POINT,
                        position,
                        ..base
                    };
                    coloured(colour, light)
                });
                (2, lights.collect())
            } else {
                continue;
            };
            let (lights, old) = match as_seven(&lights, &world, &view) {
                Some(lights) => (lights, false),
                None => (lights, true),
            };
            let setup = Setup {
                world,
                view,
                lighting: Some(Lighting {
                    lights,
                    material,
                    ambient,
                    specular: true,
                    local_viewer: true,
                    old,
                    ..Lighting::default()
                }),
                ..Setup::default()
            };
            let input: Vec<Vertex> = vertices
                .iter()
                .map(|(p, n)| Vertex {
                    position: [p[0], p[1], p[2], 1.0],
                    normal: *n,
                    ..Vertex::default()
                })
                .collect();
            let layout = Layout::of(FVF_XYZ | FVF_NORMAL).unwrap();
            let out = process(&setup, &input, &layout);
            let pairs: Vec<&str> = colours.split(' ').filter(|w| w.contains('/')).collect();
            assert_eq!(pairs.len(), out.len(), "{line}");
            for (i, (got, want)) in out.iter().zip(pairs).enumerate() {
                let (diffuse, specular) = want.split_once('/').unwrap();
                // At the eye a point light of D3DLIGHT2 gives no highlight
                // on Windows.
                let at_eye = (kind == 2 || kind == 5 && second) && vertices[i].0 == [0.0; 3];
                let both = [
                    (got.diffuse, diffuse, false),
                    (got.specular, specular, at_eye),
                ];
                for (got, want, skip) in both {
                    let got = color(got);
                    let want = u32::from_str_radix(want, 16).unwrap();
                    // The light that isn't there shows as 1.
                    let near =
                        |shift: u32| (got >> shift & 0xFF).abs_diff(want >> shift & 0xFF) <= 1;
                    let same = [0, 8, 16].into_iter().all(near);
                    assert!(same || skip, "vertex {i} {got:08X}, not {want:06X}: {line}");
                }
            }
            checked[kind] += 1;
        }
        assert_eq!(checked, [154, 16, 36, 16, 60, 20]);
    }

    /// A D3DLIGHT2 with an infinite range lights a scaled object as it does
    /// one that isn't, and a card gets a range it takes. So it does for a
    /// directional light, whose range needn't be a number.
    #[test]
    fn a_range_that_is_infinite_or_unused_leaves_the_light() {
        let endless = Light {
            range: f32::INFINITY,
            ..lamp(Law::Light2, LIGHT_POINT)
        };
        let l = Lighting {
            lights: vec![endless],
            ..Lighting::default()
        };
        let lamps = Lamps::of(&l, &WORLDS[3], &IDENTITY);
        assert_eq!(lamps.light([0.0; 3], [0.0, 0.0, -1.0]).0, [1.0; 3]);
        let sun = Light {
            range: f32::NAN,
            ..lamp(Law::Light2, LIGHT_DIRECTIONAL)
        };
        for light in [endless, sun] {
            let seven = as_seven(&[light], &IDENTITY, &IDENTITY).unwrap();
            assert_eq!(seven[0].range, f32::MAX);
        }
        let point = Light {
            range: f32::NAN,
            ..endless
        };
        assert!(as_seven(&[point], &IDENTITY, &IDENTITY).is_none());
    }

    /// Lights go Direct3D 7's way where none has a colour, however the
    /// object is scaled, and where all are of D3DLIGHT2, fade as Direct3D
    /// 7's do and light an object that isn't scaled.
    #[test]
    fn only_lights_that_light_the_same_go_direct3d_7s_way() {
        let scaled = &WORLDS[3];
        let takes = |light: Light, world: &Matrix| as_seven(&[light], world, &IDENTITY).is_some();
        assert_eq!(as_seven(&[], scaled, &IDENTITY), Some(vec![]));
        let dark = Light {
            diffuse: [0.0, 0.0, 0.0, 1.0],
            ..lamp(Law::Light1, LIGHT_POINT)
        };
        assert!(takes(dark, scaled));
        for kind in LIGHT_POINT..=LIGHT_PARALLELPOINT {
            assert!(!takes(lamp(Law::Light1, kind), &IDENTITY));
            assert!(takes(lamp(Law::Light2, kind), &IDENTITY));
            assert!(!takes(lamp(Law::Light2, kind), scaled));
        }
        let point = lamp(Law::Light2, LIGHT_POINT);
        let attenuation = [1.0, 0.5, 0.0];
        assert!(!takes(
            Light {
                attenuation,
                ..point
            },
            &IDENTITY
        ));
        assert!(!takes(
            Light {
                range: -1.0,
                ..point
            },
            &IDENTITY
        ));
        assert!(takes(
            Light {
                range: 0.0,
                ..point
            },
            &IDENTITY
        ));
    }
}
