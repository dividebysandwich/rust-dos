//! The selectable wgpu renderer and its bridge to the window compositor.
//!
//! Read back at the configured internal resolution so SDL, CRT shaders,
//! overlays, screenshots and recordings consume the same corrected frame.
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
    frame: u64,
    retry_after: u64,
    last_error: Option<String>,
    scale: u32,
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
    pub fn run(&mut self, bus: &mut Bus, selected: bool, scale: u32) {
        self.picture = None;
        self.active = false;
        self.frame = self.frame.wrapping_add(1);
        let board = bus.voodoo.as_ref().map(|card| card.board);
        if self.selected != selected
            || self.machine != bus.power_ons
            || self.board != board
            || self.scale != scale
        {
            #[cfg(feature = "rustyglide")]
            {
                self.backend = None;
            }
            self.failed = false;
            self.retry_after = 0;
            self.last_error = None;
            if let Some(card) = &mut bus.voodoo {
                card.set_mirror(false);
            }
        }
        self.machine = bus.power_ons;
        self.board = board;
        self.selected = selected;
        self.scale = scale;
        if !selected || self.failed || self.frame < self.retry_after {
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
            // Unsupported drawing is recoverable. Restart from card memory
            // after a bounded delay, without creating a new GPU device.
            self.retry_after = self.frame.saturating_add(60);
            #[cfg(feature = "rustyglide")]
            if let Some(backend) = &mut self.backend {
                backend.invalidate();
            }
            if let Some(card) = &mut bus.voodoo {
                card.set_mirror(false);
                card.set_software_picture(true);
            }
            if self.last_error.as_ref() != Some(&error) {
                bus.log_string(&format!(
                    "[3DFX] renderer=rustyglide: {error}; the software renderer draws"
                ));
                self.last_error = Some(error);
            }
        }
    }

    #[cfg(not(feature = "rustyglide"))]
    fn render(&mut self, _bus: &mut Bus) -> Result<(), String> {
        Err("this build has no rustyglide feature".into())
    }

    #[cfg(feature = "rustyglide")]
    fn render(&mut self, bus: &mut Bus) -> Result<(), String> {
        let card = bus.voodoo.as_mut().expect("checked above");
        // The power-on registers do not describe a drawable buffer yet.
        // Attach only once the guest has enabled the card's output.
        if self.backend.is_none() && !card.output() {
            return Ok(());
        }
        if self.backend.is_none() {
            self.backend = Some(Backend::new().inspect_err(|_| self.failed = true)?);
        }
        if !card.mirror_attached() {
            card.set_mirror(false);
            card.set_mirror(true);
            card.set_mirror_renderer(Renderer::Rustyglide);
            eprintln!("[3DFX] rustyglide/wgpu renderer initialized (scaled readback)");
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
        backend.set_scale(self.scale);
        backend.run(recording)?;
        if shown {
            self.picture = backend.presented_picture()?;
            self.active = true;
        } else {
            backend.invalidate_presentation();
        }
        Ok(())
    }
}
