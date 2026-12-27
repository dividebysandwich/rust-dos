//! The picture drawn with OpenGL 3, as it is or through a CRT look.

#[cfg(test)]
#[path = "gl/present_tests.rs"]
mod present_tests;
mod upscaler;

use rust_dos::render::cards::CardsGl;
use rust_dos::render::compiler::Shared;
use rust_dos::render::context::{GlApi, GlContext, WindowGl};
use rust_dos::render::host::ToadForcePicture;
use rust_dos::voodoo::gl::TextureBarrier;
use std::rc::Rc;
use crate::config::Filter;
use crate::video::Frame;
use crate::video::mono::Monochrome;
use rust_dos::config_ui::Layer;
use crate::video::shader::{self, CrtSettings, Glsl, Shader, Upscaler};
use glow::HasContext;
use super::PresentRows;
use sdl3::VideoSubsystem;
use sdl3::video::gl_attr::GLAttr;
use sdl3::video::{GLContext, GLProfile, SwapInterval, Window};
use std::collections::HashMap;

/// The address of the OpenGL function `name` in the context current on
/// this thread, or null if it has none: the loader glow takes.
pub(crate) fn proc_address(name: &str) -> *const std::ffi::c_void {
    let Ok(name) = std::ffi::CString::new(name) else { return std::ptr::null() };
    // SAFETY: SDL only reads the name.
    unsafe { sdl3::sys::video::SDL_GL_GetProcAddress(name.as_ptr()) }
        .map_or(std::ptr::null(), |f| f as *const _)
}

/// Ask SDL for `context` with the next one it makes.
fn ask_for(attr: &GLAttr, context: GlContext) {
    let (major, minor) = context.version();
    attr.set_context_profile(match context {
        GlContext::Core32 => GLProfile::Core,
        GlContext::Compatibility30 => GLProfile::Compatibility,
        GlContext::Es30 => GLProfile::GLES,
    });
    attr.set_context_version(major as u8, minor as u8);
    if context == GlContext::Core32 && cfg!(target_os = "macos") {
        attr.set_context_flags().forward_compatible().set();
    } else {
        attr.set_context_flags().set();
    }
}

/// A context and the window it draws with, or null, for the thread
/// that makes it current.
struct ForThread {
    window: *mut sdl3::sys::video::SDL_Window,
    context: sdl3::sys::video::SDL_GLContext,
}

// SAFETY: SDL makes a context current on any one thread at a time, and
// both outlive the thread (`compiler::Shared::keep`).
unsafe impl Send for ForThread {}

impl ForThread {
    /// Make the context current on this thread, or say why not.
    fn enter(&self) -> Result<(), String> {
        // SAFETY: both are alive (above), and the context is current on
        // no other thread.
        if unsafe { sdl3::sys::video::SDL_GL_MakeCurrent(self.window, self.context) } {
            Ok(())
        } else {
            Err(sdl3::get_error().to_string())
        }
    }

    fn leave(&self) {
        // SAFETY: as in `enter`. Without a context, SDL lets go of the
        // thread's.
        unsafe { sdl3::sys::video::SDL_GL_MakeCurrent(self.window, std::ptr::null_mut()) };
    }
}

/// Why there is no OpenGL 3 to draw with, and the window if one was made
/// for it, which SDL's renderer can take instead.
pub struct NoGl {
    pub window: Option<Window>,
    pub reason: String,
}

/// A linked look and where its uniforms are.
struct Program {
    program: glow::Program,
    source: Option<glow::UniformLocation>,
    output: Option<glow::UniformLocation>,
    mask: Option<glow::UniformLocation>,
    curvature: Option<glow::UniformLocation>,
    glow: Option<glow::UniformLocation>,
    line: Option<glow::UniformLocation>,
    overlay_enabled: Option<glow::UniformLocation>,
    unflipped: Option<glow::UniformLocation>,
    sharp: Option<glow::UniformLocation>,
}

// Every `unsafe` below is a call into OpenGL, whose context `open` makes
// current on this thread and which stays current for the life of the
// `GlScreen`: nothing else in the program makes one.
pub struct GlScreen {
    // Dropped in this order: the functions, the context, then the window.
    // The 3dfx card shares the functions and its renderer (`SharedGl`)
    // until this ends, which ends the renderer.
    gl: Rc<glow::Context>,
    /// The 3D cards drawn on the window's context, as the libretro core
    /// draws them (`rust_dos::render::cards`). Before the context, which
    /// their renderers need to end.
    cards: CardsGl,
    _context: GLContext,
    window: Window,
    glsl: Glsl,
    /// The OpenGL the window got.
    got: WindowGl,
    /// Empty: the vertex shader makes its triangle from the vertex number.
    vao: glow::VertexArray,
    texture: glow::Texture,
    /// The texture's size; nothing before the first frame.
    texture_size: (u32, u32),
    /// Composed frame pixels per uploaded texel.
    texture_scale: u32,
    /// Subsampled rows when a doubled VGA picture is shown at half size.
    rgba: Vec<u8>,
    /// Composed pixels that differ from the native xBRZ base.
    upscaler_overlay: Option<glow::Texture>,
    upscaler_overlay_size: Option<(u32, u32)>,
    upscaler_overlay_uploaded_revision: Option<u32>,
    upscaler_overlay_visible: bool,
    upscaler_input: shader::UpscalerInput,
    upscaler_uploaded_revision: Option<u32>,
    upscaler_gpu: Option<Result<upscaler::UpscalerGpu, String>>,
    #[cfg(test)]
    fail_overlay_upload: bool,
    /// The looks compiled so far, or why one doesn't compile.
    programs: HashMap<Shader, Result<Program, String>>,
    /// The CRT looks that read an upscaler's 2x picture.
    upscaled_looks: HashMap<Shader, Program>,
    /// The same for the upscalers, drawn in one pass without a look where
    /// `upscaler_gpu` can't draw.
    upscalers: HashMap<Upscaler, Result<Program, String>>,
    /// The look drawn with: the one chosen, or none if it doesn't compile.
    active: Shader,
    /// What scales the native picture 2x before the look, or none if it
    /// doesn't compile.
    upscaler: Upscaler,
    /// 1 for a colour tube's mask in front of the CRT looks, 0 for a
    /// monochrome tube's none (`u_mask`).
    mask: f32,
    /// The CRT look's own settings.
    crt: CrtSettings,
    /// Whether the CRT look's lines follow the 3dfx card's scale, or stay
    /// at the card's own size.
    scale_lines: bool,
    /// The scaling filter without a look.
    filter: Filter,
    renderer: String,
    /// What screenshots and recordings of the look are drawn with, made
    /// the first time one is (`capture`).
    capture: Option<Capture>,
    /// The texture of the layer over the picture (a manual's page), made
    /// the first time there is one, and the layer in it.
    layer: Option<glow::Texture>,
    layer_generation: Option<u64>,
    /// The 3D scene the picture is shown in, with `[vr]`.
    #[cfg(feature = "vr")]
    stage: Option<Box<super::stage::Stage>>,
    /// The look drawn without the tube's curve: the scene's screen has
    /// its own shape.
    flat: bool,
}

/// The scene goes first: the headset's thread draws with a context of the
/// window's.
#[cfg(feature = "vr")]
impl Drop for GlScreen {
    fn drop(&mut self) {
        drop(self.stage.take());
    }
}

