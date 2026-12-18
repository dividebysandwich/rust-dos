//! An upscaler's source-sized work, reused across overlays, captures and resizes.

use super::{Program, compile_sources};
use crate::video::shader::{self, Glsl, Upscaler, UpscalerDamage, UpscalerPass};
use glow::HasContext;

struct Target {
    texture: glow::Texture,
    framebuffer: glow::Framebuffer,
    size: (u32, u32),
}

impl Target {
    fn new(gl: &glow::Context) -> Result<Self, String> {
        // SAFETY: GlScreen owns the current context and these objects.
        unsafe {
            let texture = gl.create_texture()?;
            let framebuffer = match gl.create_framebuffer() {
                Ok(framebuffer) => framebuffer,
                Err(error) => {
                    gl.delete_texture(texture);
                    return Err(error);
                }
            };
            gl.active_texture(glow::TEXTURE0);
            gl.bind_texture(glow::TEXTURE_2D, Some(texture));
            for name in [glow::TEXTURE_MIN_FILTER, glow::TEXTURE_MAG_FILTER] {
                gl.tex_parameter_i32(glow::TEXTURE_2D, name, glow::NEAREST as i32);
            }
            for name in [glow::TEXTURE_WRAP_S, glow::TEXTURE_WRAP_T] {
                gl.tex_parameter_i32(glow::TEXTURE_2D, name, glow::CLAMP_TO_EDGE as i32);
            }
            gl.bind_framebuffer(glow::DRAW_FRAMEBUFFER, Some(framebuffer));
            gl.framebuffer_texture_2d(
                glow::DRAW_FRAMEBUFFER,
                glow::COLOR_ATTACHMENT0,
                glow::TEXTURE_2D,
                Some(texture),
                0,
            );
            Ok(Self {
                texture,
                framebuffer,
                size: (0, 0),
            })
        }
    }

    fn resize(&mut self, gl: &glow::Context, size: (u32, u32)) -> Result<(), String> {
        if self.size == size {
            return Ok(());
        }
        // SAFETY: sizes are checked against the context limit by draw.
        unsafe {
            gl.active_texture(glow::TEXTURE0);
            gl.bind_texture(glow::TEXTURE_2D, Some(self.texture));
            gl.tex_image_2d(
                glow::TEXTURE_2D,
                0,
                glow::RGBA8 as i32,
                size.0 as i32,
                size.1 as i32,
                0,
                glow::RGBA,
                glow::UNSIGNED_BYTE,
                glow::PixelUnpackData::Slice(None),
            );
            gl.bind_framebuffer(glow::DRAW_FRAMEBUFFER, Some(self.framebuffer));
            let complete =
                gl.check_framebuffer_status(glow::DRAW_FRAMEBUFFER) == glow::FRAMEBUFFER_COMPLETE;
            let error = gl.get_error();
            if !complete || error != glow::NO_ERROR {
                return Err("framebuffer allocation failed".into());
            }
        }
        self.size = size;
        Ok(())
    }

    fn destroy(self, gl: &glow::Context) {
        // SAFETY: GlScreen still owns the current context and these objects.
        unsafe {
            gl.delete_framebuffer(self.framebuffer);
            gl.delete_texture(self.texture);
        }
    }
}

pub(super) struct UpscalerGpu {
    corners: Option<Target>,
    scaled: Option<Target>,
    /// The 2x picture with the overlays on it, and its mipmap, for a CRT
    /// look to read.
    composed: Option<Target>,
    pub upscaler: Upscaler,
    /// xBRZ's pass over the corners between the pixels, which its 2x pass
    /// reads. 2xSaI has none.
    classify: Option<Program>,
    resolve: Program,
    display: Program,
    source_size: (u32, u32),
    source: Option<glow::Texture>,
    corners_valid: bool,
    scaled_valid: bool,
    corner_damage: UpscalerDamage,
    scaled_damage: UpscalerDamage,
    limit: u32,
    #[cfg(test)]
    pub draws: (usize, usize),
    #[cfg(test)]
    pub fail_composed: bool,
}

