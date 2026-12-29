//! What the renderer does another way on OpenGL ES, which the GPU drivers
//! of handhelds are built for ("OpenGL ES" in `docs/toadforce.md` has the
//! table). `caps` finds out once what the context has. Desktop OpenGL has
//! all of it and takes none of the ways here.
//!
//! - **Order of the channels.** OpenGL ES takes and gives pixels from red
//!   on, so `swap` turns the card's around on the processor.
//! - **Reads of depth and stencil.** It has none. `read_depth` draws them
//!   into a colour buffer, whose bytes are the card's.
//! - **Copies in one texture.** It refuses them, also where no pixel is
//!   shared: `copy_within` goes through a second texture.
//! - **Depth clamp and clip distances.** Two extensions, used where the
//!   driver has both. Elsewhere the host cuts at the depths 0 and 1. For
//!   most draws that is the card's near and far plane, or no vertex is
//!   near either. The others get a program that has it cut at the card's
//!   planes and writes the clamped depth (`at_the_edge`,
//!   `shader::Special::edge`).
//! - **A colour and a depth buffer of two sizes.** ANGLE on Direct3D 11
//!   refuses them. A program that draws a small texture with the top left
//!   part of the screen's depth buffer has them: `stand_in` gives such a
//!   draw a depth buffer of the colour buffer's size.
//! - **Writes of depth and stencil.** ANGLE on Direct3D 11 reports no error
//!   and gets some wrong: older versions lose the stencil of every upload,
//!   and newer ones misplace a write to a part away from the top left
//!   corner, a copy of a part with stencil, and a copy that makes a whole
//!   buffer larger. `check_depths` tries them when the renderer starts, and
//!   `draw_depth` draws the pixels where an upload goes wrong. Only a
//!   driver that a buffer can't be read from, or that gets the drawn ones
//!   wrong too, has no OpenGL renderer.

use super::scale::Part;
use super::*;

/// The channels of `pixels`, four bytes each, from red to alpha where they
/// were from blue to alpha, and the other way round.
pub(super) fn swap(pixels: &mut [u8]) {
    for pixel in pixels.as_chunks_mut::<4>().0 {
        let v = u32::from_le_bytes(*pixel);
        let turned = v & 0xFF00_FF00 | (v & 0xFF) << 16 | v >> 16 & 0xFF;
        *pixel = turned.to_le_bytes();
    }
}

/// What the renderer has of the context `gl` of `glsl`, or why it can't
/// draw there.
///
/// # Safety
///
/// The context is current.
pub(super) unsafe fn caps(gl: &glow::Context, glsl: Glsl) -> Result<Caps, String> {
    match glsl {
        Glsl::Gl150 => return Ok(Caps::DESKTOP),
        Glsl::Es300 => {}
        Glsl::Gl130 => {
            return Err(
                "the ToadForce's OpenGL renderer needs desktop OpenGL 3.2 or OpenGL ES 3.0"
                    .to_string(),
            );
        }
    }
    let extensions = gl.supported_extensions();
    let has = |name: &str| extensions.contains(name);
    let version = gl.version();
    Ok(Caps {
        es: true,
        clamp: has("GL_EXT_depth_clamp") && has("GL_EXT_clip_cull_distance"),
        border: (version.major, version.minor) >= (3, 2)
            || has("GL_EXT_texture_border_clamp")
            || has("GL_OES_texture_border_clamp"),
        // SAFETY: the caller's.
        mixed: unsafe { mixed(gl) },
        // `check_depths` finds out, once the renderer is there.
        uploads: true,
        parts: true,
        copies: true,
    })
}

/// Whether the host has framebuffers of a colour and a depth buffer of two
/// sizes, either one the larger, in every pair of the renderer's formats
/// (`ToadForceGl::formats`): a driver may take one pair and refuse another.
///
/// # Safety
///
/// The context is current.
unsafe fn mixed(gl: &glow::Context) -> bool {
    let kind = glow::TEXTURE_2D;
    let colour = (glow::RGBA8, glow::RGBA);
    let d16 = (glow::DEPTH_COMPONENT16, glow::DEPTH_COMPONENT);
    let d24 = (glow::DEPTH24_STENCIL8, glow::DEPTH_STENCIL);
    let depths = [
        (d16, glow::UNSIGNED_SHORT, glow::DEPTH_ATTACHMENT),
        (d24, glow::UNSIGNED_INT_24_8, glow::DEPTH_STENCIL_ATTACHMENT),
    ];
    // SAFETY: the caller's, and the objects are made and deleted here.
    unsafe {
        let attach = |point: u32, side: i32, (internal, order): (u32, u32), bytes: u32| {
            let texture = gl.create_texture().ok()?;
            let (internal, none) = (internal as i32, glow::PixelUnpackData::Slice(None));
            gl.bind_texture(kind, Some(texture));
            gl.tex_image_2d(kind, 0, internal, side, side, 0, order, bytes, none);
            for filter in [glow::TEXTURE_MIN_FILTER, glow::TEXTURE_MAG_FILTER] {
                gl.tex_parameter_i32(kind, filter, glow::NEAREST as i32);
            }
            gl.framebuffer_texture_2d(glow::FRAMEBUFFER, point, kind, Some(texture), 0);
            Some(texture)
        };
        let mut all = true;
        for (depth, packed, point) in depths {
            for (side, other) in [(4, 8), (8, 4)] {
                let Ok(buffer) = gl.create_framebuffer() else {
                    return false;
                };
                gl.bind_framebuffer(glow::FRAMEBUFFER, Some(buffer));
                let made = [
                    attach(glow::COLOR_ATTACHMENT0, side, colour, glow::UNSIGNED_BYTE),
                    attach(point, other, depth, packed),
                ];
                let status = gl.check_framebuffer_status(glow::FRAMEBUFFER);
                all &= status == glow::FRAMEBUFFER_COMPLETE;
                gl.bind_framebuffer(glow::FRAMEBUFFER, None);
                gl.bind_texture(kind, None);
                gl.delete_framebuffer(buffer);
                for texture in made.into_iter().flatten() {
                    gl.delete_texture(texture);
                }
            }
        }
        all
    }
}

/// The line for the log that says what an OpenGL ES driver has.
/// `took` is the time that trying its depth buffers took.
fn class(caps: Caps, anisotropic: bool, took: std::time::Duration) -> String {
    let has = |has: bool| if has { "yes" } else { "no" };
    format!(
        "[TOADFORCE] OpenGL ES: depth clamp and clip distances {}, border colours {}, \
         anisotropic filtering {}, colour and depth buffers of two sizes {}, uploads of a \
         depth buffer {}, parts of one {} (tried in {} ms)",
        has(caps.clamp),
        has(caps.border),
        has(anisotropic),
        has(caps.mixed),
        has(caps.uploads),
        has(caps.parts),
        took.as_millis(),
    )
}

/// The side of the depth buffers `check_depths` tries, in pixels.
const SIDE: u32 = 8;

/// A square depth buffer of `format` and `side` pixels a side.
fn square(format: Format, side: u32) -> Surface {
    Surface {
        offset: 0,
        pitch: 4 * side,
        width: side,
        height: side,
        format,
    }
}