/// A picture to draw through the look away from the window, and the
/// framebuffer it is drawn into and read back from.
struct Capture {
    source: glow::Texture,
    target: glow::Texture,
    framebuffer: glow::Framebuffer,
    /// The target's size; nothing before the first capture.
    size: (u32, u32),
    /// The pixels read back, four bytes a pixel, bottom row first.
    rgba: Vec<u8>,
}

impl GlScreen {
    /// Make a window of `size` with an OpenGL 3 context, trying the
    /// contexts `api` gives in turn (`GlApi::attempts`): 3.2 core, which
    /// is what macOS has, 3.0 or later with the older functions, and
    /// OpenGL ES 3.0, which the GPU drivers of ARM handhelds are built
    /// for. A `hidden` window isn't shown, and its context draws all the
    /// same.
    pub fn open(
        video: &VideoSubsystem,
        title: &str,
        (width, height): (u32, u32),
        hidden: bool,
        api: GlApi,
    ) -> Result<Self, NoGl> {
        let no_gl = |window, reason: String| NoGl { window, reason };
        // It has no OpenGL, and SDL would refuse the window.
        if video.current_video_driver() == "dummy" {
            return Err(no_gl(None, "the dummy video driver".to_string()));
        }
        let attr = video.gl_attr();
        attr.set_double_buffer(true);
        attr.set_depth_size(0);
        // SDL3 asks for an alpha channel unless told not to: the shaders'
        // alpha would show through the window, and in its pixels read back.
        attr.set_alpha_size(0);
        let mut builder = video.window(title, width, height);
        builder.position_centered().opengl().high_pixel_density();
        if hidden {
            builder.hidden();
        }
        // SDL can settle the window's OpenGL when it makes the window, from
        // the profile asked for then: EGL picks the library and a config
        // that draws only desktop OpenGL or only OpenGL ES, and X11 picks
        // GLX or EGL. So the window is made for the first context, and
        // made again where an attempt turns from desktop OpenGL to OpenGL
        // ES or back. The old window goes first: SDL keeps its library
        // loaded while a window of it is open. A window that can't be
        // made for one API is a failed attempt, and the next is tried.
        let mut window: Option<(Window, bool)> = None;
        let mut failed = Vec::new();
        let mut made = None;
        for &asked in api.attempts() {
            ask_for(&attr, asked);
            if window.as_ref().is_none_or(|&(_, es)| es != asked.is_es()) {
                window = None;
                match builder.build() {
                    Ok(built) => window = Some((built, asked.is_es())),
                    Err(e) => {
                        failed.push(format!("{}: {}", asked.describe(), e));
                        continue;
                    }
                }
            }
            let Some((built, _)) = &window else { continue };
            match built.gl_create_context() {
                Ok(context) => {
                    made = Some((asked, context));
                    break;
                }
                Err(e) => failed.push(format!("{}: {}", asked.describe(), e)),
            }
        }
        let window = window.map(|(window, _)| window);
        let (window, (asked, context)) = match (window, made) {
            (Some(window), Some(made)) => (window, made),
            // Without a context, the window that is left (if any) goes to
            // SDL's renderer.
            (window, _) => return Err(no_gl(window, failed.join("; "))),
        };
        // SAFETY: the context just made is current.
        let gl = unsafe { glow::Context::from_loader_function(proc_address) };
        let version = gl.version();
        let Some(glsl) = Glsl::for_gl(version.major, version.minor, version.is_embedded) else {
            let es = if version.is_embedded { " ES" } else { "" };
            let reason =
                format!("OpenGL{es} {}.{} is older than 3.0", version.major, version.minor);
            return Err(no_gl(Some(window), reason));
        };
        let got = WindowGl {
            context: asked,
            major: version.major,
            minor: version.minor,
        };
        // SAFETY: the context is current, and SDL looks up its functions.
        let texture_barrier = unsafe { TextureBarrier::load(&gl, proc_address) };
        // The emulator paces its frames itself, as with SDL's renderer.
        let _ = video.gl_set_swap_interval(SwapInterval::Immediate);

        // SAFETY: see `GlScreen`.
        let objects = unsafe {
            gl.create_vertex_array().and_then(|vao| {
                let texture = gl.create_texture()?;
                gl.bind_texture(glow::TEXTURE_2D, Some(texture));
                gl.tex_parameter_i32(glow::TEXTURE_2D, glow::TEXTURE_WRAP_S, glow::CLAMP_TO_EDGE as i32);
                gl.tex_parameter_i32(glow::TEXTURE_2D, glow::TEXTURE_WRAP_T, glow::CLAMP_TO_EDGE as i32);
                // Frame rows are packed, four bytes a pixel.
                gl.pixel_store_i32(glow::UNPACK_ALIGNMENT, 4);
                Ok((vao, texture))
            })
        };
        let (vao, texture) = match objects {
            Ok(objects) => objects,
            Err(e) => return Err(no_gl(Some(window), e)),
        };
        // Every picture needs the plain look, if only as the fallback.
        let plain = match compile(&gl, glsl, Shader::None) {
            Ok(plain) => plain,
            Err(e) => return Err(no_gl(Some(window), e)),
        };
        // The vendor too: on a laptop with two graphics chips it says
        // which one the driver gave the program.
        // SAFETY: see `GlScreen`.
        let (version_name, device_name, vendor) = unsafe {
            (
                gl.get_parameter_string(glow::VERSION),
                gl.get_parameter_string(glow::RENDERER),
                gl.get_parameter_string(glow::VENDOR),
            )
        };
        // The API and version first, then the driver's own words for its
        // version, which on OpenGL ES start with "OpenGL ES".
        let renderer = format!(
            "{}, {} on {} ({}), {:?}",
            got.describe(),
            version_name,
            device_name,
            vendor,
            glsl
        );
        let gl = Rc::new(gl);
        Ok(Self {
            cards: CardsGl::new(Rc::clone(&gl), glsl, &renderer, texture_barrier),
            gl,
            _context: context,
            window,
            glsl,
            got,
            vao,
            texture,
            texture_size: (0, 0),
            texture_scale: 1,
            rgba: Vec::new(),
            upscaler_overlay: None,
            upscaler_overlay_size: None,
            upscaler_overlay_uploaded_revision: None,
            upscaler_overlay_visible: false,
            upscaler_input: shader::UpscalerInput::default(),
            upscaler_uploaded_revision: None,
            upscaler_gpu: None,
            #[cfg(test)]
            fail_overlay_upload: false,
            programs: HashMap::from([(Shader::None, Ok(plain))]),
            upscaled_looks: HashMap::new(),
            upscalers: HashMap::new(),
            active: Shader::None,
            upscaler: Upscaler::None,
            mask: 1.0,
            crt: CrtSettings::default(),
            scale_lines: true,
            filter: Filter::Sharp,
            renderer,
            capture: None,
            layer: None,
            layer_generation: None,
            #[cfg(feature = "vr")]
            stage: None,
            flat: false,
        })
    }

    /// What draws the picture, for the log.
    pub fn renderer(&self) -> &str {
        &self.renderer
    }

    /// The OpenGL the window got.
    pub fn context(&self) -> WindowGl {
        self.got
    }

