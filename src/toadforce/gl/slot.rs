//! The host renderer of one OpenGL context, as the program's window and
//! the libretro core keep it, and the links a card draws through.
//!
//! The context's owner has the renderer (`HostSlot`), and a card a link
//! to it (`HostLink`, `Bus::toadforce_set_host`). The renderer ends with
//! its owner, while the context is still current, whatever a card that
//! lives longer still holds: the link then takes nothing, so the card
//! draws in software and has nothing to read back, since what the
//! renderer had ahead of card memory went with the context.

use super::ToadForceGl;
use crate::toadforce::format::{Rect, Surface};
use crate::toadforce::gpu::{self, Decline, Host};
use crate::toadforce::raster::pipeline::DrawState;
use crate::video::Frame;
use crate::video::shader::Glsl;
use std::cell::RefCell;
use std::rc::Rc;

/// A context's host renderer, made the first time a card asks for one
/// (`link`), and why there is none if it can't be made. Drop it while
/// the context is current: the renderer's own `Drop` deletes what it
/// made in it.
#[derive(Default)]
pub struct HostSlot {
    host: Rc<RefCell<Option<ToadForceGl>>>,
    failed: Option<String>,
}

impl HostSlot {
    /// Whether a card has a link to this renderer.
    pub fn linked(&self) -> bool {
        Rc::strong_count(&self.host) > 1
    }

    /// Whether `link` has yet to make the renderer, or to find that it
    /// can't.
    pub fn unmade(&self) -> bool {
        self.failed.is_none() && self.host.borrow().is_none()
    }

    /// Don't make the renderer: `link` gives `reason`.
    pub fn refuse(&mut self, reason: String) {
        self.failed = Some(reason);
    }

    /// What the renderer has had to say for the log since the last call
    /// (`ToadForceGl::take_notes`).
    pub fn notes(&self) -> Vec<String> {
        match self.host.try_borrow() {
            Ok(host) => host.as_ref().map(ToadForceGl::take_notes).unwrap_or_default(),
            Err(_) => Vec::new(),
        }
    }

    /// Why the renderer, which was made, draws nothing any more
    /// (`ToadForceGl::problem`).
    pub fn problem(&self) -> Option<&'static str> {
        let host = self.host.borrow();
        host.as_ref().and_then(ToadForceGl::problem)
    }

    /// A link to the renderer for a ToadForce (`Bus::toadforce_set_host`,
    /// which has the renderer drop the copies it has once the card's
    /// pixels are in card memory), made on `gl`, the current context,
    /// the first time. The error says why OpenGL can't draw the card
    /// here.
    ///
    /// The renderer draws the screen's picture at `scale` times the
    /// card's resolution (`toadforce_scale`).
    pub fn link(
        &mut self,
        gl: &Rc<glow::Context>,
        glsl: Glsl,
        scale: u32,
    ) -> Result<Box<dyn Host>, &str> {
        if self.unmade() {
            match ToadForceGl::new(Rc::clone(gl), glsl) {
                Ok(made) => *self.host.borrow_mut() = Some(made),
                Err(e) => self.failed = Some(e),
            }
        }
        if let Some(host) = &mut *self.host.borrow_mut() {
            host.set_scale(scale);
        }
        match &self.failed {
            Some(problem) => Err(problem),
            None => Ok(Box::new(HostLink(Rc::clone(&self.host)))),
        }
    }

    /// The `toadforce_scale` the renderer has, and the scale of the mode
    /// on the screen: 1 without a renderer.
    pub fn scale(&self) -> (u32, u32) {
        let host = self.host.borrow();
        host.as_ref().map_or((1, 1), ToadForceGl::scale)
    }

    /// The state of the pixels in the renderer's copy of `surface`
    /// (`ToadForceGl::version`). None without a renderer or a copy.
    pub fn version(&self, surface: &Surface) -> Option<u64> {
        self.host.borrow().as_ref()?.version(surface)
    }

    /// The picture of `surface` from the renderer's copy, with what
    /// `screen` has over `base` (`ToadForceGl::composite`). None without
    /// a renderer or a copy.
    pub fn composite(
        &mut self,
        surface: &Surface,
        ramp: Option<&[u32; 256]>,
        screen: &Frame,
        base: &Frame,
        over: std::ops::Range<usize>,
    ) -> Option<(glow::Texture, (u32, u32), u32)> {
        self.host.borrow_mut().as_mut()?.composite(surface, ramp, screen, base, over)
    }
}