impl UpscalerGpu {
    pub fn new(gl: &glow::Context, glsl: Glsl, upscaler: Upscaler) -> Result<Self, String> {
        let mut programs = Vec::new();
        for pass in [UpscalerPass::Corners, UpscalerPass::Resolve, UpscalerPass::Display] {
            let Some(sources) = shader::upscaler_pass_sources(upscaler, pass, glsl) else {
                continue;
            };
            match compile_sources(gl, glsl, &format!("{} {pass:?}", upscaler.name()), sources) {
                Ok(program) => programs.push(program),
                Err(error) => {
                    for program in programs {
                        // SAFETY: these programs belong to the current context.
                        unsafe { gl.delete_program(program.program) };
                    }
                    return Err(error);
                }
            }
        }
        // SAFETY: GlScreen made this context current on this thread.
        let limit = unsafe {
            let mut viewport = [0; 2];
            gl.get_parameter_i32_slice(glow::MAX_VIEWPORT_DIMS, &mut viewport);
            gl.get_parameter_i32(glow::MAX_TEXTURE_SIZE)
                .min(viewport[0])
                .min(viewport[1])
        }
        .max(0) as u32;
        Ok(Self {
            display: programs.pop().unwrap(),
            resolve: programs.pop().unwrap(),
            classify: programs.pop(),
            upscaler,
            corners: None,
            scaled: None,
            composed: None,
            source_size: (0, 0),
            source: None,
            corners_valid: false,
            scaled_valid: false,
            corner_damage: UpscalerDamage::default(),
            scaled_damage: UpscalerDamage::default(),
            limit,
            #[cfg(test)]
            draws: (0, 0),
            #[cfg(test)]
            fail_composed: false,
        })
    }

    pub fn invalidate(&mut self) {
        self.corners_valid = false;
        self.scaled_valid = false;
        self.corner_damage.clear();
        self.scaled_damage.clear();
    }

    pub fn invalidate_regions(&mut self, damage: &UpscalerDamage, size: (u32, u32)) {
        for rect in damage.expanded(size) {
            if self.corners_valid {
                self.corner_damage.add(rect);
            }
            if self.scaled_valid {
                self.scaled_damage.add(rect);
            }
        }
    }

    pub fn supports(&self, size: (u32, u32)) -> bool {
        size.0 < self.limit && size.1 < self.limit
    }

    /// Whether the 2x picture of `size` native pixels fits a texture.
    pub fn holds_scaled(&self, size: (u32, u32)) -> bool {
        self.supports(size) && self.scaled_size(size).is_some()
    }

    fn scaled_size(&self, size: (u32, u32)) -> Option<(u32, u32)> {
        match (size.0.checked_mul(2), size.1.checked_mul(2)) {
            (Some(w), Some(h)) if w <= self.limit && h <= self.limit => Some((w, h)),
            _ => None,
        }
    }

    pub fn destroy(self, gl: &glow::Context) {
        for target in [self.corners, self.scaled, self.composed].into_iter().flatten() {
            target.destroy(gl);
        }
        for program in [self.resolve, self.display].into_iter().chain(self.classify) {
            // SAFETY: GlScreen still owns the current context and programs.
            unsafe { gl.delete_program(program.program) };
        }
    }

    pub fn draw(
        &mut self,
        gl: &glow::Context,
        source: glow::Texture,
        size: (u32, u32),
        rect: (i32, i32, u32, u32),
        overlay: Option<glow::Texture>,
    ) -> Result<(), String> {
        let cached = self.scaled_size(size).filter(|&(w, h)| rect.2 >= w && rect.3 >= h);
        self.prepare(gl, source, size, cached)?;
        // SAFETY: preparation validated these textures and restored the
        // caller's framebuffer and raster state before the final draw.
        unsafe {
            let (program, texture) = if cached.is_some() {
                (&self.display, self.scaled.as_ref().unwrap().texture)
            } else {
                (&self.resolve, source)
            };
            if cached.is_none() && let Some(corners) = &self.corners {
                gl.active_texture(glow::TEXTURE2);
                gl.bind_texture(glow::TEXTURE_2D, Some(corners.texture));
            }
            gl.viewport(rect.0, rect.1, rect.2 as i32, rect.3 as i32);
            show(gl, program, texture, size, overlay, false);
        }
        Ok(())
    }

