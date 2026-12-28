//! The picture drawn with the frontend's OpenGL (libretro's hardware
//! rendering): the 3D cards drawn on the GPU as the rust-dos window
//! draws them, through the same library code (`rust_dos::render::cards`):
//! the 3dfx card's picture at `voodoo_scale` times its resolution, a
//! Banshee's or Voodoo3's composed from its desktop, overlay and cursor,
//! the ToadForce's triangles drawn by the GPU and its picture shown from
//! the GPU's copy; and every other picture uploaded as a texture. The
//! frontend makes the context when it likes (`context_reset`), and may
//! take it away and make another (`context_destroy`); the 3dfx card's
//! recording then starts again from its memory, and the pixels that only
//! the GPU has are read back into card memory before the context goes.

use std::cell::{Cell, RefCell};
use std::ffi::{CString, c_void};
use std::num::NonZeroU32;
use std::ops::Range;
use std::path::{Path, PathBuf};
use std::rc::Rc;

use glow::HasContext;
use rust_dos::hostfs as fs;
use rust_dos::render::cards::CardsGl;
use rust_dos::render::host::ToadForcePicture;
use rust_dos::video::Frame;
use rust_dos::video::compose::union;
use rust_dos::video::shader::{self, Glsl, Shader};
use rust_dos::voodoo::gl::TextureBarrier;

use crate::Callbacks;
use crate::ffi::*;

thread_local! {
    /// The frontend's hardware rendering, once it agreed to it.
    static HW: Cell<Option<retro_hw_render_callback>> = const { Cell::new(None) };
    /// What the player can do while there is none (`way_out`).
    static WAY_OUT: Cell<Option<&'static str>> = const { Cell::new(Some(NOT_ASKED)) };
    /// What is drawn with the context the frontend made, while there is one.
    static SCREEN: RefCell<Option<Screen>> = const { RefCell::new(None) };
}

/// The way out where the frontend refused every context because it is kept
/// to its video driver (`kept_to_its_driver`), with the names RetroArch's
/// menu has. It says whose settings they are, as the core has a settings
/// window of its own.
const SWITCH_OFF: &str = "For OpenGL, turn on RetroArch's Settings > Core > \
    Allow Cores to Switch the Video Driver, then load the game again";

/// The way out where the frontend wasn't asked: it takes the question only
/// as content is loaded, and a reset can start the content again with a
/// renderer that it wasn't loaded with.
const NOT_ASKED: &str = "Load the game again for the 3D renderer to change";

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
    WAY_OUT.with(|cell| cell.set(kept_to_its_driver(cb).then_some(SWITCH_OFF)));
    false
}

/// Whether the frontend has another video driver than an OpenGL one, and
/// can't switch from it for a core: in RetroArch, the setting
/// `driver_switch_enable` is off. GET_PREFERRED_HW_RENDER answers false
/// then, but still sets the context of the frontend's own driver
/// (libretro.h). A frontend that doesn't set it, such as RetroArch 1.9,
/// hasn't said why it refused.
fn kept_to_its_driver(cb: &Callbacks) -> bool {
    const UNSET: u32 = u32::MAX;
    let opengl = [
        RETRO_HW_CONTEXT_OPENGL,
        RETRO_HW_CONTEXT_OPENGLES2,
        RETRO_HW_CONTEXT_OPENGL_CORE,
        RETRO_HW_CONTEXT_OPENGLES3,
        RETRO_HW_CONTEXT_OPENGLES_VERSION,
    ];
    let mut own = UNSET;
    let data = &mut own as *mut u32 as *mut c_void;
    // SAFETY: GET_PREFERRED_HW_RENDER takes a retro_hw_context_type, a C
    // enum of 32 bits.
    let switches = unsafe { cb.env(RETRO_ENVIRONMENT_GET_PREFERRED_HW_RENDER, data) };
    !switches && own != UNSET && !opengl.contains(&own)
}

