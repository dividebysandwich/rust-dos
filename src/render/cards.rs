//! The 3D cards on the host's OpenGL, one lifecycle for every frontend
//! (#3097): the program's window and the libretro core each make a
//! `CardsGl` on their context, and it sets the cards' renderers up,
//! falls back to the cards' own rasterisers where OpenGL can't draw,
//! links the cards to the renderers, draws what they recorded, composes
//! their pictures, and reads back what only the GPU has before the
//! context goes. A frontend keeps only its context, the framebuffer and
//! the look it shows the picture with, and its notice that the context
//! goes (`unlink`).
//!
//! - The 3dfx card (`voodoo::gl`): the card records its drawing, which
//!   the renderer draws at `voodoo_scale` times its size. A Banshee's or
//!   Voodoo3's picture is its desktop, overlay and cursor, which the
//!   renderer composes as the card's video processor does. The card does
//!   its 2D operations with the renderer too, and with
//!   `voodoo_readback=gpu` reads of its buffers get the renderer's
//!   pictures of them (`voodoo::gpu`). On OpenGL ES, a driver that
//!   doesn't give back what was drawn (`VoodooGl::read_problem`) leaves
//!   both to the card.
//! - The ToadForce (`toadforce::gl`): the renderer draws the card's
//!   triangles, and the picture can be shown from its own copy of the
//!   surface on the screen.
//!
//! Making a renderer runs the graphics driver's compiler, and a driver
//! that crashes there ends the frontend. The setup is marked in the
//! frontend's folder (`setup_guard`), so that the next start on that
//! driver draws in software, unless the setting is `opengl`.

use std::cell::RefCell;
use std::path::Path;
use std::rc::Rc;

use super::Renderer;
use super::compiler::{Compiler, Shared};
use super::host::{
    Card, ToadForcePicture, VoodooRun, draws_in_software, toadforce_on_gl, voodoo_on_gl,
};
use crate::bus::Bus;
use crate::setup_guard::{self, SetupGuard};
use crate::toadforce::gl::{HostSlot, SETUP_CRASHED, SETUP_MARK};
use crate::video::Frame;
use crate::video::shader::Glsl;
use crate::voodoo::VoodooSettings;
use crate::voodoo::gl::{Keep, SharedGl, TextureBarrier, VoodooGl};
use crate::voodoo::{SETUP_CRASHED as VOODOO_SETUP_CRASHED, SETUP_MARK as VOODOO_SETUP_MARK};

/// The cards' renderers on one context. Every call is made with the
/// context current; drop it while it still is, as the renderers delete
/// what they made in it.
pub struct CardsGl {
    gl: Rc<glow::Context>,
    glsl: Glsl,
    /// The context's driver and rust-dos's version: a setup's mark is
    /// kept by it.
    setup_key: String,
    /// The context's texture barrier, for the 3dfx card's blending.
    texture_barrier: Option<TextureBarrier>,
    /// The thread that compiles shaders beside the drawing, or None in it
    /// where the frontend has no context for one, and None before it was
    /// asked (`wants_compiler`).
    compiler: Option<Option<Rc<Compiler>>>,
    /// The game that runs, where the frontend can't make a context for
    /// that thread: the shaders are compiled between two draws then, and
    /// kept for the game.
    between: Option<String>,
    /// The 3dfx card's renderer, shared with the card's link to it for
    /// its 2D operations between frames (`SharedGl`).
    voodoo: Rc<RefCell<Option<VoodooGl>>>,
    /// Why OpenGL can't draw the 3dfx card, once it couldn't.
    voodoo_failed: Option<String>,
    /// What the log said last of a 3dfx card's work that stays on the CPU
    /// beside OpenGL: a Banshee's 2D operations, or all of it.
    cpu_work_said: Option<String>,
    /// The mark that the 3dfx card's renderer is being set up, kept to
    /// the frame after.
    voodoo_guard: Option<SetupGuard>,
    /// The ToadForce's renderer, made the first time a card asks for one.
    toadforce: HostSlot,
    /// The mark that the ToadForce's renderer is being set up, kept to
    /// the frame after.
    toadforce_guard: Option<SetupGuard>,
}

