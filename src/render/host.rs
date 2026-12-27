//! What decides whether the host's OpenGL draws a 3D card, the same in
//! every frontend: the program's window and the libretro core both ask
//! these functions, and both run the card on the GPU through `cards`
//! (#3097). A frontend that has to ask for its OpenGL before the machine
//! runs, as the core asks its frontend, asks `wants_opengl`; the window
//! has OpenGL whenever the host gives it, for its own shaders.

use super::Renderer;
use crate::bus::Bus;
use crate::config::Settings;
use crate::toadforce::format::Surface;

/// Whether OpenGL draws a 3dfx card (a Voodoo Graphics or Voodoo2 add-on,
/// a Banshee or a Voodoo3) with `renderer` (`Renderer::wants_opengl`).
pub fn voodoo_on_gl(renderer: Renderer) -> bool {
    renderer.wants_opengl()
}

/// Whether OpenGL draws a ToadForce's triangles with `renderer`
/// (`Renderer::wants_opengl`).
pub fn toadforce_on_gl(renderer: Renderer) -> bool {
    renderer.wants_opengl()
}

/// Whether the machine `settings` give has a card that OpenGL draws
/// (`voodoo_on_gl`, `toadforce_on_gl`), or asks for OpenGL with
/// `renderer=opengl` alone: a frontend that has to ask for its OpenGL
/// when the content is loaded asks for it then.
pub fn wants_opengl(settings: &Settings) -> bool {
    let voodoo = settings.voodoo_board().is_some();
    let toadforce = settings.machine.is_toadforce();
    settings.voodoo_renderer() == Renderer::OpenGl
        || (voodoo && voodoo_on_gl(settings.voodoo_renderer()))
        || (toadforce && toadforce_on_gl(settings.toadforce_renderer()))
}

/// A 3D card that the host's OpenGL can draw.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Card {
    /// A 3dfx card: an add-on, a Banshee or a Voodoo3.
    Voodoo,
    ToadForce,
}

/// The CPU draws `card`, though the setting `renderer` has OpenGL draw it,
/// for the reason `problem`. The log says so, and with `shown` the screen
/// too, each once for a machine: a game is slower that way, and nothing
/// else would show why.
pub fn draws_in_software(
    bus: &mut Bus,
    card: Card,
    renderer: Renderer,
    problem: &str,
    shown: bool,
) {
    tell(bus, card, renderer, problem, None, shown);
}

/// `draws_in_software`, whose screen message ends with `way_out` in place
/// of the problem if there is one.
fn tell(
    bus: &mut Bus,
    card: Card,
    renderer: Renderer,
    problem: &str,
    way_out: Option<&str>,
    shown: bool,
) {
    let told = &mut bus.cpu_draws_told[card as usize];
    if *told == Some(true) || *told == Some(shown) {
        return;
    }
    *told = Some(shown);
    let (tag, name) = match card {
        Card::Voodoo => ("3DFX", "3dfx card"),
        Card::ToadForce => ("TOADFORCE", "ToadForce"),
    };
    bus.log_string(&format!(
        "[{tag}] renderer={}: {problem}; the software renderer draws",
        renderer.name()
    ));
    if shown {
        let detail = match way_out {
            Some(way_out) => way_out.to_string(),
            None => format!("OpenGL can't draw it: {}", in_short(problem)),
        };
        bus.notices.push((
            format!("The CPU draws the {name}'s 3D"),
            format!("Games run slower that way. {detail}"),
        ));
    }
}

/// `problem` without its details, for the screen: a status in brackets, or
/// a driver's own words after a colon, such as a shader's errors. The log
/// has them.
fn in_short(problem: &str) -> &str {
    let ends = ["\n", " (", ": "];
    let end = ends.into_iter().filter_map(|end| problem.find(end)).min();
    &problem[..end.unwrap_or(problem.len())]
}

