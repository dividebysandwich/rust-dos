//! The lights of the devices before Direct3D 7: Direct3D 3's D3DLIGHT and
//! Direct3D 5's D3DLIGHT2, as Windows 98 SE lights with them
//! (fixtures/probe-d3d-old-lights). A ToadForce has them as its light
//! models 1 and 2, and the pipeline lights the vertices it keeps with the
//! card's arithmetic (`toadforce::raster::light::Old`, which says how each
//! fades and shines), so a device draws one picture whichever of the two
//! lit a vertex. Here is what a draw makes of a viewport's lights, and the
//! tests that compare the lighting with the probe's results.

use super::pipeline::{LIGHT_DIRECTIONAL, LIGHT_PARALLELPOINT, Law, Light, Matrix};

/// The light `light` of a viewport as a draw of an object placed by `world`
/// lights with it.
///
/// - One without a colour, which has no highlights either, adds nothing:
///   None.
/// - A parallel point light of a D3DLIGHT2 shines on every vertex from
///   where it is as seen from the object's origin, which is what a
///   directional one pointing from there to the origin does. No card has
///   such a kind, so it goes as that.
pub fn for_draw(light: Light, world: &Matrix) -> Option<Light> {
    if light.diffuse[..3] == [0.0; 3] {
        return None;
    }
    Some(match (light.law, light.kind) {
        (Law::Light2, LIGHT_PARALLELPOINT) => Light {
            kind: LIGHT_DIRECTIONAL,
            direction: std::array::from_fn(|i| world[12 + i] - light.position[i]),
            ..light
        },
        _ => light,
    })
}

/// The lights of a viewport as such a draw lights with them (`for_draw`).
pub fn of_draw(lights: impl IntoIterator<Item = Light>, world: &Matrix) -> Vec<Light> {
    let lights = lights.into_iter();
    lights.filter_map(|light| for_draw(light, world)).collect()
}

/// Whether a card that transforms and lights can light with `lights`
/// (`for_draw`'s), whatever a draw's own state is: it has
/// `toadforce::caps::LIGHTS` of them at once, and no parallel point light,
/// which is left only as a D3DLIGHT's. The answer goes by nothing that two
/// passes over one surface can differ in, such as the material, so both
/// then go the same way (`Setup::own_lights`). A draw asks it of the lights'
/// words (`light::card_lacks`), which the tests hold to this.
#[cfg(test)]
pub fn card_takes(lights: impl IntoIterator<Item = Light>) -> bool {
    const MOST: usize = crate::toadforce::caps::LIGHTS as usize;
    let mut lights = lights.into_iter().enumerate();
    lights.all(|(i, light)| i < MOST && light.kind != LIGHT_PARALLELPOINT)
}

#[cfg(test)]
pub(crate) mod tests {
    use super::super::light;
    use super::super::pipeline::{
        FVF_NORMAL, FVF_XYZ, IDENTITY, LIGHT_POINT, LIGHT_SPOT, Layout, Vertex, color, process,
    };
    // A ToadForce's own tests of its host light the probe's lines too.
    pub(crate) use super::super::pipeline::{Lighting, Material, Setup};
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

    const RESULTS: &str =
        include_str!("../../../../fixtures/probe-d3d-old-lights/results-voodoo3-win98se-86box.txt");

    /// The numbers in `text`, whatever is between them.
    fn numbers(text: &str) -> Vec<f32> {
        text.split([' ', ',', ':'])
            .filter_map(|w| w.parse().ok())
            .collect()
    }

    /// What one line of the probe lit, and the colours that Windows 98 SE
    /// gave its vertices.
    pub(crate) struct Case {
        pub line: String,
        /// The object's and the camera's matrices, and the lighting, with
        /// highlights.
        pub setup: Setup,
        /// Each vertex's place and normal.
        pub vertices: Vec<([f32; 3], [f32; 3])>,
        /// Each vertex's diffuse and specular colour on Windows.
        pub want: Vec<(u32, u32)>,
        /// Where the channels that the line gives are in a colour: the
        /// first round's lines give the blue alone.
        pub channels: &'static [u32],
    }

    impl Case {
        /// The vertices as the pipeline takes them.
        fn input(&self) -> Vec<Vertex> {
            let vertex = |(p, n): &([f32; 3], [f32; 3])| Vertex {
                position: [p[0], p[1], p[2], 1.0],
                normal: *n,
                ..Vertex::default()
            };
            self.vertices.iter().map(vertex).collect()
        }

