//! The window and how the emulated picture fills it: the scale factor,
//! fullscreen, a fixed aspect ratio, the scaling filter and the CRT
//! shader. OpenGL 3 draws it (gl.rs), or where there is none SDL's own
//! renderer, without the shaders. With OpenGL, the 3dfx card's picture
//! can be drawn at a higher resolution (src/voodoo/gl.rs). Built without the
//! `gl` feature, there is only SDL's renderer (nogl.rs).

#[cfg(feature = "gl")]
mod gl;
#[cfg(not(feature = "gl"))]
#[path = "display/nogl.rs"]
mod gl;
pub mod audio_mix;
pub mod room_sound;
#[cfg(feature = "vr")]
mod stage;

use crate::config::{AspectRatio, Filter, Settings};
use crate::video::mono::Monochrome;
use crate::video::shader::{CrtSettings, Shader};
use crate::video::{self, Frame};
use gl::{GlScreen, NoGl};
use rust_dos::bus::Bus;
use rust_dos::config_ui::Layer;
use rust_dos::setup_guard;
use rust_dos::toadforce::{SETUP_CRASHED, SETUP_MARK};
use rust_dos::toadforce::Renderer as Renderer3d;
use rust_dos::voodoo::{Renderer, VoodooSettings};
use rust_dos::voodoo::{SETUP_CRASHED as VOODOO_SETUP_CRASHED, SETUP_MARK as VOODOO_SETUP_MARK};
use sdl3::VideoSubsystem;
use sdl3::pixels::PixelFormat;
use sdl3::render::{ScaleMode, Texture, TextureCreator, WindowCanvas};
use sdl3::surface::Surface;
use sdl3::video::{Window, WindowContext, WindowPos};
use std::cell::OnceCell;

/// The window's icon: packaging/linux/rust-dos.png scaled to 128x128.
static ICON_PNG: &[u8] = include_bytes!("../assets/rust-dos.png");

/// The size the picture is shown at, in the renderer's logical pixels: the
/// frame itself, or expanded to `aspect`. It only ever stretches.
pub fn display_size(width: u32, height: u32, aspect: AspectRatio) -> (u32, u32) {
    let Some((ratio_width, ratio_height)) = aspect.dimensions() else { return (width, height) };
    let width_scaled = u64::from(width) * u64::from(ratio_height);
    let height_scaled = u64::from(height) * u64::from(ratio_width);
    if width_scaled == height_scaled {
        (width, height)
    } else if width_scaled > height_scaled {
        (width, (width_scaled.div_ceil(u64::from(ratio_width))) as u32)
    } else {
        ((height_scaled.div_ceil(u64::from(ratio_height))) as u32, height)
    }
}

/// A coordinate in logical pixels (`logical` of them across the picture)
/// as the frame pixel under it (`frame` of them). Positions in the black
/// bars around the picture fall outside `0..frame`.
fn logical_to_frame(pos: i32, logical: u32, frame: u32) -> i32 {
    (pos as i64 * frame as i64).div_euclid(logical.max(1) as i64) as i32
}

/// Actual presentation damage and the producer's broader input candidates.
#[cfg(feature = "gl")]
#[derive(Clone)]
pub struct PresentRows {
    changed: std::ops::Range<usize>,
    candidates: Option<std::ops::Range<usize>>,
}

#[cfg(feature = "gl")]
impl From<std::ops::Range<usize>> for PresentRows {
    fn from(changed: std::ops::Range<usize>) -> Self {
        Self {
            changed,
            candidates: None,
        }
    }
}

pub struct Display<'a> {
    out: Output<'a>,
    frame: (u32, u32),
    scale: u32,
    fullscreen: bool,
    /// The window is never shown (`--hidden`), so it stays a window.
    hidden: bool,
    aspect: AspectRatio,
    filter: Filter,
    shader: Shader,
    crt: CrtSettings,
    /// Current tint; xBRZ applies it before filtering and uses it for captures.
    monochrome: Monochrome,
    /// What draws the picture, for the log.
    renderer: String,
    /// Why the shader the settings ask for isn't shown, if it isn't.
    warning: Option<String>,
    /// The picture as last shown, and whether the window must be drawn
    /// again whatever the picture: frames that show nothing new aren't
    /// uploaded or drawn, and those that do upload the rows that changed.
    shown: Vec<u8>,
    redraw: bool,
    /// Why OpenGL doesn't draw the 3dfx card although the settings ask for
    /// it, once said; and whether the last picture shown was the card's
    /// OpenGL drew, which the texture of `shown` isn't.
    voodoo_said: bool,
    voodoo_shown: bool,
    /// The mark that the 3dfx card's renderer is being set up, kept to
    /// the frame after (`setup_guard`).
    voodoo_guard: Option<setup_guard::SetupGuard>,
    /// The ToadForce's picture the host renderer shows from its own
    /// copy at the next `present` (`show_toadforce`).
    toadforce_picture: Option<rust_dos::toadforce::format::Surface>,
    /// The colours the picture's components show as, if not their own:
    /// the card's gamma ramp and the screen's gamma
    /// (`Bus::toadforce_gamma`).
    toadforce_ramp: Option<[u32; 256]>,
    /// Whether the log said why OpenGL doesn't draw the ToadForce.
    toadforce_said: bool,
    /// The mark that the ToadForce's renderer is being set up, kept to
    /// the frame after (`setup_guard`).
    toadforce_guard: Option<setup_guard::SetupGuard>,
    /// The layer over the picture last shown (a manual's page), by its
    /// generation.
    layer_shown: Option<u64>,
    /// The refresh rate of the display the window is on, where SDL knows
    /// it.
    refresh_hz: Option<f64>,
    /// The frame pixel the mouse was last over on the 3D scene's screen,
    /// where it stays while the mouse is off the screen.
    #[cfg(feature = "vr")]
    picked: std::cell::Cell<(i32, i32)>,
}

/// What draws the picture.
enum Output<'a> {
    Gl(Box<GlScreen>),
    /// SDL's renderer, where there is no OpenGL 3: no CRT shaders. The
    /// texture is the picture, `frame` pixels big.
    Sdl {
        canvas: WindowCanvas,
        creator: &'a TextureCreator<WindowContext>,
        texture: Texture<'a>,
        /// The layer over the picture, and its generation, once there is
        /// one.
        layer: Option<(Texture<'a>, u64)>,
    },
}

impl Output<'_> {
    fn window(&self) -> &Window {
        match self {
            Output::Gl(gl) => gl.window(),
            Output::Sdl { canvas, .. } => canvas.window(),
        }
    }

    fn window_mut(&mut self) -> &mut Window {
        match self {
            Output::Gl(gl) => gl.window_mut(),
            Output::Sdl { canvas, .. } => canvas.window_mut(),
        }
    }
}

impl<'a> Display<'a> {
    /// The window's size before the first frame: the text mode picture at
    /// the settings' scale and aspect.
    pub fn window_size(settings: &Settings) -> (u32, u32) {
        let (w, h) = display_size(video::SCREEN_WIDTH, video::SCREEN_HEIGHT, settings.aspect);
        let scale = settings.scale.max(1);
        (w * scale, h * scale)
    }