impl CardsGl {
    /// The cards' renderers on `gl`, a context of the dialect `glsl`,
    /// whose driver `driver` names.
    pub fn new(
        gl: Rc<glow::Context>,
        glsl: Glsl,
        driver: &str,
        texture_barrier: Option<TextureBarrier>,
    ) -> Self {
        CardsGl {
            gl,
            glsl,
            setup_key: format!("{} {}", env!("CARGO_PKG_VERSION"), driver),
            texture_barrier,
            compiler: None,
            between: None,
            voodoo: Rc::new(RefCell::new(None)),
            voodoo_failed: None,
            cpu_work_said: None,
            voodoo_guard: None,
            toadforce: HostSlot::default(),
            toadforce_guard: None,
        }
    }

    /// Whether a context for a thread that compiles shaders would be of
    /// use now (`set_compiler`): `renderer` has OpenGL draw a 3dfx card,
    /// whose renderer is there and takes them, and the frontend wasn't
    /// asked before. That is from the second frame on, before
    /// `run_voodoo`, while the renderer's setup is still marked: a driver
    /// that crashes as it makes the context draws in software at the next
    /// start.
    pub fn wants_compiler(&self, bus: &Bus, renderer: Renderer) -> bool {
        let voodoo = self.voodoo.borrow();
        self.compiler.is_none()
            && bus.voodoo.is_some()
            && voodoo_on_gl(renderer)
            && voodoo.as_ref().is_some_and(VoodooGl::wants_compiler)
    }

    /// Compile shaders on a thread with `shared`, for the 3dfx card's
    /// renderer there is and those after it, or where that is an error, do
    /// without the ones that need it. The renderer's context is current.
    /// The log says which. `run_voodoo` has the renderer use it.
    pub fn set_compiler(&mut self, bus: &mut Bus, shared: Result<Shared, String>) {
        let compiler = shared.and_then(|shared| Compiler::new(shared, self.glsl));
        bus.log_string(&match &compiler {
            Ok(_) => "[3DFX] Shaders for the game's modes are compiled beside the drawing".into(),
            Err(e) => format!("[3DFX] One shader draws every mode: {e}"),
        });
        self.compiler = Some(compiler.ok().map(Rc::new));
    }

    /// Compile shaders between two draws: for a frontend that has no
    /// context for another thread. They are kept for `game`, and loaded as
    /// it starts the next time.
    pub fn compile_between(&mut self, game: &str) {
        if self.between.as_deref() != Some(game) {
            self.between = Some(game.to_string());
        }
    }

    /// Have the 3dfx card's renderer get its shaders for the game's modes
    /// in the way the frontend chose, if it did. They are kept in `dir`,
    /// but not in a deterministic run, which leaves no files.
    fn make_programs(&self, bus: &mut Bus, dir: Option<&Path>) {
        let compiler = self.compiler.clone().flatten();
        if compiler.is_none() && self.between.is_none() {
            return;
        }
        let keep = dir
            .filter(|_| !crate::deterministic::active())
            .map(|dir| Keep {
                dir,
                driver: &self.setup_key,
                game: self.between.as_deref(),
            });
        let mut voodoo = self.voodoo.borrow_mut();
        let Some(voodoo) = voodoo.as_mut() else {
            return;
        };
        if !voodoo.make_programs(&self.gl, compiler, keep) {
            let folder = dir.unwrap_or(Path::new("")).join(super::SHADERS_FOLDER);
            bus.log_string(&format!(
                "[3DFX] One shader draws every mode, as two runs ended while those for the \
                 game's modes were made. Without the folder {} they are tried again",
                folder.display()
            ));
        } else if let Some([there, _, compiled, loaded, ms]) = voodoo.programs()
            && there > 0
        {
            bus.log_string(&format!(
                "[3DFX] Shaders for the game's modes: {loaded} loaded and {compiled} compiled \
                 in {ms} ms"
            ));
        }
    }

