//! The OpenGL host against the software renderer: each scene is drawn
//! through the card twice, by the software renderer and through the
//! host with what it drew read back, and the two memories are compared
//! within the bounds of "Where the OpenGL renderer may differ" in
//! `docs/toadforce.md`. Each scene prints the pixels that differ and
//! the largest difference of a channel.
//!
//! They need a desktop OpenGL context:
//! `cargo test --lib toadforce::gl -- --ignored --test-threads=1`.
//! With `TOADFORCE_TEST_GLES=1` in the environment they run on an OpenGL
//! ES context (`test_context_es`), and with `TOADFORCE_TEST_GLES=3.0` on
//! one of whose extensions the renderer uses none.

use super::shader::Caps;
use super::{ToadForceGl, pack_565, widen_565};
use crate::toadforce::format::{Format, Rect, Surface};
use crate::toadforce::gpu::Cause;
use crate::toadforce::level1::encode;
use crate::toadforce::level1::states::*;
use crate::toadforce::level1::*;
use crate::toadforce::raster::{span, texel};
use crate::toadforce::regs;
use crate::toadforce::{Live, ToadForce};
use crate::video::crt::CrtTiming;
use crate::video::shader::Glsl;
use crate::voodoo::gl::tests::{test_context, test_context_es};
use glow::HasContext;
use std::rc::Rc;

const MEMORY: u32 = 32 << 20;
const COLOUR: u32 = 0x10_0000;
const DEPTH: u32 = 0x20_0000;
const TEXTURE: u32 = 0x30_0000;
/// A second render target, which a scene samples as a texture.
const SECOND: u32 = 0x60_0000;
const SIZE: u32 = 64;

/// Position with 1 / w, two colours and two coordinate sets of four
/// numbers: 14 words.
const FVF: u32 = 0x004 | 0x040 | 0x080 | 0x200 | 2 << 16 | 2 << 18;

/// A vertex of layout `FVF`.
#[derive(Clone, Copy)]
struct V {
    x: f32,
    y: f32,
    z: f32,
    rhw: f32,
    diffuse: u32,
    specular: u32,
    /// The first set, and the second, which has the same unless a
    /// scene says otherwise.
    t: [f32; 4],
    t2: Option<[f32; 4]>,
}

fn v(x: f32, y: f32, diffuse: u32, u: f32, t: f32) -> V {
    V {
        x,
        y,
        // A depth no buffer's step is half-way to.
        z: 0.375,
        rhw: 1.0,
        diffuse,
        specular: 0,
        t: [u, t, 0.0, 1.0],
        t2: None,
    }
}

fn words(vertices: &[V]) -> Vec<u32> {
    let mut out = Vec::new();
    for v in vertices {
        out.extend([v.x, v.y, v.z, v.rhw].map(f32::to_bits));
        out.extend([v.diffuse, v.specular]);
        out.extend(v.t.map(f32::to_bits));
        out.extend(v.t2.unwrap_or(v.t).map(f32::to_bits));
    }
    out
}

/// The square from (`x`, `y`) with sides of `size`, as two triangles,
/// with the texture `repeat` times over it. Its corners are a quarter
/// of a pixel off the pixels' centres, so no centre is on an edge and
/// no texel's edge on a centre.
fn quad(x: f32, y: f32, size: f32, diffuse: u32, repeat: f32) -> Vec<V> {
    let (x, y) = (x + 0.25, y + 0.25);
    let corner = |right: bool, down: bool| {
        let (dx, dy) = (right as u8 as f32, down as u8 as f32);
        v(
            x + dx * size,
            y + dy * size,
            diffuse,
            dx * repeat,
            dy * repeat,
        )
    };
    vec![
        corner(false, false),
        corner(true, false),
        corner(false, true),
        corner(true, false),
        corner(true, true),
        corner(false, true),
    ]
}

/// The time of every access of the tests.
pub(super) fn live() -> Live {
    Rig::live()
}

/// A card with a 64x64 render target and a viewport of all of it.
struct Rig {
    card: ToadForce,
    memory: Vec<u8>,
    format: Format,
    depth: Option<Format>,
}

impl Rig {
    fn new(format: Format, depth: Option<Format>) -> Self {
        let mut rig = Rig {
            card: ToadForce::new(MEMORY, 1),
            memory: vec![0; MEMORY as usize],
            format,
            depth,
        };
        rig.card
            .write(regs::LEVEL, 1, &mut rig.memory, Self::live());
        let target = rig.target(COLOUR);
        let viewport = Viewport {
            x: 0,
            y: 0,
            width: SIZE,
            height: SIZE,
            min_z: 0.0,
            max_z: 1.0,
        };
        rig.run(|w| {
            encode::render_target(w, Some(&target));
            encode::viewport(w, &viewport);
        });
        // The triangles of the scenes face either way.
        rig.states(&[(RS_CULLMODE, 1)]);
        rig
    }

    fn live() -> Live {
        Live {
            ns: 0,
            vga: CrtTiming::VGA_400,
        }
    }

    fn surface(&self, offset: u32) -> Surface {
        Surface {
            offset,
            pitch: SIZE * self.format.bytes() + 8,
            width: SIZE,
            height: SIZE,
            format: self.format,
        }
    }

    /// The render target at `offset`, with the rig's depth buffer.
    fn target(&self, offset: u32) -> Target {
        Target {
            colour: self.surface(offset),
            depth: self.depth.map(|format| Depth {
                offset: DEPTH,
                pitch: SIZE * format.bytes(),
                format,
            }),
        }
    }

    /// Have the card show a mode of `width` by `height`.
    fn show(&mut self, width: u32, height: u32) {
        let mode = [
            (regs::MODE_WIDTH, width),
            (regs::MODE_HEIGHT, height),
            (regs::MODE_FORMAT, Format::X8R8G8B8.code()),
            (regs::MODE_PITCH, width * 4),
            (regs::MODE_REFRESH, 60),
            (regs::MODE_ENABLE, 1),
        ];
        for (register, value) in mode {
            self.card
                .write(register, value, &mut self.memory, Self::live());
        }
        assert_eq!(self.card.read(regs::ERROR, Self::live()), 0);
    }

    /// Run the commands `build` writes, which latch no error.
    fn run(&mut self, build: impl FnOnce(&mut Vec<u32>)) {
        let mut words = Vec::new();
        build(&mut words);
        self.card.submit(&words, &mut self.memory, Self::live());
        assert_eq!(self.card.read(regs::ERROR, Self::live()), 0);
    }

    fn states(&mut self, pairs: &[(u32, u32)]) {
        self.run(|w| encode::render_state(w, pairs));
    }

    fn stage(&mut self, stage: u32, pairs: &[(u32, u32)]) {
        self.run(|w| encode::stage_state(w, stage, pairs));
    }

    /// Draw `vertices` as a list of triangles.
    fn draw(&mut self, vertices: &[V]) {
        let words = words(vertices);
        self.run(|w| encode::draw(w, 4, FVF, vertices.len() as u32, &words));
    }

    fn clear(&mut self, flags: u32, colour: u32, z: f32, stencil: u32, rects: &[Rect]) {
        self.run(|w| encode::clear(w, flags, colour, z, stencil, rects));
    }

    /// Define the texture `t` as `handle` and put it on `stage`, which
    /// takes its colour and alpha.
    fn texture(&mut self, stage: u32, handle: u32, t: &Texture) {
        self.run(|w| {
            encode::define_texture(w, handle, t);
            encode::set_texture(w, stage, handle);
        });
        self.stage(
            stage,
            &[
                (TSS_COLOROP, OP_SELECT_ARG1),
                (TSS_COLORARG1, ARG_TEXTURE),
                (TSS_ALPHAOP, OP_SELECT_ARG1),
                (TSS_ALPHAARG1, ARG_TEXTURE),
            ],
        );
    }

    /// Write the levels of a texture of `format` (and its six faces
    /// with `cube`) from `at` on, each texel from `texel(level, face,
    /// x, y)`, and give its description.
    fn texels(
        &mut self,
        at: u32,
        format: Format,
        size: u32,
        levels: u32,
        cube: bool,
        texel: impl Fn(u32, u32, u32, u32) -> u32,
    ) -> Texture {
        let bytes = format.bytes();
        let mut images = Vec::new();
        let mut offset = at;
        for level in 0..levels {
            let side = (size >> level).max(1);
            for face in 0..if cube { 6 } else { 1 } {
                images.push((offset, side * bytes));
                for y in 0..side {
                    for x in 0..side {
                        let value = texel(level, face, x, y).to_le_bytes();
                        let to = (offset + (y * side + x) * bytes) as usize;
                        self.memory[to..to + bytes as usize]
                            .copy_from_slice(&value[..bytes as usize]);
                    }
                }
                offset += side * side * bytes;
            }
        }
        Texture {
            format,
            width: size,
            height: size,
            levels,
            cube,
            images,
            ..Texture::default()
        }
    }
}

/// A pattern with no two neighbours alike: a colour for each texel of
/// each level and face.
fn pattern(level: u32, face: u32, x: u32, y: u32) -> u32 {
    let n = x
        .wrapping_mul(0x9E37_79B9)
        .wrapping_add(y.wrapping_mul(0x85EB_CA6B))
        .wrapping_add((level * 7 + face).wrapping_mul(0xC2B2_AE35));
    n ^ n >> 15
}

/// A smooth ramp: red across, green down, blue by the level and the
/// face, alpha across and down.
fn ramp(side: u32) -> impl Fn(u32, u32, u32, u32) -> u32 {
    move |level, face, x, y| {
        let side = (side >> level).max(1);
        let (r, g) = (x * 255 / side.max(2), y * 255 / side.max(2));
        let b = 40 * level + 30 * face;
        let a = 255 - (x + y) * 255 / (2 * side);
        a << 24 | r << 16 | g << 8 | b
    }
}

/// How far the host may be from the software renderer.
#[derive(Clone, Copy)]
struct Bound {
    /// The largest difference of a channel of the colour buffer, in
    /// 255ths, or in steps of a 5-6-5 target's fields.
    channel: u32,
    /// The pixels that may differ by more: those a triangle's edge or
    /// a texel's edge runs through.
    outliers: u32,
    /// The largest difference of a depth, in the buffer's steps.
    depth: u32,
    /// The largest mean over the colour buffers of each pixel's largest
    /// difference of a channel, for what the host draws in its own way
    /// (anisotropic filtering), where a pixel says little.
    mean: Option<f64>,
}

/// One in 255 of a channel, or one step of a 16-bit target, and
/// nothing else.
const CLOSE: Bound = Bound {
    channel: 1,
    outliers: 0,
    depth: 1,
    mean: None,
};

/// What a scene is drawn on.
pub(super) struct Bench {
    gl: Rc<glow::Context>,
    /// `TOADFORCE_TEST_GLES`.
    gles: Option<String>,
    /// Make hosts as on a GPU without anisotropic filtering, so the
    /// shader samples an anisotropic texture (`shader::native`).
    flat: std::cell::Cell<bool>,
    /// `toadforce_scale` of the hosts, on a screen of the targets' size.
    scale: std::cell::Cell<u32>,
}

/// A bench on a new context. The window that keeps the context stays
/// in the test's own variable, which is dropped after the bench and
/// the hosts made on it.
macro_rules! bench {
    ($bench:ident, $title:literal) => {
        let gles = std::env::var("TOADFORCE_TEST_GLES").ok();
        let context = match gles {
            Some(_) => test_context_es($title),
            None => test_context($title),
        };
        let $bench = Bench {
            gl: Rc::new(context.gl),
            gles,
            flat: std::cell::Cell::new(false),
            scale: std::cell::Cell::new(1),
        };
    };
}

impl Bench {
    /// The shaders' language on the bench's context.
    fn glsl(&self) -> Glsl {
        match self.gles {
            Some(_) => Glsl::Es300,
            None => Glsl::Gl150,
        }
    }

    pub(super) fn host(&self) -> Box<ToadForceGl> {
        let gl = Rc::clone(&self.gl);
        let host = match self.gles.as_deref() {
            None => ToadForceGl::new(gl, self.glsl()),
            Some("3.0") => {
                let least = Caps {
                    es: true,
                    clamp: false,
                    border: false,
                    mixed: false,
                    uploads: false,
                    parts: false,
                    copies: false,
                };
                ToadForceGl::with_caps(gl, self.glsl(), least)
            }
            Some(_) => ToadForceGl::new(gl, self.glsl()),
        };
        let mut host = host.unwrap();
        if self.gles.as_deref() == Some("3.0") {
            host.anisotropy = 0.0;
        }
        if self.flat.get() {
            host.anisotropy = 0.0;
        }
        host.set_scale(self.scale.get());
        for note in host.take_notes() {
            println!("{note}");
        }
        Box::new(host)
    }

    /// Draw `scene` in software and through the host on targets of
    /// `format`, and compare card memory within `bound`. Gives the
    /// draws the host declined.
    fn compare(
        &self,
        name: &str,
        format: Format,
        depth: Option<Format>,
        bound: Bound,
        scene: impl Fn(&mut Rig),
    ) -> u64 {
        let mut software = Rig::new(format, depth);
        scene(&mut software);
        let mut hosted = Rig::new(format, depth);
        hosted.show(SIZE, SIZE);
        hosted.card.set_host(Some(self.host()), &mut hosted.memory);
        scene(&mut hosted);
        hosted.card.settle(&mut hosted.memory, None);
        let host = &hosted.card.describe(Rig::live())["host"];
        let declined = host["declined_draws"].as_u64().unwrap();
        let transformed = &host["counts"]["transformed_runs"];

        // The colour buffers, channel by channel.
        let (mut differing, mut largest, mut outliers, mut sum) = (0, 0, 0, 0u64);
        let mut first = None;
        for offset in [COLOUR, SECOND] {
            let surface = software.surface(offset);
            for y in 0..SIZE {
                for x in 0..SIZE {
                    let at = surface.at(x, y);
                    let pixel = |rig: &Rig| {
                        let mut word = [0; 4];
                        let bytes = format.bytes() as usize;
                        word[..bytes].copy_from_slice(&rig.memory[at..at + bytes]);
                        u32::from_le_bytes(word)
                    };
                    let (a, b) = (pixel(&software), pixel(&hosted));
                    if a == b {
                        continue;
                    }
                    let fields: &[(u32, u32)] = match format {
                        Format::R5G6B5 => &[(11, 31), (5, 63), (0, 31)],
                        _ => &[(24, 255), (16, 255), (8, 255), (0, 255)],
                    };
                    let worst = fields
                        .iter()
                        .map(|&(shift, mask)| (a >> shift & mask).abs_diff(b >> shift & mask))
                        .max()
                        .unwrap();
                    differing += 1;
                    sum += worst as u64;
                    largest = largest.max(worst);
                    if worst > bound.channel {
                        outliers += 1;
                        first.get_or_insert((x, y, a, b));
                    }
                }
            }
        }
        // The depth buffer, with the stencil.
        let (mut depth_differing, mut depth_largest, mut stencil_differing) = (0, 0, 0);
        if let Some(depth) = depth {
            let bytes = depth.bytes() as usize;
            for i in 0..(SIZE * SIZE) as usize {
                let at = DEPTH as usize + i * bytes;
                let value = |rig: &Rig| {
                    let mut word = [0; 4];
                    word[..bytes].copy_from_slice(&rig.memory[at..at + bytes]);
                    u32::from_le_bytes(word)
                };
                let (a, b) = (value(&software), value(&hosted));
                let (a, b, sa, sb) = match depth {
                    Format::D16 => (a, b, 0, 0),
                    _ => (a >> 8, b >> 8, a & 0xFF, b & 0xFF),
                };
                if a != b {
                    if a.abs_diff(b) > bound.depth && depth_largest <= bound.depth {
                        println!("  depth at {i}: software {a}, host {b}");
                    }
                    depth_differing += 1;
                    depth_largest = depth_largest.max(a.abs_diff(b));
                }
                stencil_differing += (sa != sb) as u32;
            }
        }
        let mean = sum as f64 / (2 * SIZE * SIZE) as f64;
        println!(
            "{name} ({format:?}): {differing} pixels differ, largest {largest}, \
             mean {mean:.3}, {outliers} over {}; depth {depth_differing} differ, \
             largest {depth_largest}; stencil {stencil_differing} differ; {declined} declined; \
             {transformed} transformed",
            bound.channel,
        );
        if let Some((x, y, a, b)) = first {
            println!("  first over the bound at ({x}, {y}): software {a:08X}, host {b:08X}");
        }
        // A scene compared by its mean has `channel` for the most a
        // pixel may differ by.
        match bound.mean {
            Some(most) => {
                assert!(mean <= most, "{name}: colour, mean");
                assert_eq!(outliers, 0, "{name}: colour, largest");
            }
            None => assert!(outliers <= bound.outliers, "{name}: colour"),
        }
        // A depth the shader writes (`shader::Special::edge`) comes from two
        // interpolated numbers: a step or two of 24 bits more.
        let written = self.gles.as_deref() == Some("3.0") && depth != Some(Format::D16);
        let most = bound.depth + if written { 2 } else { 0 };
        assert!(depth_largest <= most, "{name}: depth");
        assert_eq!(stencil_differing, 0, "{name}: stencil");
        declined
    }

    /// `compare` on a 32-bit target with a 16-bit depth buffer, with
    /// nothing declined.
    fn close(&self, name: &str, scene: impl Fn(&mut Rig)) {
        self.within(name, 1, scene);
    }

    /// `close` with the same colours. Where no texture is sampled the
    /// card works out the colours of a line's and a point's pixels and
    /// the host fills them in unchanged, so they agree on any GPU.
    fn exact(&self, name: &str, scene: impl Fn(&mut Rig)) {
        self.within(name, 0, scene);
    }

    /// `close` with channels at most `channel` apart.
    fn within(&self, name: &str, channel: u32, scene: impl Fn(&mut Rig)) {
        let bound = Bound { channel, ..CLOSE };
        let declined = self.compare(name, Format::A8R8G8B8, Some(Format::D16), bound, scene);
        assert_eq!(declined, 0, "{name}");
    }

    /// The bound of a sample of `pattern`, whose neighbours differ by
    /// up to all of a channel's range. A cube map is the host's filter
    /// to sample: with the linear filter (2) it rounds each weight
    /// where the card cuts it off, and it works the face's coordinates
    /// out in its own arithmetic. The shader samples the others with
    /// the card's weights, which are one of 256 apart where a
    /// coordinate comes out a little to the other side of a step.
    fn sampled(&self, name: &str, filter: u32, cube: bool, scene: impl Fn(&mut Rig)) {
        let channel = match (filter, cube) {
            (2, true) => 3,
            _ => 1,
        };
        self.within(name, channel, scene);
    }
}

const WHITE: u32 = 0xFFFF_FFFF;

/// The textures over a surface the host drew into go, however often it
/// was asked about before, and all of them are looked at only for a
/// surface that may have one.
#[test]
fn textures_over_a_drawn_surface_go_and_the_others_are_looked_at_once() {
    use super::{Texels, Textures, pipeline, texture::has_key};
    let surface = |offset, format| Surface {
        offset,
        pitch: 128,
        width: 64,
        height: 64,
        format,
    };
    let texture = |offset, format| Texture {
        format,
        width: 64,
        height: 64,
        levels: 1,
        images: vec![(offset, 128)],
        ..Texture::default()
    };
    let add = |textures: &mut Textures, texture: &Texture| {
        assert!(has_key(texture.format));
        let mut ranges = Vec::new();
        pipeline::texture_reads(texture, |r| {
            ranges.push(((r.0 as u32, r.1 as u32), Default::default()));
        });
        let texels = Texels {
            gl: glow::NativeTexture(std::num::NonZeroU32::MIN),
            key: None,
            ranges,
            sources: vec![None],
            seen: 0,
            sampling: None,
            key_sampling: None,
            used: 0,
        };
        textures.insert(texture.clone(), texels);
    };
    let dropped = |textures: &mut Textures, surface: Surface| {
        let mut n = 0;
        textures.drop_over(&[surface], |_| n += 1);
        n
    };
    let mut textures = Textures::default();
    let target = surface(COLOUR, Format::R5G6B5);
    add(&mut textures, &texture(TEXTURE, Format::A4R4G4B4));
    assert_eq!(dropped(&mut textures, target), 0);
    assert_eq!(dropped(&mut textures, target), 0);
    assert_eq!(textures.scans, 1, "nothing over it came since");
    // Elsewhere, and an image that is the surface itself: both stay.
    add(&mut textures, &texture(SECOND, Format::A4R4G4B4));
    add(&mut textures, &texture(COLOUR, Format::R5G6B5));
    assert_eq!(dropped(&mut textures, target), 0);
    assert_eq!((textures.scans, textures.len()), (1, 3));
    // Over it, as other pixels: one goes, and only that one.
    add(&mut textures, &texture(COLOUR + 256, Format::A4R4G4B4));
    assert_eq!(dropped(&mut textures, target), 1);
    assert_eq!((textures.scans, textures.len()), (2, 3));
    // Many other surfaces later it is looked at anew.
    for i in 0..Textures::APART as u32 {
        let other = surface(DEPTH + i * 0x2000, Format::D16);
        assert_eq!(dropped(&mut textures, other), 0);
    }
    let scans = textures.scans;
    assert_eq!(dropped(&mut textures, target), 0);
    assert_eq!(textures.scans, scans + 1);
}

#[test]
fn a_read_back_packs_each_pixel_as_the_rasteriser_does() {
    // Every value in each channel, and an odd count of pixels.
    let colours = (0..=256u32).map(|v| [v as u8, !v as u8, (v * 7) as u8, v as u8]);
    let pixels: Vec<u8> = colours.clone().flatten().collect();
    let mut packed = vec![1; 7];
    pack_565(&pixels, &mut packed);
    let expected = colours.map(|c| (span::pack(Format::R5G6B5, c) as u16).to_le_bytes());
    assert_eq!(packed, expected.flatten().collect::<Vec<u8>>());
}

#[test]
fn a_16_bit_pixel_goes_up_as_the_rasteriser_reads_it() {
    let pixels: Vec<u8> = (0..=u16::MAX).flat_map(u16::to_le_bytes).collect();
    let wide = widen_565(&pixels);
    let expected = (0..=u16::MAX).flat_map(|p| texel::decode(Format::R5G6B5, u32::from(p)));
    assert!(expected.eq(wide.iter().copied()));
    // And comes back as it was.
    let mut back = Vec::new();
    pack_565(&wide, &mut back);
    assert!(back == pixels);
}

/// A run of commands that drew ends with a flush, so the GPU starts on
/// the draws while the program runs on. A run that gave the GPU nothing
/// has none, and nor has one whose last host work was a read-back,
/// which waited for every command before it.
#[test]
#[ignore = "requires a desktop OpenGL context"]
fn a_run_that_drew_is_flushed_and_one_that_didnt_isnt() {
    use crate::toadforce::gpu::{Clear, Host, Pages};
    bench!(bench, "toadforce flushes");
    let mut rig = Rig::new(Format::X8R8G8B8, None);
    rig.card.set_host(Some(bench.host()), &mut rig.memory);
    let flushes = |rig: &Rig| {
        let status = rig.card.describe(Rig::live());
        status["host"]["counts"]["flushes"].as_u64().unwrap()
    };
    rig.clear(1, 0xFF10_2030, 1.0, 0, &[]);
    let before = flushes(&rig);
    rig.draw(&quad(4.0, 4.0, 40.0, 0xFFFF_0000, 1.0));
    assert_eq!(flushes(&rig), before + 1);
    // A run that only sets states queues nothing for the GPU.
    rig.states(&[(RS_CULLMODE, 1)]);
    assert_eq!(flushes(&rig), before + 1);
    // A read-back between runs, after the draw's run was flushed, adds
    // none either.
    rig.card.settle(&mut rig.memory, None);
    rig.states(&[(RS_CULLMODE, 1)]);
    assert_eq!(flushes(&rig), before + 1);

    // On the host by itself: a read after the host's last command
    // waited for it, so the end of the run flushes nothing, and without
    // the read it flushes.
    let mut host = bench.host();
    let surface = Surface {
        offset: 0,
        pitch: SIZE * 4,
        width: SIZE,
        height: SIZE,
        format: Format::X8R8G8B8,
    };
    let mut memory = vec![0; (SIZE * SIZE * 4) as usize];
    let pages = Pages::default();
    let all = rect(0, 0, SIZE, SIZE);
    let clear = Clear {
        surface,
        rects: std::slice::from_ref(&all),
        value: 0xFF10_2030,
        mask: 0xFFFF_FFFF,
        beside: None,
    };
    assert_eq!(host.clear(&clear, &memory, &pages), Some(surface));
    assert!(host.read_back_rows(&surface, (0, 32), &mut memory, false));
    host.submit();
    assert_eq!(host.flushes, 0);
    assert_eq!(host.clear(&clear, &memory, &pages), Some(surface));
    host.submit();
    assert_eq!(host.flushes, 1);
}

/// A clear of the colours and one of the depth go into one framebuffer
/// with both, that of the draws after them: a GPU that draws in tiles
/// would store and load the buffers again between several. The picture
/// is that of two clears apart.
#[test]
#[ignore = "requires a desktop OpenGL context"]
fn clears_of_a_target_are_in_one_pass() {
    use crate::toadforce::gpu::{Clear, Host, Pages};
    bench!(bench, "toadforce clears");
    let mut host = bench.host();
    let surface = |offset, format| Surface {
        offset,
        pitch: SIZE * 4,
        width: SIZE,
        height: SIZE,
        format,
    };
    let colour = surface(0, Format::X8R8G8B8);
    let depth = surface(SIZE * SIZE * 4, Format::D24X8);
    let mut memory = vec![0; (SIZE * SIZE * 8) as usize];
    let pages = Pages::default();
    let all = rect(0, 0, SIZE, SIZE);
    let both = |host: &mut super::ToadForceGl, colours: u32, depths: u32| {
        for (surface, beside, value) in [(colour, depth, colours), (depth, colour, depths)] {
            let clear = Clear {
                surface,
                rects: std::slice::from_ref(&all),
                value,
                mask: 0xFFFF_FFFF,
                beside: Some(beside),
            };
            assert_eq!(host.clear(&clear, &memory, &pages), Some(surface));
        }
    };
    // The first makes the copies.
    both(&mut host, 0xFF10_2030, 0);
    let before = host.target_changes;
    both(&mut host, 0xFF40_5060, 0xFFFF_FFFF);
    both(&mut host, 0xFF70_8090, 0xFFFF_FFFF);
    assert_eq!(host.target_changes, before);
    assert!(host.read_back(&colour, &mut memory, None));
    assert!(host.read_back(&depth, &mut memory, None));
    let (colours, depths) = memory.as_chunks::<4>().0.split_at((SIZE * SIZE) as usize);
    assert!(colours.iter().all(|&p| u32::from_le_bytes(p) & 0xFF_FFFF == 0x70_8090));
    assert!(depths.iter().all(|&p| u32::from_le_bytes(p) >> 8 == 0xFF_FFFF));
}

#[test]
#[ignore = "requires a desktop OpenGL context"]
fn triangles_without_textures_agree() {
    bench!(bench, "toadforce triangles");
    // SAFETY: the bench's context is current.
    let renderer = unsafe { bench.gl.get_parameter_string(glow::RENDERER) };
    println!("the host's renderer: {renderer}");
    let gouraud = |rig: &mut Rig| {
        rig.clear(1, 0xFF10_2030, 1.0, 0, &[]);
        // Whole coordinates: centres on the edges, by the fill rule.
        rig.draw(&[
            v(2.0, 3.0, 0xFFFF_0000, 0.0, 0.0),
            v(60.0, 10.0, 0x8000_FF00, 0.0, 0.0),
            v(8.0, 58.0, 0x4000_00FF, 0.0, 0.0),
        ]);
        // Two triangles that share an edge, with different w.
        let mut pair = quad(20.0, 20.0, 30.0, 0xC0FF_FF00, 1.0);
        pair[1].rhw = 0.25;
        pair[3].rhw = 0.25;
        pair[4].diffuse = 0xFF00_FFFF;
        rig.draw(&pair);
    };
    for format in [Format::A8R8G8B8, Format::X8R8G8B8, Format::R5G6B5] {
        assert_eq!(bench.compare("gouraud", format, None, CLOSE, gouraud), 0);
    }
    // Pixel centres at half coordinates, and flat shading from the
    // first and from the last vertex.
    for last in [0, 1] {
        bench.close("flat", |rig| {
            rig.states(&[
                (RS_SHADEMODE, 1),
                (RS_PIXEL_CENTRE, 1),
                (RS_FLAT_VERTEX, last),
            ]);
            rig.draw(&[
                v(2.5, 3.5, 0xFFFF_0000, 0.0, 0.0),
                v(60.5, 10.5, 0xFF00_FF00, 0.0, 0.0),
                v(8.5, 58.5, 0xFF00_00FF, 0.0, 0.0),
            ]);
            gouraud(rig);
        });
    }
}

/// `quad` at one depth.
fn quad_z(x: f32, y: f32, size: f32, diffuse: u32, z: f32) -> Vec<V> {
    let mut q = quad(x, y, size, diffuse, 1.0);
    q.iter_mut().for_each(|v| v.z = z);
    q
}

/// A square of all the target with a colour at each corner.
fn gradient(rig: &mut Rig, corners: [u32; 4]) {
    let mut q = quad(-1.0, -1.0, 66.0, WHITE, 1.0);
    for v in &mut q {
        let corner = (v.t[0] as usize) + 2 * (v.t[1] as usize);
        v.diffuse = corners[corner];
    }
    rig.draw(&q);
}

/// How far a depth may be off in a buffer of `depth`: a step of 16
/// bits, and of 24 what single precision leaves of them.
fn close(depth: Format) -> Bound {
    Bound {
        depth: if depth == Format::D16 { 1 } else { 4 },
        ..CLOSE
    }
}