    /// Open the window, drawn with OpenGL 3 or else SDL's renderer, whose
    /// textures come from `textures`. A `hidden` window isn't shown.
    pub fn open(
        video: &VideoSubsystem,
        title: &str,
        settings: &Settings,
        textures: &'a OnceCell<TextureCreator<WindowContext>>,
        hidden: bool,
    ) -> Result<Self, String> {
        let frame = (video::SCREEN_WIDTH, video::SCREEN_HEIGHT);
        let size = Self::window_size(settings);
        let mut warning = None;
        let (out, renderer) = match GlScreen::open(video, title, size, hidden) {
            Ok(mut gl) => {
                if let Err(problem) = gl.select(settings.shader, settings.filter) {
                    warning = Some(problem);
                }
                gl.set_color_mask(settings.monochrome == Monochrome::Off);
                gl.set_crt(settings.crt);
                gl.set_scale_lines(settings.voodoo.scale_shader);
                let renderer = gl.renderer().to_string();
                (Output::Gl(Box::new(gl)), renderer)
            }
            Err(NoGl { window, reason }) => {
                // What was asked of OpenGL isn't for SDL's renderer.
                // SAFETY: it only resets SDL's settings for new contexts.
                unsafe { sdl3::sys::video::SDL_GL_ResetAttributes() };
                let window = match window {
                    Some(window) => window,
                    None => {
                        let mut builder = video.window(title, size.0, size.1);
                        builder.position_centered();
                        if hidden {
                            builder.hidden();
                        }
                        builder.build().map_err(|e| e.to_string())?
                    }
                };
                let canvas =
                    sdl3::render::create_renderer(window, None).map_err(|e| e.to_string())?;
                let creator = textures.get_or_init(|| canvas.texture_creator());
                let texture = create_texture(creator, frame, settings.filter)?;
                if settings.shader != Shader::None {
                    warning = Some(format!(
                        "shader={} needs OpenGL 3, which isn't available ({})",
                        settings.shader.name(),
                        reason
                    ));
                }
                let name = &canvas.renderer_name;
                let renderer = format!("SDL renderer {} (no OpenGL 3: {})", name, reason);
                (Output::Sdl { canvas, creator, texture, layer: None }, renderer)
            }
        };
        let mut display = Self {
            out,
            frame,
            scale: settings.scale,
            fullscreen: false,
            hidden,
            aspect: settings.aspect,
            filter: settings.filter,
            shader: settings.shader,
            crt: settings.crt,
            monochrome: settings.monochrome,
            renderer,
            warning,
            shown: Vec::new(),
            redraw: true,
            voodoo_said: false,
            voodoo_shown: false,
            voodoo_guard: None,
            toadforce_picture: None,
            toadforce_ramp: None,
            toadforce_said: false,
            toadforce_guard: None,
            layer_shown: None,
            refresh_hz: None,
            #[cfg(feature = "vr")]
            picked: std::cell::Cell::new((0, 0)),
        };
        // For the window managers and taskbars that take the icon from the
        // window rather than from rust-dos.desktop. The test below keeps
        // the icon decoding, so there is nothing to report.
        let _ = set_icon(display.out.window_mut());
        display.set_fullscreen(settings.fullscreen)?;
        display.update_refresh_rate();
        Ok(display)
    }

    /// The window the picture is in.
    pub fn window(&self) -> &Window {
        self.out.window()
    }

    /// What draws the picture: OpenGL and its version, or SDL's renderer.
    pub fn renderer(&self) -> &str {
        &self.renderer
    }

    /// Why the shader the settings asked for at the start isn't shown.
    pub fn shader_warning(&self) -> Option<&str> {
        self.warning.as_deref()
    }

    /// Draw the window again at the next frame, whatever the picture: it
    /// was resized or uncovered.
    /// Whether the window must be drawn anew at the next `present`.
    pub fn wants_redraw(&self) -> bool {
        self.redraw
    }

    pub fn redraw(&mut self) {
        self.redraw = true;
        // The window may have moved to another display.
        self.update_refresh_rate();
    }

    fn update_refresh_rate(&mut self) {
        let display = self.out.window_mut().get_display();
        self.refresh_hz = display
            .and_then(|d| d.get_mode())
            .ok()
            .map(|mode| mode.refresh_rate as f64)
            .filter(|&hz| hz > 0.0);
    }

    /// Whether the display shows frames at `hz`, as far as SDL knows: a
    /// display with a variable refresh rate goes up to its own, and no
    /// faster. SDL rounds the rate down to whole hertz.
    pub fn shows_hz(&self, hz: f64) -> bool {
        self.refresh_hz.is_none_or(|max| hz < max + 1.0)
    }

    /// Follow the picture's size, which the video mode sets.
    pub fn set_frame_size(&mut self, width: u32, height: u32) -> Result<(), String> {
        if (width, height) == self.frame {
            return Ok(());
        }
        self.frame = (width, height);
        self.redraw = true;
        if let Output::Sdl { creator, texture, .. } = &mut self.out {
            *texture = create_texture(creator, self.frame, self.filter)?;
        }
        self.layout()
    }

    /// Take on the display settings: scale, fullscreen, aspect, filter,
    /// shader, the CRT look's own and the monochrome tube's missing mask. A
    /// shader that can't be shown is the error, once the rest is done; the
    /// setting stays, to be saved.
    pub fn apply(&mut self, settings: &Settings) -> Result<(), String> {
        let mut problem = None;
        self.redraw = true;
        self.crt = settings.crt;
        self.monochrome = settings.monochrome;
        if let Output::Gl(gl) = &mut self.out {
            gl.set_color_mask(settings.monochrome == Monochrome::Off);
            gl.set_crt(settings.crt);
            gl.set_scale_lines(settings.voodoo.scale_shader);
        }
        if (settings.shader, settings.filter) != (self.shader, self.filter) {
            let new_shader = settings.shader != self.shader;
            self.shader = settings.shader;
            self.filter = settings.filter;
            match &mut self.out {
                Output::Gl(gl) => {
                    if let Err(e) = gl.select(self.shader, self.filter)
                        && new_shader
                    {
                        problem = Some(e);
                    }
                }
                Output::Sdl { texture, .. } => {
                    set_scale_mode(texture, self.filter);
                    if new_shader && self.shader != Shader::None {
                        problem = Some("CRT shaders need OpenGL 3, which isn't available here".to_string());
                    }
                }
            }
        }
        let resize = (settings.scale, settings.aspect) != (self.scale, self.aspect);
        self.scale = settings.scale;
        self.aspect = settings.aspect;
        if settings.fullscreen != self.fullscreen {
            self.set_fullscreen(settings.fullscreen)?;
        } else if resize {
            self.layout()?;
        }
        problem.map_or(Ok(()), Err)
    }

    fn set_fullscreen(&mut self, on: bool) -> Result<(), String> {
        // SDL makes a hidden window fullscreen only once it is shown, and
        // until then it would keep its first size, whatever the picture's.
        let on = on && !self.hidden;
        // (Without a display mode set, SDL's fullscreen is the desktop's.)
        self.out.window_mut().set_fullscreen(on).map_err(|e| e.to_string())?;
        self.fullscreen = on;
        self.layout()
    }

    /// Outside fullscreen, a window to fit the picture at its display
    /// size. SDL's renderer letterboxes it through its logical size;
    /// OpenGL does at each frame.
    fn layout(&mut self) -> Result<(), String> {
        self.redraw = true;
        let (w, h) = display_size(self.frame.0, self.frame.1, self.aspect);
        if let Output::Sdl { canvas, .. } = &mut self.out {
            let letterbox = sdl3::sys::render::SDL_LOGICAL_PRESENTATION_LETTERBOX;
            canvas.set_logical_size(w, h, letterbox).map_err(|e| e.to_string())?;
        }
        if !self.fullscreen {
            fit_window(self.out.window_mut(), w, h, self.scale);
        }
        Ok(())
    }

