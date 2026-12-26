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
//! - **A part of a depth buffer, and one made larger.** ANGLE on Direct3D
//!   11 reports no error and gets three things wrong: a write to a part
//!   away from the top left corner, a copy of a part with stencil, and a
//!   copy that makes a whole buffer larger. `check_depths` tries them when
//!   the renderer starts, and where one goes wrong `patch` reads the whole
//!   buffer and writes it all back. On a driver that doesn't give a whole
//!   buffer back as it was written the renderer doesn't start.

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
    let (rgba, rgb) = ((glow::RGBA8, glow::RGBA), (glow::RGB565, glow::RGB));
    let colours = [
        (rgba, glow::UNSIGNED_BYTE),
        (rgb, glow::UNSIGNED_SHORT_5_6_5),
    ];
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
        for (colour, bytes) in colours {
            for (depth, packed, point) in depths {
                for (side, other) in [(4, 8), (8, 4)] {
                    let Ok(buffer) = gl.create_framebuffer() else {
                        return false;
                    };
                    gl.bind_framebuffer(glow::FRAMEBUFFER, Some(buffer));
                    let made = [
                        attach(glow::COLOR_ATTACHMENT0, side, colour, bytes),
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
        }
        all
    }
}

/// The line for the log that says what an OpenGL ES driver has.
fn class(caps: Caps, anisotropic: bool) -> String {
    let has = |has: bool| if has { "yes" } else { "no" };
    format!(
        "[TOADFORCE] OpenGL ES: depth clamp and clip distances {}, border colours {}, \
         anisotropic filtering {}, colour and depth buffers of two sizes {}, parts of a \
         depth buffer {}",
        has(caps.clamp),
        has(caps.border),
        has(anisotropic),
        has(caps.mixed),
        has(caps.parts),
    )
}

/// What `depths_of` found of the depth buffers of one format.
struct Found {
    /// One comes back as it was written and cleared.
    whole: bool,
    /// The host writes and copies a part of one right, and copies one into
    /// a larger one.
    parts: bool,
    /// It copies a part right, whatever its writes do.
    copies: bool,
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

/// The internal format and the size of a depth buffer of `stand_in`.
type DepthKey = (u32, (u32, u32));

/// What the renderer has for OpenGL ES alone.
#[derive(Default)]
pub(super) struct Es {
    /// `DEPTH`, made for the first read, or None where the host doesn't
    /// compile it.
    depth: Option<Option<Program<DepthUniforms>>>,
    /// The size in host pixels of each texture of `allocate`.
    sizes: HashMap<glow::Texture, (u32, u32)>,
    /// The colour buffer it draws into.
    colours: Option<(glow::Framebuffer, glow::Texture, (i32, i32))>,
    /// The depth buffers of `stand_in`, the last used last.
    depths: Vec<(DepthKey, glow::Texture)>,
    /// For the status: the depth buffers read, the copies in one texture,
    /// the runs whose vertices were looked at for the edges of the depth
    /// range, the runs with triangles past them, and the batches with a
    /// depth buffer that stands in.
    depth_reads: u64,
    copies_within: u64,
    checked: u64,
    edge: u64,
    stood_in: u64,
    /// The depth buffers read and written whole for a part (`patch`).
    patched: u64,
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

    /// Whether the host can't write or copy `size` host pixels of
    /// `texture`, a surface of `format`, since that is a part of a depth
    /// buffer (`Caps::parts`).
    fn refuses(&self, texture: glow::Texture, format: Format, size: (u32, u32)) -> bool {
        !self.caps.parts
            && format.in_mask(super::super::caps::DEPTH_FORMATS)
            && self.sides(texture) != Some(size)
    }

    /// Have `change` change the pixels of the depth buffer `texture` of
    /// `format`, given with the bytes of a row, on the processor.
    ///
    /// # Safety
    ///
    /// The context is current, in the state `enter` leaves.
    unsafe fn patch(
        &mut self,
        texture: glow::Texture,
        format: Format,
        change: impl FnOnce(&mut [u8], usize),
    ) {
        let Some((w, h)) = self.sides(texture) else {
            return;
        };
        self.es.patched += 1;
        let mut pixels = Vec::new();
        // SAFETY: the caller's.
        unsafe {
            if !self.read_depth(texture, format, (w as i32, (0, h)), &mut pixels) {
                return;
            }
            change(&mut pixels, (w * format.bytes()) as usize);
            let (_, order, kind) = self.formats(format);
            let gl = &*self.gl;
            gl.bind_texture(glow::TEXTURE_2D, Some(texture));
            let data = glow::PixelUnpackData::Slice(Some(&pixels));
            let (w, h) = (w as i32, h as i32);
            gl.tex_sub_image_2d(glow::TEXTURE_2D, 0, 0, 0, w, h, order, kind, data);
        }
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
        if self.refuses(texture, format, (width, height)) {
            let len = (width * format.bytes()) as usize;
            let left = (left * format.bytes()) as usize;
            // SAFETY: the caller's.
            unsafe {
                self.patch(texture, format, |all, row| {
                    let rows = all.chunks_exact_mut(row).skip(top as usize);
                    for (to, from) in rows.zip(pixels.chunks_exact(len)) {
                        to[left..left + len].copy_from_slice(from);
                    }
                });
            }
            return;
        }
        let (_, order, kind) = self.formats(format);
        let data = glow::PixelUnpackData::Slice(Some(pixels));
        let [x, y, w, h] = [left, top, width, height].map(|v| v as i32);
        // SAFETY: the caller's.
        unsafe {
            self.gl
                .tex_sub_image_2d(glow::TEXTURE_2D, 0, x, y, w, h, order, kind, data);
        }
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
        let Some((width, height)) = self.sides(from) else {
            return false;
        };
        let mut source = Vec::new();
        // SAFETY: the caller's.
        unsafe {
            if !self.read_depth(from, format, (width as i32, (0, height)), &mut source) {
                return false;
            }
            let bytes = format.bytes() as usize;
            let times = scales.1 / scales.0;
            self.patch(to, format, |all, row| {
                for &[src, dst, (w, h)] in rects {
                    let src = (src.0 * scales.0, src.1 * scales.0);
                    let dst = (dst.0 * scales.1, dst.1 * scales.1);
                    for y in 0..h * scales.1 {
                        for x in 0..w * scales.1 {
                            let (sx, sy) = (src.0 + x / times, src.1 + y / times);
                            let at = (sy * width + sx) as usize * bytes;
                            let to = (dst.1 + y) as usize * row + (dst.0 + x) as usize * bytes;
                            all[to..to + bytes].copy_from_slice(&source[at..at + bytes]);
                        }
                    }
                }
            });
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
            let rect = (0, top, width, end - top);
            let bytes = (width * (end - top) * 4) as usize;
            let (order, kind) = (glow::RGBA, glow::UNSIGNED_BYTE);
            if d16 {
                let mut wide = vec![0; bytes];
                readback::read_rows(&gl, rect, order, kind, &mut wide);
                out.clear();
                out.extend(wide.as_chunks::<4>().0.iter().flat_map(|p| [p[0], p[1]]));
            } else {
                out.resize(bytes, 0);
                readback::read_rows(&gl, rect, order, kind, out);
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

    /// Find out on OpenGL ES whether the host writes and copies parts of a
    /// depth buffer (`Caps::parts`, `Caps::copies`), and put what the
    /// driver has into the log. A driver that gets such a write wrong
    /// reports no error, so this does some and reads the result.
    ///
    /// An error where depth and stencil don't come back as they were
    /// written. The host would draw then, but whatever goes through card
    /// memory (a draw it declines, a program's lock, a saved state) would
    /// have wrong depths and no sign of it, where the software renderer
    /// has the right picture.
    pub(super) fn check_depths(&mut self) -> Result<(), String> {
        if !self.caps.es {
            return Ok(());
        }
        let formats = [Format::D16, Format::D24S8];
        // SAFETY: the context is current (see the module comment).
        let [sixteen, stencil] = formats.map(|format| unsafe {
            self.enter();
            let found = self.depths_of(format);
            self.leave();
            found
        });
        if !(sixteen.whole && stencil.whole) {
            let problem = "the OpenGL ES driver doesn't give depth and stencil buffers back as \
                           they were written";
            // What went wrong on the way, such as a shader's error: the
            // notes go with the renderer.
            let notes = self.take_notes();
            let why = notes.first().map(|n| n.trim_start_matches("[TOADFORCE] "));
            return Err(match why {
                Some(why) => format!("{problem} ({why})"),
                None => problem.to_string(),
            });
        }
        self.caps.parts &= sixteen.parts && stencil.parts;
        self.caps.copies &= sixteen.copies;
        // Neither the check nor its reads are the card's.
        self.es.depth_reads = 0;
        self.note(class(self.caps, self.anisotropy > 0.0));
        Ok(())
    }

    /// Whether depth buffers of `format` read back as they were written
    /// whole and as the host cleared a part of them, and whether one does
    /// once the host wrote a second part of it and copied a third from
    /// another buffer, and that one whole into one of twice its size.
    ///
    /// # Safety
    ///
    /// The context is current, in the state `enter` leaves.
    unsafe fn depths_of(&mut self, format: Format) -> Found {
        const SIDE: u32 = 8;
        const LEN: usize = (SIDE * SIDE) as usize;
        let surface = Surface {
            offset: 0,
            pitch: 4 * SIDE,
            width: SIDE,
            height: SIDE,
            format,
        };
        let bytes = format.bytes() as usize;
        // Depths apart from each other, and stencils with every bit.
        let [first, second, third] = match format {
            Format::D16 => [0x2345, 0x6789, 0xABCD],
            _ => [0x2345_675A, 0x6789_ABA5, 0xABCD_EF3C],
        };
        let pixels = |value: u32, count: usize| value.to_le_bytes()[..bytes].repeat(count);
        // Within a step of the depth, and with the same stencil.
        let close = |got: &[u8], want: u32| {
            let mut word = [0; 4];
            word[..bytes].copy_from_slice(got);
            let got = u32::from_le_bytes(word);
            match format {
                Format::D16 => got.abs_diff(want) <= 1,
                _ => (got >> 8).abs_diff(want >> 8) <= 1 && got & 0xFF == want & 0xFF,
            }
        };
        let same = |got: &[u8], want: &[u32; LEN]| {
            let mut pixels = got.chunks_exact(bytes).zip(want);
            got.len() == LEN * bytes && pixels.all(|(got, &want)| close(got, want))
        };
        // The second buffer's, each with a depth of its own: a pixel from
        // a wrong place shows.
        let own = |at: u32| match format {
            Format::D16 => second + 16 * at,
            _ => second + (at << 12),
        };
        let area = (SIDE as i32, (0, SIDE));
        let mut got = Vec::new();
        // SAFETY: the caller's, and the textures are made and deleted
        // here.
        unsafe {
            let (_, order, kind) = self.formats(format);
            let write = |gl: &glow::Context, texture, [x, y, w, h]: [i32; 4], value: u32| {
                let data = pixels(value, (w * h) as usize);
                let data = glow::PixelUnpackData::Slice(Some(&data));
                gl.bind_texture(glow::TEXTURE_2D, Some(texture));
                gl.tex_sub_image_2d(glow::TEXTURE_2D, 0, x, y, w, h, order, kind, data);
            };
            let all = [0, 0, SIDE as i32, SIDE as i32];
            let (to, _) = self.allocate(&surface, 1);
            let (from, _) = self.allocate(&surface, 1);
            write(&self.gl, to, all, first);
            let data: Vec<u8> = (0..LEN as u32).flat_map(|at| pixels(own(at), 1)).collect();
            let data = glow::PixelUnpackData::Slice(Some(&data));
            let side = SIDE as i32;
            self.gl.bind_texture(glow::TEXTURE_2D, Some(from));
            self.gl
                .tex_sub_image_2d(glow::TEXTURE_2D, 0, 0, 0, side, side, order, kind, data);
            let mut want = [first; LEN];
            let whole = self.read_depth(to, format, area, &mut got) && same(&got, &want);
            // The two buffers drawn into, as a game's are, before their
            // parts are written: rows 0 and 1 the farthest depth.
            for texture in [to, from] {
                self.attach_depth(texture, format);
                let gl = &*self.gl;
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
            write(&self.gl, to, [1, 3, 3, 2], third);
            self.blit(format, (from, to), &[[(2, 1), (4, 5), (3, 3)]], (1, 1));
            let farthest = if format == Format::D16 { 0xFFFF } else { !0 };
            for y in 0..SIDE {
                for x in 0..SIDE {
                    let value = match (x, y) {
                        (_, 0..=1) => farthest,
                        (1..=3, 3..=4) => third,
                        // The copy's first row is of the cleared part.
                        (4..=6, 5) => farthest,
                        // From (2, 1) of the second buffer.
                        (4..=6, 6..=7) => own((y - 4) * SIDE + x - 2),
                        _ => first,
                    };
                    want[(y * SIDE + x) as usize] = value;
                }
            }
            let read = self.read_depth(to, format, area, &mut got);
            let parts = read && same(&got, &want);
            // The copy by itself: a host may copy a part right and write
            // one wrong.
            let mut copy = (5..SIDE).flat_map(|y| (4..7).map(move |x| (y * SIDE + x) as usize));
            let copies = read && copy.all(|at| close(&got[at * bytes..(at + 1) * bytes], want[at]));
            let twice = Surface {
                pitch: 8 * SIDE,
                width: 2 * SIDE,
                height: 2 * SIDE,
                ..surface
            };
            let (large, _) = self.allocate(&twice, 1);
            self.blit(
                format,
                (from, large),
                &[[(0, 0), (0, 0), (SIDE, SIDE)]],
                (1, 2),
            );
            // What the second buffer has since the clear.
            let cleared: [u32; LEN] = std::array::from_fn(|i| match i as u32 {
                i if i < 2 * SIDE => farthest,
                i => own(i),
            });
            // Each quarter of what it has on its own.
            let read = self.read_depth(large, format, (2 * SIDE as i32, (0, 2 * SIDE)), &mut got);
            let larger = read
                && (0..4).all(|corner| {
                    let (left, top) = (corner % 2, corner / 2);
                    let at = |i: u32| (2 * (i / SIDE) + top) * 2 * SIDE + 2 * (i % SIDE) + left;
                    let picked = (0..LEN as u32).flat_map(|i| {
                        let start = at(i) as usize * bytes;
                        got[start..start + bytes].iter().copied()
                    });
                    let picked: Vec<u8> = picked.collect();
                    same(&picked, &cleared)
                });
            // Read last, so that the copies above were from a buffer that
            // was drawn into and not sampled since.
            let drawn = self.read_depth(from, format, area, &mut got) && same(&got, &cleared);
            self.delete_copies(&[to, from, large]);
            Found {
                whole: whole && drawn,
                parts: parts && larger,
                copies,
            }
        }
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
            "copies_within": self.es.copies_within,
            "checked_runs": self.es.checked,
            "edge_runs": self.es.edge,
            "mixed_sizes": self.caps.mixed,
            "stand_in_depths": self.es.stood_in,
            "depth_parts": self.caps.parts,
            "patched_depths": self.es.patched,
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