/// A pixel that `check_depths` writes at (`x`, `y`), as card memory has it:
/// no two alike, so that one from a wrong place shows.
fn own(format: Format, x: u32, y: u32) -> u32 {
    let at = y * SIDE + x;
    match format {
        Format::D16 => 0x2345 + 0x311 * at,
        _ => (0x23_4567 + 0x3_1101 * at) << 8 | (0x5A ^ (4 * at)),
    }
}

/// What it writes there after that, with every bit of `own` the other way.
fn other(format: Format, x: u32, y: u32) -> u32 {
    let word = !own(format, x, y);
    match format {
        Format::D16 => word & 0xFFFF,
        _ => word,
    }
}

/// What a pixel has that `clear_top` cleared.
fn farthest(format: Format) -> u32 {
    match format {
        Format::D16 => 0xFFFF,
        _ => !0,
    }
}

/// The bytes of the pixels of `part` that `value` gives.
fn pixels(format: Format, part: Part, value: impl Fn(u32, u32) -> u32) -> Vec<u8> {
    let (left, top, width, height) = part;
    let bytes = format.bytes() as usize;
    let mut out = Vec::new();
    for y in top..top + height {
        for x in left..left + width {
            out.extend_from_slice(&value(x, y).to_le_bytes()[..bytes]);
        }
    }
    out
}

/// Whether the pixel at (`x`, `y`) is in `part`.
fn within((left, top, width, height): Part, x: u32, y: u32) -> bool {
    (left..left + width).contains(&x) && (top..top + height).contains(&y)
}

/// Whether a pixel is within a step of depth of the one wanted, with the
/// same stencil.
fn close(format: Format, got: u32, want: u32) -> bool {
    match format {
        Format::D16 => got.abs_diff(want) <= 1,
        _ => (got >> 8).abs_diff(want >> 8) <= 1 && got & 0xFF == want & 0xFF,
    }
}

/// A batch's depth buffer that `stand_in` replaced: its texture, that of
/// the one drawn into, their format, and the size both have of the batch
/// in host pixels.
pub(super) struct StoodIn {
    of: glow::Texture,
    pub(super) by: glow::Texture,
    format: Format,
    size: (u32, u32),
}

/// A triangle over every pixel (`CONVERT_VERTEX`). With `u_bit` 0 it
/// writes the depth of `u_source`, in steps of `u_most`, as the bytes that
/// card memory has: from the first for a 16-bit buffer, and after the
/// stencil's for one of 24 bits (`u_first`). With another `u_bit` it writes
/// that to the stencil's byte, where the stencil test lets it.
const DEPTH: &str = "
uniform sampler2D u_source;
uniform float u_most;
uniform int u_first;
uniform int u_bit;
out vec4 o_color;
void main() {
    if (u_bit != 0) {
        o_color = vec4(float(u_bit) / 255.0, 0.0, 0.0, 0.0);
        return;
    }
    float d = texelFetch(u_source, ivec2(gl_FragCoord.xy), 0).r;
    int v = int(round(d * u_most));
    ivec3 b = ivec3(v, v >> 8, v >> 16) & 255;
    o_color = vec4(u_first == 0 ? ivec4(b, 0) : ivec4(0, b)) / 255.0;
}
";

/// Where `DEPTH`'s uniforms are.
struct DepthUniforms {
    most: Option<glow::UniformLocation>,
    first: Option<glow::UniformLocation>,
    bit: Option<glow::UniformLocation>,
}

impl Locations for DepthUniforms {
    fn resolve(gl: &glow::Context, program: glow::Program) -> Self {
        // SAFETY: the program was linked on this context, which is
        // current.
        unsafe {
            gl.use_program(Some(program));
            let source = gl.get_uniform_location(program, "u_source");
            gl.uniform_1_i32(source.as_ref(), SCRATCH_UNIT as i32);
            DepthUniforms {
                most: gl.get_uniform_location(program, "u_most"),
                first: gl.get_uniform_location(program, "u_first"),
                bit: gl.get_uniform_location(program, "u_bit"),
            }
        }
    }
}

/// Triangles over the pixels of a depth buffer that `u_source` has, which
/// begin at `u_at` and are each a block of `u_times` a side there. The red
/// number is the depth, as the depth buffer has it from 0 to 1, and the
/// green one the stencil's bits. Another `u_bit` than 0 leaves out the
/// pixels without that one.
const WRITE: &str = "
uniform sampler2D u_source;
uniform ivec2 u_at;
uniform int u_times;
uniform int u_bit;
void main() {
    ivec2 at = (ivec2(gl_FragCoord.xy) - u_at) / u_times;
    vec2 pixel = texelFetch(u_source, at, 0).rg;
    if (u_bit != 0 && (int(pixel.g) & u_bit) == 0) {
        discard;
    }
    gl_FragDepth = pixel.r;
}
";

/// Where `WRITE`'s uniforms are.
struct WriteUniforms {
    at: Option<glow::UniformLocation>,
    times: Option<glow::UniformLocation>,
    bit: Option<glow::UniformLocation>,
}

impl Locations for WriteUniforms {
    fn resolve(gl: &glow::Context, program: glow::Program) -> Self {
        // SAFETY: the program was linked on this context, which is
        // current.
        unsafe {
            gl.use_program(Some(program));
            let source = gl.get_uniform_location(program, "u_source");
            gl.uniform_1_i32(source.as_ref(), SCRATCH_UNIT as i32);
            WriteUniforms {
                at: gl.get_uniform_location(program, "u_at"),
                times: gl.get_uniform_location(program, "u_times"),
                bit: gl.get_uniform_location(program, "u_bit"),
            }
        }
    }
}

/// The internal format and the size of a depth buffer of `stand_in`.
type DepthKey = (u32, (u32, u32));

/// A depth buffer of 16 bits that `Es::colours` has every pixel of.
#[derive(Clone, Copy)]
pub(super) struct Kept {
    texture: glow::Texture,
    /// Its size in host pixels.
    size: (u32, u32),
}

/// What the renderer has for OpenGL ES alone.
#[derive(Default)]
pub(super) struct Es {
    /// `DEPTH`, made for the first read, or None where the host doesn't
    /// compile it.
    depth: Option<Option<Program<DepthUniforms>>>,
    /// `WRITE`, made for the first write by drawing, likewise.
    write: Option<Option<Program<WriteUniforms>>>,
    /// The texture `WRITE` draws from, and its size.
    source: Option<(glow::Texture, (u32, u32))>,
    /// The size in host pixels of each texture of `allocate`.
    sizes: HashMap<glow::Texture, (u32, u32)>,
    /// The colour buffer it draws into.
    colours: Option<(glow::Framebuffer, glow::Texture, (i32, i32))>,
    /// The depth buffer that `colours` still has as it is, for the next
    /// read. Whatever uses the context ends it (`ToadForceGl::enter`),
    /// and so does a texture that goes: only reads of rows with nothing
    /// but reads of colours between them find it
    /// (`ToadForceGl::read_rows`).
    pub(super) kept: Cell<Option<Kept>>,
    /// The depth buffers of `stand_in`, the last used last.
    depths: Vec<(DepthKey, glow::Texture)>,
    /// For the status: the depth buffers read, the copies in one texture,
    /// the runs whose vertices were looked at for the edges of the depth
    /// range, the runs with triangles past them, and the batches with a
    /// depth buffer that stands in.
    depth_reads: u64,
    /// Those of them that drew the whole depth buffer for the reads after
    /// them, and the reads that found it drawn, which `depth_reads` leaves
    /// out.
    whole_reads: u64,
    kept_reads: u64,
    copies_within: u64,
    checked: u64,
    edge: u64,
    stood_in: u64,
    /// The writes to depth buffers done by drawing (`draw_depth`).
    drawn: u64,
}

