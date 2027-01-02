//! Lighting: a vertex's diffuse and specular colours from the material
//! and the lights that are on ("Lighting" in chapter 9 of
//! `docs/toadforce-spec.md`). It is worked out in camera space, but for
//! the lights of models 1 and 2 (`Old`), which shine where the object is.

use super::geometry::{Matrix, direction, dot, length, multiply, normalize, transform};
use super::math;
use super::vertex::Fvf;
use crate::toadforce::gpu;
use crate::toadforce::level1::states::*;
use crate::toadforce::level1::{
    LIGHT_DIRECTIONAL, LIGHT_SPOT, LIGHTS, Level1, Light, MODEL_SEVEN, MODEL_THREE, Material,
    TRANSFORM_VIEW, TRANSFORM_WORLD,
};

/// A light that is on, in camera space.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Lamp {
    light: Light,
    position: [f32; 3],
    /// The way a directional light or a spot points, of length 1, or
    /// zeros for a light that points no way.
    axis: [f32; 3],
    /// The cosines of half a spot's inner and outer angles.
    inner: f32,
    outer: f32,
}

impl Lamp {
    /// `light`, which is in world space, as `view` puts it in camera
    /// space.
    pub fn new(light: &Light, view: &Matrix) -> Lamp {
        let p = light.position;
        let position = transform([p[0], p[1], p[2], 1.0], view);
        Lamp {
            light: *light,
            position: [position[0], position[1], position[2]],
            axis: pointing(direction(light.direction, view)),
            inner: math::cos(light.theta / 2.0),
            outer: math::cos(light.phi / 2.0),
        }
    }

    /// `light` as a directional one that shines from the way `toward`
    /// in camera space, of length 1: Direct3D's parallel point light,
    /// which the card has no kind for and its own commands never make.
    pub fn shining_from(light: &Light, toward: [f32; 3]) -> Lamp {
        Lamp {
            light: Light {
                kind: LIGHT_DIRECTIONAL,
                ..*light
            },
            position: [0.0; 3],
            axis: toward.map(|c| -c),
            inner: 1.0,
            outer: 1.0,
        }
    }
}

/// `way` with a length of 1, or zeros where it has none a float can
/// divide by: Direct3D takes a direction of 1e-25 for none.
fn pointing(way: [f32; 3]) -> [f32; 3] {
    let len = length(way);
    if len > 0.0 && len.is_finite() {
        way.map(|c| c / len)
    } else {
        [0.0; 3]
    }
}

/// Direct3D's parallel point light as a light's kind: the card has no
/// such kind and its own commands never make one. `Old::of` takes it from
/// Direct3D's pipeline, as `Lamp::shining_from` does for model 0.
pub const PARALLEL_POINT: u32 = 4;

/// A light of model 1 or 2 that is on, where the draw's object is.
#[derive(Clone, Copy, Debug, PartialEq)]
struct OldLamp {
    /// `MODEL_THREE` or `MODEL_FIVE`.
    model: u32,
    /// `LIGHT_POINT`, `LIGHT_SPOT` or `LIGHT_DIRECTIONAL`.
    kind: u32,
    diffuse: [f32; 4],
    specular: [f32; 4],
    /// Where it is: in the object's space for model 1. For model 2 the
    /// way to it from the object's origin in the world, turned back by the
    /// world matrix's rows of length 1.
    place: [f32; 3],
    /// The way it points there, of length 1.
    axis: [f32; 3],
    range: f32,
    attenuation: [f32; 3],
    falloff: f32,
    /// The cosines of half a spot's inner and outer angles.
    inner: f32,
    outer: f32,
    /// Model 1's half-way vector for the whole object.
    half: [f32; 3],
}