    /// Where `renderer` (`Settings::voodoo_renderer`) asks for OpenGL in
    /// a run that is `deterministic` or not (`Renderer::wants_opengl`),
    /// draw what the 3dfx card recorded with OpenGL; true if its picture
    /// is the one to show (`present`'s `voodoo`). Otherwise the card
    /// stops recording, and its own rasterizer draws. Outside a
    /// deterministic run the card does its 2D operations with the
    /// renderer too (`voodoo::gpu`); a deterministic run leaves them on
    /// the CPU, as the GPU's pixels depend on the host's GPU and the
    /// scale. The renderer's setup is marked (`setup_guard`), so that
    /// `auto` leaves a driver that crashed in it alone at the next start.
    pub fn run_voodoo(
        &mut self,
        bus: &mut Bus,
        renderer: Renderer,
        settings: &VoodooSettings,
        deterministic: bool,
    ) -> bool {
        // A frame went by since the renderer was set up.
        self.voodoo_guard = None;
        let want = renderer.wants_opengl(deterministic);
        let gpu_2d = !deterministic;
        let problem = match &mut self.out {
            Output::Gl(gl) => {
                let Some(card) = bus.voodoo.as_mut() else {
                    gl.drop_voodoo();
                    return false;
                };
                if !want || gl.voodoo_problem().is_some() {
                    card.set_mirror(false);
                    gl.drop_voodoo();
                    gl.voodoo_problem().filter(|_| want).map(str::to_string)
                } else {
                    // A new card, scale or sampling setting: start again
                    // from its memory.
                    if !card.mirror_attached()
                        || gl.voodoo_scale() != Some((settings.scale, settings.msaa, settings.anisotropy))
                    {
                        card.set_mirror(false);
                        card.set_mirror(true);
                        gl.drop_voodoo();
                        self.redraw = true;
                    }
                    let Some(recording) = card.take_mirror() else { return false };
                    let shown = recording.shown();
                    // Making the renderer runs the graphics driver's
                    // compiler, and a driver that crashes there ends
                    // rust-dos. The next run on that driver draws in
                    // software, unless the setting is `opengl`.
                    if gl.voodoo_unmade() {
                        let key = format!("{} {}", env!("CARGO_PKG_VERSION"), self.renderer);
                        let dir = rust_dos::config::user_dir();
                        let force = renderer == Renderer::OpenGl;
                        match setup_guard::begin(dir.as_deref(), VOODOO_SETUP_MARK, &key, force) {
                            setup_guard::Begin::Go(guard) => {
                                self.voodoo_guard = guard;
                                bus.log_string("[3DFX] Setting up the OpenGL renderer");
                                bus.flush_log();
                            }
                            // `run_voodoo` gives the reason, which the
                            // log says below.
                            setup_guard::Begin::Crashed => {
                                gl.voodoo_refuse(VOODOO_SETUP_CRASHED.to_string())
                            }
                        }
                    }
                    let Some(card) = bus.voodoo.as_mut() else { return false };
                    match gl.run_voodoo(
                        recording,
                        settings.scale,
                        settings.msaa,
                        settings.anisotropy,
                        settings.dither,
                    ) {
                        Ok(changed) => {
                            // The frame `present` gets does not change with
                            // the card's picture, which the software
                            // renderer no longer draws into it.
                            self.redraw |= changed;
                            // The card does its 2D operations with the
                            // renderer from now on, until `set_mirror(false)`
                            // takes the link away.
                            if gpu_2d && !card.gpu_linked() && gl.voodoo_scale().is_some() {
                                card.set_gpu_link(Some(gl.voodoo_link()));
                            }
                            // Reads of the buffers get the renderer's
                            // pictures of them, if asked for, where the
                            // card has a link to it.
                            card.set_gpu_reads(settings.gpu_reads && card.gpu_linked());
                            return shown;
                        }
                        Err(e) => {
                            self.voodoo_guard = None;
                            card.set_mirror(false);
                            Some(e)
                        }
                    }
                }
            }
            Output::Sdl { .. } => {
                (want && bus.voodoo.is_some()).then(|| "there is no OpenGL 3 here".to_string())
            }
        };
        if let Some(problem) = problem
            && !std::mem::replace(&mut self.voodoo_said, true)
        {
            bus.log_string(&format!(
                "[3DFX] renderer={}: {}; the software renderer draws",
                renderer.name(),
                problem
            ));
        }
        false
    }

    /// Have the window's OpenGL draw a ToadForce's triangles
    /// (`toadforce::gl`), with `renderer` `auto` or `opengl`, or the
    /// card's own rasteriser with `software`. A deterministic run draws
    /// in software whatever the setting, as the GPU's pixels depend on
    /// the host's GPU. Called every frame: a new machine's card gets the
    /// renderer, and a changed setting takes effect.
    pub fn run_toadforce(&mut self, bus: &mut Bus, renderer: Renderer3d, deterministic: bool) {
        // A frame went by since the renderer was set up, whatever the
        // card and the setting are now.
        self.toadforce_guard = None;
        if !bus.toadforce() {
            return;
        }
        let want = renderer != Renderer3d::Software && !deterministic;
        let problem = match &mut self.out {
            Output::Gl(gl) if want => {
                for note in gl.toadforce_notes() {
                    bus.log_string(&note);
                }
                // The card has no renderer yet, or the link of a
                // window that is gone.
                if bus.toadforce_hosted() && gl.toadforce_linked() {
                    return;
                }
                // Making the renderer runs the graphics driver's
                // compiler and draws a test, and a driver that crashes
                // there ends rust-dos. The log says where it was, and
                // the next run on that driver draws in software.
                if gl.toadforce_unmade() {
                    let key = format!("{} {}", env!("CARGO_PKG_VERSION"), self.renderer);
                    let dir = rust_dos::config::user_dir();
                    let force = renderer == Renderer3d::OpenGl;
                    match setup_guard::begin(dir.as_deref(), SETUP_MARK, &key, force) {
                        setup_guard::Begin::Go(guard) => self.toadforce_guard = guard,
                        setup_guard::Begin::Crashed => {
                            bus.log_string(&format!("[TOADFORCE] {SETUP_CRASHED}"));
                            gl.toadforce_refuse(SETUP_CRASHED.to_string());
                        }
                    }
                    if gl.toadforce_unmade() {
                        bus.log_string("[TOADFORCE] Setting up the OpenGL renderer");
                        bus.flush_log();
                    }
                }
                let linked = gl.toadforce_link().map_err(str::to_string);
                for note in gl.toadforce_notes() {
                    bus.log_string(&note);
                }
                match linked {
                    Ok(link) => {
                        bus.toadforce_set_host(Some(link));
                        bus.log_string("[TOADFORCE] OpenGL draws the card's triangles");
                        bus.flush_log();
                        return;
                    }
                    Err(e) => {
                        self.toadforce_guard = None;
                        Some(e)
                    }
                }
            }
            Output::Sdl { .. } if want => Some("there is no OpenGL 3 here".to_string()),
            _ => None,
        };
        if bus.toadforce_hosted() {
            bus.toadforce_set_host(None);
            self.redraw = true;
        }
        // `auto` settles for the software renderer without a word.
        if let Some(problem) = problem.filter(|_| renderer == Renderer3d::OpenGl)
            && !std::mem::replace(&mut self.toadforce_said, true)
        {
            bus.log_string(&format!(
                "[TOADFORCE] renderer=opengl: {problem}; the software renderer draws"
            ));
        }
    }

    /// Whether OpenGL shows a ToadForce's picture this frame from the
    /// host renderer's own copy of the surface on the screen, which is
    /// then not read back into card memory: `present`'s `voodoo` is
    /// the machine's picture without what is drawn over it, as for the
    /// 3dfx card's. Without `wanted`, and where the renderer hasn't
    /// the surface, the picture comes from card memory as ever. Called
    /// every frame, before the machine's picture is drawn.
    pub fn show_toadforce(&mut self, bus: &mut Bus, wanted: bool) -> bool {
        self.toadforce_picture = None;
        let linked = matches!(&self.out, Output::Gl(gl) if gl.toadforce_linked());
        if !wanted || !linked || !bus.toadforce() {
            return false;
        }
        self.toadforce_picture = bus.toadforce_host_picture();
        self.toadforce_ramp = bus.toadforce_gamma();
        // The frame `present` gets doesn't change with the card's
        // picture.
        self.redraw |= self.toadforce_picture.is_some();
        self.toadforce_picture.is_some()
    }

    /// Show `frame`, which must be as big as the last `set_frame_size`,
    /// if it differs from the one shown or the window needs drawing. The
    /// display keeps the changed rows to compare the next picture with.
    /// With `voodoo`, the machine's picture without what is drawn over it,
    /// OpenGL shows the 3dfx card's picture it drew instead
    /// (`run_voodoo`), with what `frame` has over it.
    ///
    /// `layer` goes over the picture, at as many of the window's pixels as
    /// it has (`output_scale`).
    pub fn present(&mut self, frame: &mut Frame, voodoo: Option<&Frame>, layer: Option<&Layer>) -> Result<(), String> {
        self.present_rows(frame, voodoo, layer, 0..frame.height as usize, None)
    }

