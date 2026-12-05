//! Host-side renderer code that the 3D cards share: the 3dfx cards
//! (`voodoo`) and the ToadForce (`toadforce`). What lives here does the
//! same host job for both and isn't tied to how either card draws: what
//! a card draws stays in its own module (#2937).
//!
//! - `cards`: each card's life on the host's OpenGL, which the window
//!   and the libretro core share (#3097), and `host`: whether OpenGL
//!   draws a card, the same for both.
//! - `pool`: the raster threads, which draw the rows of a frame in turn.
//! - `overlay`: the band of rows the window draws over a card's
//!   picture.
//! - `context`: which OpenGL the window asks for (`gl_api`) and got.
//! - `program`: compiling and linking the cards' shaders.
//! - `readback`: reading a buffer back from the host's OpenGL.
//! - `Renderer`: what draws the cards' pictures, the setting's values.

#[cfg(feature = "voodoo-gl")]
pub mod cards;
pub mod context;
pub mod host;
pub mod overlay;
pub mod pool;
#[cfg(feature = "voodoo-gl")]
pub mod program;
#[cfg(feature = "voodoo-gl")]
pub mod readback;

/// What draws the 3D cards' pictures on the host, the 3dfx cards' and
/// the ToadForce's (`renderer`, and the old `voodoo_renderer` and
/// `toadforce_renderer` lines).
///
/// The cards differ in a deterministic run. A 3dfx card follows
/// `wants_opengl` and `resolve`, where `opengl` still draws the window's
/// picture with OpenGL. A ToadForce draws a deterministic run in
/// software whatever the setting (`Display::run_toadforce`), unless
/// `RUST_DOS_TOADFORCE_GL_DETERMINISTIC` is set, so `wants_opengl` and
/// `resolve` don't give its renderer.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Renderer {
    /// The host's OpenGL where the window has it, outside deterministic
    /// runs, and the card's own rasterizer elsewhere (`resolve`).
    #[default]
    Auto,
    /// The host's OpenGL; where there is none, the log says so and the
    /// card's own rasterizer draws. A deterministic run draws a
    /// ToadForce in software all the same.
    OpenGl,
    /// The card's own rasterizer, on the processor.
    Software,
}

impl Renderer {
    pub const ALL: [Self; 3] = [Self::Auto, Self::OpenGl, Self::Software];

    pub fn parse(s: &str) -> Option<Self> {
        match s.trim().to_ascii_lowercase().as_str() {
            "auto" => Some(Self::Auto),
            "opengl" => Some(Self::OpenGl),
            "software" => Some(Self::Software),
            _ => None,
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Self::Auto => "auto",
            Self::OpenGl => "opengl",
            Self::Software => "software",
        }
    }

    /// Whether OpenGL is asked to draw a 3dfx card in a run that is
    /// `deterministic` or not. `auto` leaves a deterministic run to the
    /// rasterizer, whose pictures don't depend on the host's GPU;
    /// `opengl` draws the window's picture with OpenGL there too, while
    /// the debugger's pictures come from the rasterizer.
    pub fn wants_opengl(self, deterministic: bool) -> bool {
        match self {
            Self::Auto => !deterministic,
            Self::OpenGl => true,
            Self::Software => false,
        }
    }

    /// What draws a 3dfx card, `OpenGl` or `Software`, where the window
    /// has OpenGL 3 or OpenGL ES 3.0 (`window_gl`) or hasn't, in a run
    /// that is `deterministic` or not.
    pub fn resolve(self, window_gl: bool, deterministic: bool) -> Self {
        if window_gl && self.wants_opengl(deterministic) {
            Self::OpenGl
        } else {
            Self::Software
        }
    }
}