/// `draws_in_software` for a frontend that has no OpenGL 3, where the
/// machine has `card` and the setting `renderer` has OpenGL draw it. `auto`
/// settles for the CPU there, and only the log says so, unless the frontend
/// wants it `shown_at_auto` too. `way_out` is what the player can do about
/// it, a sentence for the screen, if the frontend knows of something.
/// Called every frame.
pub fn no_opengl(
    bus: &mut Bus,
    card: Card,
    renderer: Renderer,
    way_out: Option<&str>,
    shown_at_auto: bool,
) {
    let wanted = match card {
        Card::Voodoo => bus.voodoo.is_some() && voodoo_on_gl(renderer),
        Card::ToadForce => bus.toadforce() && toadforce_on_gl(renderer),
    };
    if wanted {
        let shown = renderer == Renderer::OpenGl || shown_at_auto;
        tell(bus, card, renderer, "there is no OpenGL 3 here", way_out, shown);
    }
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
/// the card's gamma ramp. Two that are equal are the same picture, for
/// the renderer of one context.
#[derive(PartialEq)]
pub struct ToadForcePicture {
    pub surface: Surface,
    pub ramp: Option<[u32; 256]>,
    /// The state of the pixels the renderer has for `surface`
    /// (`ToadForceGl::version`): the same number, the same picture.
    pub version: u64,
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::video::adapter::Adapter;
    use crate::voodoo::{Board, Voodoo};

    /// A card that the CPU has to draw is told once for each machine, on
    /// the screen in a few words where `shown` says so. A card told in the
    /// log alone is told on the screen once the setting asks for OpenGL.
    #[test]
    fn the_cpu_drawing_a_card_is_told_once() {
        let mut cpu = crate::cpu::Cpu::new(std::path::PathBuf::from("."));
        let mut told = |card, renderer, shown| {
            for _ in 0..3 {
                let problem = "no depth (error 5)\nline 2";
                draws_in_software(&mut cpu.bus, card, renderer, problem, shown);
            }
            crate::sound::take_notices(&mut cpu, &Default::default())
        };
        assert!(told(Card::Voodoo, Renderer::Auto, false).is_empty());
        for (card, name) in [(Card::ToadForce, "ToadForce"), (Card::Voodoo, "3dfx")] {
            let notices = told(card, Renderer::OpenGl, true);
            let [(title, detail)] = &notices[..] else {
                panic!("{notices:?}");
            };
            assert!(title.contains("CPU") && title.contains(name), "{title}");
            assert!(detail.ends_with(": no depth"), "{detail}");
            assert!(told(card, Renderer::Auto, false).is_empty());
            assert!(told(card, Renderer::OpenGl, true).is_empty());
        }
    }

    /// A frontend that refused its OpenGL has the player told the way out,
    /// and not that there is no OpenGL, which it can't know.
    #[test]
    fn a_frontend_s_way_out_is_told_in_place_of_the_problem() {
        let told = |way_out| {
            let mut cpu = crate::cpu::Cpu::new(std::path::PathBuf::from("."));
            cpu.bus.voodoo = Some(Voodoo::with_workers(Board::Voodoo2, 0));
            no_opengl(&mut cpu.bus, Card::Voodoo, Renderer::OpenGl, way_out, false);
            let mut notices = crate::sound::take_notices(&mut cpu, &Default::default());
            assert_eq!(notices.len(), 1, "{notices:?}");
            notices.remove(0).1
        };
        let way_out = told(Some("Turn it on: in the menu"));
        assert!(way_out.ends_with(". Turn it on: in the menu"), "{way_out}");
        assert!(!way_out.contains("no OpenGL"), "{way_out}");
        assert!(told(None).ends_with(": there is no OpenGL 3 here"));
    }

    /// The screen has none of a driver's own words: a shader's errors can be
    /// many lines of them.
    #[test]
    fn a_driver_s_words_are_for_the_log() {
        let shader = "a ToadForce shader doesn't compile";
        for details in [
            "",
            ": 0(12) : error C1008: x",
            " (0x8CDD)",
            "\n0:3: 'x': error",
        ] {
            assert_eq!(in_short(&format!("{shader}{details}")), shader);
        }
    }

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
                    toadforce_on_gl(s.toadforce_renderer())
                } else {
                    assert!(s.voodoo_board().is_some(), "{name} has a 3dfx card");
                    voodoo_on_gl(s.voodoo_renderer())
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
}