    pub fn window(&self) -> &Window {
        &self.window
    }

    pub fn window_mut(&mut self) -> &mut Window {
        &mut self.window
    }

    /// The look the picture is drawn with.
    pub fn active(&self) -> Shader {
        self.active
    }

    /// What scales the native picture 2x first.
    pub fn upscaler(&self) -> Upscaler {
        self.upscaler
    }

    /// Draw with `upscaler` and `shader`, and without either scale the
    /// picture with `filter`. One that doesn't compile is left out.
    pub fn select(
        &mut self,
        upscaler: Upscaler,
        shader: Shader,
        filter: Filter,
    ) -> Result<(), String> {
        let (gl, glsl) = (&self.gl, self.glsl);
        let mut upscales = Ok(());
        if let Some(sources) = shader::upscaler_sources(upscaler, glsl) {
            let compiled = self
                .upscalers
                .entry(upscaler)
                .or_insert_with(|| compile_sources(gl, glsl, upscaler.name(), sources));
            if let Err(e) = compiled {
                let name = upscaler.describe();
                upscales = Err(format!("The {name} upscaler doesn't work here: {e}"));
            }
        }
        let upscaler = if upscales.is_ok() { upscaler } else { Upscaler::None };
        // The textures and passes of another upscaler make way.
        let other = match &self.upscaler_gpu {
            Some(Ok(cache)) => cache.upscaler != upscaler,
            _ => self.upscaler != upscaler,
        };
        if upscaler != Upscaler::None && (other || self.upscaler_gpu.is_none()) {
            if let Some(Ok(old)) = self.upscaler_gpu.take() {
                old.destroy(gl);
            }
            let cache = upscaler::UpscalerGpu::new(gl, glsl, upscaler);
            if let Err(error) = &cache {
                let name = upscaler.describe();
                eprintln!("[DISPLAY] {name} cache unavailable: {error}; using the direct shader");
            }
            self.upscaler_gpu = Some(cache);
        }
        let compiled = self.programs.entry(shader).or_insert_with(|| compile(gl, glsl, shader));
        let result = match compiled {
            Ok(_) => Ok(()),
            Err(e) => Err(format!("The {} shader doesn't work here: {}", shader.describe(), e)),
        };
        let active = if result.is_ok() { shader } else { Shader::None };
        if (upscaler, active) != (self.upscaler, self.active) {
            self.upscaler_input.invalidate();
        }
        self.upscaler = upscaler;
        self.active = active;
        self.filter = filter;
        let mipmaps = shader::needs_mipmaps(self.active);
        // SAFETY: see `GlScreen`.
        unsafe {
            gl.bind_texture(glow::TEXTURE_2D, Some(self.texture));
            self.set_filter();
            // Without its mipmap the texture would read as black.
            if mipmaps && self.texture_size != (0, 0) {
                self.gl.generate_mipmap(glow::TEXTURE_2D);
            }
        }
        self.compile_upscaled_look();
        upscales.and(result)
    }

    /// Have the program of the look that reads the upscaler's picture. A
    /// look whose program doesn't compile goes on without the upscaler.
    fn compile_upscaled_look(&mut self) {
        let look = self.active;
        if !matches!(self.upscaler_gpu, Some(Ok(_)))
            || self.upscaler == Upscaler::None
            || self.upscaled_looks.contains_key(&look)
        {
            return;
        }
        let Some(sources) = shader::upscaled_look_sources(look, self.glsl) else { return };
        match compile_sources(&self.gl, self.glsl, look.name(), sources) {
            Ok(program) => drop(self.upscaled_looks.insert(look, program)),
            Err(error) => self.upscaler_failed(error, "drawing without the upscaler"),
        }
    }

    /// Whether a picture of `native` pixels goes through the upscaler. A
    /// CRT look reads the upscaler's 2x picture from a texture, and without
    /// one that can hold it draws the frame as it is.
    fn upscales(&self, native: (u32, u32)) -> bool {
        self.upscaler != Upscaler::None
            && (self.active == Shader::None
                || matches!(&self.upscaler_gpu, Some(Ok(cache)) if cache.holds_scaled(native)))
    }

    /// Scale the bound texture as the look and the filter want. The plain
    /// look reads it linearly for `sharp` and `linear`: `filter=sharp`
    /// moves where it samples (`u_sharp`), so that a texel's edge is
    /// blended only where a screen pixel crosses it. `hard` reads the
    /// nearest texel. xBRZ reads texels with `texelFetch`, which no filter
    /// changes.
    fn set_filter(&self) {
        let (min, mag) = match self.filter {
            _ if shader::needs_mipmaps(self.active) => (glow::LINEAR_MIPMAP_LINEAR, glow::LINEAR),
            Filter::Hard => (glow::NEAREST, glow::NEAREST),
            Filter::Sharp | Filter::Linear => (glow::LINEAR, glow::LINEAR),
        };
        // SAFETY: see `GlScreen`.
        unsafe {
            self.gl.tex_parameter_i32(glow::TEXTURE_2D, glow::TEXTURE_MIN_FILTER, min as i32);
            self.gl.tex_parameter_i32(glow::TEXTURE_2D, glow::TEXTURE_MAG_FILTER, mag as i32);
        }
    }

    /// Whether the CRT looks put a colour tube's mask in front of the
    /// picture, or show a monochrome tube, whose phosphor is one colour.
    pub fn set_color_mask(&mut self, on: bool) {
        self.mask = if on { 1.0 } else { 0.0 };
    }

    /// Show the CRT look with `crt`.
    pub fn set_crt(&mut self, crt: CrtSettings) {
        self.crt = crt;
    }

    /// Whether the CRT look's lines follow the 3dfx card's scale.
    pub fn set_scale_lines(&mut self, on: bool) {
        self.scale_lines = on;
    }