/// What a draw looks up: its state's program once, however many draws
/// have the state and however often a draw asks for it, and each
/// texture it samples once. The program that leaves out the depths
/// outside the range has a key of its own, looked up for each run that
/// needs it.
#[test]
#[ignore = "requires a desktop OpenGL context"]
fn a_draw_looks_its_program_and_textures_up_once() {
    bench!(bench, "toadforce lookups");
    let mut rig = Rig::new(Format::X8R8G8B8, Some(Format::D16));
    rig.card.set_host(Some(bench.host()), &mut rig.memory);
    let counted = |rig: &Rig| {
        let counts = &rig.card.describe(Rig::live())["host"]["counts"];
        ["program_lookups", "texture_lookups"].map(|name| counts[name].as_u64().unwrap())
    };
    // A new host has drawn already (`ToadForceGl::try_draw`).
    let mut start = counted(&rig);
    let lookups = |rig: &Rig, start: [u64; 2]| {
        let now = counted(rig);
        [now[0] - start[0], now[1] - start[1]]
    };
    let texture = rig.texels(TEXTURE, Format::X8R8G8B8, 16, 1, false, ramp(16));
    rig.texture(0, 1, &texture);
    rig.clear(CLEAR_COLOUR | CLEAR_DEPTH, 0xFF20_2020, 1.0, 0, &[]);
    rig.states(&[(RS_ZENABLE, 1), (RS_ZFUNC, 8)]);
    assert_eq!(lookups(&rig, start), [0, 0]);
    let inside = quad_z(4.0, 4.0, 20.0, 0xFFFF_FFFF, 0.5);
    rig.draw(&inside);
    assert_eq!(lookups(&rig, start), [1, 1]);
    // The same state, whose program is known.
    rig.draw(&inside);
    assert_eq!(lookups(&rig, start), [1, 2]);
    // A vertex outside the range needs the other program.
    let outside = quad_z(30.0, 4.0, 20.0, 0xFFFF_FFFF, 1.5);
    rig.draw(&outside);
    assert_eq!(lookups(&rig, start), [2, 3]);
    // A command that sets a state has the next draw lowered again.
    rig.states(&[(RS_ZFUNC, 4)]);
    rig.draw(&inside);
    assert_eq!(lookups(&rig, start), [3, 4]);
    // Another host knows nothing of what the first kept, and keeps
    // its own in its place.
    rig.card.set_host(Some(bench.host()), &mut rig.memory);
    start = counted(&rig);
    rig.draw(&inside);
    assert_eq!(lookups(&rig, start), [1, 1]);
    rig.draw(&inside);
    assert_eq!(lookups(&rig, start), [1, 2]);
}

/// A state gets the program it draws with and no other: a compile holds
/// the program up, for over 100 ms on some hosts.
#[test]
#[ignore = "requires a desktop OpenGL context"]
fn a_state_gets_only_the_program_it_draws_with() {
    bench!(bench, "toadforce programs");
    let mut rig = Rig::new(Format::X8R8G8B8, Some(Format::D16));
    rig.card.set_host(Some(bench.host()), &mut rig.memory);
    let counted = |rig: &Rig| {
        let counts = &rig.card.describe(Rig::live())["host"]["counts"];
        ["programs", "transforming_programs"].map(|name| counts[name].as_u64().unwrap())
    };
    let [screen, transforming] = counted(&rig);
    rig.clear(3, 0xFF10_2030, 1.0, 0, &[]);
    rig.states(&[(RS_LIGHTING, 0), (RS_ZENABLE, 1)]);
    perspective(&mut rig, 0.25, 0.3, 4.0);
    in_space(&mut rig);
    assert_eq!(counted(&rig), [screen, transforming + 1]);
    // Vertices on the screen need the other one.
    rig.draw(&quad_z(4.0, 4.0, 20.0, 0xFFFF_FFFF, 0.5));
    assert_eq!(counted(&rig), [screen + 1, transforming + 1]);
}

/// A texture that goes gives its slot to the next, and the others keep
/// theirs.
#[test]
fn a_texture_keeps_its_slot_until_it_goes() {
    use super::{Texels, Textures};
    let gl = |name: u32| glow::NativeTexture(std::num::NonZeroU32::new(name).unwrap());
    let texels = |name: u32| Texels {
        gl: gl(name),
        key: None,
        ranges: Vec::new(),
        sources: Vec::new(),
        seen: 0,
        sampling: None,
        key_sampling: None,
        used: 0,
    };
    let of = |width: u32| Texture {
        width,
        ..Texture::default()
    };
    let mut textures = Textures::default();
    let slots = [1, 2, 3].map(|n| textures.insert(of(n), texels(n)));
    let mut gone = Vec::new();
    textures.retain(|texture, _| texture.width != 2, |t| gone.push(t.gl));
    assert_eq!(gone, [gl(2)]);
    assert_eq!(textures.len(), 2);
    assert_eq!(textures.find(&of(2)), None);
    for n in [1, 3] {
        let slot = textures.find(&of(n)).unwrap();
        assert_eq!(slot, slots[n as usize - 1]);
        assert_eq!(textures.at(slot).gl, gl(n));
    }
    assert_eq!(textures.insert(of(4), texels(4)), slots[1]);
    assert_eq!(textures.at(slots[1]).gl, gl(4));
    assert_eq!(textures.slots.len(), 3);
    textures.retain(|_, _| false, |t| gone.push(t.gl));
    gone.sort_by_key(|t| t.0);
    assert_eq!(gone, [1, 2, 3, 4].map(gl));
    assert_eq!(textures.len(), 0);
}

#[test]
#[ignore = "requires a desktop OpenGL context"]
fn depth_tests_and_the_bias_agree() {
    bench!(bench, "toadforce depth");
    for depth in [Format::D16, Format::D24S8, Format::D24X8] {
        for func in 1..=8 {
            let name = format!("depth func {func} {depth:?}");
            let scene = |rig: &mut Rig| {
                rig.clear(CLEAR_COLOUR | CLEAR_DEPTH, 0xFF20_2020, 0.75, 0, &[]);
                rig.states(&[(RS_ZENABLE, 1), (RS_ZFUNC, func)]);
                // Nearer than the clear, at its depth, and beyond it.
                rig.draw(&quad_z(2.0, 2.0, 28.0, 0xFFFF_0000, 0.25));
                rig.draw(&quad_z(18.0, 18.0, 28.0, 0xFF00_FF00, 0.75));
                rig.draw(&quad_z(34.0, 4.0, 26.0, 0xFF00_00FF, 0.875));
                // A slope through all of them, which doesn't write.
                rig.states(&[(RS_ZWRITEENABLE, 0)]);
                let mut slope = quad(0.0, 30.0, 62.0, 0xFFFF_FF00, 1.0);
                slope.iter_mut().for_each(|v| v.z = 0.05 + 0.9 * v.t[0]);
                rig.draw(&slope);
                rig.states(&[(RS_ZWRITEENABLE, 1)]);
                slope.iter_mut().for_each(|v| v.y -= 28.0);
                rig.draw(&slope);
            };
            assert_eq!(
                bench.compare(&name, Format::X8R8G8B8, Some(depth), close(depth), scene),
                0
            );
        }
        // The same depth passes "less" only with a bias, which stops
        // at the nearest depth.
        let name = format!("depth bias {depth:?}");
        let scene = |rig: &mut Rig| {
            rig.clear(CLEAR_COLOUR | CLEAR_DEPTH, 0xFF20_2020, 1.0, 0, &[]);
            rig.states(&[(RS_ZENABLE, 1), (RS_ZFUNC, 2)]);
            rig.draw(&quad_z(2.0, 2.0, 50.0, 0xFFFF_0000, 0.625));
            rig.draw(&quad_z(6.0, 6.0, 20.0, 0xFF00_FF00, 0.625));
            for (bias, x) in [(1, 20.0), (5, 30.0), (16, 40.0)] {
                rig.states(&[(RS_ZBIAS, bias)]);
                rig.draw(&quad_z(x, 20.0, 9.0, 0xFF00_00FF + (bias << 12), 0.625));
            }
            rig.draw(&quad_z(4.0, 54.0, 8.0, 0xFFFF_FFFF, 0.0));
            rig.draw(&quad_z(8.0, 56.0, 8.0, 0xFF80_8080, 0.0));
        };
        assert_eq!(
            bench.compare(&name, Format::X8R8G8B8, Some(depth), close(depth), scene),
            0
        );
    }
}

/// The bound of a blend into a target of `format`: one in 255, and a few
/// steps of a 5-6-5 target, which the host keeps in 8 bits a channel and
/// whose layers are rounded only when read back.
fn blended(format: Format) -> Bound {
    Bound {
        channel: if format == Format::R5G6B5 { 3 } else { 1 },
        ..CLOSE
    }
}

#[test]
#[ignore = "requires a desktop OpenGL context"]
fn blends_and_write_masks_agree() {
    bench!(bench, "toadforce blend");
    let pairs = [
        (5, 6),
        (2, 2),
        (1, 3),
        (9, 1),
        (3, 4),
        (7, 8),
        (10, 9),
        (11, 2),
        (12, 1),
        (13, 1),
        (2, 6),
        // The two that set both factors, as the pixel's: none of it.
        (2, 12),
        (5, 13),
        (12, 13),
    ];
    let layers = |rig: &mut Rig| {
        rig.clear(CLEAR_COLOUR, 0x6020_4060, 1.0, 0, &[]);
        gradient(rig, [0xFFFF_0000, 0x8000_FF00, 0x4000_00FF, 0x00FF_FFFF]);
    };
    let over = |rig: &mut Rig| {
        let mut q = quad(6.0, 6.0, 50.0, WHITE, 1.0);
        for v in &mut q {
            let (right, down) = (v.t[0] as u32, v.t[1] as u32);
            v.diffuse =
                (0x30 + 0xC0 * right) << 24 | 0xFF_8020 >> (8 * down) | 0xC0 << (16 * right);
        }
        rig.draw(&q);
    };
    for format in [Format::A8R8G8B8, Format::X8R8G8B8, Format::R5G6B5] {
        let bound = blended(format);
        for (src, dst) in pairs {
            let name = format!("blend {src} {dst}");
            let scene = |rig: &mut Rig| {
                layers(rig);
                rig.states(&[
                    (RS_ALPHABLENDENABLE, 1),
                    (RS_SRCBLEND, src),
                    (RS_DESTBLEND, dst),
                ]);
                over(rig);
            };
            assert_eq!(bench.compare(&name, format, None, bound, scene), 0);
        }
        for op in 2..=5 {
            let name = format!("blend op {op}");
            let scene = |rig: &mut Rig| {
                layers(rig);
                rig.states(&[
                    (RS_ALPHABLENDENABLE, 1),
                    (RS_SRCBLEND, 5),
                    (RS_DESTBLEND, 2),
                    (RS_BLENDOP, op),
                ]);
                over(rig);
            };
            assert_eq!(bench.compare(&name, format, None, bound, scene), 0);
        }
        // The channels the mask leaves, with a blend and without, and
        // the clip rectangle of a scissor and of a small viewport.
        for mask in [0x1, 0x6, 0x8, 0xB, 0x0] {
            for blend in [0, 1] {
                let name = format!("mask {mask:X} blend {blend}");
                let scene = |rig: &mut Rig| {
                    layers(rig);
                    rig.states(&[(RS_COLORWRITEENABLE, mask), (RS_ALPHABLENDENABLE, blend)]);
                    rig.states(&[(RS_SRCBLEND, 5), (RS_DESTBLEND, 6)]);
                    over(rig);
                    rig.states(&[(RS_COLORWRITEENABLE, 0xF)]);
                    rig.run(|w| encode::scissor(w, true, [10, 12, 30, 20]));
                    over(rig);
                    let viewport = Viewport {
                        x: 20,
                        y: 8,
                        width: 30,
                        height: 40,
                        min_z: 0.0,
                        max_z: 1.0,
                    };
                    rig.run(|w| {
                        encode::scissor(w, false, [0; 4]);
                        encode::viewport(w, &viewport);
                    });
                    rig.states(&[(RS_SRCBLEND, 2), (RS_DESTBLEND, 2)]);
                    over(rig);
                };
                assert_eq!(bench.compare(&name, format, None, bound, scene), 0);
            }
        }
    }
}

/// The states of a filter: 1 for the nearest texel, 2 for linear.
fn filter(rig: &mut Rig, stage: u32, mag: u32, min: u32, mip: u32) {
    rig.stage(
        stage,
        &[
            (TSS_MAGFILTER, mag),
            (TSS_MINFILTER, min),
            (TSS_MIPFILTER, mip),
        ],
    );
}

/// A texture of every format, 8 texels a side, at `TEXTURE`.
fn formats(rig: &mut Rig) -> Vec<Texture> {
    use Format::*;
    let mut out = Vec::new();
    for format in [
        A8, L8, A8L8, R5G6B5, X1R5G5B5, A1R5G5B5, A4R4G4B4, X8R8G8B8, A8R8G8B8, V8U8, L6V5U5,
        X8L8V8U8,
    ] {
        out.push(rig.texels(
            TEXTURE + 0x1000 * out.len() as u32,
            format,
            8,
            1,
            false,
            pattern,
        ));
    }
    // A palette's 256 colours after its texels.
    let mut p8 = rig.texels(TEXTURE + 0x10000, P8, 8, 1, false, pattern);
    for i in 0..256u32 {
        let at = (TEXTURE + 0x11000 + 4 * i) as usize;
        rig.memory[at..at + 4].copy_from_slice(&pattern(3, 0, i, 7).to_le_bytes());
    }
    p8.palette = Some(TEXTURE + 0x11000);
    out.push(p8);
    // Blocks of any bytes are blocks.
    for (i, format) in [DXT1, DXT2, DXT3, DXT4, DXT5].into_iter().enumerate() {
        let at = TEXTURE + 0x20000 + 0x1000 * i as u32;
        for b in 0..64u32 {
            rig.memory[(at + b) as usize] = (pattern(1, i as u32, b, 3) >> 9) as u8;
        }
        out.push(Texture {
            format,
            width: 8,
            height: 8,
            levels: 1,
            images: vec![(at, format.line_bytes(8) as u32)],
            ..Texture::default()
        });
    }
    out
}

#[test]
#[ignore = "requires a desktop OpenGL context"]
fn textures_of_every_format_agree() {
    bench!(bench, "toadforce formats");
    for which in 0..18 {
        for linear in [1, 2] {
            let scene = |rig: &mut Rig| {
                let t = formats(rig).swap_remove(which);
                rig.texture(0, 1, &t);
                filter(rig, 0, linear, linear, 0);
                rig.clear(CLEAR_COLOUR, 0xFF10_1010, 1.0, 0, &[]);
                rig.draw(&quad(4.0, 4.0, 48.0, WHITE, 1.0));
            };
            let format = formats(&mut Rig::new(Format::A8R8G8B8, None))[which].format;
            bench.sampled(&format!("{format:?} filter {linear}"), linear, false, scene);
        }
    }
}

#[test]
#[ignore = "requires a desktop OpenGL context"]
fn address_modes_and_mip_levels_agree() {
    bench!(bench, "toadforce sampling");
    // Coordinates from before the texture to after it, twice over.
    let modes = [(1, 1), (2, 2), (3, 3), (4, 4), (1, 3), (2, 4)];
    for (across, down) in modes {
        for linear in [1, 2] {
            let scene = |rig: &mut Rig| {
                let t = rig.texels(TEXTURE, Format::A8R8G8B8, 8, 1, false, pattern);
                rig.texture(0, 1, &t);
                filter(rig, 0, linear, linear, 0);
                rig.stage(
                    0,
                    &[
                        (TSS_ADDRESSU, across),
                        (TSS_ADDRESSV, down),
                        (TSS_BORDERCOLOR, 0x80FF_8040),
                    ],
                );
                let mut q = quad(2.0, 2.0, 60.0, WHITE, 1.0);
                q.iter_mut().for_each(|v| {
                    v.t = [v.t[0] * 3.75 - 1.25, v.t[1] * 3.75 - 1.5, 0.0, 1.0];
                });
                rig.draw(&q);
            };
            let name = format!("address {across} {down} filter {linear}");
            bench.sampled(&name, linear, false, scene);
        }
    }
    // A texture of 32 with all its levels, a different pattern in
    // each, over squares of 32, 16, 8 and 4 pixels: a pixel covers 1,
    // 2, 4 and 8 texels.
    let squares = |rig: &mut Rig| {
        rig.clear(CLEAR_COLOUR, 0xFF10_1010, 1.0, 0, &[]);
        rig.draw(&quad(0.0, 0.0, 32.0, WHITE, 1.0));
        rig.draw(&quad(34.0, 0.0, 16.0, WHITE, 1.0));
        rig.draw(&quad(34.0, 18.0, 8.0, WHITE, 1.0));
        rig.draw(&quad(44.0, 18.0, 4.0, WHITE, 1.0));
    };
    let levels = |level: u32, _: u32, x: u32, y: u32| {
        // Smooth in a level, so a level off shows and a texel off
        // doesn't.
        ramp(32)(level, 0, x, y) ^ 0x40 << (8 * (level % 3))
    };
    for (mag, min, mip) in [
        (1, 1, 1),
        (2, 2, 1),
        (1, 1, 2),
        (2, 2, 2),
        (2, 1, 0),
        (1, 2, 0),
    ] {
        for (bias, first) in [(0.0f32, 0), (1.0, 0), (-1.0, 0), (0.0, 2)] {
            let scene = |rig: &mut Rig| {
                let t = rig.texels(TEXTURE, Format::A8R8G8B8, 32, 6, false, levels);
                rig.texture(0, 1, &t);
                filter(rig, 0, mag, min, mip);
                rig.stage(
                    0,
                    &[
                        (TSS_MIPMAPLODBIAS, bias.to_bits()),
                        (TSS_MAXMIPLEVEL, first),
                        (TSS_ADDRESSU, 3),
                        (TSS_ADDRESSV, 3),
                    ],
                );
                squares(rig);
            };
            bench.close(
                &format!("mip {mag} {min} {mip} bias {bias} first {first}"),
                scene,
            );
        }
    }
    // `MAXMIPLEVEL` with two filters, and a linear magnification with
    // the nearest texel of a smaller level: the host's own filter
    // changes over elsewhere than the card, and the shader's reads
    // don't.
    for (mag, min, mip) in [(2, 1, 1), (2, 1, 2), (1, 2, 1)] {
        bench.close(&format!("mip {mag} {min} {mip} first 1"), |rig| {
            let t = rig.texels(TEXTURE, Format::A8R8G8B8, 32, 6, false, levels);
            rig.texture(0, 1, &t);
            filter(rig, 0, mag, min, mip);
            rig.stage(0, &[(TSS_MAXMIPLEVEL, 1)]);
            squares(rig);
        });
    }
}

/// A program that writes one level of a texture with mip levels between
/// two draws with it, as Unreal does with the textures it animates: the
/// host decodes the images on the pages written again, and keeps the
/// others as they were.
#[test]
#[ignore = "requires a desktop OpenGL context"]
fn a_level_written_between_draws_is_sampled_as_written() {
    bench!(bench, "toadforce levels");
    // Squares of 32, 16, 8 and 4 pixels, which sample levels 0 to 3 of
    // a texture of 32.
    let squares = |rig: &mut Rig| {
        rig.draw(&quad(0.0, 0.0, 32.0, WHITE, 1.0));
        rig.draw(&quad(34.0, 0.0, 16.0, WHITE, 1.0));
        rig.draw(&quad(34.0, 18.0, 8.0, WHITE, 1.0));
        rig.draw(&quad(44.0, 18.0, 4.0, WHITE, 1.0));
    };
    let levels = |level: u32, _: u32, x: u32, y: u32| {
        ramp(32)(level, 0, x, y) ^ 0x40 << (8 * (level % 3))
    };
    let scene = |rig: &mut Rig, written: usize| {
        let t = rig.texels(TEXTURE, Format::A8R8G8B8, 32, 6, false, levels);
        rig.texture(0, 1, &t);
        filter(rig, 0, 1, 1, 2);
        rig.stage(0, &[(TSS_ADDRESSU, 3), (TSS_ADDRESSV, 3)]);
        rig.clear(CLEAR_COLOUR, 0xFF10_1010, 1.0, 0, &[]);
        squares(rig);
        // The level again, in other colours, and the squares over the
        // first ones.
        let (at, pitch) = t.images[written];
        let side = 32u32 >> written;
        for y in 0..side {
            let row: Vec<u8> = (0..side)
                .flat_map(|x| (0xFF00_00FFu32 ^ (x * 8) << 8 ^ (y * 8) << 16).to_le_bytes())
                .collect();
            poke(rig, at + y * pitch, &row);
        }
        squares(rig);
    };
    // The six levels decoded for the first squares, and then those on
    // the pages written: level 0 fills the texture's first page alone,
    // and levels 1 to 5 share the next.
    for (written, images) in [(0, 6 + 1), (2, 6 + 5)] {
        bench.close(&format!("level {written} written"), |rig| {
            scene(rig, written)
        });
        let mut rig = Rig::new(Format::A8R8G8B8, Some(Format::D16));
        rig.card.set_host(Some(bench.host()), &mut rig.memory);
        scene(&mut rig, written);
        rig.card.settle(&mut rig.memory, None);
        let counts = &rig.card.describe(Rig::live())["host"]["counts"];
        assert_eq!(
            counts["texture_images"], images,
            "level {written}: {counts}"
        );
    }
}

/// A square with its corners on whole coordinates.
fn whole_quad(x: f32, y: f32, size: f32, repeat: f32) -> Vec<V> {
    quad(x - 0.25, y - 0.25, size, WHITE, repeat)
}

#[test]
#[ignore = "requires a desktop OpenGL context"]
fn the_shader_samples_as_the_card_does() {
    bench!(bench, "toadforce shader sampling");
    let exact = Bound {
        channel: 0,
        ..CLOSE
    };
    // A texture drawn a texel to a pixel, and two pixels to a texel,
    // from whole coordinates, as a program draws its pictures: every
    // pixel is on the edge of two texels, and the nearest texel is the
    // card's or its neighbour (`tf_fixed`).
    for (mag, min) in [(1, 1), (2, 2), (2, 1), (1, 2)] {
        for address in [1, 3] {
            let name = format!("a texel to a pixel, filter {mag} {min} address {address}");
            let scene = |rig: &mut Rig| {
                let t = rig.texels(TEXTURE, Format::A8R8G8B8, 32, 1, false, pattern);
                rig.texture(0, 1, &t);
                filter(rig, 0, mag, min, 0);
                rig.stage(0, &[(TSS_ADDRESSU, address), (TSS_ADDRESSV, address)]);
                rig.clear(CLEAR_COLOUR, 0xFF10_1010, 1.0, 0, &[]);
                rig.draw(&whole_quad(0.0, 0.0, 32.0, 1.0));
                rig.draw(&whole_quad(32.0, 0.0, 32.0, 0.5));
                rig.draw(&whole_quad(0.0, 32.0, 16.0, 1.0));
                rig.draw(&whole_quad(16.0, 32.0, 48.0, 3.0));
            };
            let declined = bench.compare(&name, Format::A8R8G8B8, None, exact, scene);
            assert_eq!(declined, 0, "{name}");
        }
    }
    // A square that goes into the distance, where the level of detail
    // changes from pixel to pixel, with each way of taking the levels
    // and a bias. The texture is smooth in a level and another colour
    // in the next, so a level off shows and a weight off doesn't.
    let levels =
        |level: u32, _: u32, x: u32, y: u32| ramp(32)(level, 0, x, y) ^ 0x40 << (8 * (level % 3));
    for (mag, min, mip) in [(2, 2, 2), (2, 2, 1), (1, 1, 1), (2, 1, 2), (1, 2, 1)] {
        for bias in [0.0f32, 0.4] {
            let name = format!("into the distance, filter {mag} {min} {mip} bias {bias}");
            let scene = |rig: &mut Rig| {
                let t = rig.texels(TEXTURE, Format::A8R8G8B8, 32, 6, false, levels);
                rig.texture(0, 1, &t);
                filter(rig, 0, mag, min, mip);
                rig.stage(
                    0,
                    &[
                        (TSS_MIPMAPLODBIAS, bias.to_bits()),
                        (TSS_ADDRESSU, 2),
                        (TSS_ADDRESSV, 2),
                    ],
                );
                rig.clear(CLEAR_COLOUR, 0xFF10_1010, 1.0, 0, &[]);
                let mut q = quad(2.0, 2.0, 60.0, WHITE, 6.0);
                for v in &mut q {
                    if v.t[1] == 0.0 {
                        v.rhw = 0.125;
                    }
                }
                rig.draw(&q);
            };
            let declined = bench.compare(&name, Format::A8R8G8B8, None, CLOSE, scene);
            assert_eq!(declined, 0, "{name}");
        }
    }
    // A texture of 32 by 4 with all six levels, so the last four are a
    // texel high and the last a texel wide too, wrapped going into the
    // distance: each level's own size, and a level of 1 texel.
    for mip in [1, 2] {
        let name = format!("32 by 4 into the distance, mip {mip}");
        let scene = |rig: &mut Rig| {
            let mut images = Vec::new();
            let mut at = TEXTURE;
            for level in 0..6 {
                let (w, h) = ((32u32 >> level).max(1), (4u32 >> level).max(1));
                images.push((at, w * 4));
                for y in 0..h {
                    for x in 0..w {
                        let texel = levels(level, 0, x, y);
                        let to = (at + (y * w + x) * 4) as usize;
                        rig.memory[to..to + 4].copy_from_slice(&texel.to_le_bytes());
                    }
                }
                at += w * h * 4;
            }
            let t = Texture {
                format: Format::A8R8G8B8,
                width: 32,
                height: 4,
                levels: 6,
                images,
                ..Texture::default()
            };
            rig.texture(0, 1, &t);
            filter(rig, 0, 2, 2, mip);
            rig.clear(CLEAR_COLOUR, 0xFF10_1010, 1.0, 0, &[]);
            let mut q = quad(2.0, 2.0, 60.0, WHITE, 6.0);
            for v in &mut q {
                if v.t[1] == 0.0 {
                    v.rhw = 0.125;
                }
            }
            rig.draw(&q);
        };
        let declined = bench.compare(&name, Format::A8R8G8B8, None, CLOSE, scene);
        assert_eq!(declined, 0, "{name}");
    }
    // A filtered texture into a dithered 5-6-5 target, where a sample
    // one of 255 off is a step of the target at the pixels whose
    // dither it tips over.
    for dither in [0, 1] {
        let name = format!("565 filtered, dither {dither}");
        let scene = |rig: &mut Rig| {
            let t = rig.texels(TEXTURE, Format::A8R8G8B8, 32, 6, false, ramp(32));
            rig.texture(0, 1, &t);
            filter(rig, 0, 2, 2, 2);
            rig.states(&[(RS_DITHERENABLE, dither)]);
            rig.clear(CLEAR_COLOUR, 0xFF10_1010, 1.0, 0, &[]);
            rig.draw(&whole_quad(0.0, 0.0, 48.0, 1.0));
            rig.draw(&whole_quad(48.0, 0.0, 16.0, 1.0));
            rig.draw(&whole_quad(0.0, 48.0, 64.0, 2.0));
        };
        let declined = bench.compare(&name, Format::R5G6B5, None, exact, scene);
        assert_eq!(declined, 0, "{name}");
    }
}

/// The corners of a square whose coordinates are directions on the
/// face `face` of a cube.
fn cube_quad(face: u32) -> Vec<V> {
    let mut q = quad(4.0, 4.0, 48.0, WHITE, 1.0);
    for v in &mut q {
        let (a, b) = (v.t[0] * 1.6 - 0.8, v.t[1] * 1.6 - 0.8);
        let sign = if face.is_multiple_of(2) { 1.0 } else { -1.0 };
        let d = match face / 2 {
            0 => [sign, a, b],
            1 => [a, sign, b],
            _ => [a, b, sign],
        };
        // A direction's length doesn't matter.
        v.t = [d[0] * 3.0, d[1] * 3.0, d[2] * 3.0, 1.0];
    }
    q
}

#[test]
#[ignore = "requires a desktop OpenGL context"]
fn cube_maps_projection_and_colour_keys_agree() {
    bench!(bench, "toadforce cube");
    for face in 0..6 {
        for linear in [1, 2] {
            bench.sampled(
                &format!("cube face {face} filter {linear}"),
                linear,
                true,
                |rig| {
                    let t = rig.texels(TEXTURE, Format::R5G6B5, 8, 1, true, pattern);
                    rig.texture(0, 1, &t);
                    filter(rig, 0, linear, linear, 0);
                    rig.stage(0, &[(TSS_ADDRESSU, 3), (TSS_ADDRESSV, 3)]);
                    rig.draw(&cube_quad(face));
                },
            );
        }
    }
    // Coordinates divided by their fourth number, which differs from
    // corner to corner. The host's quotient is a step of the weights
    // off in places, which is 2 between texels that differ by all of a
    // channel's range.
    for linear in [1, 2] {
        bench.within(
            &format!("projected filter {linear}"),
            linear,
            |rig| {
                let t = rig.texels(TEXTURE, Format::A8R8G8B8, 8, 1, false, pattern);
                rig.texture(0, 1, &t);
                filter(rig, 0, linear, linear, 0);
                rig.stage(0, &[(TSS_TEXTURETRANSFORMFLAGS, TRANSFORM_PROJECTED)]);
                let mut q = quad(4.0, 4.0, 48.0, WHITE, 1.0);
                for v in &mut q {
                    let q = 1.0 + v.t[0] + 2.0 * v.t[1];
                    v.t = [v.t[0] * q, v.t[1] * q, 0.0, q];
                }
                rig.draw(&q);
            },
        );
    }
    // Every other texel has the key's value.
    let keyed = |level: u32, face: u32, x: u32, y: u32| {
        if (x + y).is_multiple_of(2) {
            0xF81F
        } else {
            pattern(level, face, x, y) & 0xF7DF
        }
    };
    for (linear, on) in [(1, 1), (2, 1), (1, 0)] {
        bench.sampled(
            &format!("colour key filter {linear} on {on}"),
            linear,
            false,
            |rig| {
                let mut t = rig.texels(TEXTURE, Format::R5G6B5, 8, 1, false, keyed);
                t.key = Some(0xF81F);
                rig.texture(0, 1, &t);
                filter(rig, 0, linear, linear, 0);
                rig.states(&[(RS_COLORKEYENABLE, on)]);
                rig.clear(CLEAR_COLOUR, 0xFF10_4010, 1.0, 0, &[]);
                rig.draw(&quad(4.0, 4.0, 48.0, WHITE, 1.0));
            },
        );
    }
    // The texture's alpha against a reference, with every function.
    for func in 1..=8 {
        bench.close(&format!("alpha test {func}"), |rig| {
            let t = rig.texels(TEXTURE, Format::A8R8G8B8, 8, 1, false, pattern);
            rig.texture(0, 1, &t);
            rig.states(&[
                (RS_ALPHATESTENABLE, 1),
                (RS_ALPHAFUNC, func),
                (RS_ALPHAREF, 0x80),
            ]);
            rig.states(&[(RS_ZENABLE, 1)]);
            rig.clear(CLEAR_COLOUR | CLEAR_DEPTH, 0xFF10_4010, 1.0, 0, &[]);
            rig.draw(&quad(4.0, 4.0, 48.0, WHITE, 1.0));
        });
    }
}

