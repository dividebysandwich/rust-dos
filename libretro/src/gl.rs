//! The picture drawn with the frontend's OpenGL (libretro's hardware
//! rendering), for the 3dfx card's OpenGL renderer (`renderer=opengl`)
//! and the ToadForce's (`renderer` `auto` or `opengl`): the 3dfx card's
//! picture at `voodoo_scale` times its resolution, as the rust-dos
//! window draws it (`rust_dos::voodoo::gl`), the ToadForce's triangles
//! drawn by the GPU and its picture shown from the GPU's copy
//! (`rust_dos::toadforce::gl`), and every other picture uploaded as a
//! texture. The frontend makes the context when it likes
//! (`context_reset`), and may take it away and make another
//! (`context_destroy`); the 3dfx card's recording then starts again from
//! its memory, and the ToadForce's pixels are read back into its memory
//! before the context goes.

use std::cell::{Cell, RefCell};
use std::ffi::{CString, c_void};
use std::num::NonZeroU32;
use std::path::Path;
use std::rc::Rc;

use glow::HasContext;
use rust_dos::bus::Bus;
use rust_dos::setup_guard::{self, SetupGuard};
use rust_dos::toadforce::format::Surface;
use rust_dos::toadforce::gl::{HostSlot, SETUP_CRASHED, SETUP_MARK};
use rust_dos::video::Frame;
use rust_dos::video::shader::{self, Glsl, Shader};
use rust_dos::voodoo::gl::{TextureBarrier, VoodooGl};
use rust_dos::voodoo::{Renderer, VoodooSettings};
use rust_dos::voodoo::{SETUP_CRASHED as VOODOO_SETUP_CRASHED, SETUP_MARK as VOODOO_SETUP_MARK};

use crate::Callbacks;
use crate::ffi::*;

thread_local! {
    /// The frontend's hardware rendering, once it agreed to it.
    static HW: Cell<Option<retro_hw_render_callback>> = const { Cell::new(None) };
    /// What is drawn with the context the frontend made, while there is one.
    static SCREEN: RefCell<Option<Screen>> = const { RefCell::new(None) };
}

/// Ask the frontend for an OpenGL 3.2 core context, a compatibility one
/// (of 3.0 or later, as the shaders need), or an OpenGL ES 3.0 one, which
/// is what RetroArch has on Android: whether it has one to give.
pub fn request(cb: &Callbacks) -> bool {
    let contexts = [
        (RETRO_HW_CONTEXT_OPENGL_CORE, 3, 2),
        (RETRO_HW_CONTEXT_OPENGL, 3, 0),
        (RETRO_HW_CONTEXT_OPENGLES3, 3, 0),
    ];
    for (context_type, version_major, version_minor) in contexts {
        let mut hw = retro_hw_render_callback {
            context_type,
            context_reset: Some(context_reset),
            get_current_framebuffer: None,
            get_proc_address: None,
            depth: false,
            stencil: false,
            // The picture's first row is at the top, as OpenGL draws.
            bottom_left_origin: true,
            version_major,
            version_minor,
            cache_context: false,
            context_destroy: Some(context_destroy),
            debug_context: false,
        };
        // SAFETY: SET_HW_RENDER takes a retro_hw_render_callback, and
        // fills in the frontend's functions.
        if unsafe { cb.env(RETRO_ENVIRONMENT_SET_HW_RENDER, &mut hw as *mut _ as *mut c_void) } {
            HW.with(|cell| cell.set(Some(hw)));
            return true;
        }
    }
    false
}

/// Whether the frontend draws with OpenGL for the core: every picture has
/// to go through `present` then.
pub fn granted() -> bool {
    HW.with(Cell::get).is_some()
}

/// Run `f` on what is drawn with the context, if there is one.
pub fn with_screen<R>(f: impl FnOnce(&mut Screen) -> R) -> Option<R> {
    SCREEN.with(|cell| cell.try_borrow_mut().ok()?.as_mut().map(f))
}