    /// The picture at 2x with `overlay` on it, as a texture with a mipmap
    /// and its rows in the frame's order, for a CRT look to read. The
    /// caller checked `holds_scaled`.
    pub fn composed(
        &mut self,
        gl: &glow::Context,
        source: glow::Texture,
        size: (u32, u32),
        overlay: Option<glow::Texture>,
    ) -> Result<glow::Texture, String> {
        let scaled = self.scaled_size(size).ok_or("the 2x picture exceeds the context limit")?;
        self.prepare(gl, source, size, Some(scaled))?;
        #[cfg(test)]
        if self.fail_composed {
            return Err("injected 2x texture failure".into());
        }
        offscreen(gl, || {
            if self.composed.is_none() {
                self.composed = Some(Target::new(gl)?);
            }
            let target = self.composed.as_mut().unwrap();
            target.resize(gl, scaled)?;
            // SAFETY: all objects belong to the current context, whose VAO
            // the caller bound; `offscreen` restores the state.
            unsafe {
                gl.bind_framebuffer(glow::DRAW_FRAMEBUFFER, Some(target.framebuffer));
                gl.viewport(0, 0, scaled.0 as i32, scaled.1 as i32);
                let base = self.scaled.as_ref().unwrap().texture;
                show(gl, &self.display, base, size, overlay, true);
                gl.bind_texture(glow::TEXTURE_2D, Some(target.texture));
                // The filters a look's frame texture has (`set_filter`), so
                // that the look's glow samples this mipmap as it samples
                // the frame's. Mesa's llvmpipe gives other roundings when
                // the two filters differ, though the glow only minifies.
                let (mipmap, linear) = (glow::LINEAR_MIPMAP_LINEAR as i32, glow::LINEAR as i32);
                gl.tex_parameter_i32(glow::TEXTURE_2D, glow::TEXTURE_MIN_FILTER, mipmap);
                gl.tex_parameter_i32(glow::TEXTURE_2D, glow::TEXTURE_MAG_FILTER, linear);
                gl.generate_mipmap(glow::TEXTURE_2D);
            }
            Ok(target.texture)
        })
    }

    /// Bring the corners of `source`, and with `cached`, its size, the 2x
    /// picture up to date.
    fn prepare(
        &mut self,
        gl: &glow::Context,
        source: glow::Texture,
        size: (u32, u32),
        cached: Option<(u32, u32)>,
    ) -> Result<(), String> {
        let halo = (
            size.0.checked_add(1).ok_or("picture width overflow")?,
            size.1.checked_add(1).ok_or("picture height overflow")?,
        );
        if halo.0 > self.limit || halo.1 > self.limit {
            return Err("the corner texture exceeds the context limit".into());
        }
        let needs_prepare = self.source != Some(source)
            || self.source_size != size
            || !self.corners_valid
            || !self.corner_damage.rects().is_empty()
            || cached.is_some() && (!self.scaled_valid || !self.scaled_damage.rects().is_empty());
        if needs_prepare {
            // SAFETY: all objects belong to GlScreen's current context. The
            // caller bound its empty VAO; each target fits MAX_TEXTURE_SIZE.
            unsafe {
                offscreen(gl, || {
                    if self.source != Some(source) {
                        self.source = Some(source);
                        self.invalidate();
                    }
                    if self.source_size != size {
                        if let Some(old) = self.scaled.take() {
                            old.destroy(gl);
                        }
                        self.source_size = size;
                        self.invalidate();
                    }
                    if let Some(classify) = &self.classify {
                        if self.corners.is_none() {
                            self.corners = Some(Target::new(gl)?);
                        }
                        let corners = self.corners.as_mut().unwrap();
                        corners.resize(gl, halo)?;
                        if !self.corners_valid || !self.corner_damage.rects().is_empty() {
                            let damage = self.corners_valid.then_some(&self.corner_damage);
                            draw_regions(gl, classify, source, size, corners, damage, false);
                            #[cfg(test)]
                            {
                                self.draws.0 += 1;
                            }
                        }
                        gl.active_texture(glow::TEXTURE2);
                        gl.bind_texture(glow::TEXTURE_2D, Some(corners.texture));
                    }
                    self.corner_damage.clear();
                    self.corners_valid = true;
                    if let Some(scaled_size) = cached {
                        if self.scaled.is_none() {
                            self.scaled = Some(Target::new(gl)?);
                        }
                        let scaled = self.scaled.as_mut().unwrap();
                        scaled.resize(gl, scaled_size)?;
                        if !self.scaled_valid || !self.scaled_damage.rects().is_empty() {
                            let damage = self.scaled_valid.then_some(&self.scaled_damage);
                            draw_regions(gl, &self.resolve, source, size, scaled, damage, true);
                            self.scaled_damage.clear();
                            self.scaled_valid = true;
                            #[cfg(test)]
                            {
                                self.draws.1 += 1;
                            }
                        }
                    }
                    Ok(())
                })?;
            }
        }
        Ok(())
    }
}