impl Es {
    /// Delete what it has in the context.
    ///
    /// # Safety
    ///
    /// The context is current.
    pub(super) unsafe fn delete(&mut self, gl: &glow::Context) {
        // SAFETY: the caller's, and the objects are the renderer's own.
        unsafe {
            if let Some(Some(program)) = self.depth.take() {
                gl.delete_program(program.program);
            }
            if let Some(Some(program)) = self.write.take() {
                gl.delete_program(program.program);
            }
            if let Some((texture, _)) = self.source.take() {
                gl.delete_texture(texture);
            }
            if let Some((buffer, texture, _)) = self.colours.take() {
                gl.delete_framebuffer(buffer);
                gl.delete_texture(texture);
            }
            for (_, texture) in self.depths.drain(..) {
                gl.delete_texture(texture);
            }
        }
    }
}

/// Whether `vertex`, laid out as `t` says, is between the near and the far
/// plane with a depth inside the buffer's range once `bias` is taken off.
fn inside(t: &gpu::Transform, bias: f32, vertex: &[u32]) -> bool {
    let m = &t.all;
    let [x, y, z] = [0, 1, 2].map(|i| f32::from_bits(vertex[i]));
    let [depth, w] = [2, 3].map(|c| x * m[c] + y * m[4 + c] + z * m[8 + c] + m[12 + c]);
    // The depth in the buffer, times w.
    let at = (t.z[0] - bias) * w + t.z[1] * depth;
    w > 0.0 && (0.0..=w).contains(&depth) && (0.0..=w).contains(&at)
}

impl ToadForceGl {
    /// Give `piece` the triangles `whole` of `run` of `batch` in order, as
    /// few parts, each with whether the host, which has no depth clamp and
    /// no clip distances, would draw them otherwise than the card: some of
    /// a triangle's pixels may have a depth to clamp, or be past the near
    /// or the far plane where the host's own isn't the same.
    ///
    /// Each triangle is asked by itself. The program for those writes
    /// depths a step or two from the host's own, so a second pass over a
    /// part of the first one's triangles, which draws at equal depths, has
    /// to take the same program for each.
    pub(super) fn at_the_edge(
        &mut self,
        run: &gpu::Run,
        batch: &Batch,
        whole: Triangles,
        mut piece: impl FnMut(Triangles, bool),
    ) {
        let bias = depth_bias(&run.state);
        // For each triangle whether a vertex of it is outside.
        let mut edges: Vec<bool> = Vec::new();
        match &run.geometry {
            None => {
                let depth = |v: &gpu::Vertex| (0.0..=1.0).contains(&(v.place[2] - bias));
                let vertices = &batch.vertices[whole.vertices.clone()];
                if !vertices.iter().all(depth) {
                    let triangles = vertices.as_chunks::<3>().0;
                    edges.extend(triangles.iter().map(|t| !t.iter().all(depth)));
                }
            }
            Some(geometry) => {
                let t = &geometry.transform;
                // The host cuts at the depths 0 and 1: the card's planes.
                if !(t.z == [0.0, 1.0] && t.far && bias == 0.0) {
                    self.es.checked += 1;
                    let words = &batch.words[geometry.words.clone()];
                    let vertices = words.chunks_exact(t.layout.words as usize);
                    let within: Vec<bool> = vertices.map(|v| inside(t, bias, v)).collect();
                    if !within.iter().all(|&within| within) {
                        let indices = &batch.indices[whole.indices.clone()];
                        let triangles = indices.as_chunks::<3>().0;
                        let all =
                            |t: &[u32; 3]| t.iter().all(|&i| within.get(i as usize) == Some(&true));
                        edges.extend(triangles.iter().map(|t| !all(t)));
                    }
                }
            }
        }
        if !edges.contains(&true) {
            piece(whole, false);
            return;
        }
        self.es.edge += 1;
        // The range of the triangles `from` to `to` in `of`.
        let part = |of: &Range<usize>, from: usize, to: usize| match of.is_empty() {
            true => of.clone(),
            false => of.start + 3 * from..of.start + 3 * to,
        };
        let mut from = 0;
        for alike in edges.chunk_by(|a, b| a == b) {
            let to = from + alike.len();
            let triangles = Triangles {
                vertices: part(&whole.vertices, from, to),
                indices: part(&whole.indices, from, to),
            };
            piece(triangles, alike[0]);
            from = to;
        }
    }

    /// Note the size in host pixels of `texture`, which `allocate` made,
    /// or with None that it is gone. Desktop OpenGL asks for none.
    pub(super) fn sized(&mut self, texture: glow::Texture, size: Option<(u32, u32)>) {
        if self.caps.es {
            match size {
                Some(size) => self.es.sizes.insert(texture, size),
                None => self.es.sizes.remove(&texture),
            };
        }
    }

    /// The size in host pixels of `texture`, one of `allocate`'s.
    fn sides(&self, texture: glow::Texture) -> Option<(u32, u32)> {
        self.es.sizes.get(&texture).copied()
    }

    /// Whether `size` host pixels of `texture`, a surface of `format`, are a
    /// part of a depth buffer that the host gets wrong (`Caps::parts`).
    fn refuses(&self, texture: glow::Texture, format: Format, size: (u32, u32)) -> bool {
        !self.caps.parts
            && format.in_mask(super::super::caps::DEPTH_FORMATS)
            && self.sides(texture) != Some(size)
    }