/// Another content is loaded: the frontend draws it without OpenGL unless
/// it is asked again.
pub fn forget() {
    HW.with(|cell| cell.set(None));
    WAY_OUT.with(|cell| cell.set(Some(NOT_ASKED)));
}

/// Whether the frontend was asked for its OpenGL and refused it.
pub fn refused() -> bool {
    !granted() && way_out() != Some(NOT_ASKED)
}

/// The note in the core's folder that the player was told on the screen
/// that the frontend refused its OpenGL. It goes once OpenGL draws.
pub struct RefusalNote {
    file: PathBuf,
    told: bool,
}

impl RefusalNote {
    pub fn file(folder: &Path) -> PathBuf {
        folder.join("opengl-refused")
    }

    pub fn open(folder: &Path) -> RefusalNote {
        let file = Self::file(folder);
        let told = fs::is_file(&file);
        RefusalNote { file, told }
    }

    pub fn is_told(&self) -> bool {
        self.told
    }

    /// A note that can't be written or deleted is as asked until the core
    /// starts again, which a reset does too.
    pub fn set_told(&mut self, told: bool) {
        self.told = told;
        let _ = match told {
            true => fs::write(&self.file, "The player was told that there is no OpenGL.\n"),
            false => fs::remove_file(&self.file),
        };
    }
}

/// What the player can do to have the frontend's OpenGL where it isn't
/// `granted`, a sentence for the screen, if the core knows of something.
pub fn way_out() -> Option<&'static str> {
    WAY_OUT.with(Cell::get)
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
/// it is still current. The pixels of a ToadForce or a 3dfx card that
/// only the GPU has are read back into card memory first
/// (`CardsGl::unlink`), so the picture and the next frame's draws go on
/// from them. A context taken away during a frame finds the machine
/// busy, so the core reads them back before the one call that may do
/// that (`Core::set_geometry`).
unsafe extern "C" fn context_destroy() {
    crate::CORE.with(|cell| {
        if let Ok(mut core) = cell.try_borrow_mut()
            && let Some(core) = core.as_mut()
        {
            CardsGl::unlink(&mut core.m.cpu.bus);
        }
    });
    SCREEN.with(|cell| {
        if let Some(screen) = cell.try_borrow_mut().ok().and_then(|mut s| s.take()) {
            screen.destroy();
        }
    });
}

