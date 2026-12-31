//! The lighting of the devices before Direct3D 7, as Windows 98 SE does it
//! (fixtures/probe-d3d-old-lights). It is worked out in the object's own
//! space, so a world matrix that scales leaves a normal its length. The
//! lights are of two kinds, by the structure SetLight was given:
//!
//! - Direct3D 3's D3DLIGHT has no range, and fades by 1 / (a0 + a1 * d +
//!   a2 * d * d), with d in the object's space, or not at all where that
//!   sum is 0. Its highlight is of one half-way vector for the whole
//!   object, made of the ways from the object's origin to the light and to
//!   the eye, and that of a point or spot light is divided by d.
//! - Direct3D 5's D3DLIGHT2 fades by a0 + a1 * n + a2 * n * n, with n the
//!   share of its range left, (range - d) / range, and d in the world. A
//!   range of 0 leaves it no light. Its highlights are Direct3D 7's, and a
//!   GLSPOT is a directional light.

use super::pipeline::{
    LIGHT_DIRECTIONAL, LIGHT_GLSPOT, LIGHT_PARALLELPOINT, LIGHT_SPOT, Law, Light, Lighting,
    Material, Matrix, multiply,
};
use crate::toadforce::raster::geometry::{dot, length, normal_matrix, normalize, times};
use crate::toadforce::raster::math;

/// A light in an object's space.
#[derive(Clone, Copy, Debug)]
struct Lamp {
    law: Law,
    kind: u32,
    diffuse: [f32; 4],
    specular: [f32; 4],
    position: [f32; 3],
    /// The way it points, of length 1.
    axis: [f32; 3],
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
    eye: [f32; 3],
    /// The object's vectors to the world.
    world: [[f32; 3]; 3],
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

impl Lamps {
    /// The lights of `l` for an object placed by `world`, seen by `view`.
    pub fn of(l: &Lighting, world: &Matrix, view: &Matrix) -> Lamps {
        // The rows of the inverse's transpose, so that a dot product with
        // one is a step back through the matrix.
        let inverse = normal_matrix(world);
        let world_view = multiply(world, view);
        let eye = back([0.0; 3], &world_view, &normal_matrix(&world_view));
        let lamps = l.lights.iter().map(|light| {
            let position = back(light.position, world, &inverse);
            let axis = normalize(inverse.map(|row| dot(light.direction, row)));
            let from_origin = match light.kind {
                LIGHT_DIRECTIONAL => axis.map(|c| -c),
                _ => normalize(position),
            };
            Lamp {
                law: light.law,
                kind: match (light.kind, light.law) {
                    (LIGHT_GLSPOT, Law::Light2) => LIGHT_DIRECTIONAL,
                    (kind, _) => kind,
                },
                diffuse: light.diffuse,
                specular: light.specular,
                position,
                axis,
                range: light.range,
                attenuation: light.attenuation,
                falloff: light.falloff,
                inner: math::cos(light.theta / 2.0),
                outer: math::cos(light.phi / 2.0),
                half: normalize(sum(from_origin, normalize(eye))),
            }
        });
        Lamps {
            lamps: lamps.collect(),
            eye,
            world: [0, 4, 8].map(|r| [world[r], world[r + 1], world[r + 2]]),
            power: l.material.power,
            specular: l.specular,
        }
    }