/// Two textures on stages 0 and 1, the second with the vertex's
/// second coordinate set, a gradient for the vertices' colours, and a
/// texture factor.
fn two_textures(rig: &mut Rig) -> Vec<V> {
    let a = rig.texels(TEXTURE, Format::A8R8G8B8, 8, 1, false, pattern);
    let b = rig.texels(TEXTURE + 0x1000, Format::A4R4G4B4, 4, 1, false, pattern);
    rig.texture(0, 1, &a);
    rig.texture(1, 2, &b);
    rig.stage(1, &[(TSS_TEXCOORDINDEX, 1)]);
    rig.states(&[(RS_TEXTUREFACTOR, 0x80C0_4020)]);
    let mut q = quad(4.0, 4.0, 48.0, WHITE, 1.0);
    for v in &mut q {
        let (right, down) = (v.t[0] as u32, v.t[1] as u32);
        v.diffuse = (0x40 + 0xBF * down) << 24 | 0x40_80FF >> (8 * right) | 0x30 << (16 * down);
        v.specular = 0x2010_4080 << (4 * right);
        v.t2 = Some([v.t[1] * 1.5, v.t[0] * 0.75, 0.0, 1.0]);
    }
    q
}

#[test]
#[ignore = "requires a desktop OpenGL context"]
fn stage_operations_agree() {
    bench!(bench, "toadforce stages");
    let ops = (2..=26).filter(|op| !matches!(op, 17 | 22 | 23));
    for op in ops {
        // Texture and what came before, with the factor as the third
        // argument, at each scale, and with arguments turned over.
        for (scale, flags) in [(1, 0), (2, ARG_COMPLEMENT), (4, ARG_ALPHA_REPLICATE)] {
            bench.close(&format!("op {op} scale {scale} flags {flags:X}"), |rig| {
                let q = two_textures(rig);
                rig.stage(
                    1,
                    &[
                        (TSS_COLOROP, op),
                        (TSS_COLORARG1, ARG_TEXTURE | flags),
                        (TSS_COLORARG2, ARG_CURRENT),
                        (TSS_COLORARG0, ARG_TFACTOR),
                        (TSS_ALPHAOP, op),
                        (TSS_ALPHAARG1, ARG_DIFFUSE),
                        (TSS_ALPHAARG2, ARG_TEXTURE | flags & ARG_COMPLEMENT),
                        (TSS_ALPHAARG0, ARG_TFACTOR),
                        (TSS_COLOR_SCALE, scale),
                        (TSS_ALPHA_SCALE, scale),
                    ],
                );
                rig.draw(&q);
            });
        }
    }
    // Four stages with four textures: the second into the temporary
    // register, the third from it and the specular colour, the fourth
    // by the factor's alpha.
    bench.close("four stages", |rig| {
        let q = two_textures(rig);
        let c = rig.texels(TEXTURE + 0x2000, Format::R5G6B5, 8, 1, false, pattern);
        let d = rig.texels(TEXTURE + 0x3000, Format::A8L8, 4, 1, false, pattern);
        rig.texture(2, 3, &c);
        rig.texture(3, 4, &d);
        rig.stage(
            1,
            &[
                (TSS_COLOROP, 7),
                (TSS_COLORARG2, ARG_DIFFUSE),
                (TSS_RESULTARG, ARG_TEMP),
            ],
        );
        // A coordinate set of its own for each, though the vertex has
        // two.
        rig.stage(
            2,
            &[
                (TSS_TEXTURETRANSFORMFLAGS, 2),
                (TSS_TEXCOORDINDEX, 0),
                (TSS_COLOROP, 25),
                (TSS_COLORARG1, ARG_TEXTURE),
                (TSS_COLORARG2, ARG_TEMP),
                (TSS_COLORARG0, ARG_SPECULAR),
                (TSS_ALPHAOP, 10),
                (TSS_ALPHAARG1, ARG_CURRENT),
                (TSS_ALPHAARG2, ARG_TEXTURE),
            ],
        );
        rig.stage(
            3,
            &[
                (TSS_TEXTURETRANSFORMFLAGS, 2),
                (TSS_TEXCOORDINDEX, 1),
                (TSS_COLOROP, 14),
                (TSS_COLORARG1, ARG_TEXTURE),
                (TSS_COLORARG2, ARG_CURRENT),
                (TSS_ALPHAOP, 7),
                (TSS_ALPHAARG1, ARG_TEXTURE),
                (TSS_ALPHAARG2, ARG_TEMP | ARG_COMPLEMENT),
            ],
        );
        rig.draw(&q);
    });
}

#[test]
#[ignore = "requires a desktop OpenGL context"]
fn bump_mapping_fog_and_the_specular_colour_agree() {
    bench!(bench, "toadforce bump");
    // The offsets of a bump texture move a smooth texture, with its
    // luminance and without.
    for (op, format) in [
        (22, Format::V8U8),
        (22, Format::X8L8V8U8),
        (23, Format::L6V5U5),
        (23, Format::X8L8V8U8),
    ] {
        bench.close(&format!("bump {op} {format:?}"), |rig| {
            let bumps = rig.texels(TEXTURE, format, 8, 1, false, pattern);
            let smooth = rig.texels(TEXTURE + 0x1000, Format::A8R8G8B8, 16, 1, false, ramp(16));
            rig.texture(0, 1, &bumps);
            rig.texture(1, 2, &smooth);
            // The offsets of the nearest texel: `pattern`'s neighbours
            // differ at random, so between two a weight one off could
            // move the offsets far. The linear filter has smooth
            // offsets in the anisotropy test.
            filter(rig, 0, 1, 1, 0);
            filter(rig, 1, 2, 2, 0);
            let matrix = [0.04f32, -0.02, 0.03, 0.05];
            let mut states = vec![(TSS_COLOROP, op)];
            for (i, m) in matrix.iter().enumerate() {
                states.push((TSS_BUMPENVMAT00 + i as u32, m.to_bits()));
            }
            states.push((TSS_BUMPENVLSCALE, 0.75f32.to_bits()));
            states.push((TSS_BUMPENVLOFFSET, 0.125f32.to_bits()));
            rig.stage(0, &states);
            rig.stage(1, &[(TSS_ADDRESSU, 3), (TSS_ADDRESSV, 3)]);
            rig.draw(&quad(4.0, 4.0, 48.0, WHITE, 1.0));
        });
    }
    // Fog by the specular colour's alpha, and by depth and by w in
    // each mode, over one colour.
    let foggy = |rig: &mut Rig| {
        let mut q = quad(2.0, 2.0, 60.0, 0xFF40_C080, 1.0);
        for v in &mut q {
            v.specular = (0x10 + 0xE0 * v.t[0] as u32) << 24;
            v.z = 0.1 + 0.8 * v.t[1];
            v.rhw = 1.0 / (1.0 + 7.0 * v.t[0]);
        }
        rig.states(&[(RS_FOGENABLE, 1), (RS_FOGCOLOR, 0x00A0_2060)]);
        rig.draw(&q);
    };
    bench.close("fog vertex", foggy);
    for mode in 1..=3 {
        for by_w in [0, 1] {
            bench.close(&format!("fog table {mode} by w {by_w}"), |rig| {
                let (start, end, density) = match by_w {
                    0 => (0.2f32, 0.8f32, 2.5f32),
                    _ => (2.0, 7.0, 0.3),
                };
                rig.states(&[
                    (RS_FOGTABLEMODE, mode),
                    (RS_FOG_BY_W, by_w),
                    (RS_FOGSTART, start.to_bits()),
                    (RS_FOGEND, end.to_bits()),
                    (RS_FOGDENSITY, density.to_bits()),
                ]);
                foggy(rig);
            });
        }
    }
    // The specular colour added after the stages.
    bench.close("specular add", |rig| {
        let q = two_textures(rig);
        rig.states(&[(RS_SPECULARENABLE, 1)]);
        rig.draw(&q);
    });
}

#[test]
#[ignore = "requires a desktop OpenGL context"]
fn stencil_operations_agree() {
    bench!(bench, "toadforce stencil");
    for op in 1..=8 {
        let scene = |rig: &mut Rig| {
            let all = CLEAR_COLOUR | CLEAR_DEPTH | CLEAR_STENCIL;
            rig.clear(all, 0xFF10_1010, 1.0, 0xFE, &[]);
            // The stencil alone of a corner, and the depth alone of
            // another.
            let corner = [Rect {
                left: 40,
                top: 0,
                width: 24,
                height: 24,
            }];
            rig.clear(CLEAR_STENCIL, 0, 0.0, 0x01, &corner);
            let other = [Rect {
                left: 0,
                top: 40,
                width: 24,
                height: 24,
            }];
            rig.clear(CLEAR_DEPTH, 0, 0.5, 0, &other);
            rig.states(&[
                (RS_ZENABLE, 1),
                (RS_STENCILENABLE, 1),
                (RS_STENCILFUNC, 8),
                (RS_STENCILPASS, op),
                (RS_STENCILZFAIL, op % 8 + 1),
                (RS_STENCILREF, 0x35),
            ]);
            // What passes, then what fails the depth test behind it.
            rig.draw(&quad_z(2.0, 2.0, 44.0, 0xFFFF_0000, 0.25));
            rig.draw(&quad_z(10.0, 10.0, 50.0, 0xFF00_FF00, 0.75));
            // What fails the stencil test, by a mask, and writes a
            // part of the bits.
            rig.states(&[
                (RS_STENCILFUNC, 3),
                (RS_STENCILMASK, 0x0F),
                (RS_STENCILWRITEMASK, 0x3C),
                (RS_STENCILFAIL, (op + 2) % 8 + 1),
            ]);
            rig.draw(&quad_z(0.0, 20.0, 62.0, 0xFF00_00FF, 0.125));
            // The stencil test without the depth test.
            rig.states(&[(RS_ZENABLE, 0), (RS_STENCILFUNC, 6), (RS_STENCILREF, 0xFF)]);
            rig.draw(&quad_z(20.0, 0.0, 30.0, 0xFFFF_FF00, 0.875));
        };
        let bound = close(Format::D24S8);
        let name = format!("stencil op {op}");
        assert_eq!(
            bench.compare(&name, Format::X8R8G8B8, Some(Format::D24S8), bound, scene),
            0
        );
    }
}

#[test]
#[ignore = "requires a desktop OpenGL context"]
fn sixteen_bit_targets_agree() {
    bench!(bench, "toadforce 565");
    let scene = |rig: &mut Rig, dither: u32, blend: u32| {
        rig.clear(CLEAR_COLOUR, 0xFF20_4060, 1.0, 0, &[]);
        rig.states(&[(RS_DITHERENABLE, dither)]);
        gradient(rig, [0xFFFF_0000, 0x8000_FF00, 0x4000_00FF, 0x00FF_FFFF]);
        let q = two_textures(rig);
        rig.states(&[
            (RS_ALPHABLENDENABLE, blend),
            (RS_SRCBLEND, 5),
            (RS_DESTBLEND, 6),
        ]);
        rig.draw(&q);
        // Layer over layer.
        for i in 0..4 {
            rig.draw(&quad(10.0 + 6.0 * i as f32, 30.0, 30.0, 0x60FF_C040, 1.0));
        }
    };
    for dither in [0, 1] {
        for blend in [0, 1] {
            let bound = match blend {
                0 => CLOSE,
                _ => blended(Format::R5G6B5),
            };
            let name = format!("565 dither {dither} blend {blend}");
            let scene = |rig: &mut Rig| scene(rig, dither, blend);
            assert_eq!(
                bench.compare(&name, Format::R5G6B5, Some(Format::D16), bound, scene),
                0
            );
        }
    }
}

/// Would catch a 16-bit pixel that changes on its way to the host and
/// back: every value there is goes up, gets a layer that adds nothing,
/// and is read back.
#[test]
#[ignore = "requires a desktop OpenGL context"]
fn every_16_bit_pixel_comes_back_as_it_went_up() {
    bench!(bench, "toadforce 565 values");
    let exact = Bound {
        channel: 0,
        outliers: 0,
        ..CLOSE
    };
    for part in 0..16u16 {
        let scene = |rig: &mut Rig| {
            let first = part << 12;
            let pixels: Vec<u8> = (first..=first | 0xFFF).flat_map(u16::to_le_bytes).collect();
            // A row at a time: there are bytes between the rows that are
            // no pixels.
            let surface = rig.surface(COLOUR);
            let len = (SIZE * 2) as usize;
            for (y, row) in (0..).zip(pixels.chunks_exact(len)) {
                poke(rig, surface.at(0, y) as u32, row);
            }
            rig.states(&[
                (RS_ALPHABLENDENABLE, 1),
                (RS_SRCBLEND, 2),
                (RS_DESTBLEND, 2),
            ]);
            // Over the first column and row too.
            rig.draw(&quad(-1.0, -1.0, 66.0, 0, 1.0));
            // The software renderer's own pixels are checked as well.
            rig.card.settle(&mut rig.memory, None);
            for (y, row) in (0..).zip(pixels.chunks_exact(len)) {
                let at = surface.at(0, y);
                assert!(rig.memory[at..at + len] == *row, "part {part}, row {y}");
            }
        };
        let declined = bench.compare("565 values", Format::R5G6B5, None, exact, scene);
        assert_eq!(declined, 0);
    }
}

/// Would catch a host that rounds each layer to a 16-bit target's bits:
/// 32 layers that each add 1 of 255 then add nothing at all, and smoke
/// of many faint layers takes on false colours.
#[test]
#[ignore = "requires a desktop OpenGL context"]
fn faint_layers_add_up_on_a_16_bit_target() {
    bench!(bench, "toadforce faint layers");
    let mut rig = Rig::new(Format::R5G6B5, None);
    rig.card.set_host(Some(bench.host()), &mut rig.memory);
    rig.clear(CLEAR_COLOUR, 0xFF80_8080, 1.0, 0, &[]);
    rig.states(&[
        (RS_ALPHABLENDENABLE, 1),
        (RS_SRCBLEND, 2),
        (RS_DESTBLEND, 2),
    ]);
    for _ in 0..32 {
        rig.draw(&quad(0.0, 0.0, 32.0, 0x0001_0101, 1.0));
    }
    rig.card.settle(&mut rig.memory, None);
    let surface = rig.surface(COLOUR);
    let fields = |x: u32| {
        let at = surface.at(x, 16);
        let pixel = u16::from_le_bytes([rig.memory[at], rig.memory[at + 1]]);
        [pixel >> 11, pixel >> 5 & 63, pixel & 31]
    };
    // 32 of 255 are 3.9 steps of 31 and 7.9 of 63.
    let (cleared, layered) = (fields(48), fields(16));
    assert_eq!(layered, [cleared[0] + 4, cleared[1] + 8, cleared[2] + 4]);
}

#[test]
#[ignore = "requires a desktop OpenGL context"]
fn the_host_and_the_processor_take_turns() {
    bench!(bench, "toadforce turns");
    for format in [Format::A8R8G8B8, Format::R5G6B5] {
        let scene = |rig: &mut Rig| {
            // The first clear is the processor's; the host has the
            // target after its first draw.
            rig.clear(CLEAR_COLOUR | CLEAR_DEPTH, 0xFF20_2020, 1.0, 0, &[]);
            rig.states(&[(RS_ZENABLE, 1)]);
            rig.draw(&quad_z(2.0, 2.0, 40.0, 0xFFFF_0000, 0.625));
            // A line in a state the host declines (`SRCALPHASAT` for
            // the destination) is the software renderer's, over what
            // the host drew.
            let line = [
                v(0.0, 20.5, WHITE, 0.0, 0.0),
                v(60.0, 24.5, 0xFF00_FFFF, 0.0, 0.0),
            ];
            let words = words(&line);
            rig.states(&[
                (RS_ALPHABLENDENABLE, 1),
                (RS_SRCBLEND, 2),
                (RS_DESTBLEND, 11),
            ]);
            rig.run(|w| encode::draw(w, 2, FVF, 2, &words));
            rig.states(&[(RS_ALPHABLENDENABLE, 0)]);
            rig.draw(&quad_z(20.0, 12.0, 30.0, 0xFF00_FF00, 0.25));
            // A second target, cleared and drawn by the host, and
            // sampled as a texture.
            let second = rig.target(SECOND);
            rig.run(|w| encode::render_target(w, Some(&second)));
            rig.clear(CLEAR_COLOUR | CLEAR_DEPTH, 0xFF00_0040, 1.0, 0, &[]);
            gradient(rig, [0xFFFF_0000, 0xFF00_FF00, 0xFF00_00FF, 0xFFFF_FFFF]);
            rig.clear(CLEAR_COLOUR | CLEAR_DEPTH, 0xFF40_0000, 0.75, 0, &[]);
            rig.draw(&quad_z(8.0, 8.0, 40.0, 0xFFC0_C040, 0.625));
            let corner = [Rect {
                left: 4,
                top: 40,
                width: 20,
                height: 16,
            }];
            rig.clear(CLEAR_COLOUR, 0xFF12_3456, 0.0, 0, &corner);
            let first = rig.target(COLOUR);
            rig.run(|w| encode::render_target(w, Some(&first)));
            let surface = rig.surface(SECOND);
            let t = Texture {
                format: surface.format,
                width: SIZE,
                height: SIZE,
                levels: 1,
                images: vec![(surface.offset, surface.pitch)],
                ..Texture::default()
            };
            rig.texture(0, 1, &t);
            rig.states(&[(RS_ZENABLE, 0)]);
            rig.draw(&quad(30.0, 30.0, 32.0, WHITE, 1.0));
            // The host's clears of a target it has.
            rig.clear(CLEAR_DEPTH, 0, 0.25, 0, &corner);
            rig.clear(CLEAR_COLOUR, 0x8033_6699, 0.0, 0, &corner);
        };
        let declined = bench.compare("turns", format, Some(Format::D16), CLOSE, scene);
        assert_eq!(declined, 1);
    }
}

/// The processor writes `bytes` to card memory at `at`, as the bus
/// does it: the card notes them where the host has newer pixels.
fn poke(rig: &mut Rig, at: u32, bytes: &[u8]) {
    let len = bytes.len() as u32;
    if rig.card.ahead() {
        rig.card.writing(at, len);
    }
    rig.memory[at as usize..][..bytes.len()].copy_from_slice(bytes);
    rig.card.wrote(at, len);
}

/// A program that locks its back buffer and writes into it between
/// the host's draws, and never reads it: a block of pixels, a row, and
/// single pixels over what the host drew, then depths in a block of
/// the depth buffer, and draws over and beside both.
fn written_between_draws(rig: &mut Rig) {
    let surface = rig.surface(COLOUR);
    let bytes = rig.format.bytes();
    let pixel = |x: u32, y: u32| {
        let p = match bytes {
            2 => (x << 11 | y << 5 | (x ^ y) & 31) & 0xFFFF,
            _ => 0xFF00_0000 | x << 18 | y << 10 | ((x * y) & 0xFF),
        };
        p.to_le_bytes()
    };
    let put = |rig: &mut Rig, x: u32, y: u32, width: u32| {
        let row: Vec<u8> = (x..x + width)
            .flat_map(|x| pixel(x, y)[..bytes as usize].to_vec())
            .collect();
        poke(rig, surface.at(x, y) as u32, &row);
    };
    rig.clear(CLEAR_COLOUR | CLEAR_DEPTH, 0xFF20_2020, 1.0, 0, &[]);
    rig.states(&[(RS_ZENABLE, 1)]);
    rig.draw(&quad_z(2.0, 2.0, 40.0, 0xFFFF_0000, 0.625));
    for y in 8..24 {
        put(rig, 30, y, 20);
    }
    put(rig, 0, 60, SIZE);
    for i in 0..6 {
        put(rig, 3 + 9 * i, 50 + i, 1);
    }
    rig.draw(&quad_z(36.0, 12.0, 20.0, 0xFF00_FF00, 0.5));
    // Depths the host tests the next quad against: near in a block's
    // left half, far in its right.
    for y in 30..46 {
        let row: Vec<u8> = (0..24u16)
            .flat_map(|x| if x < 12 { 0x1000u16 } else { 0xF000 }.to_le_bytes())
            .collect();
        poke(rig, DEPTH + (y * SIZE + 4) * 2, &row);
    }
    rig.draw(&quad_z(0.0, 28.0, 32.0, 0xFF40_80FF, 0.5));
    for y in 40..44 {
        put(rig, 20, y, 30);
    }
}

#[test]
#[ignore = "requires a desktop OpenGL context"]
fn what_the_program_writes_into_a_target_goes_to_the_hosts_copy() {
    bench!(bench, "toadforce written");
    for format in [Format::A8R8G8B8, Format::X8R8G8B8, Format::R5G6B5] {
        let name = format!("written {format:?}");
        let scene = written_between_draws;
        let declined = bench.compare(&name, format, Some(Format::D16), CLOSE, scene);
        assert_eq!(declined, 0, "{name}");
        // Nothing came back to card memory on the way, and what
        // the program wrote is what it reads.
        let mut hosted = Rig::new(format, Some(Format::D16));
        hosted.card.set_host(Some(bench.host()), &mut hosted.memory);
        written_between_draws(&mut hosted);
        let status = hosted.card.describe(Rig::live());
        assert_eq!(status["host"]["read_backs"], 0, "{name}: {status}");
        assert!(
            status["host"]["writes"].as_u64() >= Some(2),
            "{name}: {status}"
        );
        // A read of the program's is answered from the host's
        // pixels, fetched once, and is what a read-back brings.
        let surface = hosted.surface(COLOUR);
        let places = [(4, 4), (40, 14), (10, 60), (25, 41), (50, 30)];
        let read = |rig: &Rig, x, y| {
            let at = surface.at(x, y);
            let ahead = rig.card.read_ahead(at as u32, format.bytes(), &rig.memory);
            ahead.unwrap_or_else(|| {
                let mut word = [0; 4];
                let bytes = format.bytes() as usize;
                word[..bytes].copy_from_slice(&rig.memory[at..at + bytes]);
                u32::from_le_bytes(word)
            })
        };
        let before = places.map(|(x, y)| read(&hosted, x, y));
        let status = hosted.card.describe(Rig::live());
        assert_eq!(status["host"]["read_backs_for"]["lock"], 1, "{name}");
        hosted.card.settle(&mut hosted.memory, None);
        let after = places.map(|(x, y)| read(&hosted, x, y));
        assert_eq!(before, after, "{name}");
    }
}

/// More pixels written one by one between two draws than the host takes
/// as rectangles of their own: the ones around them are fetched, once,
/// and the picture is what the software renderer makes of it, with a
/// layer over the written pixels and beside them.
#[test]
#[ignore = "requires a desktop OpenGL context"]
fn many_scattered_pixels_written_between_draws_go_to_the_hosts_copy() {
    bench!(bench, "toadforce scattered");
    fn scene(rig: &mut Rig) {
        let surface = rig.surface(COLOUR);
        rig.clear(CLEAR_COLOUR, 0xFF20_2020, 1.0, 0, &[]);
        gradient(rig, [0xFFFF_0000, 0xFF00_FF00, 0xFF00_00FF, 0xFF80_8080]);
        let word: &[u8] = match rig.format.bytes() {
            2 => &[0xEF, 0x7B],
            _ => &[0x40, 0x80, 0xC0, 0xFF],
        };
        for y in 0..SIZE {
            for x in (y % 2..SIZE).step_by(2) {
                poke(rig, surface.at(x, y) as u32, word);
            }
        }
        rig.states(&[
            (RS_ALPHABLENDENABLE, 1),
            (RS_SRCBLEND, 5),
            (RS_DESTBLEND, 6),
        ]);
        rig.draw(&quad(4.0, 4.0, 50.0, 0x6020_40FF, 1.0));
    }
    const { assert!(SIZE * SIZE / 2 > 1024) };
    for format in [Format::A8R8G8B8, Format::X8R8G8B8, Format::R5G6B5] {
        let name = format!("scattered {format:?}");
        let declined = bench.compare(&name, format, None, blended(format), scene);
        assert_eq!(declined, 0, "{name}");
        let mut hosted = Rig::new(format, None);
        hosted.card.set_host(Some(bench.host()), &mut hosted.memory);
        scene(&mut hosted);
        let status = hosted.card.describe(Rig::live());
        assert_eq!(status["host"]["read_backs"], 1, "{name}: {status}");
    }
}

/// A draw, then depths the program writes into the depth buffer, and a
/// draw against them on the same target. NVIDIA's OpenGL ES driver tests
/// the second draw against the depths from before the write where both
/// draws are in one framebuffer.
#[test]
#[ignore = "requires a desktop OpenGL context"]
fn a_draw_meets_the_depths_written_since_the_last_one() {
    const RED: u32 = 0xFFFF_0000;
    const GREEN: u32 = 0xFF00_FF00;
    bench!(bench, "toadforce written depths");
    let block = rect(8, 8, 32, 16);
    for depth in [Format::D16, Format::D24S8, Format::D24X8] {
        let name = format!("written depths {depth:?}");
        let bytes = depth.bytes();
        // The first draw's depths are in front of the second's. The block
        // has nearer ones in its left half and farther ones in its right.
        let scene = |rig: &mut Rig| {
            rig.clear(CLEAR_COLOUR | CLEAR_DEPTH, 0xFF20_2020, 1.0, 0, &[]);
            rig.states(&[(RS_ZENABLE, 1)]);
            rig.draw(&quad_z(0.0, 0.0, 64.0, RED, 0.25));
            for y in block.top..block.top + block.height {
                let row: Vec<u8> = (0..block.width)
                    .flat_map(|x| {
                        let z = if x < block.width / 2 { 0x1000u32 } else { 0xF000 };
                        let z = if bytes == 2 { z } else { z << 16 };
                        z.to_le_bytes()[..bytes as usize].to_vec()
                    })
                    .collect();
                poke(rig, DEPTH + (y * SIZE + block.left) * bytes, &row);
            }
            rig.draw(&quad_z(0.0, 0.0, 64.0, GREEN, 0.5));
        };
        let declined = bench.compare(&name, Format::X8R8G8B8, Some(depth), CLOSE, scene);
        assert_eq!(declined, 0, "{name}");
        // The second draw is seen where the farther depths are.
        let mut rig = Rig::new(Format::X8R8G8B8, Some(depth));
        rig.card.set_host(Some(bench.host()), &mut rig.memory);
        scene(&mut rig);
        let status = rig.card.describe(Rig::live());
        assert_eq!(status["host"]["read_backs"], 0, "{name}: {status}");
        rig.card.settle(&mut rig.memory, None);
        let surface = rig.surface(COLOUR);
        let places = (8..24).flat_map(|y| (8..40).map(move |x| (x, y)));
        for (x, y) in places {
            let far = x >= 24;
            let at = surface.at(x, y);
            let pixel = u32::from_le_bytes(rig.memory[at..at + 4].try_into().unwrap());
            let want = if far { GREEN } else { RED };
            assert_eq!(pixel & 0xFF_FFFF, want & 0xFF_FFFF, "{name} at ({x}, {y})");
        }
    }
}

/// The bytes of rows `first` to before `end` of `s`, from its first
/// pixel's to its last's.
fn band(s: &Surface, first: u32, end: u32) -> (u32, u32) {
    let last = s.at(s.width - 1, end - 1) + s.format.bytes() as usize;
    (s.at(0, first) as u32, last as u32)
}