        /// Whether the colours `got` (diffuse and specular, as D3DCOLORs)
        /// of the vertices are Windows', to one step of 255. A light that
        /// isn't there shows as 1 in the second round.
        pub fn check(&self, got: &[(u32, u32)], by: &str) {
            assert_eq!(got.len(), self.want.len(), "{}", self.line);
            for (i, (got, want)) in got.iter().zip(&self.want).enumerate() {
                let near = |got: u32, want: u32| {
                    let apart = |&shift: &u32| (got >> shift & 0xFF).abs_diff(want >> shift & 0xFF);
                    self.channels.iter().all(|shift| apart(shift) <= 1)
                };
                let line = &self.line;
                assert!(
                    near(got.0, want.0),
                    "{by}: vertex {i} is {:06X}: {line}",
                    got.0 & 0xFF_FFFF
                );
                assert!(
                    near(got.1, want.1),
                    "{by}: vertex {i} shines {:06X}: {line}",
                    got.1 & 0xFF_FFFF
                );
            }
        }
    }

    /// The vertices of `case` lit by Direct3D's pipeline.
    fn by_pipeline(setup: &Setup, case: &Case) -> Vec<(u32, u32)> {
        let layout = Layout::of(FVF_XYZ | FVF_NORMAL).unwrap();
        let out = process(setup, &case.input(), &layout);
        out.iter()
            .map(|v| (color(v.diffuse), color(v.specular)))
            .collect()
    }

    /// The commands that give a ToadForce the state of `setup`'s lighting:
    /// what its HAL sends for a draw of a device before Direct3D 7.
    pub(crate) fn card_commands(setup: &Setup) -> Vec<Vec<u32>> {
        use crate::toadforce::level1::{self as card, encode, states};
        let l = setup.lighting.as_ref().unwrap();
        let m = &l.material;
        let material = card::Material {
            diffuse: m.diffuse,
            ambient: m.ambient,
            specular: m.specular,
            emissive: m.emissive,
            power: m.power,
        };
        let mut commands = Vec::new();
        let mut send = |build: &dyn Fn(&mut Vec<u32>)| {
            let mut words = Vec::new();
            build(&mut words);
            commands.push(words);
        };
        send(&|w| encode::transform(w, card::TRANSFORM_WORLD, &setup.world));
        send(&|w| encode::transform(w, card::TRANSFORM_VIEW, &setup.view));
        send(&|w| encode::material(w, &material));
        send(&|w| encode::ambient(w, &[l.ambient[0], l.ambient[1], l.ambient[2]]));
        let pairs = [
            (states::RS_LIGHTING, 1),
            (states::RS_SPECULARENABLE, l.specular as u32),
            (states::RS_LOCALVIEWER, l.local_viewer as u32),
            (states::RS_COLORVERTEX, 0),
        ];
        send(&|w| encode::render_state(w, &pairs));
        for slot in 0..card::LIGHTS {
            match l.lights.get(slot) {
                Some(light) => {
                    send(&|w| encode::light(w, slot as u32, &light.card()));
                    send(&|w| encode::enable_light(w, slot as u32, true));
                }
                None => send(&|w| encode::enable_light(w, slot as u32, false)),
            }
        }
        commands
    }

    /// The vertices of `case` lit by a ToadForce itself, from the commands
    /// of its state.
    fn by_card(setup: &Setup, case: &Case) -> Vec<(u32, u32)> {
        use crate::toadforce::level1::{self as card, Level1};
        use crate::toadforce::raster::geometry;
        use crate::toadforce::raster::vertex::Fvf;
        assert!(card_takes(setup.lighting.as_ref().unwrap().lights.clone()));
        let mut state = Level1::default();
        for words in card_commands(setup) {
            let opcode = words[0] as u16;
            let command = card::decode(opcode, &words, 0).expect(&case.line);
            state.apply(command).expect(&case.line);
        }
        let fvf = Fvf::parse(FVF_XYZ | FVF_NORMAL).unwrap();
        let lit = geometry::Setup::new(&state, &[], &fvf);
        let each = case.vertices.iter().map(|(p, n)| {
            let words = [p[0], p[1], p[2], n[0], n[1], n[2]].map(f32::to_bits);
            let v = lit.vertex(|at| words[at]);
            (color(v.diffuse), color(v.specular))
        });
        each.collect()
    }