    /// Write `pixels`, as card memory has them, to `texture`, a depth buffer
    /// of `format`, by drawing them: `width` by `height` pixels, each a
    /// block of `times` host pixels a side, from the host pixel (`left`,
    /// `top`) on. The depth goes through as the single-precision number
    /// nearest to it, which a host rounds back to the same step. The stencil
    /// takes a pass for each bit that some of the pixels have and others
    /// don't. False where the host can't.
    ///
    /// # Safety
    ///
    /// The context is current, in the state `enter` leaves.
    pub(super) unsafe fn draw_depth(
        &mut self,
        texture: glow::Texture,
        format: Format,
        (left, top, width, height): Part,
        times: u32,
        pixels: &[u8],
    ) -> bool {
        if width == 0 || height == 0 {
            return true;
        }
        if self.es.write.is_none() {
            let gl = &self.gl;
            let made =
                compile::<WriteUniforms>(gl, self.glsl, "ToadForce", CONVERT_VERTEX, WRITE, &[]);
            let made = made.map_err(|e| self.note(format!("[TOADFORCE] {e}")));
            self.es.write = Some(made.ok());
        }
        // SAFETY: the caller's.
        if !unsafe { self.source((width, height)) } {
            if height == 1 {
                return false;
            }
            // No memory for so many pixels at once: the upper half of the
            // rows, and then the others, which are no more than those.
            let half = height.div_ceil(2);
            let bytes = (width * half * format.bytes()) as usize;
            let (upper, lower) = pixels.split_at(bytes);
            let above = (left, top, width, half);
            let below = (left, top + half * times, width, height - half);
            // SAFETY: the caller's.
            return unsafe {
                self.draw_depth(texture, format, above, times, upper)
                    && self.draw_depth(texture, format, below, times, lower)
            };
        }
        self.es.drawn += 1;
        // The stencil's bits that every pixel has, and those that any has.
        let (mut all, mut any) = (!0, 0);
        let mut source = Vec::with_capacity((width * height) as usize * 8);
        for pixel in pixels.chunks_exact(format.bytes() as usize) {
            let (depth, stencil) = match *pixel {
                [a, b] => (u16::from_le_bytes([a, b]) as f64 / 65535.0, 0),
                [stencil, a, b, c] => {
                    let depth = u32::from_le_bytes([a, b, c, 0]);
                    (depth as f64 / 16777215.0, stencil)
                }
                _ => return false,
            };
            (all, any) = (all & stencil, any | stencil);
            source.extend((depth as f32).to_ne_bytes());
            source.extend((stencil as f32).to_ne_bytes());
        }
        let gl = Rc::clone(&self.gl);
        // SAFETY: the caller's, and the objects are the renderer's own.
        unsafe {
            let Some(Some(program)) = &self.es.write else {
                return false;
            };
            let [w, h] = [width, height].map(|v| v as i32);
            let data = glow::PixelUnpackData::Slice(Some(&source));
            let (order, kind) = (glow::RG, glow::FLOAT);
            gl.tex_sub_image_2d(glow::TEXTURE_2D, 0, 0, 0, w, h, order, kind, data);
            let [x, y, w, h] = [left, top, width * times, height * times].map(|v| v as i32);
            self.attach_depth(texture, format);
            gl.viewport(x, y, w, h);
            gl.enable(glow::SCISSOR_TEST);
            gl.scissor(x, y, w, h);
            gl.disable(glow::STENCIL_TEST);
            gl.disable(glow::BLEND);
            // Without the test a host writes no depth.
            gl.enable(glow::DEPTH_TEST);
            gl.depth_func(glow::ALWAYS);
            gl.depth_mask(true);
            gl.use_program(Some(program.program));
            gl.bind_vertex_array(Some(self.plain));
            gl.uniform_2_i32(program.uniforms.at.as_ref(), x, y);
            gl.uniform_1_i32(program.uniforms.times.as_ref(), times as i32);
            gl.uniform_1_i32(program.uniforms.bit.as_ref(), 0);
            gl.draw_arrays(glow::TRIANGLES, 0, 3);
            if format != Format::D16 {
                gl.depth_mask(false);
                gl.stencil_mask(0xFF);
                gl.clear_stencil(all as i32);
                gl.clear(glow::STENCIL_BUFFER_BIT);
                gl.clear_stencil(0);
                gl.enable(glow::STENCIL_TEST);
                gl.stencil_func(glow::ALWAYS, 0xFF, 0xFF);
                gl.stencil_op(glow::KEEP, glow::KEEP, glow::REPLACE);
                for bit in (0..8).map(|bit| 1u32 << bit) {
                    if (any & !all) as u32 & bit != 0 {
                        gl.stencil_mask(bit);
                        gl.uniform_1_i32(program.uniforms.bit.as_ref(), bit as i32);
                        gl.draw_arrays(glow::TRIANGLES, 0, 3);
                    }
                }
                gl.stencil_op(glow::KEEP, glow::KEEP, glow::KEEP);
            }
            for state in [glow::DEPTH_TEST, glow::STENCIL_TEST, glow::SCISSOR_TEST] {
                gl.disable(state);
            }
            gl.depth_func(glow::LESS);
            gl.depth_mask(true);
            gl.stencil_mask(0xFF);
            gl.use_program(None);
            gl.bind_framebuffer(glow::FRAMEBUFFER, None);
            // As a write by upload leaves it.
            gl.bind_texture(glow::TEXTURE_2D, Some(texture));
        }
        true
    }

    /// Bind the texture that `draw_depth` draws from, of at least `size`.
    /// False where the host has no memory for one.
    ///
    /// # Safety
    ///
    /// The context is current, in the state `enter` leaves.
    unsafe fn source(&mut self, size: (u32, u32)) -> bool {
        let gl = &*self.gl;
        let mut size = size;
        // SAFETY: the caller's, and the texture is the renderer's own.
        unsafe {
            if let Some((texture, had)) = self.es.source {
                if had.0 >= size.0 && had.1 >= size.1 {
                    gl.bind_texture(glow::TEXTURE_2D, Some(texture));
                    return true;
                }
                size = (size.0.max(had.0), size.1.max(had.1));
                gl.delete_texture(texture);
                self.es.source = None;
            }
            let Ok(texture) = gl.create_texture() else {
                return false;
            };
            gl.bind_texture(glow::TEXTURE_2D, Some(texture));
            let (w, h) = (size.0 as i32, size.1 as i32);
            let none = glow::PixelUnpackData::Slice(None);
            let (inside, order, kind) = (glow::RG32F as i32, glow::RG, glow::FLOAT);
            readback::drop_errors(gl);
            gl.tex_image_2d(glow::TEXTURE_2D, 0, inside, w, h, 0, order, kind, none);
            if gl.get_error() != glow::NO_ERROR {
                gl.delete_texture(texture);
                return false;
            }
            // Such a texture has no filter but the nearest texel.
            for filter in [glow::TEXTURE_MIN_FILTER, glow::TEXTURE_MAG_FILTER] {
                gl.tex_parameter_i32(glow::TEXTURE_2D, filter, glow::NEAREST as i32);
            }
            gl.tex_parameter_i32(glow::TEXTURE_2D, glow::TEXTURE_MAX_LEVEL, 0);
            self.es.source = Some((texture, size));
        }
        true
    }

    /// Write `pixels`, as a texture of `format` takes them, to the host
    /// pixels of `rect` of `texture`, which is bound.
    ///
    /// # Safety
    ///
    /// The context is current, in the state `enter` leaves.
    pub(super) unsafe fn write_part(
        &mut self,
        texture: glow::Texture,
        format: Format,
        (left, top, width, height): Part,
        pixels: &[u8],
    ) {
        let depth = format.in_mask(super::super::caps::DEPTH_FORMATS);
        if depth && !self.caps.uploads || self.refuses(texture, format, (width, height)) {
            // `check_depths` found that the host draws them.
            // SAFETY: the caller's.
            unsafe { self.draw_depth(texture, format, (left, top, width, height), 1, pixels) };
            return;
        }
        // SAFETY: the caller's.
        unsafe { self.upload_part(texture, format, (left, top, width, height), pixels) };
    }