#[test]
#[ignore = "requires a desktop OpenGL context"]
fn a_read_of_some_rows_brings_them_as_a_whole_read_back_does() {
    bench!(bench, "toadforce rows");
    let formats = [Format::A8R8G8B8, Format::X8R8G8B8, Format::R5G6B5];
    // At the card's own size and on scaled targets.
    let each = [1, 2, 3]
        .into_iter()
        .flat_map(|scale| formats.map(|f| (scale, f)));
    for (scale, format) in each {
        bench.scale.set(scale);
        let name = format!("rows {format:?} at {scale}");
        let hosted = || {
            let mut rig = Rig::new(format, Some(Format::D16));
            // Only targets of the screen's size are scaled.
            rig.show(SIZE, SIZE);
            rig.card.set_host(Some(bench.host()), &mut rig.memory);
            written_between_draws(&mut rig);
            rig
        };
        let mut whole = hosted();
        whole.card.settle(&mut whole.memory, None);
        let mut rig = hosted();
        let colour = rig.surface(COLOUR);
        let depth = Surface {
            offset: DEPTH,
            pitch: SIZE * 2,
            width: SIZE,
            height: SIZE,
            format: Format::D16,
        };
        // Bands of the colour buffer, over what the program wrote
        // and beside it, and one of the depth buffer: each brings
        // its rows as the whole read-back does, the bytes between
        // the rows left as they were, and nothing else comes back.
        let bands = [(colour, 5, 13), (colour, 40, 44), (depth, 30, 38)];
        for (s, first, end) in bands {
            let bytes = band(&s, first, end);
            rig.card.settle_rows(&mut rig.memory, bytes, Cause::Driver);
            let span = bytes.0 as usize..bytes.1 as usize;
            assert!(rig.memory[span.clone()] == whole.memory[span], "{name}");
        }
        assert!(rig.card.ahead(), "{name}");
        let before = band(&colour, 0, 5);
        let span = before.0 as usize..before.1 as usize;
        assert!(rig.memory[span.clone()] != whole.memory[span], "{name}");
        let status = rig.card.describe(Rig::live());
        let scaled = status["host"]["counts"]["scaling"]["surfaces"].as_u64();
        assert_eq!(scaled > Some(0), scale > 1, "{name}: {status}");
        let rows = &status["host"]["read_back_rows"];
        assert_eq!(status["host"]["read_backs"], 0, "{name}: {status}");
        let counts = (&rows["reads"], &rows["rows"]);
        assert_eq!(counts, (&3.into(), &20.into()), "{name}");
        let bytes = 12 * SIZE * format.bytes() + 8 * SIZE * 2;
        assert_eq!(rows["bytes"], bytes, "{name}");
        // The rest comes back whole, the same.
        rig.card.settle(&mut rig.memory, None);
        assert!(rig.memory == whole.memory, "{name}");
    }
}

/// The rig's depth buffer of 16 bits.
fn depth_of_16(offset: u32) -> Surface {
    Surface {
        offset,
        pitch: SIZE * 2,
        width: SIZE,
        height: SIZE,
        format: Format::D16,
    }
}

/// Reads of single rows of the depth buffer give what a read-back of all
/// of it gives, whatever comes between two of them. After a series of two
/// or more, OpenGL ES's first read of the next one draws the whole buffer
/// and the others take their rows from that drawing (`Es::kept`), which
/// has to end with the first thing that may change a depth.
#[test]
#[ignore = "requires a desktop OpenGL context"]
fn rows_of_the_depth_read_in_series_are_the_whole_read_backs() {
    bench!(bench, "toadforce depth rows");
    let format = Format::X8R8G8B8;
    let start = |rig: &mut Rig| {
        // Depths of its own in a second buffer, for a copy.
        for y in 0..SIZE {
            let row = (0..SIZE).flat_map(|x| ((x * 997 + y * 61) as u16).to_le_bytes());
            let row: Vec<u8> = row.collect();
            poke(rig, SECOND + y * SIZE * 2, &row);
        }
        rig.clear(CLEAR_COLOUR | CLEAR_DEPTH, 0xFF20_2020, 0.875, 0, &[]);
        rig.states(&[(RS_ZENABLE, 1)]);
        rig.draw(&quad_z(2.0, 2.0, 50.0, 0xFFFF_0000, 0.625));
    };
    let depth = depth_of_16(DEPTH);
    let row = |y: u32| {
        let (from, to) = band(&depth, y, y + 1);
        from as usize..to as usize
    };
    let read = |rig: &mut Rig, y: u32| {
        let span = row(y);
        let bytes = (span.start as u32, span.end as u32);
        rig.card.settle_rows(&mut rig.memory, bytes, Cause::Driver);
        rig.memory[span].to_vec()
    };
    let range = |rig: &mut Rig, min_z: f32, max_z: f32| {
        let viewport = Viewport {
            x: 0,
            y: 0,
            width: SIZE,
            height: SIZE,
            min_z,
            max_z,
        };
        rig.run(|w| encode::viewport(w, &viewport));
    };
    type Step<'a> = (&'a str, &'a dyn Fn(&mut Rig));
    let steps: [Step; 9] = [
        ("nothing", &|_| {}),
        ("a draw", &|rig| {
            rig.draw(&quad_z(8.0, 0.0, 30.0, 0xFF00_FF00, 0.25));
        }),
        ("a clear", &|rig| rig.clear(CLEAR_DEPTH, 0, 0.375, 0, &[])),
        ("a clear of a part", &|rig| {
            rig.clear(CLEAR_DEPTH, 0, 0.125, 0, &[rect(10, 28, 20, 36)]);
        }),
        ("a copy into it", &|rig| {
            // Both named as colours, as a program copies kept depths.
            let named = |offset| Surface {
                format: Format::R5G6B5,
                ..depth_of_16(offset)
            };
            let (to, from, all) = (named(DEPTH), named(SECOND), rect(0, 0, SIZE, SIZE));
            rig.run(|w| crate::toadforce::command::encode::blt(w, &to, &all, &from, &all, None));
        }),
        ("the processor's writes", &|rig| {
            for y in [0, 30, 40, 63] {
                poke(rig, DEPTH + (y * SIZE + 5) * 2, &[0x34, 0x12, 0x78, 0x56]);
            }
        }),
        ("another depth range and a draw", &|rig| {
            range(rig, 0.5, 0.75);
            rig.clear(CLEAR_DEPTH, 0, 1.0, 0, &[]);
            rig.draw(&quad_z(0.0, 0.0, 64.0, 0xFF00_00FF, 0.25));
            range(rig, 0.0, 1.0);
        }),
        ("a draw into a smaller target with it", &|rig| {
            let mut small = rig.target(COLOUR);
            (small.colour.width, small.colour.height) = (32, 48);
            rig.run(|w| encode::render_target(w, Some(&small)));
            rig.draw(&quad_z(0.0, 0.0, 48.0, 0xFF00_FFFF, 0.0625));
            let target = rig.target(COLOUR);
            rig.run(|w| encode::render_target(w, Some(&target)));
        }),
        ("a loaded state, on a host made again", &|rig| {
            rig.card.settle(&mut rig.memory, None);
            for y in 0..SIZE {
                poke(rig, DEPTH + y * SIZE * 2, &[y as u8; (SIZE * 2) as usize]);
            }
            rig.card.set_host(Some(bench.host()), &mut rig.memory);
            rig.draw(&quad_z(20.0, 20.0, 9.0, 0xFFFF_00FF, 0.0));
        }),
    ];
    for (name, step) in steps {
        // How many rows are read before the step, which is then between
        // two reads of a series, or before a series.
        for split in 0..=4 {
            let rig = || {
                let mut rig = Rig::new(format, Some(Format::D16));
                rig.card.set_host(Some(bench.host()), &mut rig.memory);
                start(&mut rig);
                rig
            };
            let (mut rig, mut whole) = (rig(), rig());
            // The first series, and a draw after it.
            for y in [3, 9] {
                read(&mut rig, y);
            }
            for rig in [&mut rig, &mut whole] {
                rig.draw(&quad_z(1.0, 1.0, 7.0, 0xFFFF_FFFF, 0.5));
            }
            let rows = [0, 30, SIZE - 1, 40];
            whole.card.settle(&mut whole.memory, None);
            for &y in &rows[..split] {
                let same = read(&mut rig, y) == whole.memory[row(y)];
                assert!(same, "{name}: row {y} before");
            }
            step(&mut rig);
            step(&mut whole);
            whole.card.settle(&mut whole.memory, None);
            // Those left, then the ones read before the step again.
            for &y in rows[split..].iter().chain(&rows[..split]) {
                let same = read(&mut rig, y) == whole.memory[row(y)];
                assert!(same, "{name} after {split} reads: row {y}");
            }
            rig.card.settle(&mut rig.memory, None);
            let all = band(&depth, 0, SIZE);
            let all = all.0 as usize..all.1 as usize;
            assert!(rig.memory[all.clone()] == whole.memory[all], "{name}: all");
        }
    }
}

/// How often OpenGL ES draws a depth buffer to read it: once for each
/// series of reads after the first, and never the whole of it where a
/// picture has one read. Reads of the colours between them change nothing.
#[test]
#[ignore = "requires a desktop OpenGL context"]
fn a_series_of_depth_reads_draws_the_buffer_once() {
    bench!(bench, "toadforce depth series");
    if bench.gles.is_none() {
        // Desktop OpenGL reads a depth buffer as it is.
        return;
    }
    let cases = [(1, 0, 5), (2, 4, 6), (4, 4, 8)];
    let cases = cases.iter().flat_map(|&c| [(c, false), (c, true)]);
    for ((rows, whole, drawn), colours) in cases {
        let mut rig = Rig::new(Format::X8R8G8B8, Some(Format::D16));
        rig.card.set_host(Some(bench.host()), &mut rig.memory);
        rig.states(&[(RS_ZENABLE, 1)]);
        for picture in 0..5 {
            rig.clear(CLEAR_COLOUR | CLEAR_DEPTH, 0xFF20_2020, 1.0, 0, &[]);
            rig.draw(&quad_z(2.0 + picture as f32, 2.0, 40.0, 0xFFFF_0000, 0.5));
            for i in 0..rows {
                let row = 7 * i + picture;
                let bytes = band(&depth_of_16(DEPTH), row, row + 1);
                rig.card.settle_rows(&mut rig.memory, bytes, Cause::Driver);
                if colours {
                    let bytes = band(&rig.target(COLOUR).colour, row, row + 1);
                    rig.card.settle_rows(&mut rig.memory, bytes, Cause::Driver);
                }
            }
        }
        let status = rig.card.describe(Rig::live());
        let gles = &status["host"]["counts"]["gles"];
        let counts = ["depth_reads", "whole_depth_reads", "kept_depth_reads"];
        let counts = counts.map(|c| gles[c].as_u64().unwrap());
        let want = [drawn, whole, u64::from(5 * rows) - drawn];
        assert_eq!(counts, want, "{rows} rows, colours too: {colours}");
    }
}

/// A scene over a picture drawn beforehand, as a game with fixed
/// backgrounds draws each frame: the picture's depths, which the
/// processor wrote into a second depth buffer once, are copied into
/// the target's depth buffer with a `BLT` that names both as a colour
/// format of their size, and the scene is drawn against them.
fn depth_put_back(rig: &mut Rig, frames: u32) {
    let depth = rig.depth.unwrap();
    let named = match depth.bytes() {
        2 => Format::R5G6B5,
        _ => Format::X8R8G8B8,
    };
    let buffer = |offset| Surface {
        offset,
        pitch: SIZE * depth.bytes(),
        width: SIZE,
        height: SIZE,
        format: named,
    };
    let (target, kept) = (buffer(DEPTH), buffer(SECOND));
    for y in 0..SIZE {
        let row: Vec<u8> = (0..SIZE)
            .flat_map(|x| {
                let z: u32 = if (x / 8 + y / 8) % 2 == 0 {
                    0x2000
                } else {
                    0xE000
                };
                let z = if depth.bytes() == 2 { z } else { (z << 16) | (x ^ y) };
                z.to_le_bytes()[..depth.bytes() as usize].to_vec()
            })
            .collect();
        poke(rig, kept.at(0, y) as u32, &row);
    }
    rig.states(&[(RS_ZENABLE, 1)]);
    let all = rect(0, 0, SIZE, SIZE);
    for frame in 0..frames {
        rig.clear(CLEAR_COLOUR | CLEAR_DEPTH, 0xFF20_2020, 1.0, 0, &[]);
        rig.draw(&quad_z(2.0, 2.0, 20.0, 0xFFFF_0000, 0.25));
        rig.run(|w| crate::toadforce::command::encode::blt(w, &target, &all, &kept, &all, None));
        let x = 4.0 + 6.0 * frame as f32;
        rig.draw(&quad_z(x, 8.0, 44.0, 0xFF00_FF00, 0.5));
        // A part of the kept depths alone, over what the quad left.
        let part = rect(40, 40, 16, 16);
        rig.run(|w| crate::toadforce::command::encode::blt(w, &target, &part, &kept, &part, None));
        rig.draw(&quad_z(36.0, 36.0, 24.0, 0xFF40_80FF, 0.75));
    }
}

#[test]
#[ignore = "requires a desktop OpenGL context"]
fn a_depth_buffer_copied_from_another_stays_on_the_host() {
    bench!(bench, "toadforce depth copy");
    let depths = [Format::D16, Format::D24S8, Format::D24X8];
    for depth in depths {
        let name = format!("depth copy {depth:?}");
        let scene = |rig: &mut Rig| depth_put_back(rig, 3);
        let declined = bench.compare(&name, Format::X8R8G8B8, Some(depth), CLOSE, scene);
        assert_eq!(declined, 0, "{name}");
        // The kept depths are copied to the host once for the three
        // frames, and nothing is read back.
        let counts = |frames| {
            let mut hosted = Rig::new(Format::X8R8G8B8, Some(depth));
            hosted.card.set_host(Some(bench.host()), &mut hosted.memory);
            depth_put_back(&mut hosted, frames);
            let status = hosted.card.describe(Rig::live());
            assert_eq!(status["host"]["read_backs"], 0, "{name}: {status}");
            status["host"]["counts"]["surface_uploads"]
                .as_u64()
                .unwrap()
        };
        assert_eq!(counts(3), counts(1), "{name}");
    }
}

fn rect(left: u32, top: u32, width: u32, height: u32) -> Rect {
    Rect {
        left,
        top,
        width,
        height,
    }
}

/// A frame whose surfaces stay on the host from its clear to its end:
/// a clear of a target the host has no copy of, a write of the
/// processor beside a target in a page they share, the faces of a cube
/// map and a level of a mipmapped texture as render targets with the
/// screen's depth buffer, the textures sampled, and fills and copies
/// between the surfaces.
fn on_the_host(rig: &mut Rig) {
    frame_on_the_host(rig, true);
}

/// `on_the_host`, with a quad that has four texels a pixel if
/// `minified`: a larger picture takes that from another level.
fn frame_on_the_host(rig: &mut Rig, minified: bool) {
    let format = rig.format;
    let cube = rig.texels(TEXTURE, format, 32, 2, true, pattern);
    let mipped = rig.texels(TEXTURE + 0x8_0000, format, 32, 2, false, pattern);
    let screen = rig.target(COLOUR);
    rig.clear(CLEAR_COLOUR | CLEAR_DEPTH, 0xFF20_2020, 1.0, 0, &[]);
    rig.states(&[(RS_ZENABLE, 1)]);
    rig.draw(&quad_z(2.0, 2.0, 60.0, 0xFFFF_0000, 0.625));
    // The byte after the colour buffer's last is in its last page.
    let after = rig.surface(COLOUR).end() as u32;
    assert!(!after.is_multiple_of(crate::toadforce::gpu::PAGE));
    poke(rig, after, &[0x77]);
    rig.draw(&quad_z(30.0, 30.0, 30.0, 0xFF00_00FF, 0.5));

    // The faces, each cleared and drawn into, with the top left part
    // of the screen's depth buffer.
    let image = |texture: &Texture, level: u32, face: u32| {
        let (offset, pitch) = texture.image(level, face);
        let (width, height) = texture.level_size(level);
        Surface {
            offset,
            pitch,
            width,
            height,
            format,
        }
    };
    for face in 0..6 {
        let target = Target {
            colour: image(&cube, 0, face),
            depth: screen.depth,
        };
        rig.run(|w| encode::render_target(w, Some(&target)));
        let colour = 0xFF00_0040 + face * 0x28_1400;
        rig.clear(CLEAR_COLOUR | CLEAR_DEPTH, colour, 1.0, 0, &[]);
        rig.draw(&quad_z(3.0 + face as f32, 5.0, 18.0, 0xFF40_C0FF, 0.25));
    }
    // The second level of the other texture, without a depth buffer.
    let level = Target {
        colour: image(&mipped, 1, 0),
        depth: None,
    };
    rig.run(|w| encode::render_target(w, Some(&level)));
    rig.states(&[(RS_ZENABLE, 0)]);
    rig.clear(CLEAR_COLOUR, 0xFFE0_E020, 1.0, 0, &[rect(0, 0, 16, 16)]);
    rig.draw(&quad(4.0, 4.0, 8.0, 0xFF10_8010, 1.0));

    // The screen again: the depth the faces left is tested against.
    rig.run(|w| encode::render_target(w, Some(&screen)));
    rig.states(&[(RS_ZENABLE, 1)]);
    rig.draw(&quad_z(0.0, 0.0, 40.0, 0xFF00_FF00, 0.375));
    rig.states(&[(RS_ZENABLE, 0)]);
    // The cube map, a face in each square.
    rig.texture(0, 1, &cube);
    filter(rig, 0, 1, 1, 0);
    rig.stage(0, &[(TSS_ADDRESSU, 3), (TSS_ADDRESSV, 3)]);
    for face in 0..6 {
        let mut q = cube_quad(face);
        for v in &mut q {
            v.x = (v.x - 4.0) / 4.0 + 2.0 + 10.0 * face as f32;
            v.y = (v.y - 4.0) / 4.0 + 44.0;
        }
        rig.draw(&q);
    }
    // The level drawn into, alone and under the first level.
    rig.texture(0, 1, &mipped);
    rig.stage(
        0,
        &[(TSS_ADDRESSU, 1), (TSS_ADDRESSV, 1), (TSS_MAXMIPLEVEL, 1)],
    );
    rig.draw(&quad(44.0, 2.0, 16.0, WHITE, 1.0));
    rig.stage(0, &[(TSS_MAXMIPLEVEL, 0)]);
    filter(rig, 0, 1, 1, 1);
    if minified {
        rig.draw(&quad(44.0, 20.0, 8.0, WHITE, 1.0));
    }
    filter(rig, 0, 1, 1, 0);

    // Fills and copies: into the screen, from it to a surface card
    // memory has, within it, and from card memory into it.
    let (colour, second) = (rig.surface(COLOUR), rig.surface(SECOND));
    let face = image(&cube, 0, 2);
    let all = rect(0, 0, SIZE, SIZE);
    rig.run(|w| {
        use crate::toadforce::command::encode::{blt, fill};
        fill(w, &colour, &rect(4, 30, 20, 6), 0x1234_5678);
        blt(w, &second, &all, &colour, &all, None);
        blt(
            w,
            &colour,
            &rect(40, 26, 12, 12),
            &colour,
            &rect(0, 0, 12, 12),
            None,
        );
        blt(
            w,
            &colour,
            &rect(26, 30, 8, 8),
            &face,
            &rect(2, 4, 8, 8),
            None,
        );
        blt(
            w,
            &second,
            &rect(8, 8, 16, 16),
            &face,
            &rect(0, 0, 16, 16),
            None,
        );
    });
    // From card memory through a colour key, which is one of the
    // source's pixels: the screen keeps its own there. The source is
    // the level of the mipped texture that nothing drew into.
    let face = image(&mipped, 0, 0);
    let bytes = face.format.bytes() as usize;
    let mut key = [0u8; 4];
    let at = face.at(3, 5);
    key[..bytes].copy_from_slice(&rig.memory[at..at + bytes]);
    let key = u32::from_le_bytes(key);
    rig.run(|w| {
        use crate::toadforce::command::encode::blt;
        blt(
            w,
            &colour,
            &rect(2, 40, 12, 12),
            &face,
            &rect(0, 0, 12, 12),
            Some(key),
        );
    });
    // A draw into the surface copied to, and a part of it copied back.
    let other = rig.target(SECOND);
    rig.run(|w| encode::render_target(w, Some(&other)));
    rig.run(|w| encode::set_texture(w, 0, 0));
    rig.stage(
        0,
        &[(TSS_COLORARG1, ARG_DIFFUSE), (TSS_ALPHAARG1, ARG_DIFFUSE)],
    );
    rig.draw(&quad(30.0, 4.0, 20.0, 0xFFA0_50F0, 1.0));
    rig.run(|w| encode::render_target(w, Some(&screen)));
    rig.run(|w| {
        use crate::toadforce::command::encode::blt;
        blt(
            w,
            &colour,
            &rect(52, 52, 10, 10),
            &second,
            &rect(28, 2, 10, 10),
            None,
        );
    });
}

#[test]
#[ignore = "requires a desktop OpenGL context"]
fn surfaces_stay_on_the_host_through_a_frame() {
    bench!(bench, "toadforce frame");
    for format in [Format::A8R8G8B8, Format::X8R8G8B8, Format::R5G6B5] {
        let name = format!("frame {format:?}");
        let declined = bench.compare(&name, format, Some(Format::D16), CLOSE, on_the_host);
        assert_eq!(declined, 0, "{name}");
        // Nothing of it came back to card memory on the way.
        let mut hosted = Rig::new(format, Some(Format::D16));
        hosted.card.set_host(Some(bench.host()), &mut hosted.memory);
        // What setting the host up copied doesn't count.
        let before = hosted.card.describe(Rig::live());
        let before = &before["host"]["counts"]["surface_uploads"];
        on_the_host(&mut hosted);
        let status = hosted.card.describe(Rig::live());
        assert_eq!(status["host"]["read_backs"], 0, "{name}: {status}");
        let host = &status["host"]["counts"];
        assert_eq!(&host["surface_uploads"], before, "{name}: {status}");
        assert!(
            host["texture_converts"].as_u64() >= Some(7),
            "{name}: {status}"
        );
    }
}

/// A target the host drew into, copied from into the larger surface it
/// is the top half of, which the host has no copy of yet: the host's
/// copy of the target gives way to one of the larger surface, which
/// the copy then reads from.
fn into_the_whole(rig: &mut Rig) {
    let whole = rig.surface(SECOND);
    let top = Surface {
        height: SIZE / 2,
        ..whole
    };
    let target = Target {
        colour: top,
        depth: None,
    };
    rig.run(|w| encode::render_target(w, Some(&target)));
    rig.clear(CLEAR_COLOUR, 0xFF20_4060, 1.0, 0, &[]);
    rig.draw(&quad(4.0, 2.0, 20.0, 0xFFC0_4020, 1.0));
    rig.run(|w| {
        use crate::toadforce::command::encode::blt;
        blt(
            w,
            &whole,
            &rect(8, 40, 24, 16),
            &top,
            &rect(2, 0, 24, 16),
            None,
        );
    });
}

#[test]
#[ignore = "requires a desktop OpenGL context"]
fn a_copy_into_the_surface_a_target_is_part_of_agrees() {
    bench!(bench, "toadforce copy into the whole");
    let declined = bench.compare(
        "into the whole",
        Format::A8R8G8B8,
        None,
        CLOSE,
        into_the_whole,
    );
    assert_eq!(declined, 0);
    // The copy read from a texture the host has: one deleted with the
    // copy of the target would be an error, whatever pixels a driver
    // still finds in it.
    // SAFETY: the bench's context is current.
    let error = unsafe { bench.gl.get_error() };
    assert_eq!(error, glow::NO_ERROR);
}

/// A texture of 32 with all its levels on stage 0: one smooth picture,
/// each level of it half the size of the one before.
fn mipped(rig: &mut Rig) {
    let levels = |level: u32, _: u32, x: u32, y: u32| ramp(32)(0, 0, x << level, y << level);
    let t = rig.texels(TEXTURE, Format::A8R8G8B8, 32, 6, false, levels);
    rig.texture(0, 1, &t);
}

/// Squares where a pixel covers 1, 2 and 4 texels of a texture of 32,
/// and 1.28, a level of detail between 0 and 0.5: four draws.
fn sizes(rig: &mut Rig) {
    rig.clear(CLEAR_COLOUR, 0xFF10_1010, 1.0, 0, &[]);
    rig.draw(&quad(0.0, 0.0, 32.0, WHITE, 1.0));
    rig.draw(&quad(34.0, 0.0, 16.0, WHITE, 1.0));
    rig.draw(&quad(34.0, 18.0, 8.0, WHITE, 1.0));
    rig.draw(&quad(0.0, 34.0, 25.0, WHITE, 1.0));
}

#[test]
#[ignore = "requires a desktop OpenGL context"]
fn the_states_the_host_declines_are_drawn_in_software() {
    bench!(bench, "toadforce declines");
    let declines = |name: &str, draws: u64, scene: &dyn Fn(&mut Rig)| {
        let declined = bench.compare(name, Format::A8R8G8B8, None, CLOSE, scene);
        assert_eq!(declined, draws, "{name}");
    };
    // Bump offsets on a cube map.
    declines("bump on a cube map", 1, &|rig| {
        let bumps = rig.texels(TEXTURE, Format::V8U8, 8, 1, false, pattern);
        let cube = rig.texels(TEXTURE + 0x1000, Format::R5G6B5, 8, 1, true, pattern);
        rig.texture(0, 1, &bumps);
        rig.texture(1, 2, &cube);
        let matrix = [0.04f32, -0.02, 0.03, 0.05];
        let mut states = vec![(TSS_COLOROP, 22)];
        for (i, m) in matrix.iter().enumerate() {
            states.push((TSS_BUMPENVMAT00 + i as u32, m.to_bits()));
        }
        rig.stage(0, &states);
        rig.draw(&cube_quad(1));
    });
    // A border on a cube map, which OpenGL ES never samples.
    let es = bench.gles.is_some() as u64;
    declines("border on a cube map", es, &|rig| {
        let t = rig.texels(TEXTURE, Format::R5G6B5, 8, 1, true, pattern);
        rig.texture(0, 1, &t);
        filter(rig, 0, 1, 1, 0);
        rig.stage(
            0,
            &[
                (TSS_ADDRESSU, 4),
                (TSS_ADDRESSV, 4),
                (TSS_BORDERCOLOR, 0x80FF_8040),
            ],
        );
        rig.draw(&cube_quad(1));
    });
    // `SRCALPHASAT` for the destination.
    declines("SRCALPHASAT for the destination", 1, &|rig| {
        rig.clear(CLEAR_COLOUR, 0x6020_4060, 1.0, 0, &[]);
        rig.states(&[
            (RS_ALPHABLENDENABLE, 1),
            (RS_SRCBLEND, 5),
            (RS_DESTBLEND, 11),
        ]);
        rig.draw(&quad(6.0, 6.0, 50.0, 0x80C0_4020, 1.0));
    });
    // What the host's own filter does another way than the card, and
    // the shader's reads of the texels don't: a linear magnification
    // filter with a nearest minification filter and mip levels, where
    // OpenGL magnifies further than the card.
    for mip in [1, 2] {
        declines(&format!("mag 2 min 1 mip {mip}"), 0, &|rig| {
            mipped(rig);
            filter(rig, 0, 2, 1, mip);
            sizes(rig);
        });
    }
    // A colour key on a texture blended between levels, looked up in
    // the lower of the two.
    declines("colour key between levels", 0, &|rig| {
        // Every other texel of each level has the key's value.
        let keyed = |level: u32, face: u32, x: u32, y: u32| {
            if (x + y + level).is_multiple_of(2) {
                0xF81F
            } else {
                pattern(level, face, x, y) & 0xF7DF
            }
        };
        let mut t = rig.texels(TEXTURE, Format::R5G6B5, 32, 6, false, keyed);
        t.key = Some(0xF81F);
        rig.texture(0, 1, &t);
        filter(rig, 0, 1, 1, 2);
        rig.states(&[(RS_COLORKEYENABLE, 1)]);
        sizes(rig);
    });
    // One texture on two stages, with different addressing and with
    // the same: a stage's states are the shader's numbers.
    for (clamp, draws) in [(3, 0), (1, 0)] {
        declines(
            &format!("one texture twice, address {clamp}"),
            draws,
            &|rig| {
                let t = rig.texels(TEXTURE, Format::A8R8G8B8, 8, 1, false, pattern);
                rig.texture(0, 1, &t);
                rig.texture(1, 2, &t);
                rig.stage(
                    1,
                    &[
                        (TSS_COLOROP, OP_MODULATE),
                        (TSS_COLORARG2, ARG_CURRENT),
                        (TSS_ADDRESSU, clamp),
                    ],
                );
                rig.draw(&quad(4.0, 4.0, 48.0, WHITE, 2.5));
            },
        );
    }
}