    /// Present a persistent composition, comparing only rows that may
    /// have changed since the last presentation. Keep its pixels in place
    /// so the next composition can restore just its dirty rows.
    /// For xBRZ, `base` keeps overlays out of native edge detection.
    pub fn present_rows(
        &mut self,
        frame: &Frame,
        voodoo: Option<&Frame>,
        layer: Option<&Layer>,
        candidates: std::ops::Range<usize>,
        base: Option<&Frame>,
    ) -> Result<(), String> {
        let row_bytes = frame.width as usize * 4;
        // The layer covers the 3dfx card's picture.
        let voodoo = voodoo.filter(|_| layer.is_none());
        let layer_changed = layer.map(|l| l.generation) != self.layer_shown;
        self.layer_shown = layer.map(|l| l.generation);
        // The prepared input owns xBRZ damage, including hidden base and
        // coverage-only changes. Give it a turn even with no RGBA damage.
        let xbrz = matches!(&self.out, Output::Gl(gl) if gl.active() == Shader::Xbrz);
        let rows = if self.redraw
            || layer_changed
            || self.shown.len() != frame.rgba.len()
            || self.voodoo_shown && voodoo.is_none()
        {
            0..frame.height as usize
        } else {
            match video::changed_rows_in(&self.shown, &frame.rgba, row_bytes, candidates.clone()) {
                Some(rows) => rows,
                None if xbrz => 0..0,
                None => {
                    // The 3D scene is drawn every frame all the same.
                    #[cfg(feature = "vr")]
                    if let Output::Gl(gl) = &mut self.out {
                        gl.render_stage();
                    }
                    return Ok(());
                }
            }
        };
        self.redraw = false;
        let updated = rows.start * row_bytes..rows.end * row_bytes;
        let display = display_size(frame.width, frame.height, self.aspect);
        let shown = match &mut self.out {
            Output::Gl(gl) => {
                #[cfg(feature = "gl")]
                let rows = PresentRows {
                    changed: rows,
                    candidates: Some(candidates),
                };
                let toadforce = self.toadforce_picture.take();
                self.voodoo_shown = voodoo.is_some_and(|base| match toadforce {
                    Some(surface) => {
                        let ramp = self.toadforce_ramp.as_ref();
                        gl.present_toadforce(&surface, ramp, frame, base, display)
                    }
                    None => gl.present_voodoo(frame, base, display),
                });
                if !self.voodoo_shown
                    && let Err(error) =
                        gl.present(frame, base, rows, display, layer, self.monochrome)
                {
                    let warning = format!("xBRZ couldn't prepare this frame: {error}");
                    eprintln!("[DISPLAY] {warning}");
                    self.warning = Some(warning);
                    self.shader = Shader::None;
                    gl.select(Shader::None, self.filter)?;
                    gl.present(
                        frame,
                        None,
                        0..frame.height as usize,
                        display,
                        layer,
                        self.monochrome,
                    )?;
                }
                Ok(())
            }
            Output::Sdl { canvas, creator, texture, layer: layer_texture } => {
                let height = (rows.end - rows.start) as u32;
                let rect = sdl3::rect::Rect::new(0, rows.start as i32, frame.width, height);
                let pixels = &frame.rgba[rows.start * row_bytes..rows.end * row_bytes];
                texture.update(Some(rect), pixels, row_bytes).map_err(|e| e.to_string())?;
                canvas.clear();
                // Stretched over the whole logical size: that is the 4:3
                // correction.
                canvas.copy(texture, None, None).map_err(|e| e.to_string())?;
                if let Some(layer) = layer {
                    let picture = &layer.picture;
                    let fits = layer_texture.as_ref().is_some_and(|(t, _)| {
                        let q = t.query();
                        (q.width, q.height) == (picture.width, picture.height)
                    });
                    if !fits {
                        let mut new = create_texture(creator, (picture.width, picture.height), Filter::Linear)?;
                        new.set_scale_mode(ScaleMode::Linear);
                        *layer_texture = Some((new, u64::MAX));
                    }
                    let (t, generation) = layer_texture.as_mut().expect("the layer's texture");
                    if *generation != layer.generation {
                        t.update(None, &picture.rgba, picture.width as usize * 4)
                            .map_err(|e| e.to_string())?;
                        *generation = layer.generation;
                    }
                    // In logical pixels, which the picture is stretched over.
                    let (sx, sy) = (display.0 as f32 / frame.width as f32, display.1 as f32 / frame.height as f32);
                    let (x, y, w, h) = layer.rect;
                    let to = sdl3::render::FRect::new(x * sx, y * sy, w * sx, h * sy);
                    canvas.copy(t, None, Some(to)).map_err(|e| e.to_string())?;
                }
                canvas.present();
                Ok(())
            }
        };
        if self.shown.len() == frame.rgba.len() {
            self.shown[updated.clone()].copy_from_slice(&frame.rgba[updated]);
        } else {
            self.shown.clone_from(&frame.rgba);
        }
        shown
    }

    /// The size screenshots and recordings of a `width` x `height` picture
    /// through the CRT shader are: the size the window shows it at. None
    /// where the window shows it without a shader.
    pub fn shaded_size(&self, width: u32, height: u32) -> Option<(u32, u32)> {
        match &self.out {
            Output::Gl(gl) => gl.capture_size(display_size(width, height, self.aspect), false),
            Output::Sdl { .. } => None,
        }
    }

    /// The 3dfx card's picture as OpenGL drew and composed it last
    /// (`run_voodoo`, `present`), with what was drawn over it, at the
    /// card's resolution; None while OpenGL doesn't show it.
    pub fn voodoo_picture(&mut self) -> Option<Frame> {
        match &mut self.out {
            Output::Gl(gl) if self.voodoo_shown => gl.voodoo_picture(),
            _ => None,
        }
    }

    /// `frame` through the CRT shader, as the window shows it, for a
    /// screenshot or a recording; None where the window shows it without
    /// one, unless `plain` asks for the picture as the window scales it
    /// (the debug server's `shader=true`). Drawing it again and reading
    /// it back takes time, so only captures that show the shader ask for
    /// it.
    pub fn shaded(&mut self, frame: &Frame, base: &Frame, plain: bool) -> Option<Frame> {
        match &mut self.out {
            Output::Gl(gl) => gl.capture(
                frame,
                base,
                self.monochrome,
                display_size(frame.width, frame.height, self.aspect),
                plain,
            ),
            Output::Sdl { .. } => None,
        }
    }

    /// The frame pixel under a mouse position: in logical pixels from
    /// SDL's renderer, in window coordinates with OpenGL. Outside the
    /// picture (the black bars of fullscreen, the bezel of a curved
    /// shader) the result is outside the frame.
    /// How many of the window's pixels a frame pixel is shown at, across
    /// and down.
    pub fn output_scale(&self) -> (f64, f64) {
        let display = display_size(self.frame.0, self.frame.1, self.aspect);
        let size = match &self.out {
            Output::Gl(gl) => gl.window().size_in_pixels(),
            Output::Sdl { canvas, .. } => canvas.output_size().unwrap_or(display),
        };
        let (_, _, w, h) = letterbox(size, display);
        (w as f64 / self.frame.0.max(1) as f64, h as f64 / self.frame.1.max(1) as f64)
    }

    /// How many frame pixels a pixel of mouse motion on the window (in
    /// its events' units) is, across and down.
    pub fn frame_scale(&self) -> (f64, f64) {
        let display = display_size(self.frame.0, self.frame.1, self.aspect);
        // In the window's units for both: SDL3 leaves the events of SDL's
        // renderer in them too, not in its logical size.
        let (_, _, w, h) = letterbox(self.out.window().size(), display);
        (self.frame.0 as f64 / w.max(1) as f64, self.frame.1 as f64 / h.max(1) as f64)
    }

