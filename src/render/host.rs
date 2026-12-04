//! What decides whether the host's OpenGL draws a 3D card, the same in
//! every frontend: the program's window and the libretro core both ask
//! these functions, and both run the card on the GPU through `cards`
//! (#3097). A frontend that has to ask for its OpenGL before the machine
//! runs, as the core asks its frontend, asks `wants_opengl`; the window
//! has OpenGL whenever the host gives it, for its own shaders.

use super::Renderer;
use crate::config::Settings;
use crate::toadforce::format::Surface;

/// Whether OpenGL draws a 3dfx card (a Voodoo Graphics or Voodoo2 add-on,
/// a Banshee or a Voodoo3) with `renderer`, in a run that is
/// `deterministic` or not (`Renderer::wants_opengl`).
pub fn voodoo_on_gl(renderer: Renderer, deterministic: bool) -> bool {
    renderer.wants_opengl(deterministic)
}

/// Whether OpenGL draws a ToadForce's triangles with `renderer`: unless
/// it is `software`, or the run asks for the card's own rasteriser
/// (`software`: a deterministic run, whose pictures mustn't depend on
/// the host's GPU, unless `RUST_DOS_TOADFORCE_GL_DETERMINISTIC` is set).
pub fn toadforce_on_gl(renderer: Renderer, software: bool) -> bool {
    renderer != Renderer::Software && !software
}

/// Whether the machine `settings` give has a card that OpenGL draws in a
/// run that isn't deterministic (`voodoo_on_gl`, `toadforce_on_gl`), or
/// asks for OpenGL with `renderer=opengl` alone: a frontend that has to
/// ask for its OpenGL when the content is loaded asks for it then.
pub fn wants_opengl(settings: &Settings) -> bool {
    let voodoo = settings.voodoo_board().is_some();
    let toadforce = settings.machine.is_toadforce();
    settings.voodoo_renderer() == Renderer::OpenGl
        || (voodoo && voodoo_on_gl(settings.voodoo_renderer(), false))
        || (toadforce && toadforce_on_gl(settings.toadforce_renderer(), false))
}

/// What a frame of the 3dfx card's OpenGL renderer gave
/// (`cards::CardsGl::run_voodoo`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct VoodooRun {
    /// The card's picture is the one to show: OpenGL draws it, and the
    /// card shows its 3D (or, on a Banshee or Voodoo3, its desktop).
    pub shown: bool,
    /// The picture may have changed, without the machine's picture
    /// changing with it.
    pub changed: bool,
}

/// A ToadForce's picture that the renderer shows from its own copy of
/// the surface on the screen (`cards::CardsGl::toadforce_picture`), and
/// the card's gamma ramp.
pub struct ToadForcePicture {
    pub surface: Surface,
    pub ramp: Option<[u32; 256]>,
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::video::adapter::Adapter;

    fn settings(machine: Adapter, add_on: bool, renderer: Renderer) -> Settings {
        let mut settings = Settings { machine, renderer, ..Settings::default() };
        settings.voodoo.enabled = add_on;
        settings
    }

    /// Each card, with each renderer setting: whether a frontend asks for
    /// OpenGL (`wants_opengl`, the libretro core's request) is whether
    /// the card is drawn with it once there is OpenGL (`voodoo_on_gl`,
    /// `toadforce_on_gl`, which the window and the core both run the card
    /// by, through `cards`). A machine without a 3D card asks only with
    /// `renderer=opengl`.
    #[test]
    fn every_frontend_decides_alike_for_each_card() {
        let cards = [
            (Adapter::Vga, true, "add-on Voodoo"),
            (Adapter::Voodoo3, false, "Voodoo3"),
            (Adapter::Banshee, false, "Banshee"),
            (Adapter::ToadForce, false, "ToadForce"),
        ];
        for (machine, add_on, name) in cards {
            for renderer in Renderer::ALL {
                let s = settings(machine, add_on, renderer);
                let drawn = if s.machine.is_toadforce() {
                    toadforce_on_gl(s.toadforce_renderer(), false)
                } else {
                    assert!(s.voodoo_board().is_some(), "{name} has a 3dfx card");
                    voodoo_on_gl(s.voodoo_renderer(), false)
                };
                assert_eq!(wants_opengl(&s), drawn, "{name} with renderer={}", renderer.name());
                assert_eq!(drawn, renderer != Renderer::Software, "{name}, {}", renderer.name());
            }
        }
        for renderer in Renderer::ALL {
            let s = settings(Adapter::Vga, false, renderer);
            assert_eq!(wants_opengl(&s), renderer == Renderer::OpenGl, "{}", renderer.name());
        }
    }

    /// A deterministic run leaves the 3dfx card to its rasteriser with
    /// `auto`, and draws it with OpenGL with `opengl`; a ToadForce whose
    /// run asks for software draws in software whatever the setting.
    #[test]
    fn deterministic_runs_keep_their_rules() {
        assert!(!voodoo_on_gl(Renderer::Auto, true));
        assert!(voodoo_on_gl(Renderer::OpenGl, true));
        assert!(!voodoo_on_gl(Renderer::Software, true));
        for renderer in Renderer::ALL {
            assert!(!toadforce_on_gl(renderer, true));
        }
    }
}