    /// `ToadForceGl::blit` of `rects` where the host refuses it: false
    /// where it doesn't.
    ///
    /// # Safety
    ///
    /// The context is current.
    pub(super) unsafe fn blit_parts(
        &mut self,
        format: Format,
        (from, to): (glow::Texture, glow::Texture),
        rects: &[[(u32, u32); 3]],
        scales: (u32, u32),
    ) -> bool {
        let larger = scales.0 != scales.1;
        let refused = |&[_, _, (w, h)]: &[(u32, u32); 3]| {
            self.refuses(from, format, (w * scales.0, h * scales.0))
                || self.refuses(to, format, (w * scales.1, h * scales.1))
        };
        let depth = format.in_mask(super::super::caps::DEPTH_FORMATS);
        let copies = format == Format::D16 && self.caps.copies;
        let parts = !copies && rects.iter().any(refused);
        if self.caps.parts || !depth || !(larger || parts) {
            return false;
        }
        let Some((width, _)) = self.sides(from) else {
            return false;
        };
        // The rows of `from` that the rectangles have.
        let rows = rects.iter().map(|&[src, _, (_, h)]| (src.1, src.1 + h));
        let top = rows.clone().map(|r| r.0).min().unwrap_or(0) * scales.0;
        let end = rows.map(|r| r.1).max().unwrap_or(0) * scales.0;
        let mut source = Vec::new();
        // SAFETY: the caller's.
        unsafe {
            if !self.read_depth(from, format, (width as i32, (top, end)), &mut source) {
                return false;
            }
            let bytes = format.bytes() as usize;
            let times = scales.1 / scales.0;
            for &[src, dst, (w, h)] in rects {
                // The pixels of `from`, which the draw makes larger.
                let (w, h) = (w * scales.0, h * scales.0);
                let row = w as usize * bytes;
                let mut pixels = Vec::with_capacity(row * h as usize);
                for y in 0..h {
                    let at = (src.1 * scales.0 + y - top) * width + src.0 * scales.0;
                    let at = at as usize * bytes;
                    pixels.extend_from_slice(&source[at..at + row]);
                }
                let to_part = (dst.0 * scales.1, dst.1 * scales.1, w, h);
                self.draw_depth(to, format, to_part, times, &pixels);
            }
        }
        true
    }

    /// For a host without `Caps::mixed`: a depth buffer of the size of the
    /// colour buffer `colour`, with the pixels that the depth buffer
    /// `depth` has for a batch of `size` host pixels. None where `depth`
    /// has that size itself. `put_back` takes what the batch leaves in it.
    ///
    /// # Safety
    ///
    /// The context is current, in the state `enter` leaves.
    pub(super) unsafe fn stand_in(
        &mut self,
        colour: glow::Texture,
        (of, format): (glow::Texture, Format),
        size: (u32, u32),
    ) -> Option<StoodIn> {
        /// The most depth buffers kept.
        const MOST: usize = 4;
        let wanted = self.sides(colour)?;
        if self.sides(of)? == wanted {
            return None;
        }
        self.es.stood_in += 1;
        let key = (self.formats(format).0, wanted);
        let had = self.es.depths.iter().position(|(k, _)| *k == key);
        let (_, by) = match had {
            Some(at) => self.es.depths.remove(at),
            None => {
                if self.es.depths.len() == MOST {
                    let (_, old) = self.es.depths.remove(0);
                    // SAFETY: the caller's, and the texture is the
                    // renderer's own.
                    unsafe { self.delete_copies(&[old]) };
                }
                let surface = Surface {
                    offset: 0,
                    pitch: 4 * wanted.0,
                    width: wanted.0,
                    height: wanted.1,
                    format,
                };
                // SAFETY: the caller's.
                (key, unsafe { self.allocate(&surface, 1) }.0)
            }
        };
        self.es.depths.push((key, by));
        // SAFETY: the caller's.
        unsafe { self.blit(format, (of, by), &[[(0, 0), (0, 0), size]], (1, 1)) };
        Some(StoodIn {
            of,
            by,
            format,
            size,
        })
    }

    /// Put what a batch left in the depth buffer that stood in back into
    /// its own.
    ///
    /// # Safety
    ///
    /// The context is current.
    pub(super) unsafe fn put_back(&mut self, stood: &StoodIn) {
        let rect = [(0, 0), (0, 0), stood.size];
        // SAFETY: the caller's.
        unsafe { self.blit(stood.format, (stood.by, stood.of), &[rect], (1, 1)) };
    }

    /// Copy `size` of the card's pixels from `src` to `dst` of one texture
    /// of `format`, given with its scale. The two share no pixel.
    ///
    /// # Safety
    ///
    /// The context is current, in the state `enter` leaves.
    pub(super) unsafe fn copy_within(
        &mut self,
        format: Format,
        (texture, scale): (glow::Texture, u32),
        src: (u32, u32),
        dst: (u32, u32),
        size: (u32, u32),
    ) {
        self.es.copies_within += 1;
        let host = |(x, y): (u32, u32)| (x * scale, y * scale);
        let (src, dst, size) = (host(src), host(dst), host(size));
        // SAFETY: the caller's.
        unsafe {
            let between = self.staging(format, size);
            self.blit(format, (texture, between), &[[src, (0, 0), size]], (1, 1));
            self.blit(format, (between, texture), &[[(0, 0), dst, size]], (1, 1));
        }
    }

    /// The pixels of rows `rows` (first to after last) of `texture`, a
    /// depth buffer of `format` and `width` host pixels a row, as card
    /// memory has them, into `out`, row after row. False where the host
    /// can't.
    ///
    /// # Safety
    ///
    /// The context is current, in the state `enter` leaves.
    pub(super) unsafe fn read_depth(
        &mut self,
        texture: glow::Texture,
        format: Format,
        (width, rows): (i32, (u32, u32)),
        out: &mut Vec<u8>,
    ) -> bool {
        // SAFETY: the caller's.
        unsafe {
            self.draw_as_colours(texture, format, (width, rows))
                && self.take_colours(format, (width, rows), out)
        }
    }

    /// `read_depth` of a depth buffer of 16 bits. With `more`, all of it
    /// is drawn into `Es::colours`, and `kept` says so afterwards. A read
    /// that finds it there draws nothing: drawing a row and waiting for it
    /// takes the RG Vita Pro's GPU about 0.4 ms.
    ///
    /// # Safety
    ///
    /// The context is current, in the state `enter` leaves, and with
    /// `kept` only reads of colours used it since the read that gave it.
    pub(super) unsafe fn read_kept(
        &mut self,
        texture: glow::Texture,
        (width, rows): (i32, (u32, u32)),
        more: bool,
        kept: &mut Option<Kept>,
        out: &mut Vec<u8>,
    ) -> bool {
        let has = |k: &Kept| k.texture == texture && width as u32 <= k.size.0 && rows.1 <= k.size.1;
        *kept = kept.filter(has);
        // SAFETY: the caller's.
        unsafe {
            if kept.is_some() {
                self.es.kept_reads += 1;
                return self.take_colours(Format::D16, (width, rows), out);
            }
            let whole = self.sides(texture).filter(|_| more);
            let whole = whole.map(|size| Kept { texture, size }).filter(has);
            let Some(whole) = whole else {
                return self.read_depth(texture, Format::D16, (width, rows), out);
            };
            let all = (whole.size.0 as i32, (0, whole.size.1));
            if !self.draw_as_colours(texture, Format::D16, all) {
                return false;
            }
            self.es.whole_reads += 1;
            *kept = Some(whole);
            self.take_colours(Format::D16, (width, rows), out)
        }
    }