    pub fn to_frame(&self, x: f32, y: f32) -> (i32, i32) {
        let display = display_size(self.frame.0, self.frame.1, self.aspect);
        match &self.out {
            #[cfg(feature = "vr")]
            Output::Gl(gl) if let Some(stage) = gl.stage() => {
                if let Some(uv) = stage.pick(pixel_under(gl.window(), (x, y))) {
                    let texture = stage.screen_size(display);
                    let flat = CrtSettings { curvature: 0, ..self.crt };
                    self.picked.set(screen_to_frame((uv.x, uv.y), texture, display, self.frame, (gl.active(), flat)));
                }
                self.picked.get()
            }
            Output::Gl(gl) => {
                let window = gl.window();
                let look = (gl.active(), self.crt);
                let (ws, ds) = (window.size(), window.size_in_pixels());
                window_to_frame((x, y), ws, ds, display, self.frame, look)
            }
            Output::Sdl { canvas, .. } => {
                // SDL3 leaves the events in the window's units: the
                // renderer says where they are in its logical size.
                let (mut lx, mut ly) = (0.0, 0.0);
                // SAFETY: the renderer is alive, and SDL only writes the two.
                unsafe {
                    use sdl3::sys::render::SDL_RenderCoordinatesFromWindow;
                    SDL_RenderCoordinatesFromWindow(canvas.raw(), x, y, &mut lx, &mut ly)
                };
                let (lx, ly) = (lx.floor() as i32, ly.floor() as i32);
                (
                    logical_to_frame(lx, display.0, self.frame.0),
                    logical_to_frame(ly, display.1, self.frame.1),
                )
            }
        }
    }
}

/// What has to be done before SDL starts for a VR headset to work: Xlib
/// made safe for the headset's thread, and SDL told what the headset's
/// session needs of the window's OpenGL context.
#[cfg_attr(not(feature = "vr"), allow(unused_variables))]
pub fn before_headset(vr: &rust_dos::vr::VrSettings) {
    #[cfg(feature = "vr")]
    stage::before_sdl(vr);
}

/// Write what the OpenXR runtime and OpenGL offer a VR headset to the
/// console and vr-probe.log (`--vr-probe`).
#[cfg_attr(not(feature = "vr"), allow(unused_variables))]
pub fn vr_probe(video: &sdl3::VideoSubsystem, vr: &rust_dos::vr::VrSettings) {
    #[cfg(feature = "vr")]
    stage::probe(video, vr);
    #[cfg(not(feature = "vr"))]
    println!("This build has no VR");
}

/// What a VR headset's controllers do to the machine at a frame.
#[derive(Clone, Copy, Debug, Default)]
pub struct VrControl {
    /// The frame pixel the laser points at, if it is on the screen.
    pub pointer: Option<(i32, i32)>,
    /// The mouse's left and right buttons.
    pub buttons: [bool; 2],
    /// The controllers as a gamepad, while they are one.
    pub pad: Option<rust_dos::padmap::PadSnapshot>,
    /// The menu button's presses so far: each opens or closes the
    /// settings window.
    pub menu_presses: u32,
    /// The VFX1's head tracker and puck, while the headset wears it.
    pub vfx1: Option<rust_dos::vfx1::Tracking>,
}

/// The 3D scene (`[vr]`).
#[cfg(feature = "vr")]
impl Display<'_> {
    /// Show the picture in the 3D scene of `settings`; what is worth
    /// saying about it.
    pub fn open_stage(&mut self, settings: &rust_dos::vr::VrSettings) -> Vec<String> {
        self.redraw = true;
        match &mut self.out {
            Output::Gl(gl) => gl.open_stage(settings).unwrap_or_else(|e| vec![format!("[VR] No 3D scene: {}", e)]),
            Output::Sdl { .. } => vec!["[VR] The 3D scene needs OpenGL 3, which isn't available here".to_string()],
        }
    }

    fn stage_mut(&mut self) -> Option<&mut stage::Stage> {
        match &mut self.out {
            Output::Gl(gl) => gl.stage_mut(),
            Output::Sdl { .. } => None,
        }
    }

    /// Whether the picture is shown in the 3D scene, which is drawn every
    /// frame, changed or not.
    pub fn every_frame(&self) -> bool {
        matches!(&self.out, Output::Gl(gl) if gl.stage().is_some())
    }

    /// Whether a VR headset shows the scene, or could.
    pub fn has_headset(&self) -> bool {
        matches!(&self.out, Output::Gl(gl) if gl.stage().is_some_and(|s| s.has_headset()))
    }

    /// A click at the window's point (`x`, `y`) on something of the 3D
    /// scene's (a lamp, a camera) rather than the screen: done, and true.
    pub fn click_scene(&mut self, x: f32, y: f32) -> bool {
        let Output::Gl(gl) = &mut self.out else { return false };
        let at = pixel_under(gl.window(), (x, y));
        gl.stage_mut().is_some_and(|stage| stage.click(at))
    }

    /// The mouse at the window's point (`x`, `y`): a key of the 3D scene's
    /// keyboard there shows lit.
    pub fn hover_scene(&mut self, x: f32, y: f32) {
        let Output::Gl(gl) = &mut self.out else { return };
        let at = pixel_under(gl.window(), (x, y));
        if let Some(stage) = gl.stage_mut() {
            stage.hover(at);
        }
    }

    /// Turn the window's camera by mouse motion.
    pub fn camera_look(&mut self, dx: f32, dy: f32) {
        if let Some(stage) = self.stage_mut() {
            stage.camera_mut().look(dx, dy);
        }
    }

    /// Slide the window's camera sideways and up by mouse motion.
    pub fn camera_pan(&mut self, dx: f32, dy: f32) {
        if let Some(stage) = self.stage_mut() {
            stage.camera_mut().pan(dx, dy);
        }
    }

    /// Move the window's camera ahead (back, below 0) by mouse motion.
    pub fn camera_dolly(&mut self, d: f32) {
        if let Some(stage) = self.stage_mut() {
            stage.camera_mut().dolly(d);
        }
    }

    /// Move the window's camera up (down, below 0) by `metres`.
    pub fn camera_rise(&mut self, metres: f32) {
        if let Some(stage) = self.stage_mut() {
            stage.camera_mut().rise(metres);
        }
    }

    /// The camera back where the scene starts, and the headset centred.
    pub fn recenter(&mut self) {
        if let Some(stage) = self.stage_mut() {
            stage.recenter();
        }
    }

    /// Mark the real keyboard with a controller in the headset: false
    /// without one.
    pub fn mark_vr_keyboard(&mut self) -> bool {
        self.stage_mut().is_some_and(|stage| stage.mark_keyboard())
    }

    /// A key of the host's was pressed, for the headset.
    pub fn vr_key_pressed(&mut self) {
        if let Some(stage) = self.stage_mut() {
            stage.key_pressed();
        }
    }

    /// The headset's events; what is worth saying.
    pub fn poll_headset(&mut self) -> Vec<String> {
        match &mut self.out {
            Output::Gl(gl) => gl.poll_stage(),
            Output::Sdl { .. } => Vec::new(),
        }
    }

    /// The PC's lights in the scene, as the machine's are.
    pub fn set_leds(&mut self, leds: rust_dos::vr::Leds) {
        if let Some(stage) = self.stage_mut() {
            stage.set_leds(leds);
        }
    }

    /// Where the scene's camera saves its pictures.
    pub fn set_capture_dir(&mut self, dir: &std::path::Path) {
        if let Some(stage) = self.stage_mut() {
            stage.set_capture_dir(dir);
        }
    }

    /// The running game's manuals, for the booklet in the scene.
    pub fn set_manuals(&mut self, manuals: &[std::path::PathBuf]) {
        if let Some(stage) = self.stage_mut() {
            stage.set_manuals(manuals);
        }
    }

    /// Take on the `[vr]` settings: the scene shown or not, in the window
    /// or a headset, as `mode` says. What is worth saying about it.
    pub fn apply_vr(&mut self, settings: &rust_dos::vr::VrSettings) -> Vec<String> {
        self.redraw = true;
        match &mut self.out {
            Output::Gl(gl) => gl.apply_stage(settings),
            Output::Sdl { .. } if settings.mode != rust_dos::vr::VrMode::Off => {
                vec!["[VR] The 3D scene needs OpenGL 3, which isn't available here".to_string()]
            }
            Output::Sdl { .. } => Vec::new(),
        }
    }

    /// What the headset's controllers do, while it shows the scene.
    pub fn vr_input(&self) -> Option<VrControl> {
        let Output::Gl(gl) = &self.out else { return None };
        let stage = gl.stage()?;
        let input = stage.input()?;
        let display = display_size(self.frame.0, self.frame.1, self.aspect);
        let pointer = input.pointer.map(|uv| {
            let texture = stage.screen_size(display);
            let flat = CrtSettings { curvature: 0, ..self.crt };
            screen_to_frame((uv.x, uv.y), texture, display, self.frame, (gl.active(), flat))
        });
        let vfx1 = stage.vfx1();
        Some(VrControl { pointer, buttons: input.buttons, pad: input.pad, menu_presses: input.menu_presses, vfx1 })
    }

    /// The keys typed on the keyboard in the scene since, for the machine.
    pub fn vr_keys(&mut self) -> Vec<rust_dos::vr::KeyEvent> {
        self.stage_mut().map_or_else(Vec::new, |stage| stage.take_keys())
    }

    /// The VFX1 on the desk of the scene (`[vfx1]`), or not.
    pub fn set_vfx1(&mut self, there: bool) {
        if let Some(stage) = self.stage_mut() {
            stage.set_vfx1(there);
        }
    }

    /// The pictures the VFX1's eyes see, `width` degrees across.
    pub fn show_vfx1_eyes(&mut self, left: &Frame, right: &Frame, width: f32) {
        if let Output::Gl(gl) = &mut self.out {
            gl.show_vfx1_eyes(left, right, width);
        }
    }

    /// How the sound's channels mix for where the viewer is in the scene,
    /// if it is shown.
    pub fn audio_mix(&self) -> Option<audio_mix::Mix> {
        match &self.out {
            Output::Gl(gl) => gl.stage().map(|stage| stage.audio_mix()),
            Output::Sdl { .. } => None,
        }
    }

    /// The scene's own sounds now (the rain, thunder, switches), for
    /// `sound`; silence without the scene.
    pub fn room_sound(&self, sound: &mut room_sound::RoomSound) {
        match &self.out {
            Output::Gl(gl) if let Some(stage) = gl.stage() => {
                let (ambience, effects) = stage.room_sound();
                sound.set(ambience);
                for effect in effects {
                    sound.play(effect);
                }
            }
            _ => sound.set(room_sound::Ambience::default()),
        }
    }

    /// Draw the 3D scene again with the picture as it was: the viewer may
    /// have moved.
    pub fn refresh_stage(&mut self) {
        if let Output::Gl(gl) = &mut self.out {
            gl.render_stage();
        }
    }
}