/// The frontend made a context: everything is made again in it.
unsafe extern "C" fn context_reset() {
    let Some(hw) = HW.with(Cell::get) else { return };
    let (Some(proc_address), Some(framebuffer)) = (hw.get_proc_address, hw.get_current_framebuffer) else { return };
    let address = |name: &str| {
        let Ok(name) = CString::new(name) else { return std::ptr::null() };
        // SAFETY: the frontend hands out its lookup with the context.
        unsafe { proc_address(name.as_ptr()) }.map_or(std::ptr::null(), |f| f as *const c_void)
    };
    // SAFETY: the frontend's context is current while it resets it, and
    // its functions are what it hands out for it.
    let (gl, barrier) = unsafe {
        let gl = glow::Context::from_loader_function(address);
        let barrier = TextureBarrier::load(&gl, address);
        (gl, barrier)
    };
    let screen = Screen::new(Rc::new(gl), framebuffer, barrier);
    if let Err(e) = &screen {
        crate::callbacks().log(RETRO_LOG_ERROR, &format!("The frontend's OpenGL can't draw: {}", e));
    }
    SCREEN.with(|cell| {
        if let Ok(mut current) = cell.try_borrow_mut() {
            *current = screen.ok();
        }
    });
}

/// The frontend takes its context away: what was made in it goes, while
/// it is still current. A ToadForce's pixels that only the GPU has are
/// read back into card memory first, so the picture and the next frame's
/// draws go on from them. A context taken away during a frame finds the
/// machine busy, so the core reads them back before the one call that
/// may do that (`Core::set_geometry`).
unsafe extern "C" fn context_destroy() {
    crate::CORE.with(|cell| {
        if let Ok(mut core) = cell.try_borrow_mut()
            && let Some(core) = core.as_mut()
            && core.m.cpu.bus.toadforce_hosted()
        {
            core.m.cpu.bus.toadforce_set_host(None);
            core.m.cpu.bus.vga.mark_dirty_full();
        }
    });
    SCREEN.with(|cell| {
        if let Some(screen) = cell.try_borrow_mut().ok().and_then(|mut s| s.take()) {
            screen.destroy();
        }
    });
}

pub struct Screen {
    /// The ToadForce's host renderer, made the first time a card asks
    /// for one (`run_toadforce`). Before the functions, which it needs
    /// to end.
    toadforce: HostSlot,
    /// Whether the log said why OpenGL doesn't draw the ToadForce.
    toadforce_said: bool,
    /// The mark that the ToadForce's renderer is being set up, kept to
    /// the frame after (`setup_guard`).
    toadforce_guard: Option<SetupGuard>,
    /// The context's driver, which a setup's mark is kept by.
    driver: String,
    gl: Rc<glow::Context>,
    glsl: Glsl,
    framebuffer: retro_hw_get_current_framebuffer_t,
    /// The plain look: a texture over the whole viewport.
    program: glow::Program,
    vao: glow::VertexArray,
    /// The machine's picture when the card's isn't shown.
    texture: glow::Texture,
    voodoo: Option<VoodooGl>,
    /// The scale, samples and anisotropy `voodoo` draws with.
    voodoo_key: Option<(u32, u32, u32)>,
    /// Why OpenGL can't draw the card, once it couldn't.
    voodoo_failed: Option<String>,
    /// The mark that the card's renderer is being set up, kept to the
    /// frame after (`setup_guard`).
    voodoo_guard: Option<SetupGuard>,
    /// The context's texture barrier, for the card's blending.
    texture_barrier: Option<TextureBarrier>,
}

impl Screen {
    fn new(
        gl: Rc<glow::Context>,
        framebuffer: retro_hw_get_current_framebuffer_t,
        texture_barrier: Option<TextureBarrier>,
    ) -> Result<Self, String> {
        let version = gl.version();
        let glsl = Glsl::for_gl(version.major, version.minor, version.is_embedded)
            .ok_or_else(|| format!("OpenGL {}.{} is older than 3.0", version.major, version.minor))?;
        let program = compile(&gl, glsl)?;
        // SAFETY: the context is current (`context_reset`).
        let driver = unsafe {
            let [version, renderer, vendor] =
                [glow::VERSION, glow::RENDERER, glow::VENDOR].map(|p| gl.get_parameter_string(p));
            format!("OpenGL {version} on {renderer} ({vendor}), {glsl:?}")
        };
        // SAFETY: the context is current (`context_reset`).
        unsafe {
            let vao = gl.create_vertex_array()?;
            let texture = gl.create_texture()?;
            gl.bind_texture(glow::TEXTURE_2D, Some(texture));
            for (name, value) in [
                (glow::TEXTURE_MIN_FILTER, glow::NEAREST),
                (glow::TEXTURE_MAG_FILTER, glow::NEAREST),
                (glow::TEXTURE_WRAP_S, glow::CLAMP_TO_EDGE),
                (glow::TEXTURE_WRAP_T, glow::CLAMP_TO_EDGE),
            ] {
                gl.tex_parameter_i32(glow::TEXTURE_2D, name, value as i32);
            }
            gl.bind_texture(glow::TEXTURE_2D, None);
            Ok(Screen {
                toadforce: HostSlot::default(),
                toadforce_said: false,
                toadforce_guard: None,
                driver,
                gl,
                glsl,
                framebuffer,
                program,
                vao,
                texture,
                voodoo: None,
                voodoo_key: None,
                voodoo_failed: None,
                voodoo_guard: None,
                texture_barrier,
            })
        }
    }