    /// The probe's first lines: vertices at one place whose normals are .5
    /// to 3 long and turned from the light ("directional" and "point").
    pub(crate) fn normals() -> Vec<Case> {
        let mut cases = Vec::new();
        for line in RESULTS.lines() {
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
                    lights: of_draw(vec![light], &IDENTITY),
                    material: Material {
                        diffuse: grey,
                        specular: grey,
                        power: after("power"),
                        ..Material::default()
                    },
                    specular: true,
                    local_viewer: true,
                    ..Lighting::default()
                }),
                ..Setup::default()
            };
            let (colours, _) = colours.split_once(" | drawn").unwrap();
            let (mut vertices, mut want) = (Vec::new(), Vec::new());
            for entry in colours.split(" | ").skip(1) {
                let words: Vec<&str> = entry.split(' ').collect();
                let angle = words[0].parse::<f32>().unwrap().to_radians();
                let normal = [angle.sin() * length, 0.0, -angle.cos() * length];
                vertices.push(([0.0, 0.0, 0.5], normal));
                let hex = |word: &str| u32::from_str_radix(word, 16).unwrap();
                want.push((hex(words[1]), hex(words[2])));
            }
            cases.push(Case {
                line: line.to_string(),
                setup,
                vertices,
                want,
                channels: &[0],
            });
        }
        cases
    }

    /// The probe's lines of lights: D3DLIGHT's and D3DLIGHT2's of every
    /// type, attenuation and range, on objects that are moved, turned and
    /// scaled. SetLight refuses those it did there, which leaves the light
    /// before: the second number is how many.
    pub(crate) fn first_round() -> (Vec<Case>, u32) {
        let mut cases = Vec::new();
        let mut refused = 0;
        let mut before = Light::default();
        for line in RESULTS.lines() {
            let line = line.trim();
            let (word, rest) = line.split_once(' ').unwrap_or((line, ""));
            // The second round has tests of its own.
            let second = [
                "view",
                "tilted,",
                "facing,",
                "lights",
                "cone,",
                "under,",
                "set",
                "version",
                "near,",
                "turned,",
                "dull,",
                "dark,",
                "minus,",
                "bad,",
                "squashed,",
                "fading,",
                "over,",
                "edge,",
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
            assert_eq!(light::takes(size, &data_of(&light)), taken, "{line}");
            let light = if taken { light } else { before };
            refused += !taken as u32;
            before = light;
            let grey = [strength; 4];
            let lights = vec![Light {
                diffuse: grey,
                specular: grey,
                ..light
            }];
            let setup = Setup {
                world: WORLDS[world],
                lighting: Some(Lighting {
                    lights: of_draw(lights, &WORLDS[world]),
                    material: Material {
                        diffuse: grey,
                        specular: grey,
                        power,
                        ..Material::default()
                    },
                    specular: true,
                    local_viewer: true,
                    ..Lighting::default()
                }),
                ..Setup::default()
            };
            let pairs: Vec<&str> = colours.split(' ').filter(|w| w.contains('/')).collect();
            assert_eq!(pairs.len(), vertices.len(), "{line}");
            let want = pairs.iter().map(|pair| {
                let (diffuse, specular) = pair.split_once('/').unwrap();
                let hex = |word: &str| u32::from_str_radix(word, 16).unwrap();
                (hex(diffuse), hex(specular))
            });
            cases.push(Case {
                line: line.to_string(),
                want: want.collect(),
                setup,
                vertices,
                channels: &[0],
            });
        }
        (cases, refused)
    }

    /// The probe's second round: cameras that turn, move and scale, objects
    /// that are stretched and flattened ("view", "tilted"), normals that
    /// turn away from the light but not from the half-way vector
    /// ("facing"), and up to three lights of both structures with an
    /// ambient light and a material that glows ("lights"). Then narrow
    /// cones of several falloffs ("cone"), and attenuations that give less
    /// than 0, over an ambient light ("under"). With each case is which of
    /// these six it is.
    pub(crate) fn second_round() -> Vec<(usize, Case)> {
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
        let mut cases = Vec::new();
        for line in RESULTS.lines() {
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
            let setup = Setup {
                world,
                view,
                lighting: Some(Lighting {
                    lights: of_draw(lights, &world),
                    material,
                    ambient,
                    specular: true,
                    local_viewer: true,
                    ..Lighting::default()
                }),
                ..Setup::default()
            };
            let pairs: Vec<&str> = colours.split(' ').filter(|w| w.contains('/')).collect();
            assert_eq!(pairs.len(), vertices.len(), "{line}");
            let want = pairs.iter().map(|pair| {
                let (diffuse, specular) = pair.split_once('/').unwrap();
                let hex = |word: &str| u32::from_str_radix(word, 16).unwrap();
                (hex(diffuse), hex(specular))
            });
            let case = Case {
                line: line.to_string(),
                want: want.collect(),
                setup,
                vertices: vertices.clone(),
                channels: &[0, 8, 16],
            };
            cases.push((kind, case));
        }
        cases
    }

    /// Whether a ToadForce lights `case` itself: its HAL keeps the draws
    /// of a viewport with lights the card lacks in the pipeline.
    pub(crate) fn on_card(case: &Case) -> bool {
        card_takes(case.setup.lighting.as_ref().unwrap().lights.clone())
    }

    /// The pipeline and a ToadForce light as Windows 98 SE does in the
    /// probe's lines of lights (`first_round`). Without highlights the
    /// diffuse colours stay the same.
    #[test]
    fn old_lights_light_as_windows_98_does() {
        let (cases, refused) = first_round();
        let mut on_the_card = 0;
        for case in &cases {
            case.check(&by_pipeline(&case.setup, case), "the pipeline");
            let dull = Setup {
                lighting: case.setup.lighting.clone().map(|l| Lighting {
                    specular: false,
                    ..l
                }),
                ..case.setup.clone()
            };
            let mut routes = vec![by_pipeline(&dull, case)];
            if on_card(case) {
                case.check(&by_card(&case.setup, case), "the card");
                routes.push(by_card(&dull, case));
                on_the_card += 1;
            }
            for got in routes {
                for (i, (got, want)) in got.iter().zip(&case.want).enumerate() {
                    let line = &case.line;
                    assert!((got.0 & 0xFF).abs_diff(want.0) <= 1, "dull {i}: {line}");
                    assert_eq!(got.1 & 0xFF_FFFF, 0, "dull {i}: {line}");
                }
            }
        }
        assert_eq!((cases.len(), refused), (760, 20));
        // All but a D3DLIGHT's parallel point lights.
        assert!(on_the_card > 650 && on_the_card < 760, "{on_the_card}");
    }

    /// Normals of other lengths than 1 light by as much more, and the
    /// cosine of a highlight stops at 1, in the lines whose normals turn
    /// away from the light ("directional" and "point").
    #[test]
    fn a_normals_length_counts_as_on_windows_98() {
        let cases = normals();
        for case in &cases {
            case.check(&by_pipeline(&case.setup, case), "the pipeline");
            case.check(&by_card(&case.setup, case), "the card");
        }
        let checked: usize = cases.iter().map(|case| case.vertices.len()).sum();
        assert_eq!(checked, 84 * 11);
    }

    /// The words of `l` as SetLight is given them after the size.
    fn data_of(l: &Light) -> [u32; 19] {
        let mut data = [0; 19];
        data[0] = l.kind;
        let numbers = [l.position, l.direction].concat();
        for (to, from) in data[5..11].iter_mut().zip(numbers) {
            *to = from.to_bits();
        }
        data[11] = l.range.to_bits();
        data[12] = l.falloff.to_bits();
        (data[16], data[17]) = (l.theta.to_bits(), l.phi.to_bits());
        data
    }

    /// The probe's third round: lights nearer than 1 to the vertices, on an
    /// object that is only moved and on one scaled by 100 ("near"), objects
    /// that are both turned and stretched, with rows at right angles and
    /// without ("turned"), lights with the highlights off or black
    /// ("dull"), a light whose colour is below 0 over an ambient light
    /// ("dark"), and a bright light with one whose fade is below 0, in
    /// both orders ("minus"). And its fourth: an object whose world matrix
    /// has no inverse though every row has a length ("squashed"), a
    /// D3DLIGHT2 that fades with the distance on the object whose rows
    /// aren't at right angles ("fading"), and two bright lights that pass
    /// 1 together with one whose fade is below 0 ("over").
    pub(crate) fn third_round() -> Vec<Case> {
        let moved = |scale: f32| {
            let mut m = IDENTITY;
            (m[0], m[5], m[10], m[14]) = (scale, scale, scale, 4.0);
            m
        };
        let turned = [
            [
                1.0, 0.0, 0.0, 0.0, 0.0, 1.6, 1.2, 0.0, 0.0, -0.6, 0.8, 0.0, 0.0, 0.0, 4.0, 1.0,
            ],
            [
                1.0, 0.0, 0.0, 0.0, 0.0, 1.6, 0.6, 0.0, 0.0, -1.2, 0.8, 0.0, 0.0, 0.0, 4.0, 1.0,
            ],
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
        let base = Light {
            diffuse: [1.0, 1.0, 1.0, 0.0],
            specular: [1.0, 1.0, 1.0, 0.0],
            position: [4.0, 0.0, -3.0],
            direction: [-0.6, 0.0, 0.8],
            attenuation: [1.0, 0.0, 0.0],
            range: 20.0,
            theta: 3.0,
            phi: 3.1,
            ..Light::default()
        };
        let mut cases = Vec::new();
        for line in RESULTS.lines() {
            let line = line.trim();
            let Some((what, colours)) = line.split_once(": ") else {
                continue;
            };
            let n = numbers(what);
            let law = if what.contains("D3DLIGHT2 ") {
                Law::Light2
            } else {
                Law::Light1
            };
            let mut world = moved(1.0);
            let mut vertices = figure.clone();
            let mut material = Material {
                diffuse: [1.0; 4],
                specular: [1.0; 4],
                power: 3.0,
                ..Material::default()
            };
            let (mut ambient, mut specular) = ([0.0; 4], true);
            let lights = if what.starts_with("near, ") {
                let scale = if n[0] == 0.0 { 1.0 } else { 100.0 };
                world = moved(scale);
                vertices = vec![
                    ([0.0; 3], [0.0, 0.0, -1.0]),
                    ([0.0; 3], [0.5, 0.0, -s]),
                    ([0.2 / scale, 0.0, 0.0], [0.0, 0.0, -1.0]),
                ];
                let dim = [0.05, 0.05, 0.05, 0.0];
                vec![Light {
                    law,
                    kind: n[1] as u32,
                    diffuse: dim,
                    specular: dim,
                    position: [0.0, 0.0, 4.0 - n[2]],
                    direction: [0.0, 0.0, 1.0],
                    ..base
                }]
            } else if what.starts_with("turned, ") {
                world = turned[n[0] as usize];
                vec![Light {
                    law,
                    kind: n[1] as u32,
                    direction: [-0.48, 0.6, 0.64],
                    ..base
                }]
            } else if what.starts_with("dull, ") {
                if what.contains("black") {
                    material.specular = [0.0; 4];
                } else {
                    specular = false;
                }
                vec![Light {
                    law,
                    kind: n[0] as u32,
                    ..base
                }]
            } else if what.starts_with("dark, ") {
                material.ambient = [1.0; 4];
                ambient = [128.0 / 255.0; 4];
                let below = [-0.5, -0.25, -1.0, 0.0];
                vec![Light {
                    law,
                    kind: n[0] as u32,
                    diffuse: below,
                    specular: below,
                    ..base
                }]
            } else if what.starts_with("squashed, ") {
                world = [
                    1.0, 0.0, 0.0, 0.0, 0.5, 0.0, 0.5, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 4.0, 1.0,
                ];
                vec![Light {
                    law,
                    kind: n[0] as u32,
                    direction: [-0.48, 0.6, 0.64],
                    ..base
                }]
            } else if what.starts_with("fading, ") {
                world = turned[1];
                vec![Light {
                    law,
                    kind: n[0] as u32,
                    direction: [-0.48, 0.6, 0.64],
                    attenuation: [n[1], n[2], n[3]],
                    range: n[4],
                    ..base
                }]
            } else if what.starts_with("over, ") {
                let light = |i: usize| Light {
                    law: Law::Light2,
                    kind: LIGHT_POINT,
                    diffuse: [0.9, 0.9, 0.9, 0.0],
                    specular: [0.9, 0.9, 0.9, 0.0],
                    direction: [0.0, 0.0, 1.0],
                    attenuation: [if i == n[1] as usize { -0.5 } else { 1.0 }, 0.0, 0.0],
                    range: 1000.0,
                    ..base
                };
                vec![light(0), light(1), light(2)]
            } else if what.starts_with("minus, ") {
                let light = |colour: f32, fade: f32| Light {
                    law: Law::Light2,
                    kind: LIGHT_POINT,
                    diffuse: [colour, colour, colour, 0.0],
                    specular: [colour, colour, colour, 0.0],
                    direction: [0.0, 0.0, 1.0],
                    attenuation: [fade, 0.0, 0.0],
                    range: 1000.0,
                    ..base
                };
                let (bright, below) = (light(0.9, 1.0), light(0.9, -2.0));
                if what.contains("first") {
                    vec![bright, below]
                } else if what.contains("second") {
                    vec![below, bright]
                } else {
                    vec![light(0.0, 1.0), below]
                }
            } else {
                continue;
            };
            let setup = Setup {
                world,
                lighting: Some(Lighting {
                    lights: of_draw(lights, &world),
                    material,
                    ambient,
                    specular,
                    local_viewer: true,
                    ..Lighting::default()
                }),
                ..Setup::default()
            };
            let pairs: Vec<&str> = colours.split(' ').filter(|w| w.contains('/')).collect();
            assert_eq!(pairs.len(), vertices.len(), "{line}");
            let want = pairs.iter().map(|pair| {
                let (diffuse, specular) = pair.split_once('/').unwrap();
                let hex = |word: &str| u32::from_str_radix(word, 16).unwrap();
                (hex(diffuse), hex(specular))
            });
            cases.push(Case {
                line: line.to_string(),
                want: want.collect(),
                setup,
                vertices,
                channels: &[0, 8, 16],
            });
        }
        cases
    }

    /// The same for the probe's third and fourth rounds (`third_round`),
    /// which a ToadForce lights itself but for the three lines with a
    /// D3DLIGHT of the parallel point type.
    #[test]
    fn old_lights_light_near_and_on_turned_objects_as_windows_98_does() {
        let cases = third_round();
        let mut on_the_card = 0;
        for case in &cases {
            case.check(&by_pipeline(&case.setup, case), "the pipeline");
            if on_card(case) {
                case.check(&by_card(&case.setup, case), "the card");
                on_the_card += 1;
            }
        }
        assert_eq!(cases.len(), 32 + 16 + 8 + 4 + 3 + 8 + 6 + 3);
        assert_eq!(on_the_card, cases.len() - 3);
    }

    /// The light of a "bad" or an "edge" line: a spot or another type with
    /// a cone of .5 to 1 that points along z from 0 0 -3, but for the number
    /// the line names.
    fn edge_light(what: &str) -> Light {
        let mut light = Light {
            law: if what.contains("D3DLIGHT2 ") {
                Law::Light2
            } else {
                Law::Light1
            },
            kind: numbers(what)[0] as u32,
            diffuse: [1.0, 1.0, 1.0, 0.0],
            specular: [1.0, 1.0, 1.0, 0.0],
            position: [0.0, 0.0, -3.0],
            direction: [0.0, 0.0, 1.0],
            attenuation: [1.0, 0.0, 0.0],
            range: 20.0,
            falloff: 1.0,
            theta: 0.5,
            phi: 1.0,
            ..Light::default()
        };
        match what.rsplit_once(", ").unwrap().1 {
            "direction 0 0 0" => light.direction = [0.0; 3],
            "theta 2 phi 1" => light.theta = 2.0,
            "theta -1" => light.theta = -1.0,
            "phi 3.5" => light.phi = 3.5,
            "falloff -1" => light.falloff = -1.0,
            "range not a number" => light.range = f32::NAN,
            "phi 7" => light.phi = 7.0,
            "theta 0" => light.theta = 0.0,
            "theta 0 phi 0" => (light.theta, light.phi) = (0.0, 0.0),
            "theta 1 phi 1" => light.theta = 1.0,
            "phi pi" => light.phi = std::f32::consts::PI,
            "theta not a number" => light.theta = f32::NAN,
            "phi not a number" => light.phi = f32::NAN,
            "direction 0 0 1e-25" => light.direction = [0.0, 0.0, 1e-25],
            other => panic!("{other}"),
        }
        light
    }

    /// The "edge" lines whose light SetLight took: a cone's angles at the
    /// ends of what it takes, angles that are no numbers, a direction of 0
    /// 0 1e-25, and the types without a cone with any of those. With each
    /// is whether all of the light's numbers that count are finite, as a
    /// card's have to be.
    pub(crate) fn edge_round() -> Vec<(bool, Case)> {
        let mut world = IDENTITY;
        world[14] = 4.0;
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
        let mut cases = Vec::new();
        for line in RESULTS.lines().filter(|l| l.starts_with("  edge, ")) {
            let (what, result) = line.trim().split_once(": ").unwrap();
            if !result.starts_with("00000000,") {
                continue;
            }
            let light = edge_light(what);
            let spot = light.kind == LIGHT_SPOT;
            let finite = !spot || light.theta.is_finite() && light.phi.is_finite();
            let setup = Setup {
                world,
                lighting: Some(Lighting {
                    lights: of_draw(vec![light], &world),
                    material: Material {
                        diffuse: [1.0; 4],
                        specular: [1.0; 4],
                        power: 3.0,
                        ..Material::default()
                    },
                    specular: true,
                    local_viewer: true,
                    ..Lighting::default()
                }),
                ..Setup::default()
            };
            let pairs = result.split(' ').filter(|w| w.contains('/'));
            let want = pairs.map(|pair| {
                let (diffuse, specular) = pair.split_once('/').unwrap();
                let hex = |word: &str| u32::from_str_radix(word, 16).unwrap();
                (hex(diffuse), hex(specular))
            });
            let case = Case {
                line: line.trim().to_string(),
                want: want.collect(),
                setup,
                vertices: figure.clone(),
                channels: &[0, 8, 16],
            };
            cases.push((finite, case));
        }
        cases
    }

    /// The lights of the "edge" lines light as on Windows 98 SE: a spot of
    /// a D3DLIGHT whose theta or phi is no number lights nothing, one of a
    /// D3DLIGHT2 with a cone of no width lights what is exactly on its
    /// axis, and a directional D3DLIGHT with a direction too short to
    /// measure lights nothing.
    #[test]
    fn lights_at_the_edges_light_as_windows_98_does() {
        let cases = edge_round();
        let mut on_the_card = 0;
        for (finite, case) in &cases {
            case.check(&by_pipeline(&case.setup, case), "the pipeline");
            if *finite && on_card(case) {
                case.check(&by_card(&case.setup, case), "the card");
                on_the_card += 1;
            }
        }
        assert_eq!(cases.len(), 60);
        // All but the D3DLIGHTs of the parallel point type and the spots
        // with an angle that is no number.
        assert_eq!(on_the_card, 49);
    }

    /// SetLight refuses a D3DLIGHT2 whose direction has no length, whose
    /// cone's angles are out of order or out of range, or whose range is no
    /// number, and takes a falloff below 0, and everything of a D3DLIGHT
    /// ("bad"). It takes a spot's angles at their ends: a theta of 0, also
    /// with a phi of 0, theta equal to phi, and a phi of pi. It refuses a
    /// spot's angle that is no number, and a direction too short for its
    /// square to be above 0. A point and a parallel point light are taken
    /// with any angles and direction ("edge").
    #[test]
    fn set_light_refuses_the_numbers_windows_98_refuses() {
        let mut checked = [0; 2];
        let ours = |l: &&str| l.starts_with("  bad, ") || l.starts_with("  edge, ");
        for line in RESULTS.lines().filter(ours) {
            let (what, result) = line.split_once(": ").unwrap();
            let size = if what.contains("D3DLIGHT2 ") { 80 } else { 76 };
            let light = edge_light(what);
            let takes = light::takes(size, &data_of(&light));
            assert_eq!(takes, result.starts_with("00000000,"), "{line}");
            checked[takes as usize] += 1;
        }
        assert_eq!(checked, [8 + 4, 20 + 60]);
    }

    /// SetLight takes what it does there in the lines of the second round
    /// that try structures, types and ranges ("set").
    #[test]
    fn set_light_takes_what_windows_98_takes() {
        let mut taken = [0; 2];
        for line in RESULTS.lines().filter(|l| l.starts_with("  set ")) {
            let (what, result) = line.split_once(": ").unwrap();
            let n = numbers(what);
            // SetLight itself looks at the size.
            if ![76.0, 80.0].contains(&n[0]) {
                continue;
            }
            // The probe's lights point along z, with a cone of 3 to 3.1.
            let light = Light {
                kind: n[1] as u32,
                range: n[2],
                direction: [0.0, 0.0, 1.0],
                theta: 3.0,
                phi: 3.1,
                ..Light::default()
            };
            let takes = light::takes(n[0] as u32, &data_of(&light));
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

    /// What a vertex at `p` with the normal 0, 0, -1 gets from `light` alone
    /// on an object placed by `world`.
    fn lit(light: Light, world: &Matrix, p: [f32; 3]) -> [f32; 4] {
        let setup = Setup {
            world: *world,
            lighting: Some(Lighting {
                lights: of_draw(vec![light], world),
                material: Material {
                    diffuse: [1.0; 4],
                    ..Material::default()
                },
                ..Lighting::default()
            }),
            ..Setup::default()
        };
        let vertex = Vertex {
            position: [p[0], p[1], p[2], 1.0],
            normal: [0.0, 0.0, -1.0],
            ..Vertex::default()
        };
        let layout = Layout::of(FVF_XYZ | FVF_NORMAL).unwrap();
        process(&setup, &[vertex], &layout)[0].diffuse
    }

    /// An object that its world matrix flattens gets no light of a D3DLIGHT
    /// that shines from a place, which can't be told in the object's space.
    /// It gets a directional one's, and a D3DLIGHT2's ("view 0, world 4").
    #[test]
    fn a_flattened_object_gets_no_light_of_a_d3dlight_with_a_place() {
        let at = [0.0, 0.0, 1.0];
        let mut flat = IDENTITY;
        flat[5] = 0.0;
        let (dark, white) = ([0.0, 0.0, 0.0, 1.0], [1.0; 4]);
        assert_eq!(lit(lamp(Law::Light1, LIGHT_POINT), &flat, at), dark);
        assert_eq!(lit(lamp(Law::Light1, LIGHT_DIRECTIONAL), &flat, at), white);
        assert_eq!(lit(lamp(Law::Light1, LIGHT_POINT), &IDENTITY, at), white);
        assert_eq!(lit(lamp(Law::Light2, LIGHT_POINT), &flat, at), white);
    }

    /// The same for the probe's second round (`second_round`).
    #[test]
    fn old_lights_light_through_cameras_and_together_as_windows_98_does() {
        let mut checked = [0; 6];
        let mut on_the_card = 0;
        for (kind, case) in &second_round() {
            case.check(&by_pipeline(&case.setup, case), "the pipeline");
            if on_card(case) {
                case.check(&by_card(&case.setup, case), "the card");
                on_the_card += 1;
            }
            checked[*kind] += 1;
        }
        assert_eq!(checked, [154, 16, 36, 16, 60, 20]);
        assert!(on_the_card > 250, "{on_the_card}");
    }

    /// A D3DLIGHT2 with an infinite range lights a scaled object as it does
    /// one that isn't.
    #[test]
    fn an_infinite_range_leaves_the_light() {
        let endless = Light {
            range: f32::INFINITY,
            ..lamp(Law::Light2, LIGHT_POINT)
        };
        assert_eq!(lit(endless, &WORLDS[3], [0.0; 3]), [1.0; 4]);
    }

    /// A card gets each light with its model, and finite numbers where the
    /// program's structure has others in what its kind doesn't go by. A
    /// D3DLIGHT of a type of its own is a point light.
    #[test]
    fn a_card_gets_each_light_as_its_model_and_finite() {
        use crate::toadforce::level1 as card;
        let nan = f32::NAN;
        let junk = Light {
            range: nan,
            falloff: nan,
            theta: nan,
            phi: nan,
            ambient: [nan; 4],
            ..lamp(Law::Light1, LIGHT_POINT)
        };
        let finite = |l: &card::Light| {
            let numbers = [l.range, l.falloff, l.theta, l.phi];
            let vectors = [l.position, l.direction, l.attenuation].concat();
            numbers
                .iter()
                .chain(&vectors)
                .chain(&l.ambient)
                .all(|n| n.is_finite())
        };
        for kind in [0, LIGHT_POINT, 5, 6] {
            let sent = Light { kind, ..junk }.card();
            assert_eq!((sent.kind, sent.model), (LIGHT_POINT, card::MODEL_THREE));
            assert!(finite(&sent), "{sent:?}");
            assert_eq!(sent.position, junk.position);
        }
        let sun = Light {
            kind: LIGHT_DIRECTIONAL,
            law: Law::Light2,
            position: [nan; 3],
            attenuation: [nan; 3],
            ..junk
        };
        let sent = sun.card();
        assert_eq!(
            (sent.kind, sent.model),
            (LIGHT_DIRECTIONAL, card::MODEL_FIVE)
        );
        assert!(finite(&sent), "{sent:?}");
        assert_eq!(sent.direction, sun.direction);
        // A spot keeps its cone, and a D3DLIGHT2 its range and falloff.
        let spot = Light {
            range: 7.0,
            falloff: 2.0,
            theta: 0.5,
            phi: 1.0,
            ..lamp(Law::Light2, LIGHT_SPOT)
        };
        let sent = spot.card();
        assert_eq!(
            (sent.range, sent.falloff, sent.theta, sent.phi),
            (7.0, 2.0, 0.5, 1.0)
        );
        let first = Light {
            law: Law::Light1,
            ..spot
        }
        .card();
        assert_eq!(
            (first.range, first.falloff, first.theta, first.phi),
            (0.0, 0.0, 0.5, 1.0)
        );
        // One of Direct3D 7 goes as it is.
        assert_eq!(
            lamp(Law::Light7, LIGHT_POINT).card().model,
            card::MODEL_SEVEN
        );
    }

    /// A card lights with up to its count of lights that have a colour. A
    /// D3DLIGHT2's parallel point light goes as a directional one from
    /// where it is, and lights the same. A D3DLIGHT's stays what it is,
    /// which no card lights with.
    #[test]
    fn a_draw_gets_the_lights_a_card_can_take() {
        let world = &WORLDS[2];
        let dark = Light {
            diffuse: [0.0, 0.0, 0.0, 1.0],
            ..lamp(Law::Light1, LIGHT_POINT)
        };
        assert_eq!(of_draw(vec![dark; 3], world), vec![]);
        let point = lamp(Law::Light1, LIGHT_POINT);
        assert!(card_takes(of_draw(vec![point; 8], world)));
        assert!(!card_takes(of_draw(vec![point; 9], world)));
        let mut nine = vec![point; 8];
        nine.push(dark);
        assert!(card_takes(of_draw(nine, world)));
        let parallel = lamp(Law::Light2, LIGHT_PARALLELPOINT);
        let as_sun = of_draw(vec![parallel], world);
        assert_eq!(as_sun[0].kind, LIGHT_DIRECTIONAL);
        assert!(card_takes(as_sun.clone()));
        let first = lamp(Law::Light1, LIGHT_PARALLELPOINT);
        assert!(!card_takes(of_draw(vec![first], world)));
        // As a directional light it gives what it gives as it is.
        let as_it_is = |p: [f32; 3]| {
            let setup = Setup {
                world: *world,
                lighting: Some(Lighting {
                    lights: vec![parallel],
                    material: Material {
                        diffuse: [1.0; 4],
                        specular: [1.0; 4],
                        power: 3.0,
                        ..Material::default()
                    },
                    specular: true,
                    ..Lighting::default()
                }),
                ..Setup::default()
            };
            let sent = Setup {
                lighting: setup.lighting.clone().map(|l| Lighting {
                    lights: as_sun.clone(),
                    ..l
                }),
                ..setup.clone()
            };
            let vertex = Vertex {
                position: [p[0], p[1], p[2], 1.0],
                normal: [0.3, 0.1, -0.9],
                ..Vertex::default()
            };
            let layout = Layout::of(FVF_XYZ | FVF_NORMAL).unwrap();
            let lit = |setup: &Setup| {
                let out = &process(setup, &[vertex], &layout)[0];
                (out.diffuse, out.specular)
            };
            assert_eq!(lit(&setup), lit(&sent));
            lit(&setup).0
        };
        assert!(as_it_is([0.0; 3])[0] > 0.0);
        as_it_is([2.0, 1.0, -3.0]);
    }
}