#[test]
#[ignore = "requires a desktop OpenGL context"]
fn anisotropy_and_a_linearly_filtered_bump_texture_agree() {
    bench!(bench, "toadforce anisotropy");
    // A square that goes into the distance, with each filter and as
    // much anisotropy as the card takes. The host's GPU filters
    // anisotropically in its own way; the software renderer picks the
    // level by the smaller side. Compared by the mean difference, which
    // was 1.1 to 1.5 on a GeForce RTX 4080: a level off over much of
    // the square would be several times that.
    for anisotropy in [1, 4, 8] {
        let name = format!("anisotropy {anisotropy}");
        let bound = Bound {
            channel: 29,
            mean: Some(1.6),
            ..CLOSE
        };
        let scene = |rig: &mut Rig| {
            mipped(rig);
            filter(rig, 0, 2, 3, 2);
            // Mirrored, so the picture has no edge where it repeats.
            rig.stage(
                0,
                &[
                    (TSS_MAXANISOTROPY, anisotropy),
                    (TSS_ADDRESSU, 2),
                    (TSS_ADDRESSV, 2),
                ],
            );
            rig.clear(CLEAR_COLOUR, 0xFF10_1010, 1.0, 0, &[]);
            let mut q = quad(2.0, 2.0, 60.0, WHITE, 6.0);
            for v in &mut q {
                if v.t[1] == 0.0 {
                    v.rhw = 0.125;
                }
            }
            rig.draw(&q);
        };
        let declined = bench.compare(&name, Format::A8R8G8B8, None, bound, scene);
        assert_eq!(declined, 0, "{name}");
        // A GPU without the filter: the shader takes the card's level
        // by the smaller side, as on any other square going into the
        // distance.
        bench.flat.set(true);
        let flat = format!("{name} without the host's filter");
        let declined = bench.compare(&flat, Format::A8R8G8B8, None, CLOSE, scene);
        assert_eq!(declined, 0, "{flat}");
        bench.flat.set(false);
    }
    // One texture on two stages, anisotropic on one: where the host
    // has the filter, its own filter samples one stage and the shader
    // reads the other, through one set of the host texture's
    // parameters, so the draw is the software renderer's. Without the
    // filter the shader reads both.
    let twice = |rig: &mut Rig| {
        let t = rig.texels(TEXTURE, Format::A8R8G8B8, 32, 6, false, ramp(32));
        rig.texture(0, 1, &t);
        rig.texture(1, 1, &t);
        filter(rig, 0, 2, 3, 2);
        filter(rig, 1, 2, 2, 2);
        rig.stage(0, &[(TSS_MAXANISOTROPY, 8)]);
        rig.stage(1, &[(TSS_COLOROP, OP_MODULATE), (TSS_COLORARG2, ARG_CURRENT)]);
        rig.clear(CLEAR_COLOUR, 0xFF10_1010, 1.0, 0, &[]);
        rig.draw(&quad(4.0, 4.0, 48.0, WHITE, 2.0));
    };
    let anisotropic = bench.host().anisotropy > 0.0;
    let name = "one texture twice, anisotropic once";
    let declined = bench.compare(name, Format::A8R8G8B8, None, CLOSE, twice);
    assert_eq!(declined, anisotropic as u64, "{name}");
    bench.flat.set(true);
    let name = "one texture twice, without the host's filter";
    let declined = bench.compare(name, Format::A8R8G8B8, None, CLOSE, twice);
    assert_eq!(declined, 0, "{name}");
    bench.flat.set(false);
    // Offsets from a bump texture filtered between texels, from -24 to
    // 18 across and down, so the filter mixes offsets of both signs.
    let smooth_offsets = |_: u32, _: u32, x: u32, y: u32| {
        let du = (x as i32 * 6 - 24) as u8 as u32;
        let dv = (y as i32 * 6 - 24) as u8 as u32;
        du | dv << 8 | 0xFF << 16
    };
    for format in [Format::V8U8, Format::X8L8V8U8] {
        let name = format!("linear bump {format:?}");
        bench.sampled(&name, 2, false, |rig| {
            let bumps = rig.texels(TEXTURE, format, 8, 1, false, smooth_offsets);
            let smooth = rig.texels(TEXTURE + 0x1000, Format::A8R8G8B8, 16, 1, false, ramp(16));
            rig.texture(0, 1, &bumps);
            rig.texture(1, 2, &smooth);
            filter(rig, 0, 2, 2, 0);
            filter(rig, 1, 2, 2, 0);
            let matrix = [0.4f32, -0.2, 0.3, 0.5];
            let mut states = vec![(TSS_COLOROP, 23)];
            for (i, m) in matrix.iter().enumerate() {
                states.push((TSS_BUMPENVMAT00 + i as u32, m.to_bits()));
            }
            states.push((TSS_BUMPENVLSCALE, 0.75f32.to_bits()));
            states.push((TSS_BUMPENVLOFFSET, 0.125f32.to_bits()));
            rig.stage(0, &states);
            rig.stage(1, &[(TSS_ADDRESSU, 3), (TSS_ADDRESSV, 3)]);
            rig.draw(&quad(4.0, 4.0, 48.0, WHITE, 1.0));
        });
    }
}

/// Play the recording the environment's `TOADFORCE_CAPTURE` names
/// (`toadforce::capture`) through both renderers, and print the draws
/// they draw differently (`replay`). It passes: it is a tool for
/// finding out why a program's pictures differ.
#[test]
#[ignore = "requires a desktop OpenGL context and a recording"]
fn replay_a_capture() {
    let Ok(path) = std::env::var("TOADFORCE_CAPTURE") else {
        return;
    };
    let rec = crate::toadforce::capture::Recording::read(std::path::Path::new(&path)).unwrap();
    bench!(bench, "replay");
    super::replay::replay(&bench, &rec);
}

/// A target drawn into with an alpha of its own, then sampled through
/// a texture of 8 bits of alpha over its bytes and blended by that
/// alpha: what the host fills the texture with from its copy must be
/// what a read-back and a decode of the bytes give, alpha too. The
/// clear before the draw has every channel masked off for draws, which
/// a `CLEAR` doesn't heed.
fn alpha_of_a_sampled_target(rig: &mut Rig) {
    let surface = rig.surface(SECOND);
    let target = Target {
        colour: surface,
        depth: None,
    };
    rig.run(|w| encode::render_target(w, Some(&target)));
    rig.states(&[(RS_COLORWRITEENABLE, 0)]);
    rig.clear(CLEAR_COLOUR, 0x8020_4060, 1.0, 0, &[]);
    rig.states(&[(RS_COLORWRITEENABLE, 0xF)]);
    rig.draw(&quad(4.0, 4.0, 40.0, 0x40C0_8040, 1.0));
    let texture = Texture {
        format: Format::A8R8G8B8,
        width: SIZE,
        height: SIZE,
        levels: 1,
        images: vec![(surface.offset, surface.pitch)],
        ..Texture::default()
    };
    let screen = rig.target(COLOUR);
    rig.run(|w| encode::render_target(w, Some(&screen)));
    rig.clear(CLEAR_COLOUR, 0xFF10_1010, 1.0, 0, &[]);
    rig.texture(0, 1, &texture);
    filter(rig, 0, 1, 1, 0);
    rig.states(&[
        (RS_ALPHABLENDENABLE, 1),
        (RS_SRCBLEND, 5),
        (RS_DESTBLEND, 6),
    ]);
    rig.draw(&quad(0.0, 0.0, 64.0, WHITE, 1.0));
}

#[test]
#[ignore = "requires a desktop OpenGL context"]
fn a_target_sampled_with_the_alpha_of_its_bytes_agrees() {
    bench!(bench, "toadforce alpha of a sampled target");
    for format in [Format::X8R8G8B8, Format::A8R8G8B8] {
        let name = format!("alpha of a sampled target {format:?}");
        let declined = bench.compare(&name, format, None, CLOSE, alpha_of_a_sampled_target);
        assert_eq!(declined, 0, "{name}");
        // The texture came from the host's copy, with nothing read
        // back.
        let mut hosted = Rig::new(format, None);
        hosted.card.set_host(Some(bench.host()), &mut hosted.memory);
        alpha_of_a_sampled_target(&mut hosted);
        let status = hosted.card.describe(Rig::live());
        assert_eq!(status["host"]["read_backs"], 0, "{name}: {status}");
        let converts = status["host"]["counts"]["texture_converts"].as_u64();
        assert!(converts >= Some(1), "{name}: {status}");
    }
}

/// Draw `vertices` as primitives of the kind `primitive`.
fn draw_as(rig: &mut Rig, primitive: u32, vertices: &[V]) {
    let words = words(vertices);
    rig.run(|w| encode::draw(w, primitive, FVF, vertices.len() as u32, &words));
}

/// The line from (`x0`, `y0`) to (`x1`, `y1`): the colour, the depth,
/// w and the coordinates all change along it.
fn line(x0: f32, y0: f32, x1: f32, y1: f32) -> [V; 2] {
    // Coordinates that put no texel's edge on an end of the line.
    let mut a = v(x0, y0, 0xFFFF_2010, 0.013, 0.021);
    let mut b = v(x1, y1, 0x6020_E0FF, 3.007, 2.011);
    (a.z, b.z) = (0.25, 0.8125);
    b.rhw = 0.25;
    a.specular = 0x2000_0000;
    b.specular = 0xE000_0000;
    [a, b]
}

/// Lines from one point into every octant, with ends on pixel
/// centres, between them and off the target; lines of less than a
/// pixel and of no length; and a strip.
fn lines(rig: &mut Rig) {
    let mut list = Vec::new();
    for (dx, dy) in [
        (20.0, 0.0),
        (20.0, 7.0),
        (20.0, 20.0),
        (7.3, 20.0),
        (0.0, 20.5),
        (-7.0, 20.0),
        (-20.0, 20.0),
        (-20.0, 6.75),
        (-20.5, 0.0),
        (-40.0, -9.0),
        (-20.0, -20.0),
        (-6.5, -40.0),
        (0.0, -20.0),
        (7.0, -19.5),
        (20.0, -20.0),
        (40.0, -7.25),
    ] {
        list.extend(line(31.0, 30.5, 31.0 + dx, 30.5 + dy));
    }
    list.extend(line(0.3, 60.7, 63.6, 62.2));
    // The short ones with one w: a line whose 1 / w falls to a
    // quarter inside a pixel reaches 0 within half a pixel of it,
    // where the host has no change of the coordinates to pick a mip
    // level by ("Where the OpenGL renderer may differ").
    let short = [
        line(3.0, 3.0, 3.0, 3.0),
        line(5.5, 3.5, 5.75, 3.5),
        line(8.25, 3.0, 9.0, 3.5),
    ];
    for mut ends in short {
        ends[1].rhw = 1.0;
        list.extend(ends);
    }
    draw_as(rig, 2, &list);
    let strip = [line(2.0, 50.0, 30.0, 58.0), line(61.0, 44.0, 40.0, 63.0)].concat();
    draw_as(rig, 3, &strip);
}

/// A viewport of a part of the target, or all of it.
fn viewport(rig: &mut Rig, x: u32, y: u32, width: u32, height: u32) {
    let viewport = Viewport {
        x,
        y,
        width,
        height,
        min_z: 0.0,
        max_z: 1.0,
    };
    rig.run(|w| encode::viewport(w, &viewport));
}

#[test]
#[ignore = "requires a desktop OpenGL context"]
fn lines_agree() {
    bench!(bench, "toadforce lines");
    // Which pixels: both places of the pixel centres, with and
    // without the last pixel, shaded and flat from either end.
    for centre in [0, 1] {
        for last in [0, 1] {
            for (shade, flat_last) in [(2, 0), (1, 0), (1, 1)] {
                let name = format!("lines centre {centre} last {last} shade {shade}/{flat_last}");
                bench.exact(&name, |rig| {
                    rig.clear(1, 0xFF10_2030, 1.0, 0, &[]);
                    rig.states(&[
                        (RS_PIXEL_CENTRE, centre),
                        (RS_LASTPIXEL, last),
                        (RS_SHADEMODE, shade),
                        (RS_FLAT_VERTEX, flat_last),
                    ]);
                    lines(rig);
                });
            }
        }
    }
    for format in [Format::X8R8G8B8, Format::R5G6B5] {
        // The host interpolates a square's depth in single precision
        // and rounds it by itself, as a triangle's: 2 steps of 24
        // bits over these lines.
        let bound = Bound {
            channel: 0,
            depth: 2,
            ..CLOSE
        };
        let declined = bench.compare("lines", format, Some(Format::D24S8), bound, |rig| {
            rig.clear(3, 0xFF10_2030, 1.0, 0, &[]);
            rig.states(&[(RS_ZENABLE, 1)]);
            lines(rig);
        });
        assert_eq!(declined, 0);
    }
    // Cut by a viewport and by the scissor rectangle.
    bench.exact("lines in a viewport", |rig| {
        rig.clear(1, 0xFF10_2030, 1.0, 0, &[]);
        viewport(rig, 9, 14, 40, 31);
        lines(rig);
        viewport(rig, 0, 0, SIZE, SIZE);
    });
    bench.exact("lines in a scissor rectangle", |rig| {
        rig.clear(1, 0xFF10_2030, 1.0, 0, &[]);
        rig.run(|w| encode::scissor(w, true, [20, 5, 30, 44]));
        lines(rig);
        rig.run(|w| encode::scissor(w, false, [0; 4]));
    });
    // Behind and in front of a surface, with the depth written.
    bench.exact("lines depth-tested", |rig| {
        rig.clear(3, 0xFF10_2030, 1.0, 0, &[]);
        rig.states(&[(RS_ZENABLE, 1)]);
        rig.draw(&quad_z(0.0, 0.0, 64.0, 0xFF40_4040, 0.51));
        lines(rig);
        // And over the lines, a surface behind some of them.
        rig.draw(&quad_z(10.0, 10.0, 44.0, 0xFF00_8000, 0.4));
    });
    bench.exact("lines blended", |rig| {
        rig.clear(1, 0xFF10_2030, 1.0, 0, &[]);
        rig.draw(&quad(8.0, 8.0, 40.0, 0xFF80_C020, 1.0));
        rig.states(&[
            (RS_ALPHABLENDENABLE, 1),
            (RS_SRCBLEND, 5),
            (RS_DESTBLEND, 6),
        ]);
        lines(rig);
    });
    // The alpha test, by the alpha that changes along a line.
    bench.exact("lines alpha-tested", |rig| {
        rig.clear(1, 0xFF10_2030, 1.0, 0, &[]);
        rig.states(&[
            (RS_ALPHATESTENABLE, 1),
            (RS_ALPHAREF, 0xB1),
            (RS_ALPHAFUNC, 5),
        ]);
        lines(rig);
    });
    // Fog by the specular colour's alpha, by depth and by w.
    bench.exact("lines fog vertex", |rig| {
        rig.states(&[(RS_FOGENABLE, 1), (RS_FOGCOLOR, 0x00A0_2060)]);
        lines(rig);
    });
    for by_w in [0, 1] {
        bench.exact(&format!("lines fog table by w {by_w}"), |rig| {
            let (start, end) = match by_w {
                0 => (0.2f32, 0.9f32),
                _ => (1.0, 4.5),
            };
            rig.states(&[
                (RS_FOGENABLE, 1),
                (RS_FOGCOLOR, 0x00A0_2060),
                (RS_FOGTABLEMODE, 3),
                (RS_FOG_BY_W, by_w),
                (RS_FOGSTART, start.to_bits()),
                (RS_FOGEND, end.to_bits()),
            ]);
            lines(rig);
        });
    }
    // Lines whose 1 / w falls to a quarter in less than a pixel: the
    // host gets the pixel's own values at every corner of its square.
    // No texture here: a mip filter would pick level 0 for such a
    // pixel on the host, and fog by w differs where the centre has no
    // positive 1 / w (#1003).
    bench.exact("lines whose w runs out", |rig| {
        rig.clear(3, 0xFF10_2030, 1.0, 0, &[]);
        rig.states(&[
            (RS_ZENABLE, 1),
            (RS_FOGENABLE, 1),
            (RS_FOGCOLOR, 0x00A0_2060),
        ]);
        let short = [
            line(5.5, 3.5, 5.75, 3.5),
            line(8.25, 3.0, 9.0, 3.5),
            line(20.0, 20.0, 21.5, 20.75),
            line(30.5, 30.5, 30.0, 32.25),
        ]
        .concat();
        draw_as(rig, 2, &short);
    });
    // A line whose last pixel's centre is past its end, where its
    // 1 / w is below 0: the software renderer draws the pixel, so the
    // host has to as well.
    bench.exact("a line whose w runs out past its end", |rig| {
        rig.clear(3, 0xFF10_2030, 1.0, 0, &[]);
        rig.states(&[(RS_ZENABLE, 1), (RS_PIXEL_CENTRE, 0), (RS_LASTPIXEL, 1)]);
        let mut ends = line(40.0, 40.0, 60.0, 49.7);
        ends[1].rhw = 1e-4;
        draw_as(rig, 2, &ends);
    });
    // A depth bias moves no line: lines in the plane of a surface, drawn
    // where only a nearer depth passes, don't show with it either.
    for bias in [0, 1, 16] {
        bench.exact(&format!("lines with a depth bias of {bias}"), |rig| {
            rig.clear(3, 0xFF10_2030, 1.0, 0, &[]);
            rig.states(&[(RS_ZENABLE, 1), (RS_ZFUNC, 2)]);
            rig.draw(&quad_z(0.0, 0.0, 64.0, 0xFF40_4040, 0.375));
            rig.states(&[(RS_ZBIAS, bias)]);
            let mut flat = Vec::new();
            for ends in [
                line(4.0, 6.0, 60.0, 6.0),
                line(4.0, 10.0, 60.0, 31.5),
                line(12.25, 4.0, 20.75, 60.0),
            ] {
                flat.extend(ends.map(|mut v| {
                    (v.z, v.rhw) = (0.375, 1.0);
                    v
                }));
            }
            draw_as(rig, 2, &flat);
            // And lines that go through the surface.
            lines(rig);
            rig.states(&[(RS_ZBIAS, 0)]);
        });
    }
    // A texture along the lines, with perspective: the nearest texel,
    // the linear filter, and mip levels by the coordinates' change
    // from a pixel to the next. A sample is a weight of 1/256 off
    // where the host's interpolation puts a coordinate on the other
    // side of a step, which is 1 in 255 of a channel on this texture
    // ("A sample of a 2D texture" in `docs/toadforce.md`).
    for (mag, min, mip) in [(1, 1, 0), (2, 2, 0), (2, 2, 1), (2, 2, 2)] {
        let name = format!("lines textured {mag} {min} {mip}");
        bench.within(&name, 1, |rig| {
            rig.clear(1, 0xFF10_2030, 1.0, 0, &[]);
            mipped(rig);
            filter(rig, 0, mag, min, mip);
            rig.stage(0, &[(TSS_COLOROP, OP_MODULATE), (TSS_ALPHAOP, OP_MODULATE)]);
            lines(rig);
        });
    }
    // Lines going into the distance: w grows 16 times along them, so
    // a pixel covers more and more texels and the mip level changes
    // along the line. Each level of the texture has its own blue.
    for (min, mip) in [(1, 1), (2, 1), (2, 2)] {
        let name = format!("lines into the distance, filter {min} mip {mip}");
        bench.within(&name, 1, |rig| {
            rig.clear(1, 0xFF10_2030, 1.0, 0, &[]);
            let t = rig.texels(TEXTURE, Format::A8R8G8B8, 32, 6, false, ramp(32));
            rig.texture(0, 1, &t);
            filter(rig, 0, 2, min, mip);
            let mut far = Vec::new();
            for (x0, y0, x1, y1) in [
                (2.0, 4.0, 62.0, 9.5),
                (60.5, 14.0, 3.0, 30.0),
                (6.0, 34.0, 20.5, 62.0),
                (40.0, 61.0, 61.0, 36.5),
                (30.0, 62.5, 34.0, 33.0),
            ] {
                let mut ends = line(x0, y0, x1, y1);
                ends[1].rhw = 1.0 / 16.0;
                ends[1].t = [5.37, 3.71, 0.0, 1.0];
                far.extend(ends);
            }
            draw_as(rig, 2, &far);
        });
    }
}

/// `FVF` with a point size after the position.
const FVF_SIZED: u32 = FVF | 0x020;

#[test]
#[ignore = "requires a desktop OpenGL context"]
fn points_agree() {
    bench!(bench, "toadforce points");
    // At pixel centres, on their edges and corners, between them, and
    // partly and wholly off the target.
    let places = [
        (10.0, 12.0),
        (20.5, 12.5),
        (30.25, 12.75),
        (40.5, 12.0),
        (50.0, 12.5),
        (0.0, 40.0),
        (63.5, 63.5),
        (30.0, 40.25),
        (-9.0, 30.0),
        (31.999, 51.001),
    ];
    let points = |rig: &mut Rig| {
        let list: Vec<V> = places
            .iter()
            .enumerate()
            .map(|(i, &(x, y))| {
                let mut p = v(x, y, 0xC010_F020 + 0x15_0011 * i as u32, 0.3, 0.6);
                p.z = 0.1 + 0.08 * i as f32;
                p.rhw = 1.0 / (1.0 + i as f32);
                p
            })
            .collect();
        draw_as(rig, 1, &list);
    };
    for centre in [0, 1] {
        for size in [0.25f32, 1.0, 1.5, 2.0, 3.0, 7.25, 100.0] {
            bench.exact(&format!("points centre {centre} size {size}"), |rig| {
                rig.clear(1, 0xFF10_2030, 1.0, 0, &[]);
                rig.states(&[(RS_PIXEL_CENTRE, centre), (RS_POINTSIZE, size.to_bits())]);
                points(rig);
            });
        }
    }
    // The limits of the size, and a size in each vertex.
    bench.exact("points size limits", |rig| {
        rig.clear(1, 0xFF10_2030, 1.0, 0, &[]);
        rig.states(&[
            (RS_POINTSIZE_MIN, 2.5f32.to_bits()),
            (RS_POINTSIZE_MAX, 6.0f32.to_bits()),
        ]);
        for size in [1.0f32, 4.0, 30.0] {
            rig.states(&[(RS_POINTSIZE, size.to_bits())]);
            points(rig);
        }
    });
    bench.exact("points sized by the vertex", |rig| {
        rig.clear(1, 0xFF10_2030, 1.0, 0, &[]);
        rig.states(&[(RS_POINTSIZE, 9.0f32.to_bits())]);
        let mut list = Vec::new();
        for (i, &(x, y)) in places.iter().enumerate() {
            let mut one = words(&[v(x, y, 0xFFE0_4080, 0.0, 0.0)]);
            one.insert(4, (0.75 * (i + 1) as f32).to_bits());
            list.extend(one);
        }
        rig.run(|w| encode::draw(w, 1, FVF_SIZED, places.len() as u32, &list));
    });
    // Depth-tested, blended and fogged.
    bench.exact("points depth-tested and blended", |rig| {
        rig.clear(3, 0xFF10_2030, 1.0, 0, &[]);
        rig.states(&[(RS_ZENABLE, 1), (RS_POINTSIZE, 9.0f32.to_bits())]);
        rig.draw(&quad_z(0.0, 0.0, 64.0, 0xFF40_4040, 0.45));
        rig.states(&[
            (RS_ALPHABLENDENABLE, 1),
            (RS_SRCBLEND, 5),
            (RS_DESTBLEND, 6),
            (RS_FOGENABLE, 1),
            (RS_FOGCOLOR, 0x00A0_2060),
            (RS_FOGTABLEMODE, 3),
            (RS_FOGSTART, 0.05f32.to_bits()),
            (RS_FOGEND, 0.6f32.to_bits()),
        ]);
        points(rig);
    });
    // A texture: one texel all over a point, and all of the texture
    // over a point sprite.
    for sprite in [0, 1] {
        for filtered in [1, 2] {
            let name = format!("points textured sprite {sprite} filter {filtered}");
            // A weight of 1/256 off, as any sample of a 2D texture.
            bench.within(&name, 1, |rig| {
                rig.clear(1, 0xFF10_2030, 1.0, 0, &[]);
                let t = rig.texels(TEXTURE, Format::A8R8G8B8, 16, 1, false, ramp(16));
                rig.texture(0, 1, &t);
                filter(rig, 0, filtered, filtered, 0);
                rig.stage(0, &[(TSS_COLOROP, OP_MODULATE)]);
                rig.states(&[
                    (RS_POINTSPRITEENABLE, sprite),
                    (RS_POINTSIZE, 12.5f32.to_bits()),
                ]);
                points(rig);
            });
        }
    }
}

#[test]
#[ignore = "requires a desktop OpenGL context"]
fn triangles_as_lines_and_as_points_agree() {
    bench!(bench, "toadforce fill modes");
    for fill in [2, 1] {
        for cull in [1, 2, 3] {
            for shade in [2, 1] {
                let name = format!("fill {fill} cull {cull} shade {shade}");
                // A weight of 1/256 off, as any sample of a 2D
                // texture.
                bench.within(&name, 1, |rig| {
                    rig.clear(3, 0xFF10_2030, 1.0, 0, &[]);
                    let t = rig.texels(TEXTURE, Format::A8R8G8B8, 16, 1, false, ramp(16));
                    rig.texture(0, 1, &t);
                    filter(rig, 0, 2, 2, 0);
                    rig.stage(0, &[(TSS_COLOROP, OP_MODULATE)]);
                    rig.states(&[
                        (RS_ZENABLE, 1),
                        (RS_FILLMODE, fill),
                        (RS_CULLMODE, cull),
                        (RS_SHADEMODE, shade),
                        (RS_POINTSIZE, 3.0f32.to_bits()),
                    ]);
                    // Two triangles that share an edge, facing one
                    // way, with w and the colours changing.
                    let mut pair = quad(6.0, 6.0, 30.0, 0xC0FF_FF00, 1.0);
                    pair[1].rhw = 0.25;
                    pair[3].rhw = 0.25;
                    pair[4].diffuse = 0xFF00_FFFF;
                    rig.draw(&pair);
                    // One facing the other way, partly off the target.
                    rig.draw(&[
                        v(40.0, 30.0, 0xFFFF_0000, 0.0, 0.0),
                        v(44.5, 70.0, 0xFF00_FF00, 0.0, 1.0),
                        v(72.0, 36.0, 0xFF00_00FF, 1.0, 0.0),
                    ]);
                    // A fan and a strip.
                    let fan = [
                        v(20.0, 50.0, 0xFFFF_FFFF, 0.5, 0.5),
                        v(8.0, 44.0, 0xFFFF_0000, 0.0, 0.0),
                        v(30.0, 42.0, 0xFF00_FF00, 1.0, 0.0),
                        v(34.0, 58.0, 0xFF00_00FF, 1.0, 1.0),
                        v(10.0, 60.0, 0xFFFF_FF00, 0.0, 1.0),
                    ];
                    draw_as(rig, 6, &fan);
                    draw_as(rig, 5, &fan);
                });
            }
        }
    }
}

/// The rules each renderer has code of its own for, which a scene of
/// ordinary numbers doesn't reach: flat shading beside interpolated
/// fog, wrapped coordinates, fog that starts where it ends, and
/// coordinates past the end of the card's whole numbers or no number
/// at all.
#[test]
#[ignore = "requires a desktop OpenGL context"]
fn flat_fog_wrapping_and_the_ends_of_the_ranges_agree() {
    bench!(bench, "toadforce conformance");
    // A flat triangle has one vertex's colours and every vertex's fog.
    for last in [0, 1] {
        bench.close(&format!("flat shading with fog, vertex {last}"), |rig| {
            let mut q = quad(2.0, 2.0, 60.0, WHITE, 1.0);
            let colours = [
                0xFFFF_0000,
                0xFF00_FF00,
                0xFF00_00FF,
                0xFFFF_FF00,
                0xFF00_FFFF,
                0xFFFF_00FF,
            ];
            for (v, colour) in q.iter_mut().zip(colours) {
                v.diffuse = colour;
                let fog = 0x20 + 0xD0 * v.t[0] as u32;
                v.specular = (fog << 24) | (0x0030_2010 * (1 + v.t[1] as u32));
            }
            rig.states(&[
                (RS_SHADEMODE, 1),
                (RS_FLAT_VERTEX, last),
                (RS_FOGENABLE, 1),
                (RS_FOGCOLOR, 0x00A0_2060),
                (RS_SPECULARENABLE, 1),
            ]);
            rig.draw(&q);
        });
    }
    // And one vertex's alpha, which blends the whole triangle by it
    // (D3DPSHADECAPS_ALPHAFLATBLEND): the host gets it from
    // `gpu::Vertex::flat`, the card's own rasterizer from `setup`.
    // Nothing else draws a flat, blended triangle through the former.
    for last in [0, 1] {
        bench.close(&format!("flat shading with alpha blending, vertex {last}"), |rig| {
            rig.clear(1, 0xFF10_2030, 1.0, 0, &[]);
            let mut q = quad(2.0, 2.0, 60.0, WHITE, 1.0);
            let colours = [
                0x20FF_0000,
                0xE000_FF00,
                0x8000_00FF,
                0xFFFF_FF00,
                0x4000_FFFF,
                0xC0FF_00FF,
            ];
            for (v, colour) in q.iter_mut().zip(colours) {
                v.diffuse = colour;
            }
            rig.states(&[
                (RS_SHADEMODE, 1),
                (RS_FLAT_VERTEX, last),
                (RS_ALPHABLENDENABLE, 1),
                (RS_SRCBLEND, 5),
                (RS_DESTBLEND, 6),
            ]);
            rig.draw(&q);
        });
    }
    // Coordinates that go the shorter way round, over the texture's
    // seam, in u, in v and in both.
    for wrap in [1, 2, 3] {
        for linear in [1, 2] {
            let name = format!("wrap {wrap}, filter {linear}");
            bench.sampled(&name, linear, false, |rig| {
                let t = rig.texels(TEXTURE, Format::A8R8G8B8, 8, 1, false, pattern);
                rig.texture(0, 1, &t);
                filter(rig, 0, linear, linear, 0);
                rig.states(&[(RS_WRAP0, wrap)]);
                let mut q = quad(4.0, 4.0, 48.0, WHITE, 1.0);
                for v in &mut q {
                    v.t[0] = if v.t[0] == 0.0 { 0.9 } else { 0.35 };
                    v.t[1] = if v.t[1] == 0.0 { 0.2 } else { 0.85 };
                }
                rig.draw(&q);
            });
        }
    }
    // Linear table fog that starts where it ends: nothing nearer than
    // the end is fogged, and everything from there on is. By depth,
    // and by w, which is 2 here.
    for (by_w, ends) in [(0, [0.25f32, 0.375, 0.75]), (1, [1.0, 2.0, 3.0])] {
        for end in ends {
            bench.close(&format!("fog from {end} to {end}, by w {by_w}"), |rig| {
                rig.states(&[
                    (RS_FOGENABLE, 1),
                    (RS_FOGCOLOR, 0x00A0_2060),
                    (RS_FOGTABLEMODE, 3),
                    (RS_FOG_BY_W, by_w),
                    (RS_FOGSTART, end.to_bits()),
                    (RS_FOGEND, end.to_bits()),
                ]);
                let mut q = quad(2.0, 2.0, 60.0, 0xFF40_C080, 1.0);
                for v in &mut q {
                    v.rhw = 0.5;
                }
                rig.draw(&q);
            });
        }
    }
    // A coordinate past what the card's whole numbers hold stops at
    // their end, and one that is no number is the first texel.
    for (name, u) in [
        ("far right", 3.0e9f32),
        ("far left", -3.0e9),
        ("no number", f32::NAN),
    ] {
        for linear in [1, 2] {
            let name = format!("a coordinate {name}, filter {linear}");
            bench.sampled(&name, linear, false, |rig| {
                let t = rig.texels(TEXTURE, Format::A8R8G8B8, 8, 1, false, pattern);
                rig.texture(0, 1, &t);
                filter(rig, 0, linear, linear, 0);
                let mut q = quad(4.0, 4.0, 48.0, WHITE, 1.0);
                for v in &mut q {
                    v.t[0] = u;
                }
                rig.draw(&q);
            });
        }
    }
    // Linear table fog asks the start first: ending before it starts,
    // it fogs from its start on. The square is at a depth of 0.375.
    for (start, end) in [(0.5f32, 0.25f32), (0.375, 0.25), (0.25, 0.125), (0.25, 0.5)] {
        bench.close(&format!("fog from {start} to {end}"), |rig| {
            rig.states(&[
                (RS_FOGENABLE, 1),
                (RS_FOGCOLOR, 0x00A0_2060),
                (RS_FOGTABLEMODE, 3),
                (RS_FOGSTART, start.to_bits()),
                (RS_FOGEND, end.to_bits()),
            ]);
            rig.draw(&quad_z(2.0, 2.0, 60.0, 0xFF40_C080, 0.375));
        });
    }
    // Depth outside the buffer's range: with the depth test nothing
    // of a square nearer than 0 or past 1 is drawn, and of one that
    // tilts through both ends the part between them. Without the test
    // all of each is.
    for test in [1, 0] {
        bench.close(&format!("depth outside 0 to 1, test {test}"), |rig| {
            rig.states(&[(RS_ZENABLE, test), (RS_ZFUNC, 4)]);
            rig.draw(&quad_z(2.0, 2.0, 40.0, 0xFF40_C080, 0.25));
            rig.draw(&quad_z(20.0, 20.0, 40.0, 0xFFC0_4020, -0.5));
            rig.draw(&quad_z(8.0, 30.0, 30.0, 0xFF20_40C0, 1.5));
            let mut tilted = quad_z(4.0, 44.0, 16.0, 0xFFE0_E040, 0.0);
            for v in &mut tilted {
                v.z = (v.x - 4.0) / 4.0 - 1.5;
            }
            rig.draw(&tilted);
        });
    }
}

