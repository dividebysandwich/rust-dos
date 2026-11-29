//! The selectable wgpu renderer and its bridge to the window compositor.
//!
//! Read back at the card's resolution so SDL, CRT shaders, overlays,
//! screenshots and recordings all consume the same gamma-corrected frame.
//! Guest memory remains the card's software/backlog responsibility.

use rust_dos::bus::Bus;
use rust_dos::video::Frame;
use rust_dos::voodoo::Board;
#[cfg(feature = "rustyglide")]
use rust_dos::voodoo::Renderer;
#[cfg(feature = "rustyglide")]
use rust_dos::voodoo::rustyglide::Backend;

#[derive(Default)]
pub(super) struct RustyglideDisplay {
    #[cfg(feature = "rustyglide")]
    backend: Option<Backend>,
    picture: Option<Frame>,
    active: bool,
    selected: bool,
    machine: u32,
    board: Option<Board>,
    failed: bool,
}

impl RustyglideDisplay {
    pub fn active(&self) -> bool {
        self.active
    }

    pub fn take_picture(&mut self) -> Option<Frame> {
        self.picture.take()
    }

    /// Called even in software mode to release the renderer when the
    /// setting changes, or when a deterministic run starts.
    pub fn run(&mut self, bus: &mut Bus, selected: bool) {
        self.picture = None;
        self.active = false;
        let board = bus.voodoo.as_ref().map(|card| card.board);
        if self.selected != selected || self.machine != bus.power_ons || self.board != board {
            #[cfg(feature = "rustyglide")]
            {
                self.backend = None;
            }
            self.failed = false;
            if let Some(card) = &mut bus.voodoo {
                card.set_mirror(false);
            }
        }
        self.machine = bus.power_ons;
        self.board = board;
        self.selected = selected;
        if !selected || self.failed {
            return;
        }
        if bus.voodoo.is_none() {
            #[cfg(feature = "rustyglide")]
            {
                self.backend = None;
            }
            return;
        }
        let result = self.render(bus);
        if let Err(error) = result {
            self.failed = true;
            #[cfg(feature = "rustyglide")]
            {
                self.backend = None;
            }
            if let Some(card) = &mut bus.voodoo {
                card.set_mirror(false);
                card.set_software_picture(true);
            }
            bus.log_string(&format!(
                "[3DFX] renderer=rustyglide: {error}; the software renderer draws"
            ));
        }
    }

    #[cfg(not(feature = "rustyglide"))]
    fn render(&mut self, _bus: &mut Bus) -> Result<(), String> {
        Err("this build has no rustyglide feature".into())
    }

    #[cfg(feature = "rustyglide")]
    fn render(&mut self, bus: &mut Bus) -> Result<(), String> {
        let card = bus.voodoo.as_mut().expect("checked above");
        if matches!(card.board, Board::Banshee | Board::Voodoo3) {
            return Err("Banshee/Voodoo3 scanout is not supported".into());
        }
        // The power-on registers do not describe a drawable buffer yet.
        // Attach only once the guest has enabled the card's output.
        if self.backend.is_none() && !card.output() {
            return Ok(());
        }
        if self.backend.is_none() || !card.mirror_attached() {
            self.backend = Some(Backend::new()?);
            card.set_mirror(false);
            card.set_mirror(true);
            card.set_mirror_renderer(Renderer::Rustyglide);
            eprintln!("[3DFX] rustyglide/wgpu renderer initialized (native-resolution readback)");
        }
        // Software memory/backlog services guest LFB reads, saves and
        // fallback. No GPU-only 2D operations are advertised by this link.
        card.set_gpu_reads(false);
        card.set_software_picture(false);
        let Some(recording) = card.take_mirror() else {
            return Ok(());
        };
        let shown = recording.shown();
        let backend = self.backend.as_mut().expect("initialized above");
        backend.run(recording)?;
        if shown {
            self.picture = backend.presented_picture();
            self.active = self.picture.is_some();
        }
        Ok(())
    }
}