    fn drop_voodoo(&mut self) {
        let voodoo = self.voodoo.borrow_mut().take();
        if let Some(voodoo) = voodoo {
            voodoo.destroy(&self.gl);
        }
    }

    /// The scale, samples and anisotropy the 3dfx card's renderer draws
    /// with, while there is one.
    fn voodoo_key(&self) -> Option<(u32, u32, u32)> {
        let voodoo = self.voodoo.borrow();
        voodoo.as_ref().map(|v| (v.scale(), v.samples(), v.anisotropy()))
    }

    /// Where `renderer` asks for OpenGL (`voodoo_on_gl`), draw what the
    /// 3dfx card recorded with OpenGL. Otherwise, or where OpenGL can't
    /// draw it, the card stops recording and its own rasteriser draws;
    /// the log says why once. The renderer's setup is marked in `dir`
    /// (None marks none). Called every frame, before the frame's picture
    /// is made.
    pub fn run_voodoo(
        &mut self,
        bus: &mut Bus,
        renderer: Renderer,
        settings: &VoodooSettings,
        dir: Option<&Path>,
    ) -> VoodooRun {
        // A frame went by since the renderer was set up.
        self.voodoo_guard = None;
        let want = voodoo_on_gl(renderer);
        let Some(card) = bus.voodoo.as_mut() else {
            self.drop_voodoo();
            return VoodooRun::default();
        };
        if !want || self.voodoo_failed.is_some() {
            card.set_mirror(false);
            if let Some(problem) = self.voodoo_failed.as_deref().filter(|_| want) {
                draws_in_software(bus, Card::Voodoo, renderer, problem, true);
            }
            self.drop_voodoo();
            return VoodooRun::default();
        }
        let mut changed = false;
        // A new card, context, scale or sampling setting: start again
        // from the card's memory.
        let key = (settings.scale, settings.msaa, settings.anisotropy);
        if !card.mirror_attached() || self.voodoo_key() != Some(key) {
            card.set_mirror(false);
            card.set_mirror(true);
            self.drop_voodoo();
            changed = true;
        }
        let Some(recording) = card.take_mirror() else {
            return VoodooRun { shown: false, changed };
        };
        let shown = recording.shown();
        if self.voodoo.borrow().is_none() {
            let force = renderer == Renderer::OpenGl;
            let made = match setup_guard::begin(dir, VOODOO_SETUP_MARK, &self.setup_key, force) {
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
                    if let Some(took) = voodoo.reads_tried() {
                        let took = took.as_millis();
                        bus.log_string(&format!(
                            "[3DFX] OpenGL ES: tried in {took} ms whether it gives back what \
                             it drew"
                        ));
                    }
                    *self.voodoo.borrow_mut() = Some(voodoo);
                }
                Err(e) => return self.voodoo_fails(bus, renderer, e),
            }
        } else if self.voodoo.borrow().as_ref().is_some_and(VoodooGl::wants_compiler) {
            // From the frame after the setup on, whose mark has gone: a
            // driver that crashes on a kept program would be taken for one
            // that can't draw the card, and the program would stay.
            self.make_programs(bus, dir);
        }
        // A Banshee's picture needs its compositor, which may not compile
        // here: the software renderer draws it from then on.
        let problem = recording.scanout.as_ref().and_then(|_| {
            self.voodoo.borrow().as_ref()?.banshee_problem().map(str::to_string)
        });
        if let Some(problem) = problem {
            return self.voodoo_fails(bus, renderer, problem);
        }
        // Where the renderer can't give back what it drew, the card draws
        // all of it too, and does its 2D operations itself.
        let read_problem = {
            let voodoo = self.voodoo.borrow();
            voodoo
                .as_ref()
                .and_then(|v| v.read_problem())
                .map(str::to_string)
        };
        // The log says that, or why a Banshee's 2D operations stay in
        // software for want of their program: once, and again when another
        // renderer (a new `voodoo_msaa`) has another problem.
        let line = match &read_problem {
            Some(problem) => Some(format!(
                "[3DFX] The CPU draws everything too, as OpenGL's pixels can't be read \
                 back: {problem}"
            )),
            None if recording.scanout.is_some() => {
                let voodoo = self.voodoo.borrow();
                let problem = voodoo.as_ref().and_then(|v| v.gpu_2d_problem());
                problem.map(|p| format!("[3DFX] 2D operations stay on the CPU: {p}"))
            }
            None => None,
        };
        if let Some(line) = line.filter(|line| self.cpu_work_said.as_ref() != Some(line)) {
            bus.log_string(&line);
            self.cpu_work_said = Some(line);
        }
        changed |= self.voodoo.borrow_mut().as_mut().is_some_and(|voodoo| {
            voodoo.set_dither(settings.dither);
            voodoo.run(&self.gl, recording)
        });
        let Some(card) = bus.voodoo.as_mut() else {
            return VoodooRun { shown: false, changed };
        };
        // The card does its 2D operations with the renderer from now on,
        // until `set_mirror(false)` or `unlink` takes the link away, and
        // reads of the buffers get the renderer's pictures of them where
        // the settings ask for it.
        if read_problem.is_none() && !card.gpu_linked() {
            card.set_gpu_link(Some(Box::new(SharedGl {
                gl: self.gl.clone(),
                renderer: self.voodoo.clone(),
            })));
        }
        card.set_gpu_link_problem(read_problem);
        card.set_gpu_reads(settings.gpu_reads && card.gpu_linked());
        VoodooRun { shown, changed }
    }

    /// OpenGL can't draw the 3dfx card (`problem`): its own rasteriser
    /// draws it from now on, and the log says why once.
    fn voodoo_fails(&mut self, bus: &mut Bus, renderer: Renderer, problem: String) -> VoodooRun {
        self.voodoo_guard = None;
        if let Some(card) = bus.voodoo.as_mut() {
            card.set_mirror(false);
        }
        self.drop_voodoo();
        draws_in_software(bus, Card::Voodoo, renderer, &problem, true);
        self.voodoo_failed = Some(problem);
        VoodooRun { shown: false, changed: true }
    }

    /// Have OpenGL draw a ToadForce's triangles where `renderer` asks
    /// for it (`toadforce_on_gl`), or the card's own rasteriser
    /// otherwise. Called every frame: a new machine's card, or one whose
    /// link is to a context that is gone, gets the renderer, and a
    /// changed setting takes effect, `scale` (`toadforce_scale`)
    /// included. The renderer's setup is marked in
    /// `dir` (None marks none). True if the card's picture now comes from
    /// card memory again, which the frontend draws all of then.
    pub fn run_toadforce(
        &mut self,
        bus: &mut Bus,
        renderer: Renderer,
        scale: u32,
        dir: Option<&Path>,
    ) -> bool {
        // A frame went by since the renderer was set up, whatever the
        // card and the setting are now.
        self.toadforce_guard = None;
        if !bus.toadforce() {
            return false;
        }
        let problem = if toadforce_on_gl(renderer) {
            for note in self.toadforce.notes() {
                bus.log_string(&note);
            }
            let hosted = bus.toadforce_hosted() && self.toadforce.linked();
            // The renderer is there, but gave up in a draw.
            if let Some(problem) = self.toadforce.problem().filter(|_| hosted) {
                draws_in_software(bus, Card::ToadForce, renderer, problem, true);
            }
            if hosted && self.toadforce.scale().0 == scale {
                return false;
            }
            if hosted {
                // Another scale: the renderer starts over from what card
                // memory then holds.
                bus.toadforce_set_host(None);
                bus.vga.mark_dirty_full();
            }
            if self.toadforce.unmade() {
                let force = renderer == Renderer::OpenGl;
                match setup_guard::begin(dir, SETUP_MARK, &self.setup_key, force) {
                    setup_guard::Begin::Go(guard) => self.toadforce_guard = guard,
                    setup_guard::Begin::Crashed => {
                        self.toadforce.refuse(SETUP_CRASHED.to_string());
                    }
                }
                if self.toadforce.unmade() {
                    bus.log_string("[TOADFORCE] Setting up the OpenGL renderer");
                    bus.flush_log();
                }
            }
            let linked = self.toadforce.link(&self.gl, self.glsl, scale).map_err(str::to_string);
            for note in self.toadforce.notes() {
                bus.log_string(&note);
            }
            match linked {
                Ok(link) => {
                    bus.toadforce_set_host(Some(link));
                    bus.log_string("[TOADFORCE] OpenGL draws the card's triangles");
                    bus.flush_log();
                    return hosted;
                }
                Err(problem) => {
                    self.toadforce_guard = None;
                    Some(problem)
                }
            }
        } else {
            None
        };
        if let Some(problem) = problem {
            draws_in_software(bus, Card::ToadForce, renderer, &problem, true);
        }
        // A link to a renderer that doesn't draw, or to a context that is
        // gone, goes.
        if bus.toadforce_hosted() {
            bus.toadforce_set_host(None);
            bus.vga.mark_dirty_full();
            return true;
        }
        false
    }

    /// The ToadForce's picture to show this frame from the renderer's
    /// own copy of the surface on the screen, which is then not read
    /// back into card memory, and the card's gamma ramp. Without
    /// `wanted`, and where the renderer hasn't the surface, the picture
    /// comes from card memory as ever (None). Called every frame, before
    /// the frame's picture is made.
    pub fn toadforce_picture(&mut self, bus: &mut Bus, wanted: bool) -> Option<ToadForcePicture> {
        if !wanted || !self.toadforce.linked() || !bus.toadforce() {
            return None;
        }
        let surface = bus.toadforce_host_picture()?;
        Some(ToadForcePicture {
            surface,
            ramp: bus.toadforce_gamma(),
            version: self.toadforce.version(&surface)?,
        })
    }

    /// The card's picture as a texture, its size and the card's scale:
    /// the ToadForce's `toadforce` (`toadforce_picture`), or else the
    /// 3dfx card's that `run_voodoo` drew, each with `screen`'s pixels
    /// over it where they differ from `base` (the settings window,
    /// messages), compared in the rows of `over` alone
    /// (`overlay::band`). None if there is none to show.
    pub fn composite(
        &mut self,
        screen: &Frame,
        base: &Frame,
        toadforce: Option<&ToadForcePicture>,
        over: std::ops::Range<usize>,
    ) -> Option<(glow::Texture, (u32, u32), u32)> {
        if let Some(picture) = toadforce {
            let ramp = picture.ramp.as_ref();
            let shown =
                self.toadforce.composite(&picture.surface, ramp, screen, base, over)?;
            return Some(shown);
        }
        let mut voodoo = self.voodoo.borrow_mut();
        let voodoo = voodoo.as_mut()?;
        let (texture, size) = voodoo.composite(&self.gl, screen, base, over)?;
        Some((texture, size, voodoo.scale()))
    }

    /// The 3dfx card's picture as OpenGL last composed it, read back at
    /// the card's resolution (`VoodooGl::read_picture`).
    pub fn voodoo_picture(&self) -> Option<Frame> {
        self.voodoo.borrow().as_ref()?.read_picture(&self.gl)
    }

    /// The context is about to go: read back into card memory what only
    /// the GPU has of the cards' pixels, and take the cards' links to
    /// the renderers away. The next frame links them to the renderers of
    /// the context there is then.
    pub fn unlink(bus: &mut Bus) {
        if bus.toadforce_hosted() {
            bus.toadforce_set_host(None);
            bus.vga.mark_dirty_full();
        }
        if let Some(card) = bus.voodoo.as_mut()
            && card.gpu_linked()
        {
            card.set_gpu_link(None);
        }
    }
}

impl Drop for CardsGl {
    fn drop(&mut self) {
        // A link the card still has finds no renderer from now on.
        self.drop_voodoo();
        // The ToadForce's renderer deletes what it made as its slot goes.
    }
}