    /// Draw rows `rows` of `texture`, a depth buffer of `format` and
    /// `width` host pixels a row, into `Es::colours`, whose bytes are then
    /// the pixels as card memory has them. False where the host can't.
    ///
    /// # Safety
    ///
    /// The context is current, in the state `enter` leaves.
    unsafe fn draw_as_colours(
        &mut self,
        texture: glow::Texture,
        format: Format,
        (width, rows): (i32, (u32, u32)),
    ) -> bool {
        self.es.depth_reads += 1;
        if self.es.depth.is_none() {
            let made = compile::<DepthUniforms>(
                &self.gl,
                self.glsl,
                "ToadForce",
                CONVERT_VERTEX,
                DEPTH,
                &[],
            );
            let made = made.map_err(|e| self.note(format!("[TOADFORCE] {e}"))).ok();
            self.es.depth = Some(made);
        }
        let gl = Rc::clone(&self.gl);
        let (top, end) = (rows.0 as i32, rows.1 as i32);
        // SAFETY: the caller's, and the objects are the renderer's own.
        unsafe {
            // The stencil is read with the depth buffer attached.
            let whole = match format {
                Format::D16 => None,
                _ => self.sides(texture).filter(|_| !self.caps.mixed),
            };
            let Some(buffer) = self.colours((width, end), whole) else {
                return false;
            };
            let Some(Some(program)) = &self.es.depth else {
                return false;
            };
            gl.bind_framebuffer(glow::FRAMEBUFFER, Some(buffer));
            gl.viewport(0, 0, width, end);
            gl.enable(glow::SCISSOR_TEST);
            gl.scissor(0, top, width, end - top);
            for state in [glow::DEPTH_TEST, glow::STENCIL_TEST, glow::BLEND] {
                gl.disable(state);
            }
            gl.color_mask(true, true, true, true);
            gl.use_program(Some(program.program));
            gl.bind_vertex_array(Some(self.plain));
            let d16 = format == Format::D16;
            let most = if d16 { 65535.0 } else { 16777215.0 };
            gl.uniform_1_f32(program.uniforms.most.as_ref(), most);
            gl.uniform_1_i32(program.uniforms.first.as_ref(), !d16 as i32);
            gl.uniform_1_i32(program.uniforms.bit.as_ref(), 0);
            gl.active_texture(glow::TEXTURE0 + SCRATCH_UNIT);
            gl.bind_texture(glow::TEXTURE_2D, Some(texture));
            gl.draw_arrays(glow::TRIANGLES, 0, 3);
            // The depth buffer isn't sampled while it is attached.
            gl.bind_texture(glow::TEXTURE_2D, None);
            if !d16 {
                let (point, kind) = (glow::DEPTH_STENCIL_ATTACHMENT, glow::TEXTURE_2D);
                gl.framebuffer_texture_2d(glow::FRAMEBUFFER, point, kind, Some(texture), 0);
                let status = gl.check_framebuffer_status(glow::FRAMEBUFFER);
                if status != glow::FRAMEBUFFER_COMPLETE {
                    gl.framebuffer_texture_2d(glow::FRAMEBUFFER, point, kind, None, 0);
                    self.note(format!(
                        "[TOADFORCE] the host doesn't give the stencil buffer back ({status:#06X})"
                    ));
                    return false;
                }
                // The stencil a bit at a time, added up.
                gl.color_mask(true, false, false, false);
                gl.depth_mask(false);
                gl.stencil_mask(0);
                gl.enable(glow::STENCIL_TEST);
                gl.stencil_op(glow::KEEP, glow::KEEP, glow::KEEP);
                gl.enable(glow::BLEND);
                gl.blend_equation(glow::FUNC_ADD);
                gl.blend_func(glow::ONE, glow::ONE);
                for bit in (0..8).map(|bit| 1 << bit) {
                    gl.stencil_func(glow::EQUAL, bit, bit as u32);
                    gl.uniform_1_i32(program.uniforms.bit.as_ref(), bit);
                    gl.draw_arrays(glow::TRIANGLES, 0, 3);
                }
                gl.framebuffer_texture_2d(glow::FRAMEBUFFER, point, kind, None, 0);
            }
            for state in [glow::STENCIL_TEST, glow::BLEND, glow::SCISSOR_TEST] {
                gl.disable(state);
            }
            gl.color_mask(true, true, true, true);
            gl.depth_mask(true);
            gl.stencil_mask(0xFF);
            gl.use_program(None);
            gl.bind_framebuffer(glow::FRAMEBUFFER, None);
        }
        true
    }

    /// Rows `rows` of what `draw_as_colours` drew of a depth buffer of
    /// `format`, `width` host pixels a row, into `out`, row after row.
    /// False where nothing was drawn.
    ///
    /// # Safety
    ///
    /// The context is current, in the state `enter` leaves.
    unsafe fn take_colours(
        &self,
        format: Format,
        (width, rows): (i32, (u32, u32)),
        out: &mut Vec<u8>,
    ) -> bool {
        let Some((buffer, ..)) = self.es.colours else {
            return false;
        };
        let gl = &*self.gl;
        let (top, end) = (rows.0 as i32, rows.1 as i32);
        let rect = (0, top, width, end - top);
        let bytes = (width * (end - top) * 4) as usize;
        let (order, kind) = (glow::RGBA, glow::UNSIGNED_BYTE);
        // SAFETY: the caller's, and the framebuffer is the renderer's own.
        unsafe {
            gl.bind_framebuffer(glow::FRAMEBUFFER, Some(buffer));
            if format == Format::D16 {
                let mut wide = vec![0; bytes];
                readback::read_rows(gl, rect, order, kind, &mut wide);
                out.clear();
                out.extend(wide.as_chunks::<4>().0.iter().flat_map(|p| [p[0], p[1]]));
            } else {
                out.resize(bytes, 0);
                readback::read_rows(gl, rect, order, kind, out);
            }
            gl.bind_framebuffer(glow::FRAMEBUFFER, None);
        }
        true
    }

    /// The framebuffer of a colour buffer of `size` or larger, or of just
    /// `whole`, the size of a depth buffer to attach where the host lacks
    /// `Caps::mixed`. None where the host has none.
    ///
    /// # Safety
    ///
    /// The context is current.
    unsafe fn colours(
        &mut self,
        size: (i32, i32),
        whole: Option<(u32, u32)>,
    ) -> Option<glow::Framebuffer> {
        let gl = &*self.gl;
        let whole = whole.map(|(w, h)| (w as i32, h as i32));
        let mut size = whole.unwrap_or(size);
        // SAFETY: the caller's, and the objects are the renderer's own.
        unsafe {
            if let Some((buffer, texture, had)) = self.es.colours {
                if had == size || whole.is_none() && had.0 >= size.0 && had.1 >= size.1 {
                    return Some(buffer);
                }
                if whole.is_none() {
                    size = (size.0.max(had.0), size.1.max(had.1));
                }
                gl.delete_framebuffer(buffer);
                gl.delete_texture(texture);
                self.es.colours = None;
            }
            let texture = gl.create_texture().ok()?;
            let Ok(buffer) = gl.create_framebuffer() else {
                gl.delete_texture(texture);
                return None;
            };
            gl.bind_texture(glow::TEXTURE_2D, Some(texture));
            let (rgba, none) = (glow::RGBA8 as i32, glow::PixelUnpackData::Slice(None));
            let (order, kind) = (glow::RGBA, glow::UNSIGNED_BYTE);
            gl.tex_image_2d(
                glow::TEXTURE_2D,
                0,
                rgba,
                size.0,
                size.1,
                0,
                order,
                kind,
                none,
            );
            gl.tex_parameter_i32(glow::TEXTURE_2D, glow::TEXTURE_MAX_LEVEL, 0);
            gl.bind_framebuffer(glow::FRAMEBUFFER, Some(buffer));
            let (point, kind) = (glow::COLOR_ATTACHMENT0, glow::TEXTURE_2D);
            gl.framebuffer_texture_2d(glow::FRAMEBUFFER, point, kind, Some(texture), 0);
            self.es.colours = Some((buffer, texture, size));
            Some(buffer)
        }
    }