    fn destroy(mut self) {
        self.drop_voodoo();
        // The ToadForce's renderer deletes what it made as it is dropped.
        drop(std::mem::take(&mut self.toadforce));
        // SAFETY: the context is current (`context_destroy`).
        unsafe {
            self.gl.delete_program(self.program);
            self.gl.delete_vertex_array(self.vao);
            self.gl.delete_texture(self.texture);
        }
    }

    fn drop_voodoo(&mut self) {
        if let Some(voodoo) = self.voodoo.take() {
            voodoo.destroy(&self.gl);
        }
        self.voodoo_key = None;
    }

    /// With `renderer` `auto` or `opengl`, draw what the 3dfx card
    /// recorded; true if its picture is the one to show (`present`'s
    /// `voodoo`). Otherwise the card stops recording, and its picture is
    /// drawn in software. The renderer's setup is marked in `dir`
    /// (`setup_guard`), so that a driver that crashed in it is left
    /// alone at the next start, unless `renderer` is `opengl`.
    pub fn run_voodoo(
        &mut self,
        bus: &mut Bus,
        renderer: Renderer,
        settings: &VoodooSettings,
        dir: Option<&Path>,
    ) -> bool {
        // A frame went by since the renderer was set up.
        self.voodoo_guard = None;
        let Some(card) = bus.voodoo.as_mut() else {
            self.drop_voodoo();
            return false;
        };
        // A Banshee's or Voodoo3's picture is its whole desktop, which the
        // video processor composes. The core has no compositor for that
        // (the desktop frontend's is `VoodooGl::compose`), so it draws the
        // card in software. This is the core's limit, not the card's, so
        // the check lives here and the desktop frontend has none.
        if !renderer.wants_opengl(false)
            || card.banshee.is_some()
            || self.voodoo_failed.is_some()
        {
            card.set_mirror(false);
            self.drop_voodoo();
            return false;
        }
        // A new card, context, scale or sampling setting: start again from
        // the card's memory.
        let key = (settings.scale, settings.msaa, settings.anisotropy);
        if !card.mirror_attached() || self.voodoo.is_none() || self.voodoo_key != Some(key) {
            card.set_mirror(false);
            self.drop_voodoo();
            // Making the renderer runs the graphics driver's compiler,
            // and a driver that crashes there ends the frontend. The next
            // start on that driver draws in software.
            let setup = format!("{} {}", env!("CARGO_PKG_VERSION"), self.driver);
            let force = renderer == Renderer::OpenGl;
            let made = match setup_guard::begin(dir, VOODOO_SETUP_MARK, &setup, force) {
                setup_guard::Begin::Go(guard) => {
                    self.voodoo_guard = guard;
                    bus.log_string("[3DFX] Setting up the OpenGL renderer");
                    bus.flush_log();
                    VoodooGl::new(&self.gl, self.glsl, key.0, key.1, key.2)
                }
                setup_guard::Begin::Crashed => Err(VOODOO_SETUP_CRASHED.to_string()),
            };
            match made {
                Ok(mut voodoo) => {
                    voodoo.set_texture_barrier(self.texture_barrier);
                    if let Some(card) = bus.voodoo.as_mut() {
                        card.set_mirror(true);
                    }
                    self.voodoo = Some(voodoo);
                    self.voodoo_key = Some(key);
                }
                Err(e) => {
                    self.voodoo_guard = None;
                    bus.log_string(&format!(
                        "[3DFX] renderer={}: {}; the software renderer draws",
                        renderer.name(),
                        e
                    ));
                    self.voodoo_failed = Some(e);
                    return false;
                }
            }
        }
        let Some(card) = bus.voodoo.as_mut() else { return false };
        let Some(recording) = card.take_mirror() else { return false };
        let shown = recording.shown();
        let Some(voodoo) = &mut self.voodoo else { return false };
        voodoo.set_dither(settings.dither);
        voodoo.run(&self.gl, recording);
        shown
    }