    /// Prepare the same native input for the window and shader captures.
    fn prepare_upscaler(
        &mut self,
        screen: &Frame,
        base: Option<&Frame>,
        rows: PresentRows,
        mono: Monochrome,
    ) -> Result<bool, String> {
        let mut prepared = std::mem::take(&mut self.upscaler_input);
        let (visible, changed, _) = if let Some(candidates) = rows.candidates {
            prepared.prepare_rows(screen, base, mono, candidates.clone(), candidates)
        } else {
            prepared.prepare(screen, base, mono, rows.changed)
        };
        let scale = if base.unwrap_or(screen).doubled { 2 } else { 1 };
        let source_changed = self.upscaler_uploaded_revision != Some(prepared.source_revision());
        if source_changed {
            let sequential = self
                .upscaler_uploaded_revision
                .is_some_and(|revision| revision.wrapping_add(1) == prepared.source_revision())
                && self.texture_size == (prepared.source.width, prepared.source.height);
            let rows = if sequential {
                prepared.source_rows()
            } else {
                0..prepared.source.height as usize
            };
            let partial = sequential
                && prepared.source_damage().rects()
                    != [[0, 0, prepared.source.width, prepared.source.height]];
            if partial {
                self.upload_upscaler_regions(&prepared);
            } else {
                self.upload(&prepared.source, rows, None);
            }
            self.upscaler_uploaded_revision = Some(prepared.source_revision());
        }
        self.texture_scale = scale as u32;
        self.upscaler_input = prepared;
        // Exercise fallback after the source texture has been replaced.
        #[cfg(test)]
        if std::mem::take(&mut self.fail_overlay_upload) {
            return Err("injected overlay allocation failure".into());
        }
        let revision = self.upscaler_input.overlay_revision();
        let overlay_changed = visible
            && (self.upscaler_overlay_uploaded_revision != Some(revision)
                || self.upscaler_overlay_size != Some((screen.width, screen.height)));
        if overlay_changed {
            let texture = match self.upscaler_overlay {
                Some(texture) => texture,
                None => {
                    // SAFETY: this screen owns the current context.
                    let texture = unsafe { self.gl.create_texture()? };
                    self.upscaler_overlay = Some(texture);
                    texture
                }
            };
            let gl = &self.gl;
            // SAFETY: this screen owns the current context and texture.
            unsafe {
                gl.active_texture(glow::TEXTURE1);
                gl.bind_texture(glow::TEXTURE_2D, Some(texture));
                gl.tex_parameter_i32(
                    glow::TEXTURE_2D,
                    glow::TEXTURE_MIN_FILTER,
                    glow::NEAREST as i32,
                );
                gl.tex_parameter_i32(
                    glow::TEXTURE_2D,
                    glow::TEXTURE_MAG_FILTER,
                    glow::NEAREST as i32,
                );
                if self.upscaler_overlay_size == Some((screen.width, screen.height)) {
                    // Missed revisions may change rows outside the latest
                    // band, so recover with a complete upload.
                    let rows = if self
                        .upscaler_overlay_uploaded_revision
                        .is_some_and(|old| old.wrapping_add(1) == revision)
                    {
                        self.upscaler_input.overlay_rows()
                    } else {
                        0..screen.height as usize
                    };
                    let row_bytes = screen.width as usize * 4;
                    let pixels =
                        &self.upscaler_input.overlay.rgba[rows.start * row_bytes..rows.end * row_bytes];
                    gl.tex_sub_image_2d(
                        glow::TEXTURE_2D,
                        0,
                        0,
                        rows.start as i32,
                        screen.width as i32,
                        rows.len() as i32,
                        glow::RGBA,
                        glow::UNSIGNED_BYTE,
                        glow::PixelUnpackData::Slice(Some(pixels)),
                    );
                } else {
                    gl.tex_image_2d(
                        glow::TEXTURE_2D, 0, glow::RGBA8 as i32, screen.width as i32,
                        screen.height as i32, 0, glow::RGBA, glow::UNSIGNED_BYTE,
                        glow::PixelUnpackData::Slice(Some(&self.upscaler_input.overlay.rgba)),
                    );
                    self.upscaler_overlay_size = Some((screen.width, screen.height));
                }
                gl.active_texture(glow::TEXTURE0);
            }
            self.upscaler_overlay_uploaded_revision = Some(revision);
        }
        self.upscaler_overlay_visible = visible;
        Ok(changed || source_changed || overlay_changed)
    }

    /// Show the frame, using a clean base for the upscaler when one is
    /// available. Without a base, it filters the already composed and
    /// tinted frame.
    pub fn present(
        &mut self,
        frame: &Frame,
        base: Option<&Frame>,
        rows: impl Into<PresentRows>,
        display: (u32, u32),
        layer: Option<&Layer>,
        mono: Monochrome,
    ) -> Result<(), String> {
        let rows = rows.into();
        let upscales = self.upscales(native_size(base.unwrap_or(frame)));
        if upscales {
            let damaged = !rows.changed.is_empty();
            let changed = self.prepare_upscaler(frame, base, rows.clone(), mono)?;
            if !changed && !damaged {
                self.upscaler_overlay_visible = false;
                #[cfg(feature = "vr")]
                self.render_stage();
                return Ok(());
            }
        } else {
            self.upscaler_input.invalidate();
            // The texture may hold the upscaler's native pixels.
            let native = self.upscaler_uploaded_revision.is_some();
            let rows = if native { 0..frame.height as usize } else { rows.changed };
            self.texture_scale = self.upload(frame, rows, layer);
        }
        self.draw(self.texture, self.texture_size, display, layer, 1.0);
        if upscales && !self.upscales(native_size(base.unwrap_or(frame))) {
            // The upscaler's textures failed under a CRT look, which drew
            // the native pixels without what is over them.
            self.upscaler_input.invalidate();
            self.texture_scale = self.upload(frame, 0..frame.height as usize, layer);
            self.draw(self.texture, self.texture_size, display, layer, 1.0);
        }
        self.upscaler_overlay_visible = false;
        Ok(())
    }

    fn upload_upscaler_regions(&mut self, prepared: &shader::UpscalerInput) {
        let gl = &self.gl;
        let source = &prepared.source;
        // SAFETY: this screen owns the context and source texture. Each
        // rectangle lies within the prepared source; reset unpack stride
        // before another uploader uses this context.
        unsafe {
            gl.bind_texture(glow::TEXTURE_2D, Some(self.texture));
            gl.pixel_store_i32(glow::UNPACK_ROW_LENGTH, source.width as i32);
            for &[x, y, w, h] in prepared.source_damage().rects() {
                let start = ((y * source.width + x) * 4) as usize;
                gl.tex_sub_image_2d(
                    glow::TEXTURE_2D,
                    0,
                    x as i32,
                    y as i32,
                    w as i32,
                    h as i32,
                    glow::RGBA,
                    glow::UNSIGNED_BYTE,
                    glow::PixelUnpackData::Slice(Some(&source.rgba[start..])),
                );
            }
            gl.pixel_store_i32(glow::UNPACK_ROW_LENGTH, 0);
        }
        if let Some(Ok(cache)) = &mut self.upscaler_gpu {
            cache.invalidate_regions(prepared.source_damage(), (source.width, source.height));
        }
    }