    /// Find out on OpenGL ES how depth buffers are written: by uploads
    /// (`Caps::uploads`), whole and in parts (`Caps::parts`), and by copies
    /// (`Caps::copies`), or by drawing (`draw_depth`), and put what the
    /// driver has into the log. A driver that gets a write wrong reports no
    /// error, so this does some and reads the result.
    ///
    /// An error where a depth buffer can't be read, or takes depth and
    /// stencil in no way. The host would draw then, but whatever goes
    /// through card memory (a draw it declines, a program's lock, a saved
    /// state) would have wrong depths and no sign of it, where the software
    /// renderer has the right picture.
    pub(super) fn check_depths(&mut self) -> Result<(), String> {
        if !self.caps.es {
            return Ok(());
        }
        let started = web_time::Instant::now();
        // SAFETY: the context is current (see the module comment).
        let found = unsafe {
            self.enter();
            let found = self.try_depths();
            self.leave();
            found
        };
        if let Err(problem) = found {
            // What went wrong on the way, such as a shader's error: the
            // notes go with the renderer.
            let notes = self.take_notes();
            let why = notes.first().map(|n| n.trim_start_matches("[TOADFORCE] "));
            return Err(match why {
                Some(why) => format!("{problem} ({why})"),
                None => problem.to_string(),
            });
        }
        // Neither the check nor its reads are the card's.
        (self.es.depth_reads, self.es.drawn) = (0, 0);
        self.note(class(self.caps, self.anisotropy > 0.0, started.elapsed()));
        Ok(())
    }