#[cfg(not(feature = "vr"))]
impl Display<'_> {
    pub fn set_leds(&mut self, _leds: rust_dos::vr::Leds) {}

    pub fn set_manuals(&mut self, _manuals: &[std::path::PathBuf]) {}

    pub fn set_vfx1(&mut self, _there: bool) {}

    pub fn show_vfx1_eyes(&mut self, _left: &Frame, _right: &Frame, _width: f32) {}

    pub fn set_capture_dir(&mut self, _dir: &std::path::Path) {}

    pub fn apply_vr(&mut self, settings: &rust_dos::vr::VrSettings) -> Vec<String> {
        if settings.mode == rust_dos::vr::VrMode::Off {
            Vec::new()
        } else {
            self.open_stage(settings)
        }
    }

    pub fn vr_input(&self) -> Option<VrControl> {
        None
    }

    pub fn audio_mix(&self) -> Option<audio_mix::Mix> {
        None
    }

    pub fn room_sound(&self, _sound: &mut room_sound::RoomSound) {}

    pub fn open_stage(&mut self, _settings: &rust_dos::vr::VrSettings) -> Vec<String> {
        vec!["[VR] This build has no 3D scene (the vr feature)".to_string()]
    }

    pub fn every_frame(&self) -> bool {
        false
    }

    pub fn has_headset(&self) -> bool {
        false
    }

    pub fn hover_scene(&mut self, _x: f32, _y: f32) {}

    pub fn click_scene(&mut self, _x: f32, _y: f32) -> bool {
        false
    }

    pub fn camera_look(&mut self, _dx: f32, _dy: f32) {}

    pub fn camera_pan(&mut self, _dx: f32, _dy: f32) {}

    pub fn camera_dolly(&mut self, _d: f32) {}

    pub fn camera_rise(&mut self, _metres: f32) {}

    pub fn recenter(&mut self) {}

    pub fn mark_vr_keyboard(&mut self) -> bool {
        false
    }

    pub fn vr_key_pressed(&mut self) {}

    pub fn vr_keys(&mut self) -> Vec<rust_dos::vr::KeyEvent> {
        Vec::new()
    }

    pub fn poll_headset(&mut self) -> Vec<String> {
        Vec::new()
    }


    pub fn refresh_stage(&mut self) {}
}

impl Display<'_> {
    /// Put the host's pointer over the frame's point (`fx`, `fy`), on the
    /// picture as it is drawn (but for the CRT shader's curve).
    pub fn warp_mouse(&self, mouse: &sdl3::mouse::MouseUtil, (fx, fy): (f64, f64)) {
        let display = display_size(self.frame.0, self.frame.1, self.aspect);
        let window = self.out.window();
        let (x, y) = match &self.out {
            Output::Gl(_) => {
                let (ws, ds) = (window.size(), window.size_in_pixels());
                frame_to_window((fx, fy), ws, ds, display, self.frame)
            }
            // SDL's renderer says where its logical point is in the window.
            Output::Sdl { canvas, .. } => {
                let lx = (fx / self.frame.0.max(1) as f64 * display.0 as f64) as f32;
                let ly = (fy / self.frame.1.max(1) as f64 * display.1 as f64) as f32;
                let (mut x, mut y) = (0.0, 0.0);
                // SAFETY: the renderer is alive, and SDL only writes the two.
                unsafe {
                    use sdl3::sys::render::SDL_RenderCoordinatesToWindow;
                    SDL_RenderCoordinatesToWindow(canvas.raw(), lx, ly, &mut x, &mut y)
                };
                (x, y)
            }
        };
        mouse.warp_mouse_in_window(window, x, y);
    }
}

/// The window's point showing the frame's point (`fx`, `fy`): the reverse
/// of `window_to_frame`, without a shader's curve. SDL3 takes the point in
/// fractions of the window's units, which a high-DPI window has more
/// pixels than.
fn frame_to_window(
    (fx, fy): (f64, f64),
    window: Size,
    drawable: Size,
    display: Size,
    frame: Size,
) -> (f32, f32) {
    let (vx, vy, vw, vh) = letterbox(drawable, display);
    let px = vx as f64 + fx / frame.0.max(1) as f64 * vw as f64;
    let py = vy as f64 + fy / frame.1.max(1) as f64 * vh as f64;
    let x = px * window.0 as f64 / drawable.0.max(1) as f64;
    let y = py * window.1 as f64 / drawable.1.max(1) as f64;
    (x as f32, y as f32)
}

/// The middle of the drawable's pixel under the window's point (`x`, `y`).
/// SDL3 gives the point in fractions of the window's units, so a high-DPI
/// window's mouse tells apart each of the drawable's pixels.
fn drawable_pixel((x, y): (f32, f32), window: Size, drawable: Size) -> (f32, f32) {
    let px = (x * drawable.0 as f32 / window.0.max(1) as f32).floor() + 0.5;
    let py = (y * drawable.1 as f32 / window.1.max(1) as f32).floor() + 0.5;
    (px, py)
}

/// `drawable_pixel` in `window`, for the 3D scene's picking.
#[cfg(feature = "vr")]
fn pixel_under(window: &Window, at: (f32, f32)) -> (f32, f32) {
    drawable_pixel(at, window.size(), window.size_in_pixels())
}