    fn upload(
        &mut self,
        frame: &Frame,
        rows: std::ops::Range<usize>,
        layer: Option<&Layer>,
    ) -> u32 {
        let gl = &self.gl;
        // Sharp and hard scaling draw a doubled picture from its native
        // pixels as they would the doubled ones, with a quarter of the
        // upload bytes: each native pixel covers twice the screen pixels.
        // xBRZ recovers native pixels during preparation.
        let half = frame.doubled
            && layer.is_none()
            && self.upscaler == Upscaler::None
            && self.active == Shader::None
            && matches!(self.filter, Filter::Sharp | Filter::Hard);
        let (scale, rows) = if half { (2, rows.start / 2..rows.end.div_ceil(2)) } else { (1, rows) };
        let size = (frame.width / scale, frame.height / scale);
        let (width, height) = (size.0 as i32, size.1 as i32);
        let rows = if size != self.texture_size { 0..size.1 as usize } else { rows };
        if !rows.is_empty() || size != self.texture_size {
            self.upscaler_uploaded_revision = None;
            if let Some(Ok(cache)) = &mut self.upscaler_gpu {
                cache.invalidate();
            }
        }
        let row_bytes = frame.width as usize * 4;
        let pixels = if half {
            let w = size.0 as usize;
            self.rgba.resize(rows.len() * w * 4, 0);
            for (y, out) in rows.clone().zip(self.rgba.chunks_exact_mut(w * 4)) {
                let src = frame.rgba[2 * y * row_bytes..(2 * y + 1) * row_bytes]
                    .as_chunks::<8>().0;
                for (rgba, pair) in out.as_chunks_mut::<4>().0.iter_mut().zip(src) {
                    rgba.copy_from_slice(&pair[..4]);
                }
            }
            &self.rgba[..]
        } else {
            &frame.rgba[rows.start * row_bytes..rows.end * row_bytes]
        };
        // SAFETY: see `GlScreen`.
        unsafe {
            gl.bind_texture(glow::TEXTURE_2D, Some(self.texture));
            if size != self.texture_size {
                let none = glow::PixelUnpackData::Slice(None);
                gl.tex_image_2d(
                    glow::TEXTURE_2D,
                    0,
                    glow::RGBA8 as i32,
                    width,
                    height,
                    0,
                    glow::RGBA,
                    glow::UNSIGNED_BYTE,
                    none,
                );
                self.texture_size = size;
            }
            let pixels = glow::PixelUnpackData::Slice(Some(pixels));
            let (y, h) = (rows.start as i32, (rows.end - rows.start) as i32);
            gl.tex_sub_image_2d(glow::TEXTURE_2D, 0, 0, y, width, h, glow::RGBA, glow::UNSIGNED_BYTE, pixels);
            if shader::needs_mipmaps(self.active) {
                gl.generate_mipmap(glow::TEXTURE_2D);
            }
        }
        scale
    }

    /// A context for a thread that compiles shaders, whose objects are
    /// the window's context's too. The window's is current after it.
    pub fn share(&self) -> Result<Shared, String> {
        let video = self.window.subsystem();
        let attr = video.gl_attr();
        let window_current = || {
            let current = self.window.gl_make_current(&self._context);
            current.map_err(|e| e.to_string())
        };
        let make = |window: &Window| {
            window_current()?;
            ask_for(&attr, self.got.context);
            attr.set_share_with_current_context(true);
            let context = window.gl_create_context().map_err(|e| e.to_string());
            attr.set_share_with_current_context(false);
            context
        };
        let driver = video.current_video_driver();
        let made = (|| -> Result<_, String> {
            // EGL draws without a window. WGL and GLX take a hidden one
            // with the window's pixel format, and so does EGL under
            // Wayland: there SDL makes no context current without a
            // window, and still says that it did.
            if !driver.eq_ignore_ascii_case("wayland") {
                let context = make(&self.window)?;
                let alone = ForThread {
                    window: std::ptr::null_mut(),
                    // SAFETY: the context is alive while `ForThread` is
                    // used.
                    context: unsafe { context.raw() },
                };
                if alone.enter().is_ok() {
                    return Ok((alone, context, None));
                }
            }
            // Without a desktop, SDL shows every window: a second one
            // would take the display's mode and the keyboard.
            if driver.eq_ignore_ascii_case("kmsdrm") {
                return Err("the driver needs a second window".to_string());
            }
            let mut builder = video.window("Rust-DOS shaders", 64, 64);
            let hidden = builder.opengl().hidden().build();
            let hidden = hidden.map_err(|e| e.to_string())?;
            let context = make(&hidden)?;
            let both = ForThread {
                window: hidden.raw(),
                // SAFETY: as above.
                context: unsafe { context.raw() },
            };
            Ok((both, context, Some(hidden)))
        })();
        if made.is_err() {
            // WGL makes a context of its own current on the way to a new
            // one, and leaves none where that fails. SDL doesn't know, and
            // wouldn't make the window's current again unless it is told
            // to let go first.
            // SAFETY: the window is alive.
            unsafe {
                sdl3::sys::video::SDL_GL_MakeCurrent(self.window.raw(), std::ptr::null_mut());
            }
        }
        window_current()?;
        let (raw, context, window) = made?;
        let raw = std::sync::Arc::new(std::sync::Mutex::new(raw));
        let left = std::sync::Arc::clone(&raw);
        Ok(Shared {
            enter: Box::new(move || {
                raw.lock().map_err(|e| e.to_string())?.enter()?;
                // SAFETY: the context just made current on this thread.
                Ok(unsafe { glow::Context::from_loader_function(proc_address) })
            }),
            leave: Box::new(move || {
                if let Ok(raw) = left.lock() {
                    raw.leave();
                }
            }),
            // The context goes before its window.
            keep: Box::new((context, window)),
        })
    }

    /// The 3D cards on the window's context (`rust_dos::render::cards`).
    pub fn cards(&mut self) -> &mut CardsGl {
        &mut self.cards
    }

    /// The 3dfx card's picture as OpenGL last composed it, read back at
    /// the card's resolution (`CardsGl::voodoo_picture`).
    pub fn voodoo_picture(&mut self) -> Option<Frame> {
        self.cards.voodoo_picture()
    }

    /// Show the card's picture (`CardsGl::composite`): the ToadForce's
    /// `toadforce`, from the host renderer's copy, or else the 3dfx
    /// card's, with what `screen` has over `base` (the settings window,
    /// messages) in the rows of `over` on it, letterboxed at `display`
    /// proportions. False if there is none to show.
    pub fn present_card(
        &mut self,
        screen: &Frame,
        base: &Frame,
        toadforce: Option<&ToadForcePicture>,
        over: std::ops::Range<usize>,
        display: (u32, u32),
    ) -> bool {
        let Some((texture, size, scale)) = self.cards.composite(screen, base, toadforce, over)
        else {
            return false;
        };
        self.upscaler_input.invalidate();
        let line = shader::line_scale(self.scale_lines.then_some(scale));
        // SAFETY: see `GlScreen`.
        unsafe {
            self.gl.bind_texture(glow::TEXTURE_2D, Some(texture));
            self.set_filter();
            if shader::needs_mipmaps(self.active) {
                self.gl.generate_mipmap(glow::TEXTURE_2D);
            }
        }
        self.draw(texture, size, display, None, line);
        true
    }

    /// Draw `texture`, a picture of `size` pixels, into the window with the
    /// look, letterboxed at `display` proportions, and show it. With the 3D
    /// scene, it goes on the scene's screen instead. `line` is the texels a
    /// CRT line spans (`u_line`).
    fn draw(&mut self, texture: glow::Texture, size: (u32, u32), display: (u32, u32), layer: Option<&Layer>, line: f32) {
        #[cfg(feature = "vr")]
        if let Some(stage) = &mut self.stage {
            let target = stage.screen_size(display);
            if stage.begin_screen(&self.gl, target) {
                self.flat = true;
                self.compose(texture, size, display, layer, target, line);
                self.flat = false;
                if let Some(stage) = &mut self.stage {
                    stage.end_screen(&self.gl);
                }
            }
            // SAFETY: see `GlScreen`.
            unsafe { self.gl.bind_framebuffer(glow::FRAMEBUFFER, None) };
            self.render_stage();
            return;
        }
        let drawable = self.window.size_in_pixels();
        self.compose(texture, size, display, layer, drawable, line);
        self.window.gl_swap_window();
    }

