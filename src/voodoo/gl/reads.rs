//! Reads back of the card's memory and of the depth buffer on OpenGL ES,
//! which reads pixels as bytes from red to alpha and neither integers of a
//! byte nor depths. A pass over the rows asked for draws them into a
//! texture it reads, with the card's own bytes in its channels
//! (`bytes.frag`, `depths.frag`), so the processor converts nothing.
//! Desktop OpenGL reads both as they are and has none of this.
//!
//! The colours need no pass: they are in a texture of red to alpha on
//! either.

use super::super::mirror::Layout;
use super::uniforms::Reads as Uniforms;
use super::*;

pub(super) const BYTES_FRAG: &str = include_str!("bytes.frag");
pub(super) const DEPTHS_FRAG: &str = include_str!("depths.frag");

/// The passes' programs, and the texture they draw into.
pub(super) struct Reads {
    bytes: Program<Uniforms>,
    depths: Program<Uniforms>,
    vao: glow::VertexArray,
    packed: RefCell<Scratch>,
    /// How long `VoodooGl::check_reads` took, for the log.
    pub tried: std::time::Duration,
}

impl Reads {
    pub fn new(gl: &glow::Context, glsl: Glsl) -> Result<Self, String> {
        let bytes: Program<Uniforms> = compile(gl, glsl, "3dfx", QUAD_VERT, BYTES_FRAG, &[])?;
        let depths = compile(gl, glsl, "3dfx", QUAD_VERT, DEPTHS_FRAG, &[]);
        // SAFETY: see `VoodooGl`; the objects are made and deleted here.
        // Both programs' sampler stays at texture unit 0.
        unsafe {
            let depths: Program<Uniforms> = match depths {
                Ok(depths) => depths,
                Err(e) => {
                    gl.delete_program(bytes.program);
                    return Err(e);
                }
            };
            let vao = match gl.create_vertex_array() {
                Ok(vao) => vao,
                Err(e) => {
                    gl.delete_program(bytes.program);
                    gl.delete_program(depths.program);
                    return Err(e);
                }
            };
            Ok(Self {
                bytes,
                depths,
                vao,
                packed: RefCell::new(Scratch::colour()),
                tried: std::time::Duration::ZERO,
            })
        }
    }

    pub fn delete(&self, gl: &glow::Context) {
        // SAFETY: see `VoodooGl`.
        unsafe {
            gl.delete_program(self.bytes.program);
            gl.delete_program(self.depths.program);
            gl.delete_vertex_array(self.vao);
            self.packed.borrow_mut().delete(gl);
        }
    }

    /// Rows `top..bottom` of layer `layer` of `memory`, an array texture
    /// of bytes `width` across (a multiple of 4), into `out`, which has
    /// their size. False if OpenGL has no texture to draw them into.
    ///
    /// # Safety
    /// See `VoodooGl`.
    pub unsafe fn bytes(
        &self,
        gl: &glow::Context,
        memory: glow::Texture,
        (layer, width): (u32, u32),
        (top, bottom): (u32, u32),
        out: &mut [u8],
    ) -> bool {
        let size = ((width / 4) as i32, (bottom - top) as i32);
        let from = [layer as i32, top as i32];
        let source = (glow::TEXTURE_2D_ARRAY, memory);
        // SAFETY: the caller's.
        unsafe { self.pass(gl, &self.bytes, source, from, size, out) }
    }

    /// The card's rows `top..bottom` of `depth`, a depth texture `scale`
    /// of whose pixels are one of the card's, `width` of the card's pixels
    /// a row, into `out`: the low and the high byte of each value. A row
    /// has a value more where `width` is odd. False if OpenGL has no
    /// texture to draw them into.
    ///
    /// # Safety
    /// See `VoodooGl`.
    pub unsafe fn depths(
        &self,
        gl: &glow::Context,
        depth: glow::Texture,
        (width, scale): (u32, u32),
        (top, bottom): (u32, u32),
        out: &mut Vec<u8>,
    ) -> bool {
        let (w, h) = (width.div_ceil(2), bottom - top);
        out.resize(w as usize * h as usize * 4, 0);
        let from = [top as i32, scale as i32];
        let source = (glow::TEXTURE_2D, depth);
        // SAFETY: the caller's.
        unsafe { self.pass(gl, &self.depths, source, from, (w as i32, h as i32), out) }
    }