/// Do `work`, which draws into framebuffers of its own, without the raster
/// state of the caller, and restore that and its framebuffer.
fn offscreen<T>(
    gl: &glow::Context,
    work: impl FnOnce() -> Result<T, String>,
) -> Result<T, String> {
    // SAFETY: GlScreen owns the current context.
    unsafe {
        let framebuffer = gl.get_parameter_framebuffer(glow::DRAW_FRAMEBUFFER_BINDING);
        let mut scissor = [0; 4];
        gl.get_parameter_i32_slice(glow::SCISSOR_BOX, &mut scissor);
        let states = [glow::BLEND, glow::DITHER, glow::SCISSOR_TEST]
            .map(|state| (state, gl.is_enabled(state)));
        for &(state, _) in &states {
            gl.disable(state);
        }
        let done = work();
        gl.bind_framebuffer(glow::DRAW_FRAMEBUFFER, framebuffer);
        gl.scissor(scissor[0], scissor[1], scissor[2], scissor[3]);
        for (state, enabled) in states {
            if enabled {
                gl.enable(state);
            }
        }
        gl.active_texture(glow::TEXTURE0);
        done
    }
}

/// Draw `texture` with the overlay into the framebuffer and viewport set,
/// with the frame's first row at the top, or as the first row of a texture
/// (`unflipped`).
fn show(
    gl: &glow::Context,
    program: &Program,
    texture: glow::Texture,
    size: (u32, u32),
    overlay: Option<glow::Texture>,
    unflipped: bool,
) {
    // SAFETY: the caller owns the context, VAO and textures.
    unsafe {
        gl.use_program(Some(program.program));
        gl.uniform_2_f32(program.source.as_ref(), size.0 as f32, size.1 as f32);
        gl.uniform_1_i32(program.unflipped.as_ref(), unflipped as i32);
        gl.uniform_1_i32(program.overlay_enabled.as_ref(), overlay.is_some() as i32);
        if let Some(overlay) = overlay {
            gl.active_texture(glow::TEXTURE1);
            gl.bind_texture(glow::TEXTURE_2D, Some(overlay));
        }
        gl.active_texture(glow::TEXTURE0);
        gl.bind_texture(glow::TEXTURE_2D, Some(texture));
        gl.draw_arrays(glow::TRIANGLES, 0, 3);
    }
}

fn draw_regions(
    gl: &glow::Context,
    program: &Program,
    source: glow::Texture,
    size: (u32, u32),
    target: &Target,
    damage: Option<&UpscalerDamage>,
    unflipped: bool,
) {
    // SAFETY: draw owns the current context and restores the scissor box
    // and enable state after both cached passes, including on failure.
    unsafe {
        if let Some(damage) = damage {
            gl.enable(glow::SCISSOR_TEST);
            for &[x, y, w, h] in damage.rects() {
                // Corner storage has an extra top/left kernel; the 2x
                // target stores four output pixels per source pixel.
                let rect = if unflipped {
                    [x * 2, y * 2, w * 2, h * 2]
                } else {
                    [x, y, w + 1, h + 1]
                };
                gl.scissor(
                    rect[0] as i32,
                    rect[1] as i32,
                    rect[2] as i32,
                    rect[3] as i32,
                );
                draw(gl, program, source, size, target, unflipped);
            }
            gl.disable(glow::SCISSOR_TEST);
        } else {
            draw(gl, program, source, size, target, unflipped);
        }
    }
}

fn draw(
    gl: &glow::Context,
    program: &Program,
    source: glow::Texture,
    size: (u32, u32),
    target: &Target,
    unflipped: bool,
) {
    // SAFETY: the caller owns the context, VAO, source and target. Their
    // dimensions were checked before allocating the target storage.
    unsafe {
        gl.bind_framebuffer(glow::DRAW_FRAMEBUFFER, Some(target.framebuffer));
        gl.viewport(0, 0, target.size.0 as i32, target.size.1 as i32);
        gl.use_program(Some(program.program));
        gl.uniform_2_f32(program.source.as_ref(), size.0 as f32, size.1 as f32);
        gl.uniform_1_i32(program.overlay_enabled.as_ref(), 0);
        gl.uniform_1_i32(program.unflipped.as_ref(), unflipped as i32);
        gl.active_texture(glow::TEXTURE0);
        gl.bind_texture(glow::TEXTURE_2D, Some(source));
        gl.draw_arrays(glow::TRIANGLES, 0, 3);
    }
}