    /// Draw `texture` as `draw` does into the framebuffer bound, of
    /// `(dw, dh)` pixels.
    fn compose(&mut self, texture: glow::Texture, size: (u32, u32), display: (u32, u32), layer: Option<&Layer>, (dw, dh): (u32, u32), line: f32) {
        let gl = &self.gl;
        // SAFETY: see `GlScreen`.
        unsafe {
            gl.viewport(0, 0, dw as i32, dh as i32);
            gl.clear_color(0.0, 0.0, 0.0, 1.0);
            gl.clear(glow::COLOR_BUFFER_BIT);
        }
        if dw > 0 && dh > 0 {
            let (x, y, w, h) = super::letterbox((dw, dh), display);
            // OpenGL counts rows from the bottom.
            self.draw_look(texture, size, (x as i32, (dh - y - h) as i32, w, h), line);
            if let Some(layer) = layer {
                let scale = self.texture_scale as f32;
                let (sx, sy) = (
                    w as f32 / (size.0.max(1) as f32 * scale),
                    h as f32 / (size.1.max(1) as f32 * scale),
                );
                let (lx, ly, lw, lh) = layer.rect;
                let top = y as f32 + ly * sy;
                let at = ((x as f32 + lx * sx) as i32, (dh as f32 - top - lh * sy) as i32);
                self.draw_layer(layer, (at.0, at.1, (lw * sx) as u32, (lh * sy) as u32));
            }
        }
    }

    /// Draw `layer` as it is, smoothly scaled, into the `x, y, width,
    /// height` of the framebuffer (y from the bottom).
    fn draw_layer(&mut self, layer: &Layer, rect: (i32, i32, u32, u32)) {
        let gl = &self.gl;
        let Some(Ok(plain)) = self.programs.get(&Shader::None) else { return };
        let picture = &layer.picture;
        // SAFETY: see `GlScreen`.
        unsafe {
            let texture = match self.layer {
                Some(texture) => texture,
                None => match gl.create_texture() {
                    Ok(texture) => {
                        gl.bind_texture(glow::TEXTURE_2D, Some(texture));
                        for (name, value) in [
                            (glow::TEXTURE_WRAP_S, glow::CLAMP_TO_EDGE),
                            (glow::TEXTURE_WRAP_T, glow::CLAMP_TO_EDGE),
                            (glow::TEXTURE_MIN_FILTER, glow::LINEAR),
                            (glow::TEXTURE_MAG_FILTER, glow::LINEAR),
                        ] {
                            gl.tex_parameter_i32(glow::TEXTURE_2D, name, value as i32);
                        }
                        self.layer = Some(texture);
                        texture
                    }
                    Err(_) => return,
                },
            };
            gl.bind_texture(glow::TEXTURE_2D, Some(texture));
            if self.layer_generation != Some(layer.generation) {
                let pixels = glow::PixelUnpackData::Slice(Some(&picture.rgba));
                let (w, h) = (picture.width as i32, picture.height as i32);
                gl.tex_image_2d(glow::TEXTURE_2D, 0, glow::RGBA8 as i32, w, h, 0, glow::RGBA, glow::UNSIGNED_BYTE, pixels);
                self.layer_generation = Some(layer.generation);
            }
            let (x, y, w, h) = rect;
            gl.viewport(x, y, w as i32, h as i32);
            // The full-screen triangle can extend beyond the viewport;
            // clip it to the layer rectangle to prevent bleed.
            gl.enable(glow::SCISSOR_TEST);
            gl.scissor(x, y, w as i32, h as i32);
            gl.use_program(Some(plain.program));
            gl.uniform_2_f32(plain.source.as_ref(), picture.width as f32, picture.height as f32);
            gl.uniform_2_f32(plain.output.as_ref(), w as f32, h as f32);
            // The layer (a manual's page) is smooth at any scale.
            gl.uniform_1_i32(plain.sharp.as_ref(), 0);
            gl.active_texture(glow::TEXTURE0);
            gl.bind_vertex_array(Some(self.vao));
            gl.draw_arrays(glow::TRIANGLES, 0, 3);
            gl.disable(glow::SCISSOR_TEST);
            // The look's own texture, as `select` left it.
            gl.bind_texture(glow::TEXTURE_2D, Some(self.texture));
        }
    }

    /// Draw `texture`, a picture of `size` pixels, with the look into the
    /// `x, y, width, height` of the framebuffer bound (y from the bottom).
    fn draw_look(
        &mut self,
        texture: glow::Texture,
        size: (u32, u32),
        (x, y, w, h): (i32, i32, u32, u32),
        line: f32,
    ) {
        if size.0 == 0 || size.1 == 0 {
            return;
        }
        // A look reads the upscaler's 2x picture in place of the texture. A
        // 3D card's picture can have more pixels than the window shows it
        // at (`voodoo_scale`). Four times as many again would show nothing
        // more there, for a lot of the GPU's memory and time.
        let (mut picture, mut pixels, mut lines) = (texture, size, line);
        let magnified = texture == self.texture || (w >= size.0 && h >= size.1);
        let upscaled = magnified && self.active != Shader::None && self.upscales(size);
        if upscaled && let Some(Ok(cache)) = &mut self.upscaler_gpu {
            if texture != self.texture {
                cache.invalidate();
            }
            // SAFETY: this screen owns the context and empty VAO.
            unsafe { self.gl.bind_vertex_array(Some(self.vao)) };
            let overlay = self.upscaler_overlay.filter(|_| self.upscaler_overlay_visible);
            match cache.composed(&self.gl, texture, size, overlay) {
                Ok(composed) => {
                    let doubled = texture == self.texture && self.texture_scale == 2;
                    (picture, pixels) = (composed, (size.0 * 2, size.1 * 2));
                    lines = shader::upscaled_line(line, doubled);
                }
                Err(error) => self.upscaler_failed(error, "drawing without the upscaler"),
            }
        }
        let upscaled = picture != texture;
        if self.active == Shader::None
            && self.upscaler != Upscaler::None
            && w >= size.0
            && h >= size.1
            && let Some(Ok(cache)) = &mut self.upscaler_gpu
            && cache.supports(size)
        {
            // The 3dfx compositor can repaint its texture without an upload.
            if texture != self.texture {
                cache.invalidate();
            }
            // SAFETY: this screen owns the context and empty VAO.
            unsafe { self.gl.bind_vertex_array(Some(self.vao)) };
            let overlay = self.upscaler_overlay.filter(|_| self.upscaler_overlay_visible);
            match cache.draw(&self.gl, texture, size, (x, y, w, h), overlay) {
                Ok(()) => return,
                Err(error) => self.upscaler_failed(error, "using the direct shader"),
            }
        }
        let gl = &self.gl;
        // `select` compiled the active look, and the upscaler.
        let program = match (self.active, self.upscaler) {
            (Shader::None, upscaler) if upscaler != Upscaler::None => {
                self.upscalers.get(&upscaler).and_then(|program| program.as_ref().ok())
            }
            (look, _) if upscaled => self.upscaled_looks.get(&look),
            (look, _) => self.programs.get(&look).and_then(|program| program.as_ref().ok()),
        };
        let Some(program) = program else { return };
        // SAFETY: see `GlScreen`.
        unsafe {
            gl.viewport(x, y, w as i32, h as i32);
            gl.use_program(Some(program.program));
            gl.uniform_2_f32(program.source.as_ref(), pixels.0 as f32, pixels.1 as f32);
            gl.uniform_2_f32(program.output.as_ref(), w as f32, h as f32);
            gl.uniform_1_f32(program.mask.as_ref(), self.mask);
            let [cx, cy] = if self.flat { [0.0, 0.0] } else { self.active.curvature(self.crt) };
            gl.uniform_2_f32(program.curvature.as_ref(), cx, cy);
            gl.uniform_1_f32(program.glow.as_ref(), self.active.glow(self.crt));
            gl.uniform_1_f32(program.line.as_ref(), lines);
            gl.uniform_1_i32(program.overlay_enabled.as_ref(), self.upscaler_overlay_visible as i32);
            gl.uniform_1_i32(program.sharp.as_ref(), (self.filter == Filter::Sharp) as i32);
            if self.upscaler_overlay_visible {
                gl.active_texture(glow::TEXTURE1);
                gl.bind_texture(glow::TEXTURE_2D, self.upscaler_overlay);
            }
            gl.active_texture(glow::TEXTURE0);
            gl.bind_texture(glow::TEXTURE_2D, Some(picture));
            gl.bind_vertex_array(Some(self.vao));
            gl.draw_arrays(glow::TRIANGLES, 0, 3);
        }
    }