/// Where a picture of `inner` proportions goes in `outer` pixels, as big as
/// fits: x, y (from the top), width and height. The same as SDL's renderer
/// makes of a logical size.
fn letterbox(outer: Size, inner: Size) -> (u32, u32, u32, u32) {
    let (ow, oh) = (outer.0 as u64, outer.1 as u64);
    let (iw, ih) = (inner.0.max(1) as u64, inner.1.max(1) as u64);
    if iw * oh == ih * ow {
        (0, 0, outer.0, outer.1)
    } else if iw * oh > ih * ow {
        // Wider: bars above and below.
        let h = (ih * ow / iw) as u32;
        (0, (outer.1 - h) / 2, outer.0, h)
    } else {
        let w = (iw * oh / ih) as u32;
        ((outer.0 - w) / 2, 0, w, outer.1)
    }
}

/// Width and height.
type Size = (u32, u32);

/// A mouse position in window coordinates as the frame pixel under it,
/// through the letterbox and the curvature of the shader with its CRT
/// settings: in a `window` whose drawable has `drawable` pixels (more on a
/// high-DPI screen), the `frame` shown at `display` proportions.
fn window_to_frame(
    at: (f32, f32),
    window: Size,
    drawable: Size,
    display: Size,
    frame: Size,
    (shader, crt): (Shader, CrtSettings),
) -> (i32, i32) {
    let (vx, vy, vw, vh) = letterbox(drawable, display);
    let (px, py) = drawable_pixel(at, window, drawable);
    let u = (px - vx as f32) / vw.max(1) as f32;
    let v = (py - vy as f32) / vh.max(1) as f32;
    let (u, v) = shader.warp(crt, u, v);
    ((u * frame.0 as f32).floor() as i32, (v * frame.1 as f32).floor() as i32)
}

/// A point of the 3D scene's screen (`uv`, 0 to 1 across and down its
/// texture of `texture` pixels) as the frame pixel there: through the
/// letterbox of the `frame` shown at `display` proportions, and the look's
/// overscan.
#[cfg_attr(not(feature = "vr"), allow(dead_code))]
fn screen_to_frame(
    (u, v): (f32, f32),
    texture: Size,
    display: Size,
    frame: Size,
    (shader, crt): (Shader, CrtSettings),
) -> (i32, i32) {
    let (x, y, w, h) = letterbox(texture, display);
    let u = (u * texture.0 as f32 - x as f32) / w.max(1) as f32;
    let v = (v * texture.1 as f32 - y as f32) / h.max(1) as f32;
    let (u, v) = shader.warp(crt, u, v);
    ((u * frame.0 as f32).floor() as i32, (v * frame.1 as f32).floor() as i32)
}

/// The icon's width, height and pixels, four bytes each: red, green, blue
/// and alpha.
fn icon() -> Result<(u32, u32, Vec<u8>), String> {
    let mut reader = png::Decoder::new(std::io::Cursor::new(ICON_PNG)).read_info().map_err(|e| e.to_string())?;
    let mut pixels = vec![0; reader.output_buffer_size().ok_or("the icon is too big")?];
    let info = reader.next_frame(&mut pixels).map_err(|e| e.to_string())?;
    if (info.color_type, info.bit_depth) != (png::ColorType::Rgba, png::BitDepth::Eight) {
        return Err(format!("the icon is {:?} {:?}, not 8-bit RGBA", info.color_type, info.bit_depth));
    }
    pixels.truncate(info.buffer_size());
    Ok((info.width, info.height, pixels))
}

fn set_icon(window: &mut Window) -> Result<(), String> {
    let (width, height, mut pixels) = icon()?;
    let surface = Surface::from_data(&mut pixels, width, height, width * 4, PixelFormat::RGBA32)
        .map_err(|e| e.to_string())?;
    // SDL keeps a copy.
    window.set_icon(surface);
    Ok(())
}

/// Scale `texture` as `filter` says. `filter=sharp` is SDL's pixel-art
/// mode (SDL 3.4), which gives every texel the same size on the screen
/// with a blended edge, as the OpenGL plain look does. The sdl3 crate has
/// no name for it, and its `Texture::scale_mode` panics on reading it
/// back, so nothing here calls that. An SDL older than 3.4 (a Linux
/// distribution's own) refuses the mode as an invalid parameter, and the
/// texture then samples the nearest texel, as `hard` does.
fn set_scale_mode(texture: &mut Texture, filter: Filter) {
    match filter {
        Filter::Sharp => {
            let pixel_art = sdl3::sys::surface::SDL_ScaleMode::PIXELART;
            // SAFETY: the texture is alive, and SDL only sets its mode.
            if !unsafe { sdl3::sys::render::SDL_SetTextureScaleMode(texture.raw(), pixel_art) } {
                texture.set_scale_mode(ScaleMode::Nearest);
            }
        }
        Filter::Hard => texture.set_scale_mode(ScaleMode::Nearest),
        Filter::Linear => texture.set_scale_mode(ScaleMode::Linear),
    }
}

fn create_texture<'a>(
    creator: &'a TextureCreator<WindowContext>,
    (width, height): (u32, u32),
    filter: Filter,
) -> Result<Texture<'a>, String> {
    let mut texture = creator
        .create_texture_streaming(PixelFormat::RGBA32, width, height)
        .map_err(|e| e.to_string())?;
    set_scale_mode(&mut texture, filter);
    Ok(texture)
}

/// Make the window `scale` times the picture's size, or as big as fits the
/// desktop with its frame, and move it where all of it is on the desktop.
fn fit_window(window: &mut Window, width: u32, height: u32, scale: u32) {
    let Ok(bounds) = window.get_display().and_then(|display| display.get_usable_bounds()) else {
        let _ = window.set_size(width * scale.max(1), height * scale.max(1));
        return;
    };
    let (top, left, bottom, right) = window.border_size().unwrap_or((0, 0, 0, 0));
    let (top, left, bottom, right) = (top as i32, left as i32, bottom as i32, right as i32);
    let room = (
        (bounds.width() as i32 - left - right).max(0) as u32,
        (bounds.height() as i32 - top - bottom).max(0) as u32,
    );
    let (w, h) = window_fit((width, height), scale, room);
    let _ = window.set_size(w, h);
    let (x, y) = window.position();
    let inside = |at: i32, low: i32, high: i32| at.min(high).max(low);
    let moved = (
        inside(x, bounds.x() + left, bounds.right() - right - w as i32),
        inside(y, bounds.y() + top, bounds.bottom() - bottom - h as i32),
    );
    if moved != (x, y) {
        window.set_position(WindowPos::Positioned(moved.0), WindowPos::Positioned(moved.1));
    }
}