/// The lights of models 1 and 2 of a draw, which are Direct3D 3's
/// D3DLIGHT and Direct3D 5's D3DLIGHT2 as Windows 98 SE lights with them
/// (fixtures/probe-d3d-old-lights). They take a normal as the vertex has
/// it, so a world matrix that scales leaves it its length.
///
/// - Model 1 is taken into the object's space: its place by the world
///   matrix's rows, each divided by the square of its length, and its
///   direction by the rows as they are (the transpose). For rows at right
///   angles the first is the inverse. It has no range. With d the distance
///   there, it fades by `1 / (a0 + a1 * d + a2 * d * d)`, or not at all
///   where that sum is 1 or less. A spot fades evenly from its inner angle
///   to its outer one, whatever its falloff, and lights nothing with an
///   inner angle that is no number. Its highlight is of one half-way
///   vector for the whole object, made of the ways from the object's
///   origin to the light and to the eye, and that of a point or spot light
///   is divided by d, so that a light nearer than 1 shines by as much
///   more. An object that the world matrix flattens, so that a row has no
///   length, gets light from a directional one only.
/// - Model 2 has the vertex's place with each number times the length of
///   its row of the world matrix, and the light's and the eye's places
///   from the object's origin turned back by the rows, brought to a length
///   of 1. For rows at right angles that is the world turned back. With n
///   the share of its range left, `(range - d) / range`, it fades by `a0 +
///   a1 * n + a2 * n * n`, which takes light away where it is below 0. A
///   range of 0 leaves it no light. A spot's cone is whole from its inner
///   angle in, that angle included, so one of no width lights what is on
///   its axis, where model 1's lights nothing. Its highlight has a half-way
///   vector for each vertex, and a vertex where the eye is has none from a
///   point or spot light.
///
/// The eye's place comes from the transpose of the matrix to camera
/// space, where the inverse would be right for one that scales too.
#[derive(Clone, Debug, PartialEq)]
pub struct Old {
    lamps: Vec<OldLamp>,
    /// What a place of the object's space is multiplied by, number by
    /// number, to be where model 2's lamps have theirs: the lengths of the
    /// world matrix's rows.
    lengths: [f32; 3],
    /// The eye there.
    eye: [f32; 3],
}