    /// The light and the highlights that a vertex at `p` with the normal
    /// `n`, both in the object's space, gets.
    pub fn light(&self, p: [f32; 3], n: [f32; 3]) -> ([f32; 3], [f32; 3]) {
        let mut lit = [0.0f32; 3];
        let mut shine = [0.0f32; 3];
        for lamp in &self.lamps {
            // The way to the light, what the distance leaves of it, and
            // what a D3DLIGHT's highlight is divided by.
            let (to, reach, far) = match lamp.kind {
                LIGHT_DIRECTIONAL => (lamp.axis.map(|c| -c), 1.0, 1.0),
                LIGHT_PARALLELPOINT => (normalize(lamp.position), 1.0, 1.0),
                _ => {
                    let to = sub(lamp.position, p);
                    let d = length(to);
                    let [a0, a1, a2] = lamp.attenuation;
                    let reach = if lamp.law == Law::Light1 {
                        let under = a0 + a1 * d + a2 * d * d;
                        if under > 0.0 { 1.0 / under } else { 1.0 }
                    } else {
                        let d = length(times(to, &self.world));
                        let left = (lamp.range - d) / lamp.range;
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
            if !(factor > 0.0 && facing > 0.0) {
                continue;
            }
            let factor = factor.min(math::POW_MAX);
            for (sum, c) in lit.iter_mut().zip(lamp.diffuse) {
                *sum += c * facing * factor;
            }
            if !self.specular {
                continue;
            }
            let (half, share) = if lamp.law == Law::Light1 {
                (lamp.half, factor / far)
            } else {
                (normalize(sum(to, normalize(sub(self.eye, p)))), factor)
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

/// The lights of `l` as Direct3D 7 would have them, where they light an
/// object placed by `world` and seen by `view` the same, so that a card
/// can light it: none where the two would differ.
pub fn as_seven(l: &Lighting, world: &Matrix, view: &Matrix) -> Option<Vec<Light>> {
    // A matrix that turns and moves only keeps lengths and angles.
    let rigid = |m: &Matrix| {
        let row = |r: usize| [m[r * 4], m[r * 4 + 1], m[r * 4 + 2]];
        (0..3).all(|i| (0..=i).all(|j| (dot(row(i), row(j)) - (i == j) as u32 as f32).abs() < 1e-3))
    };
    if !rigid(world) || !rigid(view) {
        return None;
    }
    l.lights
        .iter()
        .map(|light| {
            let mut seven = Light {
                law: Law::Light7,
                ..*light
            };
            match (light.law, light.kind) {
                (Law::Light7, _) => {}
                // Its highlights are its own.
                (Law::Light1, _) if l.specular && light.specular != [0.0; 4] => return None,
                (_, LIGHT_DIRECTIONAL | LIGHT_PARALLELPOINT) => {}
                (Law::Light1, _) => {
                    seven.range = f32::MAX;
                    if light.attenuation == [0.0; 3] {
                        seven.attenuation = [1.0, 0.0, 0.0];
                    }
                }
                (Law::Light2, LIGHT_GLSPOT) => seven.kind = LIGHT_DIRECTIONAL,
                (Law::Light2, _) => {
                    let [a0, a1, a2] = light.attenuation;
                    if a0 <= 0.0 || a1 != 0.0 || a2 != 0.0 {
                        return None;
                    }
                    seven.attenuation = [1.0 / a0, 0.0, 0.0];
                }
            }
            Some(seven)
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::super::pipeline::{
        FVF_NORMAL, FVF_XYZ, IDENTITY, Layout, Setup, Vertex, color, process,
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
    #[test]
    fn old_lights_light_as_windows_98_does() {
        let results = include_str!(
            "../../../../fixtures/probe-d3d-old-lights/results-voodoo3-win98se-86box.txt"
        );
        let (mut checked, mut sevens) = (0, 0);
        for line in results.lines() {
            let line = line.trim();
            let (word, rest) = line.split_once(' ').unwrap_or((line, ""));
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
            let grey = [strength; 4];
            let mut lighting = Lighting {
                lights: vec![Light {
                    diffuse: grey,
                    specular: grey,
                    ..light
                }],
                material: Material {
                    diffuse: grey,
                    specular: grey,
                    power,
                    ..Material::default()
                },
                specular: true,
                local_viewer: true,
                old: true,
                ..Lighting::default()
            };
            if let Some(lights) = as_seven(&lighting, &WORLDS[world], &IDENTITY) {
                sevens += 1;
                lighting.lights = lights;
                lighting.old = false;
            }
            let setup = Setup {
                world: WORLDS[world],
                lighting: Some(lighting),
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
            for (i, out) in process(&setup, &input, &layout).iter().enumerate() {
                // At the eye, where nothing is seen, a D3DLIGHT2 gives no
                // highlight. The emulator gives one there.
                if !old && world == 0 && vertices[i].0 == [0.0; 3] {
                    continue;
                }
                let (diffuse, specular) = pairs[i].split_once('/').unwrap();
                for (got, want) in [(out.diffuse, diffuse), (out.specular, specular)] {
                    let got = (color(got) & 0xFF) as i32;
                    let want = i32::from_str_radix(want, 16).unwrap();
                    assert!((got - want).abs() <= 1, "vertex {i} {got:02X}: {line}");
                }
            }
            checked += 1;
        }
        assert_eq!(checked, 760);
        assert!(sevens > 0);
    }
}