/// The window's size for a picture `size` big at `scale` in `room`: the
/// picture `scale` times over if that fits, else the largest of its shape
/// that does, but never smaller than the picture. Dropping to the next
/// whole scale instead would leave a 1366x768 desktop, or 1920x1080 at
/// 150%, with 1x whatever the scale.
fn window_fit((width, height): Size, scale: u32, room: Size) -> Size {
    let scale = scale.max(1);
    let wanted = (width * scale, height * scale);
    if wanted.0 <= room.0 && wanted.1 <= room.1 {
        return wanted;
    }
    let (w, h) = (width as u64, height as u64);
    let fit = if room.0 as u64 * h <= room.1 as u64 * w {
        (room.0, (room.0 as u64 * h / w) as u32)
    } else {
        ((room.1 as u64 * w / h) as u32, room.1)
    };
    if fit.0 < width || fit.1 < height { (width, height) } else { fit }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn icon_decodes() {
        let (width, height, pixels) = icon().unwrap();
        assert_eq!((width, height), (128, 128));
        assert_eq!(pixels.len(), 128 * 128 * 4);
        // Transparent in the corner, the opaque orange gear in the middle of
        // its top edge.
        assert_eq!(pixels[3], 0);
        let top = (12 * 128 + 64) * 4;
        assert!(pixels[top + 3] == 255 && pixels[top] > pixels[top + 2]);
    }

    #[test]
    fn fixed_aspect_ratio_expands_without_cropping() {
        use AspectRatio::*;
        assert_eq!(display_size(640, 400, None), (640, 400));
        assert_eq!(display_size(640, 400, FourThree), (640, 480));
        assert_eq!(display_size(640, 400, FiveFour), (640, 512));
        assert_eq!(display_size(640, 400, SixteenTen), (640, 400));
        assert_eq!(display_size(640, 400, SixteenNine), (712, 400));
        assert_eq!(display_size(640, 350, FourThree), (640, 480));
        assert_eq!(display_size(640, 480, FourThree), (640, 480));
        assert_eq!(display_size(1024, 768, FourThree), (1024, 768));
        // Taller than the target ratio widens instead.
        assert_eq!(display_size(640, 512, FourThree), (683, 512));
    }

    #[test]
    fn window_takes_the_scale_or_as_much_as_fits() {
        // 2x fits a 1920x1080 desktop.
        assert_eq!(window_fit((640, 400), 2, (1920, 1040)), (1280, 800));
        // Not 1366x768's (less the taskbar and the title bar): as big as
        // fits, not back to 1x.
        assert_eq!(window_fit((640, 400), 2, (1366, 697)), (1115, 697));
        assert_eq!(window_fit((640, 400), 4, (1366, 697)), (1115, 697));
        // Wider than tall room fits the width.
        assert_eq!(window_fit((640, 480), 3, (1000, 2000)), (1000, 750));
        // Never less than 1x, even where that doesn't fit.
        assert_eq!(window_fit((640, 400), 1, (600, 300)), (640, 400));
        assert_eq!(window_fit((640, 400), 2, (600, 300)), (640, 400));
        assert_eq!(window_fit((640, 400), 0, (1920, 1040)), (640, 400));
    }

    #[test]
    fn mouse_positions_map_to_frame_pixels() {
        // 640x400 shown as 640x480.
        assert_eq!(logical_to_frame(479, 480, 400), 399);
        assert_eq!(logical_to_frame(240, 480, 400), 200);
        assert_eq!(logical_to_frame(0, 480, 400), 0);
        // The black bars of fullscreen.
        assert_eq!(logical_to_frame(-3, 480, 400), -3);
        assert_eq!(logical_to_frame(490, 480, 400), 408);
    }

    #[test]
    fn letterbox_as_sdl_does() {
        // 4:3 in 16:9 has bars left and right.
        assert_eq!(letterbox((1920, 1080), (640, 480)), (240, 0, 1440, 1080));
        // 16:10 in 4:3 has them above and below.
        assert_eq!(letterbox((1024, 768), (640, 400)), (0, 64, 1024, 640));
        assert_eq!(letterbox((1280, 800), (640, 400)), (0, 0, 1280, 800));
    }

    #[test]
    fn window_positions_map_to_frame_pixels() {
        let at = |pos, (window, drawable, display, frame), shader| {
            window_to_frame(pos, window, drawable, display, frame, (shader, CrtSettings::default()))
        };
        // A 640x400 frame at 2x, as SDL's renderer maps it.
        let twice = ((1280, 800), (1280, 800), (640, 400), (640, 400));
        for x in [0, 1, 639, 1278, 1279] {
            let at = at((x as f32, (x / 2) as f32), twice, Shader::None);
            assert_eq!(at, (logical_to_frame(x, 1280, 640), x / 4));
        }
        // The bars of fullscreen are outside the frame.
        let full = ((1920, 1080), (1920, 1080), (640, 480), (640, 400));
        assert_eq!(at((100.0, 540.0), full, Shader::None).0, -62);
        assert_eq!(at((1900.0, 540.0), full, Shader::None).0, 738);
        assert_eq!(at((960.0, 1079.0), full, Shader::None), (320, 399));
        // A high-DPI window has twice the pixels in its drawable, and its
        // mouse comes in fractions of the window's units, a step for each.
        let retina = ((640, 400), (1280, 800), (640, 400), (640, 400));
        assert_eq!(at((320.0, 200.0), retina, Shader::None), (320, 200));
        assert_eq!(at((320.5, 200.5), retina, Shader::None), (320, 200));
        let fine = ((640, 480), (1280, 960), (640, 480), (1280, 960));
        assert_eq!(at((320.0, 200.0), fine, Shader::None), (640, 400));
        assert_eq!(at((320.5, 200.5), fine, Shader::None), (641, 401));
        // The curved tube keeps the middle and bends the corners away.
        assert_eq!(at((639.0, 399.0), twice, Shader::Crt), (319, 199));
        let (x, y) = at((0.0, 0.0), twice, Shader::Crt);
        assert!(x < 0 && y < 0);
        // A flat CRT only has the overscan.
        let flat = CrtSettings { curvature: 0, ..CrtSettings::default() };
        let (window, drawable, display, frame) = twice;
        let flat = window_to_frame((0.0, 0.0), window, drawable, display, frame, (Shader::Crt, flat));
        assert!(flat.0 > x && flat.0 < 0 && flat.1 > y && flat.1 < 0, "{:?}", flat);
        assert_eq!(at((0.0, 0.0), twice, Shader::Aperture), (0, 0));
    }

    #[test]
    fn frame_points_map_back_to_the_window() {
        for (window, drawable, display, frame) in [
            ((1280, 800), (1280, 800), (640, 400), (640, 400)),
            ((1920, 1080), (1920, 1080), (640, 480), (320, 200)),
            ((640, 400), (1280, 800), (640, 400), (640, 400)),
        ] {
            for point in [(0.5, 0.5), (160.5, 100.5), (319.5, 199.5)] {
                let pos = frame_to_window(point, window, drawable, display, frame);
                let back = window_to_frame(pos, window, drawable, display, frame, (Shader::None, CrtSettings::default()));
                assert_eq!(back, (point.0 as i32, point.1 as i32), "{:?} in {:?}", point, (window, frame));
            }
        }
    }

    /// SDL's renderer, which draws where there is no OpenGL 3, gives the
    /// sharp picture's pixels one width too: one-pixel stripes cover 2.5
    /// screen pixels each at 2.5 times, and 2 at twice, unblended. This
    /// is the window's renderer (Direct3D on Windows, OpenGL on Mesa in
    /// CI); SDL's software renderer samples the nearest texel in its
    /// pixel-art mode (#1250).
    #[test]
    #[ignore = "requires a desktop with a GPU renderer"]
    fn sdl_sharp_scaling_gives_texels_one_width() {
        let sdl = sdl3::init().unwrap();
        let video = sdl.video().unwrap();
        let window = video.window("Sharp scaling", 64, 16).hidden().build().unwrap();
        let mut canvas = window.into_canvas();
        let creator = canvas.texture_creator();
        let stripes: Vec<u8> =
            (0..16).flat_map(|x| if x % 2 == 0 { [255; 4] } else { [0, 0, 0, 255] }).collect();
        for (out, scale) in [(32u32, 2.0), (40, 2.5)] {
            let mut texture = creator.create_texture_streaming(PixelFormat::RGBA32, 16, 1).unwrap();
            set_scale_mode(&mut texture, Filter::Sharp);
            texture.update(None, &stripes, 64).unwrap();
            let mut target = creator.create_texture_target(PixelFormat::RGBA32, out, 1).unwrap();
            let mut row = Vec::new();
            canvas
                .with_texture_canvas(&mut target, |c| {
                    c.copy(&texture, None, None).unwrap();
                    let read = c.read_pixels(None).unwrap();
                    let read = read.convert_format(PixelFormat::RGBA32).unwrap();
                    row = read.with_lock(|p| p[..out as usize * 4].to_vec());
                })
                .unwrap();
            // Each screen pixel's white goes to the white stripe it
            // overlaps and its black to the black one.
            let mut cover = [0.0f64; 16];
            for (x, pixel) in row.as_chunks::<4>().0.iter().enumerate() {
                let white = pixel[0] as f64 / 255.0;
                let (from, to) = (x as f64 / scale, (x + 1) as f64 / scale);
                for (texel, share) in cover.iter_mut().enumerate() {
                    if (texel as f64) < to && from < (texel + 1) as f64 {
                        *share += if texel % 2 == 0 { white } else { 1.0 - white };
                    }
                }
            }
            for (texel, width) in cover.iter().enumerate() {
                assert!((width - scale).abs() <= 2.0 / 255.0, "{out}: texel {texel}: {cover:?} {row:?}");
            }
            if scale == 2.0 {
                assert!(row.iter().all(|&b| b == 0 || b == 255), "{row:?}");
            }
        }
    }
}
