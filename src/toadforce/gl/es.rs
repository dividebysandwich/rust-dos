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
//!   near either. The others get a program that clamps and cuts itself
//!   (`at_the_edge`, `shader::Special::edge`).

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
    })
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

/// What the renderer has for OpenGL ES alone.
#[derive(Default)]
pub(super) struct Es {
    /// `DEPTH`, made for the first read, or None where the host doesn't
    /// compile it.
    depth: Option<Option<Program<DepthUniforms>>>,
    /// The colour buffer it draws into.
    colours: Option<(glow::Framebuffer, glow::Texture, (i32, i32))>,
    /// For the status: the depth buffers read, the copies in one texture,
    /// the runs whose vertices were looked at for the edges of the depth
    /// range, and the runs drawn with a program that clamps and cuts.
    depth_reads: u64,
    copies_within: u64,
    checked: u64,
    edge: u64,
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
        }
    }
}

/// Whether every vertex of `words`, laid out as `t` says, is between the
/// near and the far plane with a depth inside the buffer's range once
/// `bias` is taken off: every pixel of the triangles is then too.
fn inside(t: &gpu::Transform, bias: f32, words: &[u32]) -> bool {
    let m = &t.all;
    words.chunks_exact(t.layout.words as usize).all(|vertex| {
        let [x, y, z] = [0, 1, 2].map(|i| f32::from_bits(vertex[i]));
        let [depth, w] = [2, 3].map(|c| x * m[c] + y * m[4 + c] + z * m[8 + c] + m[12 + c]);
        // The depth in the buffer, times w.
        let at = (t.z[0] - bias) * w + t.z[1] * depth;
        w > 0.0 && (0.0..=w).contains(&depth) && (0.0..=w).contains(&at)
    })
}

impl ToadForceGl {
    /// Whether the host, which has no depth clamp and no clip distances,
    /// would draw `run` of `batch` otherwise than the card: some of its
    /// pixels may have a depth to clamp, or be past the near or the far
    /// plane where the host's own isn't the same.
    pub(super) fn at_the_edge(&mut self, run: &gpu::Run, batch: &Batch) -> bool {
        let bias = depth_bias(&run.state);
        let edge = match &run.geometry {
            None => {
                let vertices = &batch.vertices[run.vertices.clone()];
                !vertices
                    .iter()
                    .all(|v| (0.0..=1.0).contains(&(v.place[2] - bias)))
            }
            Some(geometry) => {
                let t = &geometry.transform;
                // The host cuts at the depths 0 and 1: the card's planes.
                if t.z == [0.0, 1.0] && t.far && bias == 0.0 {
                    return false;
                }
                self.es.checked += 1;
                !inside(t, bias, &batch.words[geometry.words.clone()])
            }
        };
        self.es.edge += edge as u64;
        edge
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
            let Some(buffer) = self.colours((width, end)) else {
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
        }
        true
    }

    /// The framebuffer of a colour buffer of `size` or larger, or None
    /// where the host has none.
    ///
    /// # Safety
    ///
    /// The context is current.
    unsafe fn colours(&mut self, size: (i32, i32)) -> Option<glow::Framebuffer> {
        let gl = &*self.gl;
        let mut size = size;
        // SAFETY: the caller's, and the objects are the renderer's own.
        unsafe {
            if let Some((buffer, texture, had)) = self.es.colours {
                if had.0 >= size.0 && had.1 >= size.1 {
                    return Some(buffer);
                }
                size = (size.0.max(had.0), size.1.max(had.1));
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