    /// Draw `(w, h)` pixels with `program` from the texture `source` and
    /// read them into `out`.
    ///
    /// # Safety
    /// See `VoodooGl`.
    unsafe fn pass(
        &self,
        gl: &glow::Context,
        program: &Program<Uniforms>,
        source: (u32, glow::Texture),
        from: [i32; 2],
        (w, h): (i32, i32),
        out: &mut [u8],
    ) -> bool {
        // SAFETY: the caller's.
        unsafe {
            gl.active_texture(glow::TEXTURE0);
            // This may bind another texture to the unit, so it comes first.
            let Some(fbo) = self.packed.borrow_mut().bind(gl, (w, h)) else {
                return false;
            };
            gl.bind_texture(source.0, Some(source.1));
            // What an earlier read left there needn't be kept, which saves
            // a GPU that draws in tiles from loading it.
            gl.invalidate_framebuffer(glow::DRAW_FRAMEBUFFER, &[glow::COLOR_ATTACHMENT0]);
            gl.viewport(0, 0, w, h);
            gl.disable(glow::BLEND);
            gl.disable(glow::DEPTH_TEST);
            gl.disable(glow::STENCIL_TEST);
            gl.disable(glow::SCISSOR_TEST);
            gl.disable(glow::DITHER);
            gl.color_mask(true, true, true, true);
            gl.use_program(Some(program.program));
            let u = &program.uniforms;
            u.u_rect.set(gl, [0.0, 0.0, w as f32, h as f32]);
            u.u_size.set(gl, [w as f32, h as f32]);
            u.u_from.set(gl, from);
            gl.bind_vertex_array(Some(self.vao));
            gl.draw_arrays(glow::TRIANGLE_STRIP, 0, 4);
            gl.enable(glow::DITHER);
            gl.bind_framebuffer(glow::READ_FRAMEBUFFER, Some(fbo));
            readback::read_rows(gl, (0, 0, w, h), glow::RGBA, glow::UNSIGNED_BYTE, out);
            restore(gl);
        }
        true
    }
}

/// The width and height of the buffers `VoodooGl::check_reads` tries.
const TRY: (u32, u32) = (16, 8);

impl VoodooGl {
    /// Why what the renderer has can't be read back here: no program, or
    /// a driver that gives other bytes than were written. None where it
    /// can. A program would get wrong pixels then, so the card draws its
    /// buffers itself.
    pub fn read_problem(&self) -> Option<&str> {
        self.read_problem.as_deref()
    }

    /// How long it took to try the reads on OpenGL ES (`check_reads`).
    pub fn reads_tried(&self) -> Option<std::time::Duration> {
        Some(self.reads.as_ref()?.tried)
    }

    /// Write a few pixels, depths and bytes of memory the way a program's
    /// go there, read them back, and say what came back wrong. Called
    /// before the first recording, whose snapshot replaces the buffers.
    pub(super) fn check_reads(&mut self, gl: &glow::Context) -> Result<(), String> {
        let (width, height) = TRY;
        let count = width * height;
        // From one end of the range to the other.
        let colour: Vec<u16> = (0..count)
            .map(|i| (i * 65535 / (count - 1)) as u16)
            .collect();
        let depth: Vec<u16> = colour.iter().rev().copied().collect();
        let snapshot = Snapshot {
            layout: Layout {
                width,
                height,
                color: vec![0],
                aux: Some(count),
            },
            color: vec![colour.clone()],
            aux: Some(depth.clone()),
        };
        self.run_commands(gl, &[Command::Resync(Box::new(snapshot))]);
        let read = |key, pixels: &[u16], what: &str| {
            // From the second row on, as a band of a buffer is read.
            let mut out = vec![0; ((height - 1) * width) as usize];
            if self.read_buffer(gl, key, (1, height), &mut out) && out == pixels[width as usize..] {
                return Ok(());
            }
            Err(format!(
                "the driver doesn't give {what} back as it was written"
            ))
        };
        let colours = read(Some(0), &colour, "a colour buffer");
        let depths = read(None, &depth, "a depth buffer");
        self.drop_targets(gl);
        self.staging.clear();
        self.alpha = AlphaPlanes::default();
        (self.width, self.height) = (0, 0);
        colours.and(depths)?;
        if let Ok(banshee) = &mut self.banshee {
            let bytes: Vec<u8> = (0..MEMORY_ROW)
                .map(|i| (i * 167 + (i >> 8)) as u8)
                .collect();
            banshee.memory.put(gl, MEMORY_ROW, 0, &bytes);
            let mut out = vec![0; bytes.len()];
            if !self.read_memory(gl, 0, &mut out) || out != bytes {
                let problem = "the driver doesn't give the card's memory back as it was written";
                return Err(problem.to_string());
            }
        }
        Ok(())
    }
}