    /// Have the GPU draw a ToadForce's triangles (`toadforce::gl`), with
    /// `renderer` `auto` or `opengl`, or the card's own rasteriser with
    /// `software`. Called every frame: a new machine's card, or one whose
    /// link is to a context that is gone, gets the renderer, and a
    /// changed setting takes effect. The renderer's setup is marked in
    /// `dir` (`setup_guard`), so that a driver that crashed in it is left
    /// alone at the next start, unless `renderer` is `opengl`.
    pub fn run_toadforce(
        &mut self,
        bus: &mut Bus,
        renderer: rust_dos::toadforce::Renderer,
        dir: Option<&Path>,
    ) {
        // A frame went by since the renderer was set up, whatever the
        // card and the setting are now.
        self.toadforce_guard = None;
        if !bus.toadforce() {
            return;
        }
        let log = |bus: &mut Bus, notes: Vec<String>| notes.iter().for_each(|n| bus.log_string(n));
        if renderer != rust_dos::toadforce::Renderer::Software {
            log(bus, self.toadforce.notes());
            if bus.toadforce_hosted() && self.toadforce.linked() {
                return;
            }
            // Making the renderer runs the graphics driver's compiler
            // and draws a test, and a driver that crashes there ends the
            // frontend. The log says where it was, and the next start on
            // that driver draws in software.
            if self.toadforce.unmade() {
                let key = format!("{} {}", env!("CARGO_PKG_VERSION"), self.driver);
                let force = renderer == rust_dos::toadforce::Renderer::OpenGl;
                match setup_guard::begin(dir, SETUP_MARK, &key, force) {
                    setup_guard::Begin::Go(guard) => self.toadforce_guard = guard,
                    setup_guard::Begin::Crashed => {
                        bus.log_string(&format!("[TOADFORCE] {SETUP_CRASHED}"));
                        self.toadforce.refuse(SETUP_CRASHED.to_string());
                    }
                }
                if self.toadforce.unmade() {
                    bus.log_string("[TOADFORCE] Setting up the OpenGL renderer");
                    bus.flush_log();
                }
            }
            let linked = self.toadforce.link(&self.gl, self.glsl).map_err(str::to_string);
            log(bus, self.toadforce.notes());
            match linked {
                Ok(link) => {
                    bus.toadforce_set_host(Some(link));
                    bus.log_string("[TOADFORCE] OpenGL draws the card's triangles");
                }
                Err(problem) => {
                    self.toadforce_guard = None;
                    // A link to a context that is gone draws nothing.
                    if bus.toadforce_hosted() {
                        bus.toadforce_set_host(None);
                        bus.vga.mark_dirty_full();
                    }
                    // `auto` settles for the software renderer without
                    // a word.
                    if renderer == rust_dos::toadforce::Renderer::OpenGl
                        && !std::mem::replace(&mut self.toadforce_said, true)
                    {
                        bus.log_string(&format!(
                            "[TOADFORCE] renderer=opengl: {problem}; the software renderer draws"
                        ));
                    }
                }
            }
            return;
        }
        if bus.toadforce_hosted() {
            bus.toadforce_set_host(None);
            bus.vga.mark_dirty_full();
        }
    }

    /// The ToadForce's picture to show this frame from the renderer's
    /// own copy of the surface on the screen, which is then not read
    /// back into card memory, and the card's gamma ramp. Without
    /// `wanted`, and where the renderer hasn't the surface, the picture
    /// comes from card memory as ever (None). Called every frame, before
    /// the display picks up the frame (`Bus::sync_display`).
    pub fn show_toadforce(&mut self, bus: &mut Bus, wanted: bool) -> Option<ToadForcePicture> {
        if !wanted || !self.toadforce.linked() || !bus.toadforce() {
            return None;
        }
        let surface = bus.toadforce_host_picture()?;
        Some(ToadForcePicture { surface, ramp: bus.toadforce_gamma() })
    }