fn sub(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    std::array::from_fn(|i| a[i] - b[i])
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

impl Old {
    /// `lights`, which are of model 1 or 2 and on, for an object placed by
    /// `world` and seen by `view`: None when there are none.
    pub fn of(
        lights: impl IntoIterator<Item = Light>,
        world: &Matrix,
        view: &Matrix,
    ) -> Option<Old> {
        // Most lit draws have none, and do without the matrices below.
        let mut lights = lights.into_iter().peekable();
        lights.peek()?;
        let rows = rows(world);
        let squares = rows.map(|row| dot(row, row));
        let flat = squares.contains(&0.0);
        let turn = rows.map(normalize);
        let turned = |way: [f32; 3]| turn.map(|row| dot(way, row));
        let origin = [world[12], world[13], world[14]];
        // Only its way from the object's origin counts.
        let eye_there = normalize(eye_by(&multiply(world, view)));
        let lamps: Vec<OldLamp> = lights
            .filter(|l| !flat || l.model != MODEL_THREE || l.kind == LIGHT_DIRECTIONAL)
            // A spot whose inner angle is no number lights nothing.
            .filter(|l| l.kind != LIGHT_SPOT || !l.theta.is_nan())
            .map(|light| {
                let first = light.model == MODEL_THREE;
                let (place, axis) = if first {
                    let from = sub(light.position, origin);
                    let place = std::array::from_fn(|i| dot(from, rows[i]) / squares[i]);
                    (place, rows.map(|row| dot(light.direction, row)))
                } else {
                    (turned(sub(light.position, origin)), turned(light.direction))
                };
                // A direction too short for a float to measure is none, and
                // such a directional light lights nothing.
                let axis = pointing(axis);
                // The way to it from the object's origin, or against its
                // direction. A parallel point light shines on every vertex
                // from there, as a directional one does.
                let (kind, axis, from_origin) = match light.kind {
                    LIGHT_DIRECTIONAL => (LIGHT_DIRECTIONAL, axis, axis.map(|c| -c)),
                    PARALLEL_POINT => {
                        let from_origin = normalize(place);
                        (LIGHT_DIRECTIONAL, from_origin.map(|c| -c), from_origin)
                    }
                    kind => (kind, axis, normalize(place)),
                };
                let sum: [f32; 3] = std::array::from_fn(|i| from_origin[i] + eye_there[i]);
                OldLamp {
                    model: light.model,
                    kind,
                    diffuse: light.diffuse,
                    specular: light.specular,
                    place,
                    axis,
                    range: light.range,
                    attenuation: light.attenuation,
                    falloff: if first { 1.0 } else { light.falloff },
                    inner: math::cos(light.theta / 2.0),
                    outer: math::cos(light.phi / 2.0),
                    half: normalize(sum),
                }
            })
            .collect();
        (!lamps.is_empty()).then(|| Old {
            lamps,
            lengths: rows.map(length),
            eye: turned(sub(eye_by(view), origin)),
        })
    }

    /// Add the light and the highlights that a vertex at `p` with the
    /// normal `n`, both as its layout has them, gets to `lit` and `shine`,
    /// for a material of the power `power`.
    fn add(
        &self,
        p: [f32; 3],
        n: [f32; 3],
        specular: bool,
        power: f32,
        lit: &mut [f32; 3],
        shine: &mut [f32; 3],
    ) {
        let q: [f32; 3] = std::array::from_fn(|i| p[i] * self.lengths[i]);
        for lamp in &self.lamps {
            let first = lamp.model == MODEL_THREE;
            // The way to the light, what the distance leaves of it, and
            // what model 1's highlight is divided by.
            let (to, reach, far) = if lamp.kind == LIGHT_DIRECTIONAL {
                (lamp.axis.map(|c| -c), 1.0, 1.0)
            } else {
                let to = sub(lamp.place, if first { p } else { q });
                let d = length(to);
                let [a0, a1, a2] = lamp.attenuation;
                let reach = if first {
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
            };
            let cone = if lamp.kind == LIGHT_SPOT {
                let rho = -dot(to, lamp.axis);
                // Model 2 asks the inner angle first, so a cone of no width
                // lights what is exactly on its axis.
                if !first && rho >= lamp.inner {
                    1.0
                } else if rho <= lamp.outer {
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
            if !specular {
                continue;
            }
            let (half, share) = if first {
                (lamp.half, factor / far)
            } else {
                // A vertex where the eye is gets no highlight from a light
                // with a place, and one from a directional light.
                let eye = sub(self.eye, q);
                if lamp.kind != LIGHT_DIRECTIONAL && eye == [0.0; 3] {
                    continue;
                }
                let eye = normalize(eye);
                let sum: [f32; 3] = std::array::from_fn(|i| to[i] + eye[i]);
                (normalize(sum), factor)
            };
            let glint = dot(n, half);
            if glint > 0.0 && share.is_finite() {
                let bright = math::pow_unit(glint, power) * share;
                for (sum, c) in shine.iter_mut().zip(lamp.specular) {
                    *sum += c * bright;
                }
            }
        }
    }
}

/// Where a colour of the lit surface comes from.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Source {
    Material,
    Diffuse,
    Specular,
}

impl Source {
    /// From a material source state's value (`D3DMCS_`), for a vertex
    /// whose colours stand for the material's (`COLORVERTEX`) where it
    /// has them: `diffuse` and `specular` say which it has.
    pub fn of(value: u32, diffuse: bool, specular: bool) -> Source {
        match value {
            1 if diffuse => Source::Diffuse,
            2 if specular => Source::Specular,
            _ => Source::Material,
        }
    }
}

/// The lighting of a draw's state.
#[derive(Clone, Debug, PartialEq)]
pub struct Lighting {
    /// The lights of model 0, and those of models 1 and 2.
    lamps: Vec<Lamp>,
    old: Option<Old>,
    /// The material of the front, and of the back.
    materials: [Material; 2],
    /// The ambient light, red first.
    ambient: [f32; 3],
    specular: bool,
    /// `SINGLE_COLOUR`: the specular light goes into the diffuse
    /// colour.
    single: bool,
    local_viewer: bool,
    /// The sources of the diffuse, specular, ambient and emissive
    /// colours of the front, and of the back: those of a side
    /// `COLORVERTEX_FACES` leaves out are the material's.
    sources: [[Source; 4]; 2],
}

impl Lighting {
    /// Whether it has lights of the light models 1 and 2.
    pub fn has_old(&self) -> bool {
        self.old.is_some()
    }

    /// The lighting as a host works it out for the front of a
    /// triangle, with normals through `normals` to camera space.
    pub fn hosted(&self, normals: &[[f32; 3]; 3], normalize: bool) -> gpu::Lights {
        let three = |c: [f32; 4]| [c[0], c[1], c[2]];
        let lamps = self.lamps.iter().map(|lamp| gpu::Lamp {
            kind: lamp.light.kind,
            position: lamp.position,
            axis: lamp.axis,
            diffuse: three(lamp.light.diffuse),
            specular: three(lamp.light.specular),
            ambient: three(lamp.light.ambient),
            range: lamp.light.range,
            attenuation: lamp.light.attenuation,
            inner: lamp.inner,
            outer: lamp.outer,
            falloff: lamp.light.falloff,
            spot_model: lamp.light.spot_model,
            model: MODEL_SEVEN,
            half: [0.0; 3],
        });
        let old = self
            .old
            .iter()
            .flat_map(|old| &old.lamps)
            .map(|lamp| gpu::Lamp {
                kind: lamp.kind,
                position: lamp.place,
                axis: lamp.axis,
                diffuse: three(lamp.diffuse),
                specular: three(lamp.specular),
                ambient: [0.0; 3],
                range: lamp.range,
                attenuation: lamp.attenuation,
                inner: lamp.inner,
                outer: lamp.outer,
                falloff: lamp.falloff,
                spot_model: 0,
                model: lamp.model,
                half: lamp.half,
            });
        let m = &self.materials[0];
        gpu::Lights {
            lamps: lamps.chain(old).collect(),
            object: self.old.as_ref().map_or([0.0; 3], |old| old.lengths),
            object_eye: self.old.as_ref().map_or([0.0; 3], |old| old.eye),
            old: self.old.is_some(),
            material: [m.diffuse, m.specular, m.ambient, m.emissive],
            power: m.power,
            ambient: self.ambient,
            specular: self.specular,
            single: self.single,
            local_viewer: self.local_viewer,
            sources: self.sources[0].map(|source| match source {
                Source::Material => 0,
                Source::Diffuse => 1,
                Source::Specular => 2,
            }),
            normals: std::array::from_fn(|i| normals[i / 3][i % 3]),
            normalize,
        }
    }

    /// The lighting of the state `l` for vertices laid out as `fvf`.
    pub fn new(l: &Level1, fvf: &Fvf) -> Lighting {
        let view = &l.transforms[TRANSFORM_VIEW as usize];
        let world = &l.transforms[TRANSFORM_WORLD as usize];
        let on = (0..LIGHTS)
            .filter(|i| l.lights_on >> i & 1 != 0)
            .map(|i| &l.lights[i]);
        let lamps = on
            .clone()
            .filter(|light| light.model == MODEL_SEVEN)
            .map(|light| Lamp::new(light, view))
            .collect();
        let old = Old::of(
            on.filter(|light| light.model != MODEL_SEVEN).copied(),
            world,
            view,
        );
        // A colour the vertex hasn't got is the material's.
        let own = l.state(RS_COLORVERTEX) != 0;
        let (diffuse, specular) = (own && fvf.diffuse.is_some(), own && fvf.specular.is_some());
        let source = |id: u32| Source::of(l.state(id), diffuse, specular);
        let sources = [
            source(RS_DIFFUSEMATERIALSOURCE),
            source(RS_SPECULARMATERIALSOURCE),
            source(RS_AMBIENTMATERIALSOURCE),
            source(RS_EMISSIVEMATERIALSOURCE),
        ];
        let faces = l.state(RS_COLORVERTEX_FACES);
        let side = |bit: u32| {
            if faces & bit != 0 {
                sources
            } else {
                [Source::Material; 4]
            }
        };
        let single = l.state(RS_SINGLE_COLOUR) != 0;
        Lighting {
            lamps,
            old,
            materials: [l.material, l.material_back],
            ambient: l.ambient,
            specular: single || l.state(RS_SPECULARENABLE) != 0,
            single,
            local_viewer: l.state(RS_LOCALVIEWER) != 0,
            sources: [side(1), side(2)],
        }
    }

    /// The lighting of `lamps` and the lights of models 1 and 2 `old` on a
    /// surface of `material` under the ambient light `ambient` (red, green,
    /// blue), for a renderer that has those from somewhere else than the
    /// card's state: Direct3D's pipeline, which lights the vertices it
    /// keeps with the card's arithmetic, so a device draws one picture
    /// whichever of the two lit a vertex. `sources` are those of the
    /// diffuse, specular, ambient and emissive colours.
    pub fn of(
        lamps: Vec<Lamp>,
        old: Option<Old>,
        material: Material,
        ambient: [f32; 3],
        specular: bool,
        local_viewer: bool,
        sources: [Source; 4],
    ) -> Lighting {
        Lighting {
            lamps,
            old,
            materials: [material; 2],
            ambient,
            specular,
            single: false,
            local_viewer,
            sources: [sources; 2],
        }
    }

    /// The diffuse and specular colours of a vertex at `eye` with the
    /// normal `n`, both in camera space, whose own colours are
    /// `diffuse` and `specular`. The specular colour's alpha is 1, for
    /// no fog. With `back` they are those of a triangle's back: `n` is
    /// then the normal turned round already. `place` and `own` are the
    /// vertex's place and normal as its layout has them, which the lights
    /// of models 1 and 2 go by: `own` is turned round for a back too.
    #[allow(clippy::too_many_arguments)]
    pub fn light(
        &self,
        eye: [f32; 3],
        n: [f32; 3],
        place: [f32; 3],
        own: [f32; 3],
        diffuse: Option<[f32; 4]>,
        specular: Option<[f32; 4]>,
        back: bool,
    ) -> ([f32; 4], [f32; 4]) {
        let m = &self.materials[back as usize];
        let mut ambient = self.ambient;
        let mut lit = [0.0f32; 3];
        let mut shine = [0.0f32; 3];
        // The way to the eye, which is at the origin, or straight
        // back for an eye infinitely far away. A draw lit by lights of
        // the models 1 and 2 alone has no use for it.
        let to_eye = if self.local_viewer && !self.lamps.is_empty() {
            normalize(eye.map(|c| -c))
        } else {
            [0.0, 0.0, -1.0]
        };
        for lamp in &self.lamps {
            let light = &lamp.light;
            // The way to the light, and what the distance leaves of
            // it.
            let (to, reach) = if light.kind == LIGHT_DIRECTIONAL {
                (lamp.axis.map(|c| -c), 1.0)
            } else {
                let to: [f32; 3] = std::array::from_fn(|i| lamp.position[i] - eye[i]);
                let d = length(to);
                // A light reaches what is nearer than its range. A
                // distance or a sum that is no number makes a factor
                // that is none, which the test below leaves out.
                if d >= light.range {
                    continue;
                }
                let a = &light.attenuation;
                let under = a[0] + a[1] * d + a[2] * d * d;
                if under <= 0.0 {
                    continue;
                }
                (normalize(to), 1.0 / under)
            };
            let cone = if light.kind == LIGHT_SPOT {
                let rho = -dot(to, lamp.axis);
                // A spot that points no way has a rho of 0, which is
                // outside any cone up to half a turn wide.
                if rho <= lamp.outer {
                    0.0
                } else if light.spot_model == 1 {
                    math::pow_unit(rho, light.falloff)
                } else if rho > lamp.inner || lamp.inner <= lamp.outer {
                    1.0
                } else {
                    let share = (rho - lamp.outer) / (lamp.inner - lamp.outer);
                    math::pow_unit(share, light.falloff)
                }
            } else {
                1.0
            };
            // A falloff below 0 can make the cone's share any size:
            // what the light adds stays a number.
            let factor = reach * cone;
            if factor.is_nan() || factor <= 0.0 {
                continue;
            }
            let factor = factor.min(math::POW_MAX);
            for (a, l) in ambient.iter_mut().zip(light.ambient) {
                *a += l * factor;
            }
            let facing = dot(n, to);
            if facing.is_nan() || facing <= 0.0 {
                continue;
            }
            for (d, l) in lit.iter_mut().zip(light.diffuse) {
                *d += l * facing * factor;
            }
            if self.specular {
                let half: [f32; 3] = std::array::from_fn(|i| to[i] + to_eye[i]);
                let glint = dot(n, normalize(half));
                if glint > 0.0 {
                    let p = math::pow_unit(glint, m.power);
                    for (s, l) in shine.iter_mut().zip(light.specular) {
                        *s += l * p * factor;
                    }
                }
            }
        }
        if let Some(old) = &self.old {
            old.add(place, own, self.specular, m.power, &mut lit, &mut shine);
        }
        self.coloured(ambient, lit, shine, diffuse, specular, back)
    }

    /// The colours `light` gives for the ambient light, the lights'
    /// included, and the sums of their diffuse and specular light.
    fn coloured(
        &self,
        ambient: [f32; 3],
        lit: [f32; 3],
        shine: [f32; 3],
        diffuse: Option<[f32; 4]>,
        specular: Option<[f32; 4]>,
        back: bool,
    ) -> ([f32; 4], [f32; 4]) {
        let sources = &self.sources[back as usize];
        let of = |which: usize, material: [f32; 4]| match sources[which] {
            Source::Diffuse => diffuse.unwrap_or(material),
            Source::Specular => specular.unwrap_or(material),
            Source::Material => material,
        };
        let m = &self.materials[back as usize];
        let m_diffuse = of(0, m.diffuse);
        let m_specular = of(1, m.specular);
        let m_ambient = of(2, m.ambient);
        let m_emissive = of(3, m.emissive);
        let mut out_d = [0.0; 4];
        let mut out_s = [0.0, 0.0, 0.0, 1.0];
        for c in 0..3 {
            out_d[c] = m_emissive[c] + m_ambient[c] * ambient[c] + m_diffuse[c] * lit[c];
            if self.single {
                out_d[c] += m_specular[c] * shine[c];
            } else {
                out_s[c] = m_specular[c] * shine[c];
            }
        }
        out_d[3] = m_diffuse[3];
        (
            out_d.map(|c| c.clamp(0.0, 1.0)),
            out_s.map(|c| c.clamp(0.0, 1.0)),
        )
    }
}