pub struct Screen {
    /// The 3D cards on the context, as the program's window has them
    /// (`rust_dos::render::cards`). Before the functions, which it needs
    /// to end.
    pub cards: CardsGl,
    gl: Rc<glow::Context>,
    framebuffer: retro_hw_get_current_framebuffer_t,
    /// The plain look: a texture over the whole viewport.
    program: glow::Program,
    vao: glow::VertexArray,
    /// The machine's picture when the card's isn't shown, its size, and
    /// the rows of the picture that changed since it was filled.
    texture: glow::Texture,
    texture_size: (u32, u32),
    changed: Range<usize>,
    /// The pixels of a doubled picture at half its size, for the upload.
    half: Vec<u8>,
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
                cards: CardsGl::new(Rc::clone(&gl), glsl, &driver, texture_barrier),
                gl,
                framebuffer,
                program,
                vao,
                texture,
                texture_size: (0, 0),
                changed: 0..0,
                half: Vec::new(),
            })
        }
    }

    fn destroy(self) {
        let Screen { cards, gl, program, vao, texture, .. } = self;
        // The cards' renderers delete what they made as they go.
        drop(cards);
        // SAFETY: the context is current (`context_destroy`).
        unsafe {
            gl.delete_program(program);
            gl.delete_vertex_array(vao);
            gl.delete_texture(texture);
        }
    }

    /// Bring the texture up to date with `screen`: the rows that changed,
    /// or all of it at another size. A doubled picture's texture has its
    /// own pixels, half the size, which cover twice the pixels each.
    fn upload(&mut self, screen: &Frame) {
        let scale = if screen.doubled { 2 } else { 1 };
        let size = (screen.width / scale as u32, screen.height / scale as u32);
        let resized = self.texture_size != size;
        let changed = std::mem::replace(&mut self.changed, 0..0);
        let rows = if resized {
            0..size.1 as usize
        } else {
            changed.start / scale..changed.end.div_ceil(scale).min(size.1 as usize)
        };
        if rows.is_empty() {
            return;
        }
        let row_bytes = screen.width as usize * 4;
        let pixels = if screen.doubled {
            self.half.resize(rows.len() * row_bytes / 2, 0);
            for (y, out) in rows.clone().zip(self.half.chunks_exact_mut(row_bytes / 2)) {
                let row = &screen.rgba[2 * y * row_bytes..(2 * y + 1) * row_bytes];
                let pairs = row.as_chunks::<8>().0;
                for (pixel, pair) in out.as_chunks_mut::<4>().0.iter_mut().zip(pairs) {
                    pixel.copy_from_slice(&pair[..4]);
                }
            }
            &self.half[..]
        } else {
            &screen.rgba[rows.start * row_bytes..rows.end * row_bytes]
        };
        let gl = &self.gl;
        let (w, h) = (size.0 as i32, size.1 as i32);
        let (y, count) = (rows.start as i32, rows.len() as i32);
        // SAFETY: the frontend's context is current while the core runs.
        unsafe {
            gl.bind_texture(glow::TEXTURE_2D, Some(self.texture));
            // Frame rows are packed RGBA, four bytes a pixel.
            gl.pixel_store_i32(glow::UNPACK_ALIGNMENT, 4);
            let (target, format, kind) = (glow::TEXTURE_2D, glow::RGBA, glow::UNSIGNED_BYTE);
            if resized {
                let none = glow::PixelUnpackData::Slice(None);
                gl.tex_image_2d(target, 0, glow::RGBA8 as i32, w, h, 0, format, kind, none);
            }
            let pixels = glow::PixelUnpackData::Slice(Some(pixels));
            gl.tex_sub_image_2d(target, 0, 0, y, w, count, format, kind, pixels);
        }
        self.texture_size = size;
    }

    /// Draw the picture into the frontend's framebuffer: with `base`, the
    /// machine's picture without what is drawn over it, the card's
    /// picture (`CardsGl::composite`: the ToadForce's `toadforce`, or the
    /// 3dfx card's) with what `screen` has over it; else `screen`, whose
    /// rows outside `changed` are as they were last frame. Returns the
    /// size drawn.
    pub fn present(
        &mut self,
        screen: &Frame,
        changed: Range<usize>,
        base: Option<&Frame>,
        toadforce: Option<&ToadForcePicture>,
    ) -> (u32, u32) {
        self.changed = union(self.changed.clone(), changed);
        // Over a card's picture the core composes all of `screen` each
        // frame (`Core::render`), so any row may differ from `base`.
        let rows = 0..screen.height as usize;
        let composite = base
            .and_then(|base| self.cards.composite(screen, base, toadforce, rows))
            .map(|(texture, size, _)| (texture, size));
        if composite.is_none() {
            self.upload(screen);
        }
        let Screen { gl, framebuffer, program, vao, texture: own, .. } = self;
        // SAFETY: the frontend's context is current while the core runs.
        unsafe {
            let (texture, (w, h)) = match composite {
                Some(picture) => picture,
                None => (*own, (screen.width, screen.height)),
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

#[cfg(test)]
mod tests {
    use super::*;

    /// The next start finds the note, and once OpenGL drew, finds none.
    #[test]
    fn the_note_of_a_refusal_goes_again() {
        let dir = std::env::temp_dir().join(format!("rust-dos-refusal-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        assert!(!RefusalNote::open(&dir).is_told());
        RefusalNote::open(&dir).set_told(true);
        let mut note = RefusalNote::open(&dir);
        assert!(note.is_told());
        note.set_told(false);
        assert!(!note.is_told());
        assert!(!RefusalNote::open(&dir).is_told());
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