    /// Do without the upscaler's textures from now on, for `error`.
    fn upscaler_failed(&mut self, error: String, instead: &str) {
        let name = self.upscaler.describe();
        eprintln!("[DISPLAY] {name} cache unavailable: {error}; {instead}");
        if let Some(Ok(cache)) = self.upscaler_gpu.take() {
            cache.destroy(&self.gl);
        }
        self.upscaler_gpu = Some(Err(error));
    }

    /// Show the picture in the 3D scene of `settings`, from now on. What is
    /// worth saying about it: the scene or headset that can't be had.
    #[cfg(feature = "vr")]
    pub fn open_stage(&mut self, settings: &rust_dos::vr::VrSettings) -> Result<Vec<String>, String> {
        // Its shaders and OpenXR need desktop OpenGL: no scene is read.
        if self.got.context.is_es() {
            let got = self.got.describe();
            return Err(format!("it needs desktop OpenGL, and the window has {got}"));
        }
        let (stage, notes) = super::stage::Stage::new(&self.gl, self.glsl, settings, &self.window, &self._context)?;
        self.stage = Some(Box::new(stage));
        Ok(notes)
    }

    /// Take on the `[vr]` settings: the scene shown, closed with `mode`
    /// off, or changed. What is worth saying about it.
    #[cfg(feature = "vr")]
    pub fn apply_stage(&mut self, settings: &rust_dos::vr::VrSettings) -> Vec<String> {
        if settings.mode == rust_dos::vr::VrMode::Off {
            if let Some(stage) = self.stage.take() {
                stage.close(&self.gl);
            }
            return Vec::new();
        }
        match &mut self.stage {
            Some(stage) => stage.apply(&self.gl, settings, &self.window, &self._context),
            None => self.open_stage(settings).unwrap_or_else(|e| vec![format!("[VR] No 3D scene: {}", e)]),
        }
    }

    /// The 3D scene's news: the headset's, and a scene read since, which
    /// takes the place of the one shown.
    #[cfg(feature = "vr")]
    pub fn poll_stage(&mut self) -> Vec<String> {
        match &mut self.stage {
            Some(stage) => stage.poll(&self.gl),
            None => Vec::new(),
        }
    }

    #[cfg(feature = "vr")]
    pub fn stage(&self) -> Option<&super::stage::Stage> {
        self.stage.as_deref()
    }

    #[cfg(feature = "vr")]
    pub fn stage_mut(&mut self) -> Option<&mut super::stage::Stage> {
        self.stage.as_deref_mut()
    }

    /// The pictures the VFX1's eyes see, to the headset.
    #[cfg(feature = "vr")]
    pub fn show_vfx1_eyes(&mut self, left: &Frame, right: &Frame, width: f32) {
        if let Some(stage) = &mut self.stage {
            stage.show_eyes(&self.gl, left, right, width);
        }
    }

    /// Draw the 3D scene again, with the picture its screen has, and show
    /// it: the viewer may have moved.
    #[cfg(feature = "vr")]
    pub fn render_stage(&mut self) {
        let drawable = self.window.size_in_pixels();
        if let Some(stage) = &mut self.stage {
            stage.render(&self.gl, drawable);
            self.window.gl_swap_window();
        }
    }

    /// The size the window shows a picture of `display` proportions at,
    /// without the black bars around it, if it shows it through a look,
    /// or with `plain` also without one.
    pub fn capture_size(&self, display: (u32, u32), plain: bool) -> Option<(u32, u32)> {
        let (_, _, w, h) = super::letterbox(self.window.size_in_pixels(), display);
        let look = self.active != Shader::None || self.upscaler != Upscaler::None;
        ((plain || look) && w > 0 && h > 0).then_some((w, h))
    }