    /// Draw the picture into the frontend's framebuffer: with `base`, the
    /// machine's picture without what is drawn over it, the ToadForce's
    /// picture `toadforce` (`show_toadforce`) or the 3dfx card's picture
    /// `run_voodoo` drew, with what `screen` has over it; else `screen`.
    /// Returns the size drawn.
    pub fn present(
        &mut self,
        screen: &Frame,
        base: Option<&Frame>,
        toadforce: Option<&ToadForcePicture>,
    ) -> (u32, u32) {
        let Screen {
            gl,
            framebuffer,
            program,
            vao,
            texture: own,
            voodoo: card,
            toadforce: host,
            ..
        } = self;
        let composite = base.and_then(|base| match toadforce {
            Some(picture) => host.composite(&picture.surface, picture.ramp.as_ref(), screen, base),
            None => card.as_mut()?.composite(gl, screen, base),
        });
        // SAFETY: the frontend's context is current while the core runs.
        unsafe {
            let (texture, (w, h)) = match composite {
                Some(picture) => picture,
                None => {
                    gl.bind_texture(glow::TEXTURE_2D, Some(*own));
                    // Frame rows are packed RGBA, four bytes a pixel.
                    gl.pixel_store_i32(glow::UNPACK_ALIGNMENT, 4);
                    let pixels = glow::PixelUnpackData::Slice(Some(&screen.rgba));
                    let (w, h) = (screen.width as i32, screen.height as i32);
                    gl.tex_image_2d(
                        glow::TEXTURE_2D,
                        0,
                        glow::RGBA8 as i32,
                        w,
                        h,
                        0,
                        glow::RGBA,
                        glow::UNSIGNED_BYTE,
                        pixels,
                    );
                    (*own, (screen.width, screen.height))
                }
            };
            let target = NonZeroU32::new(framebuffer() as u32).map(glow::NativeFramebuffer);
            gl.bind_framebuffer(glow::FRAMEBUFFER, target);
            gl.viewport(0, 0, w as i32, h as i32);
            gl.disable(glow::BLEND);
            gl.disable(glow::DEPTH_TEST);
            gl.disable(glow::SCISSOR_TEST);
            gl.disable(glow::CULL_FACE);
            gl.color_mask(true, true, true, true);
            gl.use_program(Some(*program));
            gl.active_texture(glow::TEXTURE0);
            gl.bind_texture(glow::TEXTURE_2D, Some(texture));
            gl.bind_vertex_array(Some(*vao));
            gl.draw_arrays(glow::TRIANGLES, 0, 3);
            gl.bind_vertex_array(None);
            gl.bind_texture(glow::TEXTURE_2D, None);
            gl.use_program(None);
            (w, h)
        }
    }
}

/// A ToadForce's picture that the renderer shows from its own copy
/// (`Screen::show_toadforce`).
pub struct ToadForcePicture {
    surface: Surface,
    ramp: Option<[u32; 256]>,
}

/// The plain look's program (`shader::sources`), its texture on unit 0.
fn compile(gl: &glow::Context, glsl: Glsl) -> Result<glow::Program, String> {
    let (vertex, fragment) = shader::sources(Shader::None, glsl);
    // SAFETY: the context is current (`context_reset`).
    unsafe {
        let program = gl.create_program()?;
        let mut stages = Vec::new();
        let mut problem = None;
        for (kind, source) in [(glow::VERTEX_SHADER, vertex), (glow::FRAGMENT_SHADER, fragment)] {
            let stage = gl.create_shader(kind)?;
            gl.shader_source(stage, &source);
            gl.compile_shader(stage);
            gl.attach_shader(program, stage);
            stages.push(stage);
            if !gl.get_shader_compile_status(stage) {
                problem = Some(format!("the shader doesn't compile: {}", gl.get_shader_info_log(stage)));
                break;
            }
        }
        if problem.is_none() {
            if glsl != Glsl::Es300 {
                gl.bind_frag_data_location(program, 0, "o_color");
            }
            gl.link_program(program);
            if !gl.get_program_link_status(program) {
                problem = Some(format!("the shader doesn't link: {}", gl.get_program_info_log(program)));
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
        let frame = gl.get_uniform_location(program, "u_frame");
        gl.uniform_1_i32(frame.as_ref(), 0);
        gl.use_program(None);
        Ok(program)
    }
}