impl Drop for HostSlot {
    fn drop(&mut self) {
        self.host.borrow_mut().take();
    }
}

/// A card's link to a context's renderer (`HostSlot::link`).
struct HostLink(Rc<RefCell<Option<ToadForceGl>>>);

impl Host for HostLink {
    fn name(&self) -> &str {
        "OpenGL"
    }

    fn declines(&self, state: &DrawState) -> Option<Decline> {
        match &*self.0.borrow() {
            Some(host) => host.declines(state),
            None => Some(Decline::NoHost),
        }
    }

    fn draws(&self, state: &DrawState) -> bool {
        let host = self.0.borrow();
        host.as_ref().is_some_and(|host| host.draws(state))
    }

    fn transforms(&self, state: &DrawState, old: bool) -> bool {
        let host = self.0.borrow();
        host.as_ref()
            .is_some_and(|host| host.transforms(state, old))
    }

    fn draw(&mut self, batch: &gpu::Batch, memory: &[u8], pages: &gpu::Pages) -> Vec<Surface> {
        match &mut *self.0.borrow_mut() {
            Some(host) => host.draw(batch, memory, pages),
            None => Vec::new(),
        }
    }

    fn clear(&mut self, clear: &gpu::Clear, memory: &[u8], pages: &gpu::Pages) -> Option<Surface> {
        let mut host = self.0.borrow_mut();
        host.as_mut()?.clear(clear, memory, pages)
    }

    fn fill(
        &mut self,
        dst: &Surface,
        rect: &Rect,
        value: u32,
        memory: &[u8],
        pages: &gpu::Pages,
    ) -> Option<Surface> {
        let mut host = self.0.borrow_mut();
        host.as_mut()?.fill(dst, rect, value, memory, pages)
    }

    fn blt(
        &mut self,
        dst: &Surface,
        dst_rect: &Rect,
        src: &Surface,
        src_rect: &Rect,
        key: Option<u32>,
        memory: &[u8],
        pages: &gpu::Pages,
    ) -> Option<Surface> {
        let mut host = self.0.borrow_mut();
        host.as_mut()?.blt(dst, dst_rect, src, src_rect, key, memory, pages)
    }

    fn write(&mut self, surface: &Surface, rects: &[Rect], memory: &[u8]) -> bool {
        let mut host = self.0.borrow_mut();
        host.as_mut().is_some_and(|h| h.write(surface, rects, memory))
    }

    fn read_back(
        &mut self,
        surface: &Surface,
        memory: &mut [u8],
        pages: Option<&gpu::Pages>,
    ) -> bool {
        let mut host = self.0.borrow_mut();
        host.as_mut().is_some_and(|h| h.read_back(surface, memory, pages))
    }

    fn read_back_rows(
        &mut self,
        surface: &Surface,
        rows: (u32, u32),
        memory: &mut [u8],
        more: bool,
    ) -> bool {
        let mut host = self.0.borrow_mut();
        host.as_mut().is_some_and(|h| h.read_back_rows(surface, rows, memory, more))
    }

    fn submit(&mut self) {
        if let Some(host) = &mut *self.0.borrow_mut() {
            host.submit();
        }
    }

    fn shows(&mut self, surface: &Surface, memory: &[u8], pages: &gpu::Pages) -> bool {
        let mut host = self.0.borrow_mut();
        host.as_mut().is_some_and(|h| h.shows(surface, memory, pages))
    }

    fn screen(&mut self, size: Option<(u32, u32)>) {
        if let Some(host) = &mut *self.0.borrow_mut() {
            host.screen(size);
        }
    }

    fn forget(&mut self) {
        if let Some(host) = &mut *self.0.borrow_mut() {
            host.forget();
        }
    }

    fn status(&self) -> serde_json::Value {
        match &*self.0.borrow() {
            Some(host) => host.status(),
            None => serde_json::Value::Null,
        }
    }
}