/// Level 0's `FILL` and `BLT` alone, on a surface the host has ahead
/// and between it and card memory: values and pixels with bits their
/// format doesn't define, which a fill writes and a copy keeps
/// (chapter 9 of `docs/toadforce-spec.md`). Nothing here is drawn, so
/// the host has no rounding of its own to add.
fn fills_and_copies(rig: &mut Rig) {
    use crate::toadforce::command::encode::{blt, fill};
    let (colour, second) = (rig.surface(COLOUR), rig.surface(SECOND));
    let all = rect(0, 0, SIZE, SIZE);
    let bytes = rig.format.bytes();
    // The second surface in card memory, every bit of it used.
    for y in 0..SIZE {
        let row: Vec<u8> = (0..SIZE * bytes)
            .map(|i| (i * 37 + y * 101 + (i / bytes) * 59) as u8)
            .collect();
        poke(rig, second.at(0, y) as u32, &row);
    }
    // A clear puts the colour buffer on the host, and a fill of all of
    // it gives every bit a value that is the same either way.
    rig.clear(CLEAR_COLOUR, 0xFF00_0000, 1.0, 0, &[]);
    rig.run(|w| fill(w, &colour, &all, 0x5A12_3456));
    let key = {
        let at = second.at(3, 2);
        let mut word = [0u8; 4];
        word[..bytes as usize].copy_from_slice(&rig.memory[at..at + bytes as usize]);
        u32::from_le_bytes(word)
    };
    rig.run(|w| {
        fill(w, &colour, &rect(4, 4, 20, 6), 0xA5FE_DCBA);
        fill(w, &colour, &rect(10, 8, 30, 30), 0x00FF_00FF);
        fill(w, &colour, &rect(63, 63, 1, 1), 0xFFFF_FFFF);
        // Within the host's surface, apart.
        blt(
            w,
            &colour,
            &rect(44, 44, 16, 16),
            &colour,
            &rect(2, 2, 16, 16),
            None,
        );
        // From card memory into it, and through a key.
        blt(
            w,
            &colour,
            &rect(0, 46, 16, 16),
            &second,
            &rect(8, 8, 16, 16),
            None,
        );
        blt(
            w,
            &colour,
            &rect(20, 44, 12, 12),
            &second,
            &rect(0, 0, 12, 12),
            Some(key),
        );
        // From it into card memory's surface.
        blt(
            w,
            &second,
            &rect(32, 0, 24, 24),
            &colour,
            &rect(0, 0, 24, 24),
            None,
        );
        // Within it over itself, stretched, and keyed from it: the
        // processor's, after a read-back.
        blt(
            w,
            &colour,
            &rect(6, 6, 20, 20),
            &colour,
            &rect(2, 2, 20, 20),
            None,
        );
        blt(
            w,
            &second,
            &rect(0, 32, 32, 32),
            &colour,
            &rect(0, 0, 16, 16),
            None,
        );
        blt(
            w,
            &second,
            &rect(40, 40, 16, 16),
            &colour,
            &rect(0, 0, 16, 16),
            Some(0x5A12_3456),
        );
        // And a fill after them, on whichever side the surface is.
        fill(w, &colour, &rect(30, 2, 8, 3), 0x8001_7FFE);
    });
}

#[test]
#[ignore = "requires a desktop OpenGL context"]
fn fills_and_copies_have_the_bytes_the_processor_writes() {
    bench!(bench, "toadforce fills and copies");
    let exact = Bound {
        channel: 0,
        outliers: 0,
        ..CLOSE
    };
    for format in [Format::A8R8G8B8, Format::X8R8G8B8, Format::R5G6B5] {
        let name = format!("fills and copies {format:?}");
        bench.compare(&name, format, None, exact, fills_and_copies);
    }
}

/// `FILL`s of the depth buffer named as colour of its pixel size, as
/// DirectDraw's `DDBLT_DEPTHFILL` sends them, while the host has it
/// ahead: the nearest and the farthest depth, which the host clears,
/// and values between them with every bit set some way, which it
/// writes as they are. Quads the depth test lets through where the
/// fills leave a depth behind them show the fills to the draws after.
fn depth_fills(rig: &mut Rig) {
    use crate::toadforce::command::encode::fill;
    let depth = rig.target(COLOUR).depth_surface().unwrap();
    let as_colour = Surface {
        format: if depth.format == Format::D16 {
            Format::R5G6B5
        } else {
            Format::X8R8G8B8
        },
        ..depth
    };
    let between = between(depth.format);
    let farthest = if depth.format != Format::D16 {
        0xFFFF_FFFF
    } else {
        0xFFFF
    };
    rig.clear(CLEAR_COLOUR | CLEAR_DEPTH, 0xFF20_2020, 1.0, 0, &[]);
    rig.states(&[(RS_ZENABLE, 1)]);
    rig.draw(&quad_z(2.0, 2.0, 40.0, 0xFFFF_0000, 0.5));
    rig.run(|w| fill(w, &as_colour, &rect(8, 8, 24, 16), 0));
    rig.run(|w| fill(w, &as_colour, &rect(40, 40, 20, 12), between));
    rig.draw(&quad_z(0.0, 0.0, 60.0, 0xFF00_FF00, 0.75));
    rig.run(|w| fill(w, &as_colour, &rect(0, 0, SIZE, SIZE), farthest));
    rig.draw(&quad_z(4.0, 4.0, 30.0, 0xFF00_00FF, 0.25));
    rig.run(|w| fill(w, &as_colour, &rect(20, 20, 10, 10), between));
}

/// The depth between the nearest and the farthest that `depth_fills`
/// writes, with every byte of a pixel of `depth` set some way.
fn between(depth: Format) -> u32 {
    if depth == Format::D16 {
        0x8011
    } else {
        0x8000_0011
    }
}

#[test]
#[ignore = "requires a desktop OpenGL context"]
fn depth_fills_have_the_bytes_the_processor_writes() {
    bench!(bench, "toadforce depth fills");
    for depth in [Format::D16, Format::D24X8, Format::D24S8] {
        let name = format!("depth fills {depth:?}");
        let bound = close(depth);
        let declined = bench.compare(&name, Format::X8R8G8B8, Some(depth), bound, depth_fills);
        assert_eq!(declined, 0);
        // Every fill was the host's: nothing was read back for one.
        let mut hosted = Rig::new(Format::X8R8G8B8, Some(depth));
        hosted.card.set_host(Some(bench.host()), &mut hosted.memory);
        depth_fills(&mut hosted);
        let host = &hosted.card.describe(Rig::live())["host"];
        assert_eq!(host["read_backs"], 0, "{name}: read-backs");
        // The last fill's bytes exactly, where `compare` allows the
        // draws' depths a rounding.
        hosted.card.settle(&mut hosted.memory, None);
        let surface = hosted.target(COLOUR).depth_surface().unwrap();
        let bytes = depth.bytes() as usize;
        let want = &between(depth).to_le_bytes()[..bytes];
        for (x, y) in (20..30).flat_map(|y| (20..30).map(move |x| (x, y))) {
            let at = surface.at(x, y);
            assert_eq!(&hosted.memory[at..at + bytes], want, "{name} at ({x}, {y})");
        }
    }
}

#[test]
#[ignore = "requires a desktop OpenGL context"]
fn a_depth_fill_passes_over_an_older_copy_of_the_bytes_under_another_format() {
    use crate::toadforce::gpu::{Clear, Host, Pages};
    bench!(bench, "toadforce depth fill past an older copy");
    for (depth, named) in [
        (Format::D16, Format::R5G6B5),
        (Format::D24S8, Format::X8R8G8B8),
    ] {
        let mut host = bench.host();
        let surface = Surface {
            offset: 0,
            pitch: SIZE * depth.bytes(),
            width: SIZE,
            height: SIZE,
            format: depth,
        };
        let as_colour = Surface {
            format: named,
            ..surface
        };
        let bytes = depth.bytes() as usize;
        let mut memory = vec![0xAB; (SIZE * SIZE) as usize * bytes];
        let pages = Pages::default();
        // The depth buffer cleared to the farthest on the host, so its
        // copy is ahead of card memory.
        let all = rect(0, 0, SIZE, SIZE);
        let clear = Clear {
            surface,
            rects: std::slice::from_ref(&all),
            value: 0xFFFF_FFFF,
            mask: 0xFFFF_FFFF,
            beside: None,
        };
        assert_eq!(host.clear(&clear, &memory, &pages), Some(surface));
        // Before it, a copy of the same bytes under the colour format
        // the fill names them with, made from card memory and not
        // ahead: the host's commands drop such a copy as they write
        // the bytes, so it is put there by hand.
        // SAFETY: the bench's context is current.
        unsafe {
            host.enter();
            let at = host.copy(&as_colour, &memory, &pages, false, 1);
            host.leave();
            let older = host.copies.remove(at);
            host.copies.insert(0, older);
        }
        assert!(!host.copies[0].ahead && host.copies[1].ahead);
        // The fill goes into the copy that is ahead, with its bits.
        let value = between(depth);
        let part = rect(8, 8, 24, 16);
        let filled = host.fill(&as_colour, &part, value, &memory, &pages);
        assert_eq!(filled, Some(surface), "{depth:?}");
        assert!(host.copies.iter().all(|c| c.surface.format != named));
        assert!(host.read_back(&surface, &mut memory, Some(&pages)));
        let far = &0xFFFF_FFFFu32.to_le_bytes()[..bytes];
        let inner = &value.to_le_bytes()[..bytes];
        for (x, y) in (0..SIZE).flat_map(|y| (0..SIZE).map(move |x| (x, y))) {
            let inside = (8..32).contains(&x) && (8..24).contains(&y);
            let at = surface.at(x, y);
            let want = if inside { inner } else { far };
            assert_eq!(&memory[at..at + bytes], want, "{depth:?} at ({x}, {y})");
        }
    }
}

/// A position, a colour and a coordinate set of two numbers, for the
/// card to transform: 6 words.
const FVF_UNLIT: u32 = 0x002 | 0x040 | 0x100;

/// The words of a vertex of `FVF_UNLIT`.
fn unlit(p: [f32; 3], diffuse: u32, u: f32, t: f32) -> [u32; 6] {
    [
        p[0].to_bits(),
        p[1].to_bits(),
        p[2].to_bits(),
        diffuse,
        u.to_bits(),
        t.to_bits(),
    ]
}

/// A projection with the eye's plane at `near` and a field of view of
/// 90 degrees, and the world turned about its y axis and moved away
/// from the eye.
fn perspective(rig: &mut Rig, near: f32, turn: f32, away: f32) {
    let far = 40.0;
    let q = far / (far - near);
    let projection = [
        1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, q, 1.0, 0.0, 0.0, -q * near, 0.0,
    ];
    let (s, c) = turn.sin_cos();
    let world = [
        c, 0.0, -s, 0.0, 0.0, 1.0, 0.0, 0.0, s, 0.0, c, 0.0, 0.0, 0.0, away, 1.0,
    ];
    rig.run(|w| {
        encode::transform(w, TRANSFORM_PROJECTION, &projection);
        encode::transform(w, TRANSFORM_WORLD, &world);
    });
}

/// Triangles for the card to transform: a floor that runs through the
/// eye's plane and past the far one, a strip and a fan that turn
/// their backs or their fronts, and indexed ones.
fn in_space(rig: &mut Rig) {
    let draw = |rig: &mut Rig, primitive: u32, vertices: &[[u32; 6]]| {
        let words: Vec<u32> = vertices.iter().flatten().copied().collect();
        rig.run(|w| encode::draw(w, primitive, FVF_UNLIT, vertices.len() as u32, &words));
    };
    // The floor, from behind the eye to past the far plane.
    draw(
        rig,
        4,
        &[
            unlit([-6.0, -1.5, -30.0], 0xFFFF_FFFF, 0.0, 0.0),
            unlit([6.0, -1.5, -30.0], 0xFFFF_8080, 6.0, 0.0),
            unlit([6.0, -1.5, 60.0], 0xFF80_FF80, 6.0, 40.0),
            unlit([-6.0, -1.5, -30.0], 0xFFFF_FFFF, 0.0, 0.0),
            unlit([6.0, -1.5, 60.0], 0xFF80_FF80, 6.0, 40.0),
            unlit([-6.0, -1.5, 60.0], 0xFF80_80FF, 0.0, 40.0),
        ],
    );
    // A strip that folds, so half of it shows its back.
    let strip: Vec<[u32; 6]> = (0..8)
        .map(|i| {
            let x = -2.0 + 0.6 * (i / 2) as f32;
            let (y, z) = match i % 2 {
                0 => (-0.5, 0.2 * (i / 2 % 2) as f32),
                _ => (1.2, 0.9 - 0.3 * (i / 2) as f32),
            };
            unlit([x, y, z], 0xFF20_2020 + 0x1F_0F07 * i, x, y)
        })
        .collect();
    draw(rig, 5, &strip);
    // A fan about a point nearer the eye.
    let fan: Vec<[u32; 6]> = std::iter::once(unlit([1.0, 0.3, -1.0], 0xFFFF_FFFF, 0.5, 0.5))
        .chain((0..7).map(|i| {
            let a = i as f32;
            let (s, c) = a.sin_cos();
            unlit([1.0 + c, 0.3 + s, 0.4], 0xFF00_40FF + 0x20_1000 * i, c, s)
        }))
        .collect();
    draw(rig, 6, &fan);
}

#[test]
#[ignore = "requires a desktop OpenGL context"]
fn the_vertices_the_host_transforms_agree() {
    bench!(bench, "toadforce transform");
    // The host cuts and rounds the positions in its own arithmetic,
    // and interpolates from the vertices where the card does from the
    // rounded corners: a colour or a depth is a step off in places,
    // and a pixel a texel's edge runs through has the texel of the
    // other side.
    let bound = Bound {
        outliers: 4,
        ..CLOSE
    };
    for cull in [1, 2, 3] {
        for (clipping, centre) in [(1, 0), (0, 1)] {
            for textured in [false, true] {
                let name = format!("cull {cull} clipping {clipping} textured {textured}");
                let scene = |rig: &mut Rig| {
                    rig.clear(3, 0xFF10_2030, 1.0, 0, &[]);
                    rig.states(&[
                        (RS_LIGHTING, 0),
                        (RS_ZENABLE, 1),
                        (RS_CULLMODE, cull),
                        (RS_CLIPPING, clipping),
                        (RS_PIXEL_CENTRE, centre),
                    ]);
                    if textured {
                        let t = rig.texels(TEXTURE, Format::A8R8G8B8, 8, 1, false, pattern);
                        rig.texture(0, 1, &t);
                        filter(rig, 0, 1, 1, 0);
                    }
                    perspective(rig, 0.25, 0.3, 4.0);
                    in_space(rig);
                    viewport(rig, 9, 14, 40, 31);
                    perspective(rig, 0.5, -0.4, 3.0);
                    in_space(rig);
                    viewport(rig, 0, 0, SIZE, SIZE);
                };
                let declined =
                    bench.compare(&name, Format::A8R8G8B8, Some(Format::D16), bound, scene);
                assert_eq!(declined, 0, "{name}");
            }
        }
    }
    // Fog at the vertices: linear and the two exponential ones, by
    // the depth and by the distance from the eye.
    for mode in [1, 2, 3] {
        for range in [0, 1] {
            let name = format!("vertex fog {mode} range {range}");
            let scene = |rig: &mut Rig| {
                rig.clear(3, 0xFF10_2030, 1.0, 0, &[]);
                rig.states(&[
                    (RS_LIGHTING, 0),
                    (RS_ZENABLE, 1),
                    (RS_FOGENABLE, 1),
                    (RS_FOGCOLOR, 0x00C0_40FF),
                    (RS_FOGVERTEXMODE, mode),
                    (RS_RANGEFOGENABLE, range),
                    (RS_FOGSTART, 2.0f32.to_bits()),
                    (RS_FOGEND, 9.0f32.to_bits()),
                    (RS_FOGDENSITY, 0.2f32.to_bits()),
                ]);
                perspective(rig, 0.25, 0.3, 4.0);
                in_space(rig);
            };
            let declined = bench.compare(&name, Format::A8R8G8B8, Some(Format::D16), bound, scene);
            assert_eq!(declined, 0, "{name}");
        }
    }
    // Flat triangles, whose corners have one colour in the second draw
    // and not in the first: the host transforms the second only.
    let flat = |rig: &mut Rig| {
        rig.clear(3, 0xFF10_2030, 1.0, 0, &[]);
        rig.states(&[(RS_LIGHTING, 0), (RS_ZENABLE, 1), (RS_SHADEMODE, 1)]);
        let t = rig.texels(TEXTURE, Format::A8R8G8B8, 8, 1, false, pattern);
        rig.texture(0, 1, &t);
        filter(rig, 0, 2, 2, 0);
        perspective(rig, 0.25, 0.3, 4.0);
        for (left, colours) in [(-2.0, [0xFFFF_4020, 0xFF20_FF40]), (0.2, [0xFFC0_A080; 2])] {
            let words: Vec<u32> = (0..6u32)
                .flat_map(|i| {
                    let (x, y) = ((i % 2) as f32, (i / 2) as f32);
                    let colour = colours[(i % 2) as usize];
                    unlit([left + 1.6 * x, y - 1.0, 0.4 * x], colour, x, y)
                })
                .collect();
            rig.run(|w| encode::draw(w, 5, FVF_UNLIT, 6, &words));
        }
    };
    let declined = bench.compare("flat", Format::A8R8G8B8, Some(Format::D16), bound, flat);
    assert_eq!(declined, 0, "flat");
    let mut rig = Rig::new(Format::A8R8G8B8, Some(Format::D16));
    rig.card.set_host(Some(bench.host()), &mut rig.memory);
    flat(&mut rig);
    rig.card.settle(&mut rig.memory, None);
    let counts = &rig.card.describe(Rig::live())["host"]["counts"];
    assert_eq!(counts["transformed_runs"], 1, "{counts}");
    // The host did transform them: the three draws, each in a
    // command list of its own.
    let mut rig = Rig::new(Format::A8R8G8B8, Some(Format::D16));
    rig.card.set_host(Some(bench.host()), &mut rig.memory);
    rig.states(&[(RS_LIGHTING, 0)]);
    perspective(&mut rig, 0.25, 0.3, 4.0);
    in_space(&mut rig);
    rig.card.settle(&mut rig.memory, None);
    let counts = &rig.card.describe(Rig::live())["host"]["counts"];
    assert_eq!(counts["transformed_runs"], 3, "{counts}");
}

/// A position, a normal, a colour and a coordinate set of two
/// numbers, for the card to transform and light: 9 words.
const FVF_LIT: u32 = 0x002 | 0x010 | 0x040 | 0x100;

/// A sphere of `FVF_LIT` vertices about `centre`, as a list of
/// triangles, its normals pointing out and twice as long as 1.
fn sphere(centre: [f32; 3], radius: f32, diffuse: u32) -> Vec<u32> {
    let (rings, sides) = (6, 10);
    let at = |ring: u32, side: u32| {
        let a = std::f32::consts::PI * ring as f32 / rings as f32;
        let b = std::f32::consts::TAU * side as f32 / sides as f32;
        let n = [a.sin() * b.cos(), a.cos(), a.sin() * b.sin()];
        let p: [f32; 3] = std::array::from_fn(|i| centre[i] + radius * n[i]);
        [
            p[0].to_bits(),
            p[1].to_bits(),
            p[2].to_bits(),
            (2.0 * n[0]).to_bits(),
            (2.0 * n[1]).to_bits(),
            (2.0 * n[2]).to_bits(),
            diffuse,
            (side as f32 / sides as f32).to_bits(),
            (ring as f32 / rings as f32).to_bits(),
        ]
    };
    let mut words = Vec::new();
    for ring in 0..rings {
        for side in 0..sides {
            let corners = [
                at(ring, side),
                at(ring + 1, side),
                at(ring + 1, side + 1),
                at(ring, side),
                at(ring + 1, side + 1),
                at(ring, side + 1),
            ];
            words.extend(corners.iter().flatten());
        }
    }
    words
}

#[test]
#[ignore = "requires a desktop OpenGL context"]
fn the_vertices_the_host_lights_agree() {
    bench!(bench, "toadforce lighting");
    // A colour is the sum of the lights' shares, each rounded by the
    // host in its own order, and a highlight's power is the host's
    // `pow`: a step or two of a channel.
    let bound = Bound {
        channel: 2,
        outliers: 4,
        ..CLOSE
    };
    let material = Material {
        diffuse: [0.8, 0.7, 0.6, 1.0],
        ambient: [0.3, 0.3, 0.4, 1.0],
        specular: [0.9, 0.9, 0.9, 1.0],
        emissive: [0.05, 0.0, 0.1, 1.0],
        power: 12.0,
    };
    let light = |kind: u32, spot_model: u32| Light {
        kind,
        diffuse: [0.9, 0.8, 0.7, 1.0],
        specular: [0.6, 0.7, 0.9, 1.0],
        ambient: [0.1, 0.05, 0.0, 1.0],
        position: [-3.0, 3.0, -2.0],
        direction: [0.5, -0.6, 0.7],
        range: 30.0,
        falloff: 2.0,
        attenuation: [0.4, 0.05, 0.01],
        theta: 0.5,
        phi: 1.3,
        spot_model,
        model: 0,
    };
    let lamps = [
        ("directional", light(LIGHT_DIRECTIONAL, 0)),
        ("point", light(LIGHT_POINT, 0)),
        ("spot", light(LIGHT_SPOT, 0)),
        ("spot of OpenGL", light(LIGHT_SPOT, 1)),
    ];
    for (name, lamp) in &lamps {
        // Plain; then with specular light, a near eye, normals made
        // of length 1 and the vertex's colour for the material's
        // diffuse and ambient ones; then that with the specular light
        // in the diffuse colour and fog.
        for variant in 0..3 {
            let name = format!("lit by a {name} light, variant {variant}");
            let scene = |rig: &mut Rig| {
                rig.clear(3, 0xFF10_2030, 1.0, 0, &[]);
                let on = (variant > 0) as u32;
                rig.states(&[
                    (RS_LIGHTING, 1),
                    (RS_ZENABLE, 1),
                    (RS_SPECULARENABLE, on),
                    (RS_LOCALVIEWER, on),
                    (RS_NORMALIZENORMALS, on),
                    (RS_COLORVERTEX, on),
                    (RS_DIFFUSEMATERIALSOURCE, on),
                    (RS_AMBIENTMATERIALSOURCE, on),
                    (RS_SINGLE_COLOUR, (variant == 2) as u32),
                    (RS_FOGENABLE, (variant == 2) as u32),
                    (RS_FOGCOLOR, 0x00C0_40FF),
                    (RS_FOGVERTEXMODE, 3),
                    (RS_FOGSTART, 2.0f32.to_bits()),
                    (RS_FOGEND, 9.0f32.to_bits()),
                ]);
                rig.run(|w| {
                    encode::material(w, &material);
                    encode::ambient(w, &[0.2, 0.25, 0.3]);
                    encode::light(w, 0, lamp);
                    encode::enable_light(w, 0, true);
                    // A second light, which every scene has.
                    let mut fill = light(LIGHT_POINT, 0);
                    fill.position = [4.0, -1.0, 1.0];
                    fill.diffuse = [0.2, 0.3, 0.5, 1.0];
                    encode::light(w, 3, &fill);
                    encode::enable_light(w, 3, true);
                });
                perspective(rig, 0.25, 0.3, 4.0);
                let words = sphere([0.0, 0.0, 0.0], 1.6, 0xFFC0_E0A0);
                let count = (words.len() / 9) as u32;
                rig.run(|w| encode::draw(w, 4, FVF_LIT, count, &words));
            };
            let declined = bench.compare(&name, Format::A8R8G8B8, Some(Format::D16), bound, scene);
            assert_eq!(declined, 0, "{name}");
        }
    }
    // The host did light them.
    let mut rig = Rig::new(Format::A8R8G8B8, Some(Format::D16));
    rig.card.set_host(Some(bench.host()), &mut rig.memory);
    perspective(&mut rig, 0.25, 0.3, 4.0);
    let words = sphere([0.0, 0.0, 0.0], 1.6, 0xFFC0_E0A0);
    rig.run(|w| encode::draw(w, 4, FVF_LIT, (words.len() / 9) as u32, &words));
    rig.card.settle(&mut rig.memory, None);
    let counts = &rig.card.describe(Rig::live())["host"]["counts"];
    assert_eq!(counts["transformed_runs"], 1, "{counts}");
}

/// A texture matrix that turns, scales and moves the coordinates, as
/// rows for a row vector.
const TEXTURE_MATRIX: [f32; 16] = [
    0.8, 0.3, 0.1, 0.0, -0.3, 0.7, 0.2, 0.0, 0.2, -0.1, 0.9, 0.3, 0.5, 0.5, 0.1, 1.0,
];

/// Coordinates the host makes for the vertices it transforms, from
/// the vertex's normal, its place and the reflection of the line of
/// sight in camera space, and the sphere map, each as they are,
/// through a texture matrix and projected; then the same sphere drawn
/// twice, the second time with a texture matrix and an equal depth
/// test, as The Sims 2's terrain passes are. A pixel where the second
/// pass misses the first one's depth lacks its colour, so the picture
/// agrees with the card's only where the passes meet, but for the
/// bound's pixels on a texel's edge.
#[test]
#[ignore = "requires a desktop OpenGL context"]
fn the_coordinates_the_host_makes_agree() {
    bench!(bench, "toadforce coordinates");
    // A coordinate is the host's arithmetic, and a pixel a texel's
    // edge runs through may have the other side's texel.
    let bound = Bound {
        channel: 2,
        outliers: 16,
        ..close(Format::D24S8)
    };
    let textured = |rig: &mut Rig| {
        let t = rig.texels(TEXTURE, Format::A8R8G8B8, 16, 1, false, ramp(16));
        rig.texture(0, 1, &t);
        filter(rig, 0, 2, 2, 0);
        rig.stage(0, &[(TSS_ADDRESSU, 1), (TSS_ADDRESSV, 1)]);
        rig.states(&[(RS_LIGHTING, 0), (RS_ZENABLE, 1)]);
        perspective(rig, 0.25, 0.3, 4.0);
    };
    let sphere_words = sphere([0.0, 0.0, 0.0], 1.6, 0xFFC0_E0A0);
    let count = (sphere_words.len() / 9) as u32;
    // None, two numbers through the matrix, three projected.
    let matrices = [0, 2, 3 | TRANSFORM_PROJECTED];
    for generate in 0..=4u32 {
        for flags in matrices {
            // The sphere's normals are twice unit length, so the modes
            // made from the normal show whether they are normalized.
            for (local, normalize) in [(0, 1), (1, 1), (0, 0)] {
                if local == 1 && generate < 3 || normalize == 0 && !matches!(generate, 1 | 3 | 4) {
                    continue;
                }
                let name = format!(
                    "generate {generate} flags {flags:#x} local viewer {local} normalize {normalize}"
                );
                let scene = |rig: &mut Rig| {
                    rig.clear(3, 0xFF10_2030, 1.0, 0, &[]);
                    textured(rig);
                    rig.states(&[(RS_LOCALVIEWER, local), (RS_NORMALIZENORMALS, normalize)]);
                    rig.stage(
                        0,
                        &[
                            (TSS_TEXCOORDINDEX, generate << 16),
                            (TSS_TEXTURETRANSFORMFLAGS, flags),
                        ],
                    );
                    rig.run(|w| {
                        encode::transform(w, TRANSFORM_TEXTURE, &TEXTURE_MATRIX);
                        encode::draw(w, 4, FVF_LIT, count, &sphere_words);
                    });
                };
                let declined =
                    bench.compare(&name, Format::A8R8G8B8, Some(Format::D24S8), bound, scene);
                assert_eq!(declined, 0, "{name}");
            }
        }
    }
    let twice = |rig: &mut Rig| {
        rig.clear(3, 0xFF10_2030, 1.0, 0, &[]);
        textured(rig);
        rig.run(|w| encode::draw(w, 4, FVF_LIT, count, &sphere_words));
        rig.states(&[
            (RS_ZFUNC, 3),
            (RS_ZWRITEENABLE, 0),
            (RS_ALPHABLENDENABLE, 1),
            (RS_SRCBLEND, 2),
            (RS_DESTBLEND, 2),
        ]);
        rig.stage(0, &[(TSS_TEXTURETRANSFORMFLAGS, 2)]);
        rig.run(|w| {
            encode::transform(w, TRANSFORM_TEXTURE, &TEXTURE_MATRIX);
            encode::draw(w, 4, FVF_LIT, count, &sphere_words);
        });
    };
    let name = "a second pass through a texture matrix at equal depths";
    let declined = bench.compare(name, Format::A8R8G8B8, Some(Format::D24S8), bound, twice);
    assert_eq!(declined, 0, "{name}");
    // The host made them: both draws, each in a command list of its
    // own.
    let mut rig = Rig::new(Format::A8R8G8B8, Some(Format::D24S8));
    rig.card.set_host(Some(bench.host()), &mut rig.memory);
    twice(&mut rig);
    rig.card.settle(&mut rig.memory, None);
    let counts = &rig.card.describe(Rig::live())["host"]["counts"];
    assert_eq!(counts["transformed_runs"], 2, "{counts}");
}