    /// `frame` drawn with the look as the window shows a picture of
    /// `display` proportions, at the size it shows it (`capture_size`),
    /// for a screenshot or a recording. None without a look, unless
    /// `plain` asks for the picture scaled as the window scales it
    /// (`filter`), or if OpenGL can't draw it away from the window. It
    /// costs drawing the picture again and reading it back, so only
    /// captures ask for it. With `toadforce` the picture is the one
    /// `present_card` shows of it, at the renderer's scale.
    pub fn capture(
        &mut self,
        frame: &Frame,
        base: &Frame,
        toadforce: Option<&ToadForcePicture>,
        mono: Monochrome,
        display: (u32, u32),
        plain: bool,
    ) -> Option<Frame> {
        let (w, h) = self.capture_size(display, plain)?;
        if self.capture.is_none() {
            match self.make_capture() {
                Ok(capture) => self.capture = Some(capture),
                Err(e) => eprintln!("[DISPLAY] Captures can't show the shader: {}", e),
            }
        }
        self.capture.as_ref()?;
        let card = match toadforce {
            Some(_) => {
                let rows = 0..frame.height as usize;
                Some(self.cards.composite(frame, base, toadforce, rows)?)
            }
            None => None,
        };
        let native = card.is_none() && self.upscales(native_size(base));
        if native {
            let prepared =
                self.prepare_upscaler(frame, Some(base), (0..frame.height as usize).into(), mono);
            // Captures may add overlays outside the producer's next band.
            self.upscaler_input.invalidate();
            prepared.ok()?;
        }
        let mut capture = self.capture.take()?;
        let gl = &self.gl;
        capture.rgba.resize(w as usize * h as usize * 4, 0);
        // SAFETY: see `GlScreen`.
        let complete = unsafe {
            let rgba8 = glow::RGBA8 as i32;
            if let Some((texture, ..)) = card {
                gl.bind_texture(glow::TEXTURE_2D, Some(texture));
                self.set_filter();
                if shader::needs_mipmaps(self.active) {
                    gl.generate_mipmap(glow::TEXTURE_2D);
                }
            } else if !native {
                gl.bind_texture(glow::TEXTURE_2D, Some(capture.source));
                let pixels = glow::PixelUnpackData::Slice(Some(&frame.rgba));
                let (fw, fh) = (frame.width as i32, frame.height as i32);
                gl.tex_image_2d(
                    glow::TEXTURE_2D,
                    0,
                    rgba8,
                    fw,
                    fh,
                    0,
                    glow::RGBA,
                    glow::UNSIGNED_BYTE,
                    pixels,
                );
                self.set_filter();
                if shader::needs_mipmaps(self.active) {
                    gl.generate_mipmap(glow::TEXTURE_2D);
                }
            }
            gl.bind_framebuffer(glow::FRAMEBUFFER, Some(capture.framebuffer));
            if capture.size != (w, h) {
                gl.bind_texture(glow::TEXTURE_2D, Some(capture.target));
                let none = glow::PixelUnpackData::Slice(None);
                let (tw, th) = (w as i32, h as i32);
                gl.tex_image_2d(glow::TEXTURE_2D, 0, rgba8, tw, th, 0, glow::RGBA, glow::UNSIGNED_BYTE, none);
                let target = Some(capture.target);
                gl.framebuffer_texture_2d(glow::FRAMEBUFFER, glow::COLOR_ATTACHMENT0, glow::TEXTURE_2D, target, 0);
                capture.size = (w, h);
            }
            let complete = gl.check_framebuffer_status(glow::FRAMEBUFFER) == glow::FRAMEBUFFER_COMPLETE;
            if complete {
                let (texture, size, scale) = match card {
                    Some(card) => card,
                    None if native => (self.texture, self.texture_size, 1),
                    None => (capture.source, (frame.width, frame.height), 1),
                };
                let line = shader::line_scale(self.scale_lines.then_some(scale));
                self.draw_look(texture, size, (0, 0, w, h), line);
                self.gl.pixel_store_i32(glow::PACK_ALIGNMENT, 4);
                let pixels = glow::PixelPackData::Slice(Some(&mut capture.rgba));
                self.gl.read_pixels(
                    0, 0, w as i32, h as i32, glow::RGBA, glow::UNSIGNED_BYTE, pixels,
                );
            }
            self.gl.bind_framebuffer(glow::FRAMEBUFFER, None);
            complete
        };
        self.upscaler_overlay_visible = false;
        if native && !self.upscales(native_size(base)) {
            // As in `present`: the upscaler's textures failed under a CRT
            // look, which drew the native pixels without what is over them.
            self.capture = Some(capture);
            return self.capture(frame, base, None, mono, display, plain);
        }
        // Rows from the top, four bytes a pixel.
        let shaded = complete.then(|| {
            let mut frame = Frame::new(w, h);
            let rows = frame.rgba.chunks_exact_mut(w as usize * 4)
                .zip(capture.rgba.chunks_exact(w as usize * 4).rev());
            for (to, from) in rows {
                for (out, pixel) in to.as_chunks_mut::<4>().0.iter_mut()
                    .zip(from.as_chunks::<4>().0)
                {
                    *out = [pixel[0], pixel[1], pixel[2], 255];
                }
            }
            frame
        });
        self.capture = Some(capture);
        shaded
    }

    /// The textures and framebuffer of captures of the look.
    fn make_capture(&self) -> Result<Capture, String> {
        let gl = &self.gl;
        // SAFETY: see `GlScreen`.
        unsafe {
            let source = gl.create_texture()?;
            let target = gl.create_texture()?;
            for texture in [source, target] {
                gl.bind_texture(glow::TEXTURE_2D, Some(texture));
                gl.tex_parameter_i32(glow::TEXTURE_2D, glow::TEXTURE_WRAP_S, glow::CLAMP_TO_EDGE as i32);
                gl.tex_parameter_i32(glow::TEXTURE_2D, glow::TEXTURE_WRAP_T, glow::CLAMP_TO_EDGE as i32);
            }
            gl.tex_parameter_i32(glow::TEXTURE_2D, glow::TEXTURE_MIN_FILTER, glow::NEAREST as i32);
            gl.tex_parameter_i32(glow::TEXTURE_2D, glow::TEXTURE_MAG_FILTER, glow::NEAREST as i32);
            let framebuffer = gl.create_framebuffer()?;
            Ok(Capture { source, target, framebuffer, size: (0, 0), rgba: Vec::new() })
        }
    }
}

/// The size of `frame` without the doubling of its pixels.
fn native_size(frame: &Frame) -> (u32, u32) {
    let scale = if frame.doubled { 2 } else { 1 };
    (frame.width / scale, frame.height / scale)
}

/// Compile and link a look. The error is the first line of the log; the
/// whole log goes to the terminal.
fn compile(gl: &glow::Context, glsl: Glsl, shader: Shader) -> Result<Program, String> {
    compile_sources(gl, glsl, shader.name(), shader::sources(shader, glsl))
}

fn compile_sources(
    gl: &glow::Context,
    glsl: Glsl,
    name: &str,
    (vertex, fragment): (String, String),
) -> Result<Program, String> {
    let failed = |what: &str, log: String| {
        eprintln!("[DISPLAY] The {name} shader {what}:\n{log}");
        let first = log.lines().find(|line| !line.trim().is_empty()).unwrap_or("no log");
        format!("{} ({})", what, first.trim())
    };
    // SAFETY: see `GlScreen`.
    unsafe {
        let program = gl.create_program()?;
        let mut stages = Vec::new();
        let mut problem = None;
        for (kind, source) in [(glow::VERTEX_SHADER, vertex), (glow::FRAGMENT_SHADER, fragment)] {
            let stage = match gl.create_shader(kind) {
                Ok(stage) => stage,
                Err(error) => {
                    problem = Some(error);
                    break;
                }
            };
            gl.shader_source(stage, &source);
            gl.compile_shader(stage);
            gl.attach_shader(program, stage);
            stages.push(stage);
            if !gl.get_shader_compile_status(stage) {
                problem = Some(failed("doesn't compile", gl.get_shader_info_log(stage)));
                break;
            }
        }
        if problem.is_none() {
            if glsl != Glsl::Es300 {
                gl.bind_frag_data_location(program, 0, "o_color");
            }
            gl.link_program(program);
            if !gl.get_program_link_status(program) {
                problem = Some(failed("doesn't link", gl.get_program_info_log(program)));
            }
        }
        for stage in stages {
            gl.detach_shader(program, stage);
            gl.delete_shader(stage);
        }
        if let Some(problem) = problem {
            gl.delete_program(program);
            return Err(problem);
        }
        gl.use_program(Some(program));
        gl.uniform_1_i32(gl.get_uniform_location(program, "u_frame").as_ref(), 0);
        gl.uniform_1_i32(gl.get_uniform_location(program, "u_overlay").as_ref(), 1);
        gl.uniform_1_i32(gl.get_uniform_location(program, "u_corners").as_ref(), 2);
        Ok(Program {
            program,
            source: gl.get_uniform_location(program, "u_source"),
            output: gl.get_uniform_location(program, "u_output"),
            mask: gl.get_uniform_location(program, "u_mask"),
            curvature: gl.get_uniform_location(program, "u_curvature"),
            glow: gl.get_uniform_location(program, "u_glow"),
            line: gl.get_uniform_location(program, "u_line"),
            overlay_enabled: gl.get_uniform_location(program, "u_overlay_enabled"),
            unflipped: gl.get_uniform_location(program, "u_unflipped"),
            sharp: gl.get_uniform_location(program, "u_sharp"),
        })
    }
}
