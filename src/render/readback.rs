//! Reading a 3D card's buffers back from the host's OpenGL: the steps
//! that are the same on every card. Each card still decides which of
//! its buffers to read and what the bytes it gets back mean: the 3dfx
//! cards turn widened 5-6-5 colours and depth over 65535 back into
//! their values, the ToadForce packs wide colours as its software
//! renderer does.
//!
//! The pack alignment is OpenGL's reset state, 4, between calls, as the
//! display and both cards' renderers leave it.

use glow::HasContext;

/// The pixels of `(x, y, width, height)` of the bound read framebuffer,
/// of `format` and `kind`, into `out`, packed row after row with
/// nothing between rows. `out` holds exactly those bytes.
///
/// # Safety
///
/// The context is current, and the framebuffer bound for reading is the
/// caller's, with the buffer to read selected. `out` holds at least
/// `width * height` pixels of `format` and `kind`: OpenGL writes the
/// rows through a pointer, past the end of a shorter slice.
pub unsafe fn read_rows(
    gl: &glow::Context,
    (x, y, width, height): (i32, i32, i32, i32),
    format: u32,
    kind: u32,
    out: &mut [u8],
) {
    // SAFETY: the caller's.
    unsafe {
        gl.pixel_store_i32(glow::PACK_ALIGNMENT, 1);
        let pixels = glow::PixelPackData::Slice(Some(out));
        gl.read_pixels(x, y, width, height, format, kind, pixels);
        gl.pixel_store_i32(glow::PACK_ALIGNMENT, 4);
    }
}

/// Drop the errors that `gl` has of the commands before, so that the next
/// one it gives is of the next command. A context that is lost has one each
/// time it is asked, so this stops after a few.
///
/// # Safety
///
/// The context is current.
pub unsafe fn drop_errors(gl: &glow::Context) {
    for _ in 0..8 {
        // SAFETY: the caller's.
        if unsafe { gl.get_error() } == glow::NO_ERROR {
            break;
        }
    }
}

/// A framebuffer with one texture attached, kept from one read to the
/// next: where a read resolves samples or picks one of each block
/// before it reads. It grows to the largest size asked for, so reads of
/// bands of any height share it.
pub struct Scratch {
    kind: Kind,
    made: Option<Made>,
}

#[derive(Clone, Copy)]
enum Kind {
    /// RGBA8, the colour attachment.
    Colour,
    /// DEPTH24_STENCIL8, the depth and stencil attachment.
    Depth,
}

struct Made {
    fbo: glow::Framebuffer,
    texture: glow::Texture,
    size: (i32, i32),
}

impl Scratch {
    /// A scratch for colour, RGBA8.
    pub const fn colour() -> Self {
        Scratch {
            kind: Kind::Colour,
            made: None,
        }
    }

    /// A scratch for depth and stencil, DEPTH24_STENCIL8.
    pub const fn depth() -> Self {
        Scratch {
            kind: Kind::Depth,
            made: None,
        }
    }

    /// The framebuffer, at least `size`, bound for drawing. None if
    /// OpenGL couldn't make it; the scratch is empty then.
    ///
    /// # Safety
    ///
    /// The context is current, and it is the one the scratch was used
    /// with before.
    pub unsafe fn bind(
        &mut self,
        gl: &glow::Context,
        (w, h): (i32, i32),
    ) -> Option<glow::Framebuffer> {
        let fits = self
            .made
            .as_ref()
            .is_some_and(|m| m.size.0 >= w && m.size.1 >= h);
        if !fits {
            let size = match &self.made {
                Some(m) => (m.size.0.max(w), m.size.1.max(h)),
                None => (w, h),
            };
            // SAFETY: the caller's.
            unsafe {
                self.delete(gl);
                self.made = Some(self.make(gl, size)?);
            }
        }
        let fbo = self.made.as_ref()?.fbo;
        // SAFETY: the caller's.
        unsafe { gl.bind_framebuffer(glow::DRAW_FRAMEBUFFER, Some(fbo)) };
        Some(fbo)
    }

    /// The texture `bind` last attached, for a shader to read. None while
    /// there is none.
    pub fn texture(&self) -> Option<glow::Texture> {
        Some(self.made.as_ref()?.texture)
    }

    /// Give the framebuffer and its texture back to OpenGL.
    ///
    /// # Safety
    ///
    /// As for `bind`.
    pub unsafe fn delete(&mut self, gl: &glow::Context) {
        if let Some(made) = self.made.take() {
            // SAFETY: the caller's; the objects are the scratch's own.
            unsafe {
                gl.delete_framebuffer(made.fbo);
                gl.delete_texture(made.texture);
            }
        }
    }

    /// # Safety
    ///
    /// As for `bind`.
    unsafe fn make(&self, gl: &glow::Context, (w, h): (i32, i32)) -> Option<Made> {
        let (internal, format, kind, attachment) = match self.kind {
            Kind::Colour => (
                glow::RGBA8,
                glow::RGBA,
                glow::UNSIGNED_BYTE,
                glow::COLOR_ATTACHMENT0,
            ),
            Kind::Depth => (
                glow::DEPTH24_STENCIL8,
                glow::DEPTH_STENCIL,
                glow::UNSIGNED_INT_24_8,
                glow::DEPTH_STENCIL_ATTACHMENT,
            ),
        };
        // SAFETY: the caller's.
        unsafe {
            let texture = gl.create_texture().ok()?;
            gl.bind_texture(glow::TEXTURE_2D, Some(texture));
            for name in [glow::TEXTURE_MIN_FILTER, glow::TEXTURE_MAG_FILTER] {
                gl.tex_parameter_i32(glow::TEXTURE_2D, name, glow::NEAREST as i32);
            }
            for name in [glow::TEXTURE_WRAP_S, glow::TEXTURE_WRAP_T] {
                gl.tex_parameter_i32(glow::TEXTURE_2D, name, glow::CLAMP_TO_EDGE as i32);
            }
            let none = glow::PixelUnpackData::Slice(None);
            gl.tex_image_2d(
                glow::TEXTURE_2D,
                0,
                internal as i32,
                w,
                h,
                0,
                format,
                kind,
                none,
            );
            let Ok(fbo) = gl.create_framebuffer() else {
                gl.delete_texture(texture);
                return None;
            };
            gl.bind_framebuffer(glow::DRAW_FRAMEBUFFER, Some(fbo));
            gl.framebuffer_texture_2d(
                glow::DRAW_FRAMEBUFFER,
                attachment,
                glow::TEXTURE_2D,
                Some(texture),
                0,
            );
            // Without memory for the texture a draw into it does nothing,
            // and a read would leave the caller with whatever bytes it
            // had. OpenGL before 4.1 misses a colour buffer beside the
            // depth, which a driver may copy depths without.
            let no_colour = [
                glow::FRAMEBUFFER_INCOMPLETE_DRAW_BUFFER,
                glow::FRAMEBUFFER_INCOMPLETE_READ_BUFFER,
            ];
            let status = gl.check_framebuffer_status(glow::DRAW_FRAMEBUFFER);
            let usable = status == glow::FRAMEBUFFER_COMPLETE
                || matches!(self.kind, Kind::Depth) && no_colour.contains(&status);
            if !usable {
                gl.delete_framebuffer(fbo);
                gl.delete_texture(texture);
                drop_errors(gl);
                return None;
            }
            // Unbound, as a texture made and deleted for each read left
            // its unit: later uploads to the unit can't reach it.
            gl.bind_texture(glow::TEXTURE_2D, None);
            Some(Made {
                fbo,
                texture,
                size: (w, h),
            })
        }
    }
}