    /// `check_depths`' look at the driver, into `caps`.
    ///
    /// # Safety
    ///
    /// The context is current, in the state `enter` leaves.
    unsafe fn try_depths(&mut self) -> Result<(), &'static str> {
        let formats = [Format::D16, Format::D24S8];
        // SAFETY: the caller's.
        unsafe {
            // Whatever else is found is read.
            if !formats.iter().all(|&format| self.clears_read(format)) {
                return Err("the OpenGL ES driver gives depth and stencil back wrong");
            }
            if !formats.iter().all(|&f| self.takes(f, false)) {
                self.caps.uploads = false;
            }
            for format in formats {
                let (parts, copies) = self.copies_of(format);
                self.caps.parts &= parts;
                if format == Format::D16 {
                    self.caps.copies &= copies;
                }
            }
            let draws = !self.caps.uploads || !self.caps.parts;
            if draws && !formats.iter().all(|&f| self.takes(f, true)) {
                return Err("the OpenGL ES driver takes no depth and stencil right");
            }
        }
        Ok(())
    }

    /// Whether what the host cleared parts of a depth buffer of `format` to
    /// is read as that, in its place. Nothing is written another way.
    ///
    /// # Safety
    ///
    /// The context is current, in the state `enter` leaves.
    unsafe fn clears_read(&mut self, format: Format) -> bool {
        let side = SIDE as i32;
        let half = side / 2;
        // Depths that are exact in single precision, and stencils that
        // together have every bit set and clear.
        let parts = [
            (0, 0, 0.25, 0x5A),
            (half, 0, 0.5, 0xA5),
            (0, half, 0.75, 0x00),
            (half, half, 1.0, 0xFF),
        ];
        // SAFETY: the caller's, and the texture is made and deleted here.
        unsafe {
            let (texture, _) = self.allocate(&square(format, SIDE), 1);
            self.attach_depth(texture, format);
            let gl = &*self.gl;
            gl.enable(glow::SCISSOR_TEST);
            gl.depth_mask(true);
            gl.stencil_mask(0xFF);
            for (x, y, depth, stencil) in parts {
                gl.scissor(x, y, half, half);
                gl.clear_depth_f32(depth);
                gl.clear_stencil(stencil);
                gl.clear(glow::DEPTH_BUFFER_BIT | glow::STENCIL_BUFFER_BIT);
            }
            gl.clear_depth_f32(1.0);
            gl.clear_stencil(0);
            gl.disable(glow::SCISSOR_TEST);
            gl.bind_framebuffer(glow::FRAMEBUFFER, None);
            let want = |x: u32, y: u32| {
                let part = (y / (SIDE / 2) * 2 + x / (SIDE / 2)) as usize;
                let (_, _, depth, stencil) = parts[part];
                match format {
                    Format::D16 => (depth * 65535.0).round() as u32,
                    _ => ((depth as f64 * 16777215.0).round() as u32) << 8 | stencil as u32,
                }
            };
            let right = self.has(texture, format, SIDE, want);
            self.delete_copies(&[texture]);
            right
        }
    }

    /// Whether a depth buffer of `format` has the pixels written to all of
    /// it: uploaded, or `drawn`, and then to a part of it too. And whether
    /// one still has them once the host drew into it, as into a game's.
    /// Whether an upload gets a part right is `copies_of`'s to find.
    ///
    /// # Safety
    ///
    /// The context is current, in the state `enter` leaves.
    unsafe fn takes(&mut self, format: Format, drawn: bool) -> bool {
        let part = (1, 3, 3, 2);
        let whole = (0, 0, SIDE, SIDE);
        let all = pixels(format, whole, |x, y| own(format, x, y));
        let some = pixels(format, part, |x, y| other(format, x, y));
        let mut right = true;
        for over in [false, true] {
            let want = |x: u32, y: u32| match y {
                0..=1 if over => farthest(format),
                _ if drawn && within(part, x, y) => other(format, x, y),
                _ => own(format, x, y),
            };
            // SAFETY: the caller's, and the texture is made and deleted
            // here.
            unsafe {
                let (texture, _) = self.allocate(&square(format, SIDE), 1);
                if drawn {
                    right &= self.draw_depth(texture, format, whole, 1, &all)
                        && self.draw_depth(texture, format, part, 1, &some);
                } else {
                    self.upload_part(texture, format, whole, &all);
                }
                // Not read before: a host may keep what was written aside
                // until then.
                if over {
                    self.clear_top(texture, format);
                }
                right &= self.has(texture, format, SIDE, want);
                self.delete_copies(&[texture]);
            }
        }
        right
    }

    /// Clear rows 0 and 1 of `texture`, a depth buffer of `format`, to the
    /// farthest depth and every bit of the stencil (`farthest`).
    ///
    /// # Safety
    ///
    /// The context is current, in the state `enter` leaves.
    unsafe fn clear_top(&self, texture: glow::Texture, format: Format) {
        let gl = &*self.gl;
        // SAFETY: the caller's.
        unsafe {
            self.attach_depth(texture, format);
            gl.enable(glow::SCISSOR_TEST);
            gl.scissor(0, 0, SIDE as i32, 2);
            gl.depth_mask(true);
            gl.stencil_mask(0xFF);
            gl.clear_depth_f32(1.0);
            gl.clear_stencil(0xFF);
            gl.clear(glow::DEPTH_BUFFER_BIT | glow::STENCIL_BUFFER_BIT);
            gl.clear_stencil(0);
            gl.disable(glow::SCISSOR_TEST);
            gl.bind_framebuffer(glow::FRAMEBUFFER, None);
        }
    }

    /// Upload `pixels`, as a texture of `format` takes them, to a part of
    /// `texture`, whatever `caps` say.
    ///
    /// # Safety
    ///
    /// The context is current, in the state `enter` leaves.
    unsafe fn upload_part(
        &mut self,
        texture: glow::Texture,
        format: Format,
        (left, top, width, height): Part,
        pixels: &[u8],
    ) {
        let (_, order, kind) = self.formats(format);
        let data = glow::PixelUnpackData::Slice(Some(pixels));
        let [x, y, w, h] = [left, top, width, height].map(|v| v as i32);
        // SAFETY: the caller's.
        unsafe {
            self.gl.bind_texture(glow::TEXTURE_2D, Some(texture));
            self.gl
                .tex_sub_image_2d(glow::TEXTURE_2D, 0, x, y, w, h, order, kind, data);
            // NVIDIA's OpenGL ES driver tests depth against what the
            // buffer held before the upload where the next draw is in the
            // framebuffer of the last. A framebuffer made anew has the
            // draws see it. Desktop OpenGL keeps its own: each new one is
            // asked whether it is complete, which waits for the driver
            // (`attach`).
            if self.caps.es && format.in_mask(super::super::caps::DEPTH_FORMATS) {
                let gl = &self.gl;
                self.framebuffers.retain(|&(_, depth), &mut buffer| {
                    let keep = depth != Some(texture);
                    if !keep {
                        gl.delete_framebuffer(buffer);
                    }
                    keep
                });
            }
        }
    }

    /// Whether a depth buffer of `format` that was drawn into has what the
    /// host writes to a part of it (with `Caps::uploads` alone) and copies
    /// to another from a second buffer, and one of twice its size what the
    /// host copies there; and whether the copy of a part is right,
    /// whatever the rest is.
    ///
    /// # Safety
    ///
    /// The context is current, in the state `enter` leaves.
    unsafe fn copies_of(&mut self, format: Format) -> (bool, bool) {
        if !self.caps.parts {
            return (false, false);
        }
        let written = (1, 3, 3, 2);
        let copied = (4, 5, 3, 3);
        // SAFETY: the caller's, and the textures are made and deleted
        // here.
        unsafe {
            let surfaces = [SIDE, SIDE, 2 * SIDE].map(|side| square(format, side));
            let [to, from, large] = surfaces.map(|surface| self.allocate(&surface, 1).0);
            let whole = (0, 0, SIDE, SIDE);
            let first = pixels(format, whole, |_, _| own(format, 0, 0));
            self.write_part(to, format, whole, &first);
            let second = pixels(format, whole, |x, y| own(format, x, y));
            self.write_part(from, format, whole, &second);
            // The two buffers drawn into, as a game's are, before their
            // parts are written: rows 0 and 1 the farthest depth.
            for texture in [to, from] {
                self.clear_top(texture, format);
            }
            let some = pixels(format, written, |x, y| other(format, x, y));
            let wrote = self.caps.uploads;
            if wrote {
                self.upload_part(to, format, written, &some);
            }
            self.blit(format, (from, to), &[[(2, 1), (4, 5), (3, 3)]], (1, 1));
            let farthest = farthest(format);
            // What the second buffer has since the clear.
            let cleared = |x: u32, y: u32| if y < 2 { farthest } else { own(format, x, y) };
            // What the first one has, from the copy where that is.
            let want = |x: u32, y: u32| match (x, y) {
                _ if within(copied, x, y) => cleared(x - 2, y - 4),
                _ if wrote && within(written, x, y) => other(format, x, y),
                (_, 0..=1) => farthest,
                _ => own(format, 0, 0),
            };
            let parts = self.has(to, format, SIDE, want);
            // The copy by itself: a host may copy a part right and write
            // one wrong.
            let copies = self.has_part(to, format, SIDE, copied, want);
            let twice = [(0, 0), (0, 0), (SIDE, SIDE)];
            self.blit(format, (from, large), &[twice], (1, 2));
            let larger = self.has(large, format, 2 * SIDE, |x, y| cleared(x / 2, y / 2));
            self.delete_copies(&[to, from, large]);
            (parts && larger, copies)
        }
    }

    /// Whether `texture`, a square depth buffer of `format` and `side`
    /// pixels a side, has at each pixel what `want` says (`close`).
    ///
    /// # Safety
    ///
    /// The context is current, in the state `enter` leaves.
    unsafe fn has(
        &mut self,
        texture: glow::Texture,
        format: Format,
        side: u32,
        want: impl Fn(u32, u32) -> u32,
    ) -> bool {
        // SAFETY: the caller's.
        unsafe { self.has_part(texture, format, side, (0, 0, side, side), want) }
    }

    /// `has`, looking at the pixels of `part` alone.
    ///
    /// # Safety
    ///
    /// The context is current, in the state `enter` leaves.
    unsafe fn has_part(
        &mut self,
        texture: glow::Texture,
        format: Format,
        side: u32,
        part: Part,
        want: impl Fn(u32, u32) -> u32,
    ) -> bool {
        let bytes = format.bytes() as usize;
        let mut got = Vec::new();
        // SAFETY: the caller's.
        let read = unsafe { self.read_depth(texture, format, (side as i32, (0, side)), &mut got) };
        read && got.len() == (side * side) as usize * bytes
            && got.chunks_exact(bytes).enumerate().all(|(at, got)| {
                let (x, y) = (at as u32 % side, at as u32 / side);
                let mut word = [0; 4];
                word[..bytes].copy_from_slice(got);
                !within(part, x, y) || close(format, u32::from_le_bytes(word), want(x, y))
            })
    }

    /// The status of what is here, or null on desktop OpenGL.
    pub(super) fn es_status(&self) -> serde_json::Value {
        if !self.caps.es {
            return serde_json::Value::Null;
        }
        serde_json::json!({
            "clamp_and_clip": self.caps.clamp,
            "border": self.caps.border,
            "anisotropic": self.anisotropy > 0.0,
            "depth_reads": self.es.depth_reads,
            "whole_depth_reads": self.es.whole_reads,
            "kept_depth_reads": self.es.kept_reads,
            "copies_within": self.es.copies_within,
            "checked_runs": self.es.checked,
            "edge_runs": self.es.edge,
            "mixed_sizes": self.caps.mixed,
            "stand_in_depths": self.es.stood_in,
            "depth_parts": self.caps.parts,
            "depth_uploads": self.caps.uploads,
            "drawn_depths": self.es.drawn,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_swap_turns_red_and_blue_around() {
        let mut pixels = [1, 2, 3, 4, 5, 6, 7, 8];
        swap(&mut pixels);
        assert_eq!(pixels, [3, 2, 1, 4, 7, 6, 5, 8]);
    }
}