/// The host's vertex shader has the card's rules at the ends: a light
/// with an attenuation sum of 0 adds nothing, a power below 0 (the
/// material's, a spot's falloff) is 1 over the power above it, and
/// linear fog that starts after it ends leaves what is nearer than
/// its start and fogs the rest. The card keeps a draw whose
/// coordinates wrap.
#[test]
#[ignore = "requires a desktop OpenGL context"]
fn the_host_lights_and_fogs_by_the_cards_rules_at_the_ends() {
    bench!(bench, "toadforce lighting rules");
    let bound = Bound {
        channel: 2,
        outliers: 4,
        ..CLOSE
    };
    let light = |kind: u32| Light {
        kind,
        diffuse: [0.9, 0.8, 0.7, 1.0],
        specular: [0.6, 0.7, 0.9, 1.0],
        ambient: [0.3, 0.2, 0.1, 1.0],
        position: [-3.0, 3.0, -2.0],
        direction: [0.5, -0.6, 0.7],
        range: 30.0,
        falloff: 2.0,
        attenuation: [0.4, 0.05, 0.01],
        theta: 0.5,
        phi: 1.3,
        spot_model: 0,
        model: 0,
    };
    let mut dark = light(LIGHT_POINT);
    dark.attenuation = [0.0; 3];
    let mut wide = light(LIGHT_SPOT);
    wide.falloff = -1.5;
    // A range that ends inside the sphere.
    let mut short = light(LIGHT_POINT);
    short.range = 4.5;
    let scenes = [
        ("an attenuation sum of 0", dark, 12.0f32, (2.0f32, 9.0f32)),
        ("a power below 0", light(LIGHT_DIRECTIONAL), -2.0, (2.0, 9.0)),
        ("a falloff below 0", wide, 12.0, (2.0, 9.0)),
        ("a range inside the sphere", short, 12.0, (2.0, 9.0)),
        ("fog that starts after it ends", light(LIGHT_POINT), 12.0, (4.2, 2.0)),
    ];
    for (name, lamp, power, (start, end)) in &scenes {
        let material = Material {
            diffuse: [0.8, 0.7, 0.6, 1.0],
            ambient: [0.3, 0.3, 0.4, 1.0],
            specular: [0.9, 0.9, 0.9, 1.0],
            emissive: [0.05, 0.0, 0.1, 1.0],
            power: *power,
        };
        let scene = |rig: &mut Rig| {
            rig.clear(3, 0xFF10_2030, 1.0, 0, &[]);
            rig.states(&[
                (RS_LIGHTING, 1),
                (RS_ZENABLE, 1),
                (RS_SPECULARENABLE, 1),
                (RS_NORMALIZENORMALS, 1),
                (RS_FOGENABLE, 1),
                (RS_FOGCOLOR, 0x00C0_40FF),
                (RS_FOGVERTEXMODE, 3),
                (RS_FOGSTART, start.to_bits()),
                (RS_FOGEND, end.to_bits()),
            ]);
            rig.run(|w| {
                encode::material(w, &material);
                encode::ambient(w, &[0.1, 0.1, 0.1]);
                encode::light(w, 0, lamp);
                encode::enable_light(w, 0, true);
            });
            perspective(rig, 0.25, 0.3, 4.0);
            let words = sphere([0.0, 0.0, 0.0], 1.6, 0xFFC0_E0A0);
            let count = (words.len() / 9) as u32;
            rig.run(|w| encode::draw(w, 4, FVF_LIT, count, &words));
        };
        let declined = bench.compare(name, Format::A8R8G8B8, Some(Format::D16), bound, scene);
        assert_eq!(declined, 0, "{name}");
    }
    // The host lit those, and the card a textured sphere that wraps.
    for (wrap, runs) in [(0, 1), (1, 0)] {
        let mut rig = Rig::new(Format::A8R8G8B8, Some(Format::D16));
        rig.card.set_host(Some(bench.host()), &mut rig.memory);
        let t = rig.texels(TEXTURE, Format::A8R8G8B8, 8, 1, false, pattern);
        rig.texture(0, 1, &t);
        rig.states(&[(RS_WRAP0, wrap)]);
        perspective(&mut rig, 0.25, 0.3, 4.0);
        let words = sphere([0.0, 0.0, 0.0], 1.6, 0xFFC0_E0A0);
        rig.run(|w| encode::draw(w, 4, FVF_LIT, (words.len() / 9) as u32, &words));
        rig.card.settle(&mut rig.memory, None);
        let counts = &rig.card.describe(Rig::live())["host"]["counts"];
        assert_eq!(counts["transformed_runs"], runs, "wrap {wrap}: {counts}");
    }
}

/// The depth and the stencil that the renderer draws where an upload goes
/// wrong (`draw_depth`) are read back as the same bits: every step of 16
/// bits, and steps over the whole range of 24 with every stencil. A part of
/// a buffer leaves the rest alone, and so does one that is drawn larger.
#[test]
#[ignore = "requires a desktop OpenGL context"]
fn drawn_depths_come_back_as_the_same_bits() {
    bench!(bench, "toadforce drawn depths");
    if bench.gles.is_none() {
        // Desktop OpenGL's uploads and reads need no other way.
        return;
    }
    const SIDE: u32 = 256;
    let mut host = bench.host();
    for format in [Format::D16, Format::D24S8] {
        let surface = Surface {
            offset: 0,
            pitch: 4 * SIDE,
            width: SIDE,
            height: SIDE,
            format,
        };
        // The odd factor takes every stencil by every part of the range.
        let word = |i: u32| match format {
            Format::D16 => i,
            _ => (i * 256 + (i * 37) % 256) << 8 | (i * 7 + i / 256) & 0xFF,
        };
        let bytes = format.bytes() as usize;
        let mut want: Vec<u8> = (0..SIDE * SIDE)
            .flat_map(|i| word(i).to_le_bytes().into_iter().take(bytes))
            .collect();
        let whole = (0, 0, SIDE, SIDE);
        let mut got = Vec::new();
        let mut differing = |host: &mut ToadForceGl, texture, want: &[u8], name: &str| {
            // SAFETY: the bench's context is current, entered below.
            let read =
                unsafe { host.read_depth(texture, format, (SIDE as i32, (0, SIDE)), &mut got) };
            assert!(read && got.len() == want.len(), "{name}");
            let pairs = got.chunks_exact(bytes).zip(want.chunks_exact(bytes));
            let wrong = pairs.clone().filter(|(got, want)| got != want).count();
            let first = pairs.enumerate().find(|(_, (got, want))| got != want);
            println!("{name} {format:?}: {wrong} pixels differ, first {first:02X?}");
            wrong
        };
        // SAFETY: the bench's context is current, and the texture is made
        // and deleted here.
        unsafe {
            host.enter();
            let (texture, _) = host.allocate(&surface, 1);
            assert!(host.draw_depth(texture, format, whole, 1, &want));
            assert_eq!(differing(&mut host, texture, &want, "whole"), 0);
            // A part, with the pixels of another.
            let (left, top, width, height) = (37, 101, 90, 55);
            let part: Vec<u8> = (0..width * height)
                .flat_map(|i| word(65535 - i).to_le_bytes().into_iter().take(bytes))
                .collect();
            assert!(host.draw_depth(texture, format, (left, top, width, height), 1, &part));
            for (y, row) in part.chunks_exact(width as usize * bytes).enumerate() {
                let at = ((top + y as u32) * SIDE + left) as usize * bytes;
                want[at..at + row.len()].copy_from_slice(row);
            }
            assert_eq!(differing(&mut host, texture, &want, "a part"), 0);
            // Another one, whose pixels are blocks of 3 host pixels a side.
            let (left, top, width, height, times) = (5, 7, 20, 11, 3);
            let part: Vec<u8> = (0..width * height)
                .flat_map(|i| word(97 * i).to_le_bytes().into_iter().take(bytes))
                .collect();
            assert!(host.draw_depth(texture, format, (left, top, width, height), times, &part));
            for y in 0..height * times {
                for x in 0..width * times {
                    let from = (y / times * width + x / times) as usize * bytes;
                    let at = ((top + y) * SIDE + left + x) as usize * bytes;
                    want[at..at + bytes].copy_from_slice(&part[from..from + bytes]);
                }
            }
            assert_eq!(differing(&mut host, texture, &want, "larger"), 0);
            host.delete_copies(&[texture]);
            host.leave();
        }
    }
}

/// Triangles through the near and the far plane, with a part of the depth
/// range in the viewport, a bias and no clipping, are cut and clamped as
/// the card has them, whatever the host has for it.
#[test]
#[ignore = "requires a desktop OpenGL context"]
fn the_ends_of_the_depth_range_agree() {
    bench!(bench, "toadforce depth range");
    // The planes cut the triangles at corners that a GPU rounds in its own
    // way. That is up to 14 steps of 24 bits with NVIDIA's OpenGL and 18
    // with ANGLE; 32 are an eighth of a step of a 16-bit buffer.
    let bound = Bound {
        outliers: 4,
        depth: 32,
        ..CLOSE
    };
    for (min_z, max_z) in [(0.0, 1.0), (0.2, 0.6), (0.0, 0.1), (0.9, 1.0)] {
        for (bias, clipping) in [(0, 1), (1, 1), (16, 1), (0, 0), (16, 0)] {
            let name = format!("depths {min_z} to {max_z}, bias {bias}, clipping {clipping}");
            let scene = |rig: &mut Rig| {
                rig.clear(7, 0xFF10_2030, 1.0, 0, &[]);
                let viewport = Viewport {
                    x: 0,
                    y: 0,
                    width: SIZE,
                    height: SIZE,
                    min_z,
                    max_z,
                };
                rig.run(|w| encode::viewport(w, &viewport));
                rig.states(&[
                    (RS_ZENABLE, 1),
                    (RS_ZWRITEENABLE, 1),
                    (RS_ZFUNC, 4),
                    (RS_ZBIAS, bias),
                    (RS_CLIPPING, clipping),
                    (RS_LIGHTING, 0),
                ]);
                perspective(rig, 0.5, 0.4, 3.0);
                in_space(rig);
            };
            let depth = Some(Format::D24S8);
            let declined = bench.compare(&name, Format::A8R8G8B8, depth, bound, scene);
            assert_eq!(declined, 0, "{name}");
            // The host took the three draws' vertices as they were, so its
            // planes cut them. One without the clamp needs the shader of
            // `Special::edge` for the floor, unless the depths 0 and 1
            // are the card's planes.
            let mut rig = Rig::new(Format::A8R8G8B8, depth);
            rig.card.set_host(Some(bench.host()), &mut rig.memory);
            scene(&mut rig);
            rig.card.settle(&mut rig.memory, None);
            let counts = &rig.card.describe(Rig::live())["host"]["counts"];
            assert_eq!(counts["transformed_runs"], 3, "{name}: {counts}");
            if counts["gles"]["clamp_and_clip"] == false {
                let planes = (min_z, max_z, bias) == (0.0, 1.0, 0);
                let edge = counts["gles"]["edge_runs"] != 0;
                assert_eq!(edge, !planes, "{name}: {counts}");
            }
        }
    }
}

/// Triangles with a depth bias go nearer by the part of their slope the
/// card has, whichever renderer draws them: a fan of steep ones, filled and
/// as their edges and corners, against a surface that cuts through them.
#[test]
#[ignore = "requires a desktop OpenGL context"]
fn a_bias_by_the_slope_agrees() {
    bench!(bench, "toadforce slope bias");
    for depth in [Format::D16, Format::D24S8] {
        // The host works the slope out in its own precision: a quarter of
        // it is taken `ZBIAS` times.
        let bound = Bound {
            outliers: 6,
            depth: if depth == Format::D16 { 1 } else { 40 },
            ..CLOSE
        };
        // `ZBIAS`, the fill mode, and Direct3D 9's slope scale and steps,
        // for draws that write depth and that don't.
        let cases = [
            (1, 3, 0.0f32, 0.0f32),
            (2, 3, 0.0, 0.0),
            (16, 3, 0.0, 0.0),
            (0, 3, 0.0, 0.0),
            (2, 2, 0.0, 0.0),
            (16, 2, 0.0, 0.0),
            (16, 1, 0.0, 0.0),
            (0, 3, -1.0, 2.0),
            (0, 3, 1.0, -2.0),
            (0, 3, 2.0, 4.0),
            (0, 3, 0.0, -300.0),
            (0, 2, 2.0, 4.0),
            (0, 1, -2.0, -4.0),
        ];
        let writing = [0, 1].map(|writes| cases.map(|case| (writes, case)));
        for (writes, (bias, fill, slopes, steps)) in writing.into_iter().flatten() {
            let most = if depth == Format::D16 {
                65535.0
            } else {
                16777215.0
            };
            let offset = [
                (RS_SLOPESCALEDEPTHBIAS, slopes.to_bits()),
                (RS_DEPTHBIAS, (steps / most).to_bits()),
            ];
            let name = format!(
                "slopes {depth:?}, bias {bias} {slopes} {steps}, fill {fill}, writes {writes}"
            );
            let scene = |rig: &mut Rig| {
                rig.clear(3, 0xFF20_2020, 1.0, 0, &[]);
                rig.states(&[(RS_ZENABLE, 1), (RS_ZFUNC, 4), (RS_CULLMODE, 1)]);
                rig.draw(&quad_z(-1.0, -1.0, 66.0, 0xFF40_4040, 0.5));
                rig.states(&[(RS_ZBIAS, bias), (RS_FILLMODE, fill)]);
                rig.states(&[(RS_ZWRITEENABLE, writes)]);
                rig.states(&offset);
                rig.states(&[(RS_POINTSIZE, 5.0f32.to_bits())]);
                // From the middle of the surface to in front of it and
                // behind it, each steeper than the one before.
                for i in 0..8 {
                    let (sin, cos) = (i as f32 * 0.785 + 0.1).sin_cos();
                    let (side, up) = ((i as f32 * 0.785 + 0.8).sin_cos(), 0.002 * 1.9f32.powi(i));
                    let mut fan = vec![
                        v(32.0, 32.0, 0xFF20_C040 + ((i as u32) << 4), 0.0, 0.0),
                        v(32.0 + 29.0 * cos, 32.0 + 29.0 * sin, 0xFFC0_2040, 0.0, 0.0),
                        v(
                            32.0 + 29.0 * side.1,
                            32.0 + 29.0 * side.0,
                            0xFF40_20C0,
                            0.0,
                            0.0,
                        ),
                    ];
                    fan[0].z = 0.5;
                    fan[1].z = 0.5 + up.min(0.4);
                    fan[2].z = 0.5 - up.min(0.4) * 0.5;
                    rig.draw(&fan);
                }
                rig.states(&[(RS_ZBIAS, 0), (RS_FILLMODE, 3), (RS_ZWRITEENABLE, 1)]);
                rig.states(&offset.map(|(state, _)| (state, 0)));
            };
            let declined = bench.compare(&name, Format::X8R8G8B8, Some(depth), bound, scene);
            assert_eq!(declined, 0, "{name}");
        }
    }
}

/// An edge that ends at the far end of the depth range has its whole bias
/// from one pixel to the last, though the corners of its square lie past the
/// range.
#[test]
#[ignore = "requires a desktop OpenGL context"]
fn an_edge_to_the_end_of_the_range_keeps_its_bias() {
    bench!(bench, "toadforce biased edge");
    for cull in [1, 2, 3] {
        let bound = Bound { depth: 40, ..CLOSE };
        let scene = |rig: &mut Rig| {
            rig.clear(3, 0xFF20_2020, 1.0, 0, &[]);
            rig.states(&[(RS_ZENABLE, 1), (RS_ZFUNC, 8), (RS_CULLMODE, cull)]);
            // A part of the slope for a draw that writes depth, whose
            // depths the comparison sees.
            rig.states(&[(RS_ZBIAS, 16), (RS_FILLMODE, 2)]);
            rig.states(&[(RS_SLOPESCALEDEPTHBIAS, (-4.0f32).to_bits())]);
            for (top, from, to) in [(4.0, 0.9, 1.0), (24.0, 1.0, 1.0)] {
                let at = |x: f32, y: f32, z: f32| {
                    let mut v = v(x, y, 0xFF40_C020, 0.0, 0.0);
                    v.z = z;
                    v
                };
                let across = [
                    at(8.0, top, from),
                    at(40.0, top, to),
                    at(8.0, top + 12.0, from),
                ];
                let back = [across[0], across[2], across[1]];
                rig.draw(&across);
                rig.draw(&back);
            }
            rig.states(&[(RS_ZBIAS, 0), (RS_FILLMODE, 3)]);
            rig.states(&[(RS_SLOPESCALEDEPTHBIAS, 0)]);
        };
        let name = format!("edges to the ends of the range, cull {cull}");
        let depth = Some(Format::D24S8);
        let declined = bench.compare(&name, Format::X8R8G8B8, depth, bound, scene);
        assert_eq!(declined, 0, "{name}");
    }
}

/// Marks on the ground (shadows, tracks), drawn over it with a `ZBIAS` of 2
/// and other triangles than the ground's, are seen whole. The eye, the
/// distances and the sizes are those of a game's (Giants: Citizen Kabuto):
/// the near plane is 1 from the eye, the far one 12,000, and the ground 10
/// below it, thousands from the world's origin. There the corners' rounding
/// to a part of a pixel is worth many steps of depth. The marks nearest the
/// eye go past the near plane, for which a host without a depth clamp has a
/// shader that writes the depth.
#[test]
#[ignore = "requires a desktop OpenGL context"]
fn marks_on_the_ground_are_seen_whole() {
    const MARK: u32 = 0xFF20_FF40;
    const LEVEL: f32 = 154.1176;
    bench!(bench, "toadforce marks");
    let scene = |rig: &mut Rig, compare: u32, bias: u32| {
        rig.clear(7, 0xFF10_2030, 1.0, 0, &[]);
        let projection = [
            1.25, 0.0, 0.0, 0.0, 0.0, 1.66, 0.0, 0.0, 0.0, 0.0, 1.000_083, 1.0, 0.0, 0.0,
            -1.000_083, 0.0,
        ];
        // The game's axes: z is up, and the eye at (-2700, -1880).
        let (s, c) = (0.647_053_7f32, 0.762_444_4f32);
        let (x, y) = (-2700.0f32, -1880.0f32);
        let view = [
            c,
            0.0,
            -s,
            0.0,
            s,
            0.0,
            c,
            0.0,
            0.0,
            1.0,
            0.0,
            0.0,
            -(x * c + y * s),
            -(LEVEL + 10.0),
            -(y * c - x * s),
            1.0,
        ];
        rig.run(|w| {
            encode::transform(w, TRANSFORM_PROJECTION, &projection);
            encode::transform(w, TRANSFORM_VIEW, &view);
        });
        rig.states(&[(RS_ZENABLE, 1), (RS_ZWRITEENABLE, 1), (RS_ZFUNC, 4)]);
        rig.states(&[(RS_LIGHTING, 0), (RS_CULLMODE, 1)]);
        let squares = |from: (f32, f32), side: f32, count: u32, colour: u32| {
            let mut words = Vec::new();
            for i in 0..count * count {
                let (x, y) = (
                    from.0 + side * (i % count) as f32,
                    from.1 + side * (i / count) as f32,
                );
                let at =
                    |a: f32, b: f32| unlit([x + a * side, y + b * side, LEVEL], colour, 0.0, 0.0);
                for (a, b) in [
                    (0.0, 0.0),
                    (1.0, 0.0),
                    (1.0, 1.0),
                    (0.0, 0.0),
                    (1.0, 1.0),
                    (0.0, 1.0),
                ] {
                    words.extend(at(a, b));
                }
            }
            words
        };
        let draw = |rig: &mut Rig, words: &[u32]| {
            rig.run(|w| encode::draw(w, 4, FVF_UNLIT, words.len() as u32 / 6, words));
        };
        draw(rig, &squares((-3200.0, -2400.0), 50.0, 24, 0xFF80_6040));
        rig.states(&[(RS_ZWRITEENABLE, 0), (RS_ZFUNC, compare), (RS_ZBIAS, bias)]);
        draw(rig, &squares((-2763.7, -1897.1), 7.3, 15, MARK));
        rig.states(&[(RS_ZBIAS, 0)]);
    };
    let marks = |host: bool, compare: u32, bias: u32| {
        let mut rig = Rig::new(Format::A8R8G8B8, Some(Format::D24S8));
        if host {
            rig.card.set_host(Some(bench.host()), &mut rig.memory);
        }
        scene(&mut rig, compare, bias);
        rig.card.settle(&mut rig.memory, None);
        if host {
            let counts = &rig.card.describe(Rig::live())["host"]["counts"];
            assert_eq!(counts["transformed_runs"], 2, "{counts}");
            // The ground has no bias, and the whole depth range.
            if bias != 0 && counts["gles"]["clamp_and_clip"] == false {
                assert_ne!(counts["gles"]["edge_runs"], 0, "{counts}");
            }
        }
        let surface = rig.surface(COLOUR);
        let pixels = (0..SIZE).flat_map(|y| (0..SIZE).map(move |x| (x, y)));
        let marked = |&(x, y): &(u32, u32)| {
            let at = surface.at(x, y);
            rig.memory[at..at + 4] == MARK.to_le_bytes()
        };
        pixels.filter(marked).count()
    };
    for host in [false, true] {
        // A depth test that always passes shows all there is of them.
        let [all, without, with] = [(8, 0), (4, 0), (4, 2)].map(|(c, b)| marks(host, c, b));
        println!("marks, host {host}: {all} pixels, {without} with no bias, {with} with 2");
        assert!(all > 300, "host {host}: {all}");
        assert!(
            without * 10 < all * 9,
            "host {host}: {without} of {all} with no bias"
        );
        assert!(with * 100 >= all * 98, "host {host}: {with} of {all}");
    }
}

/// A second pass over a part of the first one's triangles, drawn where the
/// depths are equal, covers them whole. The first pass has triangles past
/// the near and the far plane, for which a host without a depth clamp has
/// a shader that writes the depth.
#[test]
#[ignore = "requires a desktop OpenGL context"]
fn a_second_pass_over_some_triangles_meets_their_depths() {
    const SECOND_PASS: u32 = 0xFF20_FF40;
    bench!(bench, "toadforce passes");
    let bound = Bound {
        depth: 32,
        ..CLOSE
    };
    let corner = |x: f32, y: f32, z: f32, colour| unlit([x, y, z], colour, 0.0, 0.0);
    let floor = [
        corner(-6.0, -1.5, -30.0, 0xFF80_8080),
        corner(6.0, -1.5, -30.0, 0xFF80_8080),
        corner(6.0, -1.5, 60.0, 0xFF80_8080),
    ];
    let wall = |colour| {
        [
            corner(-2.0, -1.0, 0.0, colour),
            corner(2.0, -1.0, 0.0, colour),
            corner(2.5, 6.0, 20.0, colour),
        ]
    };
    // The second pass writes depth or, like a light map, doesn't.
    for (min_z, max_z, bias, writes) in [
        (0.0, 1.0, 0, 1),
        (0.2, 0.6, 0, 1),
        (0.0, 1.0, 16, 1),
        (0.0, 1.0, 16, 0),
    ] {
        let scene = |rig: &mut Rig| {
            rig.clear(7, 0xFF10_2030, 1.0, 0, &[]);
            let viewport = Viewport {
                x: 0,
                y: 0,
                width: SIZE,
                height: SIZE,
                min_z,
                max_z,
            };
            rig.run(|w| encode::viewport(w, &viewport));
            rig.states(&[
                (RS_ZENABLE, 1),
                (RS_ZWRITEENABLE, 1),
                (RS_ZFUNC, 4),
                (RS_ZBIAS, bias),
                (RS_LIGHTING, 0),
            ]);
            perspective(rig, 0.5, 0.4, 3.0);
            let draw = |rig: &mut Rig, vertices: &[[u32; 6]]| {
                let words: Vec<u32> = vertices.iter().flatten().copied().collect();
                let count = vertices.len() as u32;
                rig.run(|w| encode::draw(w, 4, FVF_UNLIT, count, &words));
            };
            draw(rig, &[floor, wall(0xFFFF_2020)].concat());
            rig.states(&[(RS_ZFUNC, 3), (RS_ZWRITEENABLE, writes)]);
            draw(rig, &wall(SECOND_PASS));
        };
        let name = format!("two passes, depths {min_z} to {max_z}, bias {bias}, writes {writes}");
        let depth = Some(Format::D24S8);
        let declined = bench.compare(&name, Format::A8R8G8B8, depth, bound, scene);
        assert_eq!(declined, 0, "{name}");
        // It is there to be seen, and the host transformed both.
        let mut rig = Rig::new(Format::A8R8G8B8, depth);
        rig.card.set_host(Some(bench.host()), &mut rig.memory);
        scene(&mut rig);
        rig.card.settle(&mut rig.memory, None);
        let surface = rig.surface(COLOUR);
        let pixels = (0..SIZE).flat_map(|y| (0..SIZE).map(move |x| (x, y)));
        let second = pixels
            .filter(|&(x, y)| {
                let at = surface.at(x, y);
                rig.memory[at..at + 4] == SECOND_PASS.to_le_bytes()
            })
            .count();
        assert!(second > 200, "{name}: {second} pixels of the second pass");
        let counts = &rig.card.describe(Rig::live())["host"]["counts"];
        assert_eq!(counts["transformed_runs"], 2, "{name}: {counts}");
    }
}

/// A cube map whose second level the host's own filter sampled, and whose
/// first one is drawn into and sampled after that. The filter moved the
/// texture's base level, and OpenGL ES has no complete framebuffer for the
/// levels before it.
#[test]
#[ignore = "requires a desktop OpenGL context"]
fn a_level_before_the_base_one_is_drawn_into() {
    bench!(bench, "toadforce base level");
    bench.sampled("a level before the base one", 1, true, |rig| {
        let format = rig.format;
        let cube = rig.texels(TEXTURE, format, 16, 2, true, pattern);
        let screen = rig.target(COLOUR);
        rig.clear(CLEAR_COLOUR | CLEAR_DEPTH, 0xFF20_2020, 1.0, 0, &[]);
        rig.states(&[(RS_ZENABLE, 0)]);
        rig.texture(0, 1, &cube);
        filter(rig, 0, 1, 1, 0);
        rig.stage(
            0,
            &[(TSS_ADDRESSU, 3), (TSS_ADDRESSV, 3), (TSS_MAXMIPLEVEL, 1)],
        );
        rig.draw(&cube_quad(0));
        // Into each face's first level.
        for face in 0..6 {
            let (offset, pitch) = cube.image(0, face);
            let level = Target {
                colour: Surface {
                    offset,
                    pitch,
                    width: 16,
                    height: 16,
                    format,
                },
                depth: None,
            };
            rig.run(|w| encode::render_target(w, Some(&level)));
            rig.clear(CLEAR_COLOUR, 0xFF10_4000 + face * 0x20_0818, 1.0, 0, &[]);
        }
        rig.run(|w| encode::render_target(w, Some(&screen)));
        rig.stage(0, &[(TSS_MAXMIPLEVEL, 0)]);
        rig.draw(&cube_quad(0));
    });
}

/// Coordinates and depths from vertices with 1 / w far from 1, and from a
/// picture drawn over the target with 1 / w of 1, a texel to a pixel.
///
/// The two sides of a triangle go no further apart than 1000 times. The
/// GPU rounds a coordinate otherwise than the software renderer where it is
/// within some 4000th of a texel of the next one. From 3000 times on, the
/// coordinates of whole columns are that near the texture's end. Desktop
/// OpenGL and OpenGL ES give the same pixels there.
#[test]
#[ignore = "requires a desktop OpenGL context"]
fn any_w_gives_the_cards_coordinates() {
    bench!(bench, "toadforce w");
    let pairs = [
        (1.0, 1.0),
        (1.0e-5, 1.0e-5),
        (1.0e4, 1.0e4),
        (1.0e-3, 1.0),
        (0.1, 100.0),
    ];
    for (left, right) in pairs {
        for z in [-0.25, 0.375, 1.25] {
            bench.close(&format!("1 / w {left} and {right}, depth {z}"), |rig| {
                rig.clear(1, 0xFF10_2030, 1.0, 0, &[]);
                let t = rig.texels(TEXTURE, Format::A8R8G8B8, SIZE, 1, false, pattern);
                rig.texture(0, 1, &t);
                let mut quad = quad(0.0, 0.0, SIZE as f32, 0xFFFF_FFFF, 1.0);
                for v in &mut quad {
                    v.rhw = if v.x < 1.0 { left } else { right };
                    v.z = z;
                }
                rig.draw(&quad);
            });
        }
    }
}

/// The scenes whose surfaces go between the host, the processor and
/// each other, at two to four times the card's resolution: what is
/// read back is within the bounds it has at 1, since one pixel of each
/// block samples where the card does and only it is read.
#[test]
#[ignore = "requires a desktop OpenGL context"]
fn a_scaled_target_reads_back_as_the_cards() {
    bench!(bench, "toadforce scaled");
    type Scene = (&'static str, fn(&mut Rig), u64);
    let scenes: [Scene; 7] = [
        ("frame", |rig| frame_on_the_host(rig, false), 0),
        ("half centres", at_half_centres, 0),
        ("clipped", short_of_the_edge, 0),
        ("written", written_between_draws, 0),
        ("whole", into_the_whole, 0),
        ("depth put back", |rig| depth_put_back(rig, 3), 0),
        ("declined", declined_between_draws, 1),
    ];
    for scale in [2, 3, 4] {
        bench.scale.set(scale);
        for format in [Format::A8R8G8B8, Format::X8R8G8B8, Format::R5G6B5] {
            for depth in [Format::D16, Format::D24S8] {
                for (name, scene, software) in scenes {
                    // It writes 16-bit depths itself.
                    if name == "written" && depth != Format::D16 {
                        continue;
                    }
                    let name = format!("{name} at {scale}, {depth:?}");
                    let declined = bench.compare(&name, format, Some(depth), CLOSE, scene);
                    assert_eq!(declined, software, "{name}");
                }
            }
        }
    }
}

/// A triangle and a quad that cuts it by its depth, with the card's
/// pixel centres at half coordinates, as OpenGL has them. No edge goes
/// through a centre.
fn at_half_centres(rig: &mut Rig) {
    rig.clear(CLEAR_COLOUR | CLEAR_DEPTH, 0xFF20_2020, 1.0, 0, &[]);
    rig.states(&[(RS_ZENABLE, 1), (RS_PIXEL_CENTRE, 1)]);
    rig.draw(&[
        v(2.75, 4.625, 0xFFFF_0000, 0.0, 0.0),
        v(59.75, 10.875, 0xFFFF_0000, 0.0, 0.0),
        v(7.375, 58.5, 0xFFFF_0000, 0.0, 0.0),
    ]);
    rig.draw(&quad_z(20.0, 12.0, 30.0, 0xFF00_FF00, 0.25));
}

/// A filtered picture of about a texel a pixel that ends between the last
/// pixels' centres and the target's edges, which has strips to the
/// edges on a scaled target.
fn short_of_the_edge(rig: &mut Rig) {
    // The one in `X8R8G8B8`, of 8 by 8 texels.
    let t = formats(rig).swap_remove(7);
    rig.texture(0, 1, &t);
    filter(rig, 0, 2, 2, 0);
    rig.clear(CLEAR_COLOUR | CLEAR_DEPTH, 0xFF20_2020, 1.0, 0, &[]);
    rig.draw(&quad(-0.75, -0.75, 64.0625, WHITE, 8.0));
}

/// Two quads of the host's with a line of the software renderer's
/// between them, which tests and writes depth.
fn declined_between_draws(rig: &mut Rig) {
    rig.clear(CLEAR_COLOUR | CLEAR_DEPTH, 0xFF20_2020, 1.0, 0, &[]);
    rig.states(&[(RS_ZENABLE, 1)]);
    rig.draw(&quad_z(2.0, 2.0, 40.0, 0xFFFF_0000, 0.625));
    // `SRCALPHASAT` for the destination is one the host declines.
    rig.states(&[
        (RS_ALPHABLENDENABLE, 1),
        (RS_SRCBLEND, 2),
        (RS_DESTBLEND, 11),
    ]);
    let line = words(&[
        v(0.0, 20.5, WHITE, 0.0, 0.0),
        v(60.0, 24.5, 0xFF00_FFFF, 0.0, 0.0),
    ]);
    rig.run(|w| encode::draw(w, 2, FVF, 2, &line));
    rig.states(&[(RS_ALPHABLENDENABLE, 0)]);
    rig.draw(&quad_z(20.0, 12.0, 30.0, 0xFF00_FF00, 0.5));
}

/// The picture of `rig`'s target as the window shows it, with a pixel
/// `over` an empty frame, as rows of RGBA, and how many host pixels a
/// side one of the card's is.
fn composed(
    bench: &Bench,
    slot: &mut super::HostSlot,
    rig: &mut Rig,
    over: Option<(u32, u32)>,
) -> (Vec<[u8; 4]>, u32) {
    let surface = rig.surface(COLOUR);
    assert!(rig.card.host_shows(&surface, &mut rig.memory));
    let base = crate::video::Frame::new(SIZE, SIZE);
    let mut screen = base.clone();
    if let Some((x, y)) = over {
        let at = ((y * SIZE + x) * 4) as usize;
        screen.rgba[at..at + 4].copy_from_slice(&[1, 2, 3, 255]);
    }
    let (texture, size, scale) = slot
        .composite(&surface, None, &screen, &base, 0..SIZE as usize)
        .unwrap();
    assert_eq!(size, (SIZE * scale, SIZE * scale));
    let gl = &bench.gl;
    let mut bytes = vec![0; (size.0 * size.1 * 4) as usize];
    // SAFETY: the bench's context is current.
    unsafe {
        let buffer = gl.create_framebuffer().unwrap();
        gl.bind_framebuffer(glow::FRAMEBUFFER, Some(buffer));
        let (point, kind) = (glow::COLOR_ATTACHMENT0, glow::TEXTURE_2D);
        gl.framebuffer_texture_2d(glow::FRAMEBUFFER, point, kind, Some(texture), 0);
        let rect = (0, 0, size.0 as i32, size.1 as i32);
        let (format, kind) = (glow::RGBA, glow::UNSIGNED_BYTE);
        crate::render::readback::read_rows(gl, rect, format, kind, &mut bytes);
        gl.bind_framebuffer(glow::FRAMEBUFFER, None);
        gl.delete_framebuffer(buffer);
    }
    (bytes.as_chunks::<4>().0.to_vec(), scale)
}

/// The card's pixels whose blocks have more than one colour in
/// `picture`.
fn detailed(picture: &[[u8; 4]], scale: u32) -> Vec<(u32, u32)> {
    let across = SIZE * scale;
    let mut out = Vec::new();
    for y in 0..SIZE {
        for x in 0..SIZE {
            let at = |i: u32| {
                let (dx, dy) = (i % scale, i / scale);
                picture[((y * scale + dy) * across + x * scale + dx) as usize]
            };
            if (1..scale * scale).any(|i| at(i) != at(0)) {
                out.push((x, y));
            }
        }
    }
    out
}

/// A rig with a scaled host of `slot`'s and a wedge drawn, whose edges
/// have more detail than the card's pixels.
fn wedge(bench: &Bench, slot: &mut super::HostSlot, format: Format, scale: u32) -> Rig {
    let mut rig = Rig::new(format, Some(Format::D16));
    rig.show(SIZE, SIZE);
    let link = slot.link(&bench.gl, bench.glsl(), scale).unwrap();
    rig.card.set_host(Some(link), &mut rig.memory);
    draw_wedge(&mut rig);
    rig
}

fn draw_wedge(rig: &mut Rig) {
    rig.clear(CLEAR_COLOUR | CLEAR_DEPTH, 0xFF20_2020, 1.0, 0, &[]);
    rig.draw(&[
        v(5.0, 3.0, 0xFFFF_0000, 0.0, 0.0),
        v(60.0, 21.0, 0xFFFF_0000, 0.0, 0.0),
        v(11.0, 58.0, 0xFFFF_0000, 0.0, 0.0),
    ]);
}

/// The window's picture has the detail of the scale, and keeps it when
/// card memory takes part: pixels the processor writes, before and
/// after a read-back, change their own blocks and no others. What is
/// drawn over the picture is a block a pixel.
#[test]
#[ignore = "requires a desktop OpenGL context"]
fn a_scaled_picture_keeps_its_detail_around_what_card_memory_changes() {
    bench!(bench, "toadforce detail");
    for format in [Format::X8R8G8B8, Format::R5G6B5] {
        for scale in [1, 2, 3] {
            let mut slot = super::HostSlot::default();
            let mut rig = wedge(&bench, &mut slot, format, scale);
            let (before, got) = composed(&bench, &mut slot, &mut rig, None);
            assert_eq!(got, scale);
            let edges = detailed(&before, scale);
            if scale == 1 {
                assert!(edges.is_empty());
                continue;
            }
            assert!(edges.len() > 60, "{} blocks", edges.len());
            // The frame drawn again after a state was loaded: the same
            // picture as before.
            rig.card.settle(&mut rig.memory, None);
            rig.card.forget();
            draw_wedge(&mut rig);
            let (again, _) = composed(&bench, &mut slot, &mut rig, None);
            assert!(again == before);
            let surface = rig.surface(COLOUR);
            let bytes = format.bytes() as usize;
            let same = |now: &[[u8; 4]], but: &[(u32, u32)]| {
                for (i, (a, b)) in now.iter().zip(&before).enumerate() {
                    let i = i as u32;
                    let at = (i % (SIZE * scale) / scale, i / (SIZE * scale) / scale);
                    let changed = but.contains(&at);
                    assert_eq!(a != b, changed, "{format:?} at {scale}: {at:?}");
                }
            };
            let first = edges[20];
            let at = surface.at(first.0, first.1) as u32;
            poke(&mut rig, at, &[0xAA; 4][..bytes]);
            let (now, _) = composed(&bench, &mut slot, &mut rig, None);
            same(&now, &[first]);
            rig.card.settle(&mut rig.memory, None);
            let second = edges[30];
            let at = surface.at(second.0, second.1) as u32;
            poke(&mut rig, at, &[0xAA; 4][..bytes]);
            let (now, _) = composed(&bench, &mut slot, &mut rig, None);
            same(&now, &[first, second]);
            assert!(!detailed(&now, scale).contains(&second));
            // Over the picture alone.
            let third = edges[40];
            let (now, _) = composed(&bench, &mut slot, &mut rig, Some(third));
            same(&now, &[first, second, third]);
            // Most of it new, as a film's frame is: it comes from card
            // memory.
            let rows = vec![0x55; (surface.pitch * SIZE) as usize];
            poke(&mut rig, surface.offset, &rows);
            assert!(!rig.card.host_shows(&surface, &mut rig.memory));
        }
    }
}

/// The scaled copy knows the card's pixels of every band of rows read
/// back, as a blit out of the picture and then a look at one pixel above
/// it leave them. So a row of the first band that the processor stores
/// again with one pixel changed, as GDI does with the rows it draws on,
/// changes that pixel's block, and the others keep their detail.
#[test]
#[ignore = "requires a desktop OpenGL context"]
fn a_scaled_picture_keeps_its_detail_in_each_band_of_rows_read() {
    bench!(bench, "toadforce detail in bands");
    for format in [Format::X8R8G8B8, Format::R5G6B5] {
        for scale in [2, 3] {
            let mut slot = super::HostSlot::default();
            let mut rig = wedge(&bench, &mut slot, format, scale);
            let (before, got) = composed(&bench, &mut slot, &mut rig, None);
            assert_eq!(got, scale);
            let surface = rig.surface(COLOUR);
            for (first, end) in [(22, 30), (2, 3)] {
                let rows = band(&surface, first, end);
                rig.card.fetch_rows(&mut rig.memory, rows);
            }
            // A block with detail, and another in its row.
            let edges = detailed(&before, scale);
            let in_row = |y: u32| edges.iter().filter(|e| e.1 == y).count();
            let &(x, y) = edges
                .iter()
                .find(|e| (22..30).contains(&e.1) && in_row(e.1) > 1)
                .unwrap();
            let bytes = format.bytes() as usize;
            let row = surface.at(0, y);
            let mut pixels = rig.memory[row..][..SIZE as usize * bytes].to_vec();
            pixels[x as usize * bytes..][..bytes].fill(0xAA);
            poke(&mut rig, row as u32, &pixels);
            let (now, _) = composed(&bench, &mut slot, &mut rig, None);
            let across = SIZE * scale;
            for (i, (a, b)) in now.iter().zip(&before).enumerate() {
                let i = i as u32;
                let at = (i % across / scale, i / across / scale);
                assert_eq!(a != b, at == (x, y), "{format:?} at {scale}: {at:?}");
            }
        }
    }
}

/// The number of `rig`'s picture (`HostSlot::version`), or None where the
/// screen shows card memory instead.
fn numbered(slot: &super::HostSlot, rig: &mut Rig) -> Option<u64> {
    let surface = rig.surface(COLOUR);
    let shows = rig.card.host_shows(&surface, &mut rig.memory);
    shows.then(|| slot.version(&surface).expect("a copy"))
}

/// The window leaves out a picture whose number it has shown, so each
/// draw, clear and write of the processor into the surface on the screen
/// gives it another, with no flip. Showing it doesn't, nor does what is
/// drawn elsewhere.
#[test]
#[ignore = "requires a desktop OpenGL context"]
fn a_picture_has_one_number_until_its_pixels_change() {
    bench!(bench, "toadforce picture numbers");
    for format in [Format::X8R8G8B8, Format::R5G6B5] {
        for scale in [1, 2] {
            let mut slot = super::HostSlot::default();
            let mut rig = wedge(&bench, &mut slot, format, scale);
            let mut last = numbered(&slot, &mut rig);
            assert!(last.is_some());
            let mut changes = |slot: &super::HostSlot, rig: &mut Rig, by: &str| {
                let now = numbered(slot, rig);
                assert_ne!(now, last, "{by}, {format:?} at {scale}");
                assert_eq!(numbered(slot, rig), now, "after {by}");
                last = now;
            };
            rig.draw(&quad(2.0, 2.0, 3.0, WHITE, 1.0));
            changes(&slot, &mut rig, "a draw");
            let part = Rect {
                left: 1,
                top: 1,
                width: 1,
                height: 1,
            };
            rig.clear(CLEAR_COLOUR, 0xFF12_3456, 1.0, 0, &[part]);
            changes(&slot, &mut rig, "a clear");
            // A whole pixel, which goes into the renderer's copy: a write
            // of part of one has the surface read back.
            let at = rig.surface(COLOUR).at(9, 9) as u32;
            let bytes = format.bytes() as usize;
            poke(&mut rig, at, &[0xAA; 4][..bytes]);
            changes(&slot, &mut rig, "a write");
            // Card memory has the picture too now, as after a screenshot.
            // Without a scale the screen shows it from there next.
            rig.card.settle(&mut rig.memory, None);
            poke(&mut rig, at, &[0x55; 4][..bytes]);
            changes(&slot, &mut rig, "a write after a read-back");
            draw_wedge(&mut rig);
            changes(&slot, &mut rig, "a frame drawn over it");
            // The next frame's surface.
            let next = rig.target(TEXTURE);
            rig.run(|w| encode::render_target(w, Some(&next)));
            draw_wedge(&mut rig);
            composed(&bench, &mut slot, &mut rig, Some((3, 3)));
            assert_eq!(numbered(&slot, &mut rig), last, "drawn elsewhere");
        }
    }
}

/// A quad from 0 to the screen's size, as a game draws a background or
/// a fade, covers every host pixel up to the right and bottom edges,
/// with the card's pixel centres at whole coordinates (Direct3D 7) and
/// at half ones (OpenGL). So does one that the program clipped just
/// past the last centre, as Heavy Gear II does.
#[test]
#[ignore = "requires a desktop OpenGL context"]
fn a_quad_of_the_whole_screen_covers_every_host_pixel() {
    bench!(bench, "toadforce whole screen");
    for (centre, short) in [(0, 0.0), (1, 0.0), (0, 0.45), (1, 0.45)] {
        for scale in [1, 2, 3, 4] {
            let mut slot = super::HostSlot::default();
            let mut rig = wedge(&bench, &mut slot, Format::X8R8G8B8, scale);
            rig.states(&[(RS_PIXEL_CENTRE, centre)]);
            let side = SIZE as f32 - short;
            let corner = |x, y| v(x, y, 0xFF33_5577, 0.0, 0.0);
            rig.draw(&[
                corner(0.0, 0.0),
                corner(side, 0.0),
                corner(0.0, side),
                corner(side, 0.0),
                corner(side, side),
                corner(0.0, side),
            ]);
            let (picture, got) = composed(&bench, &mut slot, &mut rig, None);
            assert_eq!(got, scale);
            let bare = picture.iter().filter(|p| p[..3] != [0x33, 0x55, 0x77]);
            let name = format!("centres {centre} at {scale}, {short} short");
            assert_eq!(bare.count(), 0, "{name}");
        }
    }
}

/// A picture of a texel a pixel whose right and bottom sides are half a
/// pixel short of the edges, as Direct3D 7 programs draw them: the rest
/// of the last pixels has their colour, and not that of the texture's
/// other side, which a wrapped coordinate past the last texel gives.
#[test]
#[ignore = "requires a desktop OpenGL context"]
fn the_end_of_the_last_block_has_the_last_texel() {
    bench!(bench, "toadforce last texel");
    for scale in [2, 3, 4] {
        let mut slot = super::HostSlot::default();
        let mut rig = wedge(&bench, &mut slot, Format::X8R8G8B8, scale);
        // Green, and red in the first column and row.
        let texel = |_, _, x, y| match (x, y) {
            (0, _) | (_, 0) => 0xFFFF_0000,
            _ => 0xFF00_FF00,
        };
        let t = rig.texels(TEXTURE, Format::X8R8G8B8, SIZE, 1, false, texel);
        rig.texture(0, 1, &t);
        filter(&mut rig, 0, 1, 1, 0);
        rig.draw(&quad(-0.75, -0.75, SIZE as f32, WHITE, 1.0));
        let (picture, _) = composed(&bench, &mut slot, &mut rig, None);
        let side = (SIZE * scale) as usize;
        let block = scale as usize;
        for y in block..side {
            for x in block..side {
                let got = &picture[y * side + x][..3];
                assert_eq!(got, [0, 255, 0], "{x}, {y} at {scale}");
            }
        }
    }
}

/// A dithered colour has the pattern of the card's pixels: a block of
/// one colour each.
#[test]
#[ignore = "requires a desktop OpenGL context"]
fn a_cell_of_the_dither_is_a_block() {
    bench!(bench, "toadforce dither cells");
    for scale in [2, 3] {
        let mut slot = super::HostSlot::default();
        let mut rig = wedge(&bench, &mut slot, Format::R5G6B5, scale);
        rig.states(&[(RS_DITHERENABLE, 1)]);
        rig.draw(&quad(-2.0, -2.0, 70.0, 0xFF33_5577, 1.0));
        let (picture, _) = composed(&bench, &mut slot, &mut rig, None);
        assert_eq!(detailed(&picture, scale), []);
        let colours: std::collections::HashSet<_> = picture.iter().collect();
        assert!(colours.len() > 1, "the colour is dithered");
    }
}

/// Only targets of the screen's size are scaled, and what each has
/// follows the mode: a new one, one too large for the scale asked, and
/// the first one again.
#[test]
#[ignore = "requires a desktop OpenGL context"]
fn the_scale_follows_the_mode() {
    bench!(bench, "toadforce modes");
    let mut slot = super::HostSlot::default();
    let mut rig = wedge(&bench, &mut slot, Format::X8R8G8B8, 4);
    assert_eq!(slot.scale(), (4, 4));
    let (before, scale) = composed(&bench, &mut slot, &mut rig, None);
    assert_eq!(scale, 4);
    // The target isn't the screen's any more, and what it held stays.
    rig.show(1600, 1200);
    assert_eq!(slot.scale(), (4, 2));
    let mut software = Rig::new(Format::X8R8G8B8, Some(Format::D16));
    draw_wedge(&mut software);
    let more = quad(40.0, 40.0, 10.0, 0xFF00_FF00, 1.0);
    rig.draw(&more);
    software.draw(&more);
    let (_, scale) = composed(&bench, &mut slot, &mut rig, None);
    assert_eq!(scale, 1);
    rig.card.settle(&mut rig.memory, None);
    let bytes = band(&rig.surface(COLOUR), 0, SIZE);
    let span = bytes.0 as usize..bytes.1 as usize;
    assert!(rig.memory[span.clone()] == software.memory[span]);
    // Back, and the first scene again.
    rig.show(SIZE, SIZE);
    draw_wedge(&mut rig);
    let (now, _) = composed(&bench, &mut slot, &mut rig, None);
    assert!(now == before);
    let notes = slot.notes().join("\n");
    assert!(notes.contains("1600x1200 is drawn at 2 times"), "{notes}");
}

/// A surface the host can't make at the mode's scale gets the next
/// lower one it can, which the mode then has, and the log says so. A
/// surface that asks for more than the mode has doesn't raise it. What
/// the host can't make here is a texture wider than its limit, which
/// fails in `glTexImage2D` as one without memory does.
#[test]
#[ignore = "requires a desktop OpenGL context"]
fn a_surface_the_host_cant_make_lowers_the_scale() {
    bench!(bench, "toadforce no room");
    bench.scale.set(4);
    let mut host = bench.host();
    // SAFETY: the bench's context is current.
    let most = unsafe { bench.gl.get_parameter_i32(glow::MAX_TEXTURE_SIZE) } as u32;
    let surface = Surface {
        offset: 0,
        pitch: 4 * (most / 2),
        width: most / 2,
        height: 1,
        format: Format::X8R8G8B8,
    };
    let make = |host: &mut ToadForceGl| {
        // SAFETY: as above, and the texture is the host's own.
        unsafe {
            host.enter();
            let (texture, scale) = host.allocate(&surface, 4);
            host.gl.delete_texture(texture);
            host.leave();
            scale
        }
    };
    host.set_screen(Some((SIZE, SIZE)));
    assert_eq!(host.scale(), (4, 4));
    host.take_notes();
    assert_eq!(make(&mut host), 2);
    assert_eq!(host.scale(), (4, 2));
    let notes = host.take_notes().join("\n");
    assert!(notes.contains("drawn at 2 times its size"), "{notes}");
    // The mode has less by now, and keeps it.
    host.scaling.scale = 1;
    assert_eq!(make(&mut host), 2);
    assert_eq!(host.scale(), (4, 1));
    assert!(host.take_notes().is_empty());
}

/// The host lights with the light models 1 and 2 as Windows 98 SE lights
/// with a D3DLIGHT and a D3DLIGHT2: every vertex of the probe's lines
/// (fixtures/probe-d3d-old-lights) that a ToadForce lights itself, through
/// the commands its Direct3D HAL sends, in software and on the host. A
/// vertex is drawn as the corner of a triangle, which a projection made
/// for it spreads over 4096 pixels each way, so the pixel beside the
/// corner in the vertex's cell of the target has a thousandth of the other
/// corners' colours at most. The diffuse colours come from a pass without
/// highlights and the specular ones from a pass with a material that is
/// black but for them. Each is Windows' to one step of 255, as the
/// pipeline's are.
#[test]
#[ignore = "requires a desktop OpenGL context"]
fn the_host_lights_with_the_old_lights_as_windows_98_does() {
    use crate::toadforce::raster::geometry::{multiply, transform};
    use crate::win32::old_light_probe as probe;
    use probe::{Lighting, Material as Surface, Setup};
    bench!(bench, "toadforce old lights");
    const CELL: u32 = 8;
    const STEP: f32 = 1.0 / 16.0;
    let cross = |a: [f32; 3], b: [f32; 3]| {
        [
            a[1] * b[2] - a[2] * b[1],
            a[2] * b[0] - a[0] * b[2],
            a[0] * b[1] - a[1] * b[0],
        ]
    };
    let dot = |a: [f32; 3], b: [f32; 3]| a[0] * b[0] + a[1] * b[1] + a[2] * b[2];
    // Draw the vertices of `case`, lit by `setup`, into `rig`'s cells.
    let draw = |rig: &mut Rig, setup: &Setup, case: &probe::Case| {
        rig.run(|w| encode::scissor(w, false, [0, 0, SIZE, SIZE]));
        rig.clear(1, 0xFF20_4060, 1.0, 0, &[]);
        for words in probe::card_commands(setup) {
            rig.run(|w| w.extend(&words));
        }
        let to_eye = multiply(&setup.world, &setup.view);
        let sides = [[STEP, 0.0, 0.0], [0.0, STEP, 0.0], [0.0, 0.0, STEP]];
        let eye_of = |p: [f32; 3]| {
            let e = transform([p[0], p[1], p[2], 1.0], &to_eye);
            [e[0], e[1], e[2]]
        };
        for (i, (p, n)) in case.vertices.iter().enumerate() {
            // The two sides whose ways in camera space are furthest from
            // one line.
            let e0 = eye_of(*p);
            let ways = sides.map(|s| {
                let e = eye_of([p[0] + s[0], p[1] + s[1], p[2] + s[2]]);
                [e[0] - e0[0], e[1] - e0[1], e[2] - e0[2]]
            });
            let area = |a: usize, b: usize| {
                let c = cross(ways[a], ways[b]);
                dot(c, c)
            };
            let pairs = [(0, 1), (0, 2), (1, 2)];
            let (a, b) = pairs
                .into_iter()
                .max_by(|x, y| area(x.0, x.1).total_cmp(&area(y.0, y.1)))
                .unwrap();
            assert!(area(a, b) > 0.0, "{}", case.line);
            let (da, db) = (ways[a], ways[b]);
            let up = cross(da, db);
            // The first side goes 4096 pixels to the right and the second
            // as many down: 128 of the screen's -1 to 1 each.
            let (ua, vb) = (cross(db, up), cross(up, da));
            let u = ua.map(|c| 128.0 * c / dot(da, ua));
            let v = vb.map(|c| -128.0 * c / dot(db, vb));
            let cell = (
                i as u32 % (SIZE / CELL) * CELL,
                i as u32 / (SIZE / CELL) * CELL,
            );
            // The corner is a pixel and a half before the cell's middle
            // pixel, both ways.
            let half = SIZE as f32 / 2.0;
            let x = (cell.0 as f32 + 2.5) / half - 1.0;
            let y = 1.0 - (cell.1 as f32 + 2.5) / half;
            let projection = [
                u[0],
                v[0],
                0.0,
                0.0,
                u[1],
                v[1],
                0.0,
                0.0,
                u[2],
                v[2],
                0.0,
                0.0,
                x - dot(u, e0),
                y - dot(v, e0),
                0.5,
                1.0,
            ];
            let corners = [[0.0; 3], sides[a], sides[b]];
            let words: Vec<u32> = corners
                .iter()
                .flat_map(|s| [p[0] + s[0], p[1] + s[1], p[2] + s[2], n[0], n[1], n[2]])
                .map(f32::to_bits)
                .collect();
            rig.run(|w| {
                encode::transform(w, TRANSFORM_PROJECTION, &projection);
                encode::scissor(w, true, [cell.0, cell.1, CELL, CELL]);
                encode::draw(w, 4, 0x002 | 0x010, 3, &words);
            });
        }
    };
    let cells = |rig: &Rig, count: usize| -> Vec<u32> {
        let surface = rig.surface(COLOUR);
        let pixel = |i: u32| {
            let (x, y) = (i % (SIZE / CELL) * CELL + 4, i / (SIZE / CELL) * CELL + 4);
            let at = surface.at(x, y);
            u32::from_le_bytes(rig.memory[at..at + 4].try_into().unwrap())
        };
        (0..count as u32).map(pixel).collect()
    };
    let mut software = Rig::new(Format::A8R8G8B8, None);
    let mut hosted = Rig::new(Format::A8R8G8B8, None);
    hosted.show(SIZE, SIZE);
    hosted.card.set_host(Some(bench.host()), &mut hosted.memory);

    let (first, _) = probe::first_round();
    let second = probe::second_round().into_iter().map(|(_, case)| case);
    let cases: Vec<probe::Case> = probe::normals()
        .into_iter()
        .chain(first)
        .chain(second)
        .chain(probe::third_round())
        .chain(probe::edge_round().into_iter().filter(|c| c.0).map(|c| c.1))
        .filter(probe::on_card)
        .collect();
    let (mut vertices, mut apart) = (0, 0);
    for case in &cases {
        let lighting = case.setup.lighting.clone().unwrap();
        let dull = Setup {
            lighting: Some(Lighting {
                specular: false,
                ..lighting.clone()
            }),
            ..case.setup.clone()
        };
        let shine = Setup {
            lighting: Some(Lighting {
                material: Surface {
                    specular: lighting.material.specular,
                    power: lighting.material.power,
                    ..Surface::default()
                },
                ambient: [0.0; 4],
                ..lighting
            }),
            ..case.setup.clone()
        };
        let count = case.vertices.len();
        let mut colours = |setup: &Setup| {
            draw(&mut software, setup, case);
            draw(&mut hosted, setup, case);
            hosted.card.settle(&mut hosted.memory, None);
            [cells(&software, count), cells(&hosted, count)]
        };
        let (diffuse, specular) = (colours(&dull), colours(&shine));
        for (which, by) in ["in software", "on the host"].into_iter().enumerate() {
            let got: Vec<(u32, u32)> = diffuse[which]
                .iter()
                .zip(&specular[which])
                .map(|(&d, &s)| (d, s))
                .collect();
            case.check(&got, by);
        }
        vertices += count;
        let near = |a: &[u32], b: &[u32]| a.iter().zip(b).filter(|(a, b)| a != b).count();
        apart += near(&diffuse[0], &diffuse[1]) + near(&specular[0], &specular[1]);
    }
    let host = &hosted.card.describe(Rig::live())["host"];
    println!(
        "{} lines, {vertices} vertices, {apart} colours differ between the two; {host}",
        cases.len(),
    );
    assert_eq!(host["declined_draws"], 0, "{host}");
    // The host transformed and lit them.
    let runs = host["counts"]["transformed_runs"].as_u64().unwrap();
    assert!(runs >= 2 * vertices as u64, "{host}");
    assert!(vertices > 10_000, "{vertices}");
}
