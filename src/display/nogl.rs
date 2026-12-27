//! What stands in for gl.rs in a build without OpenGL (the `gl` feature
//! off, as on Redox): a screen there never is, so the display always takes
//! SDL's renderer.

use crate::config::Filter;
use crate::video::Frame;
use crate::video::shader::{CrtSettings, Shader, Upscaler};
use rust_dos::bus::Bus;
use rust_dos::config_ui::Layer;
use rust_dos::render::Renderer;
use rust_dos::render::host::{ToadForcePicture, VoodooRun};
use rust_dos::voodoo::VoodooSettings;
use sdl3::VideoSubsystem;
use sdl3::video::Window;

/// Why there is no OpenGL 3 to draw with, and the window if one was made
/// for it, which SDL's renderer can take instead.
pub struct NoGl {
    pub window: Option<Window>,
    pub reason: String,
}

/// No value of it exists.
pub enum GlScreen {}

impl GlScreen {
    pub fn open(
        _video: &VideoSubsystem,
        _title: &str,
        _size: (u32, u32),
        _hidden: bool,
        _api: rust_dos::render::context::GlApi,
    ) -> Result<Self, NoGl> {
        Err(NoGl {
            window: None,
            reason: "built without OpenGL".to_string(),
        })
    }

    pub fn renderer(&self) -> &str {
        match *self {}
    }

    pub fn context(&self) -> rust_dos::render::context::WindowGl {
        match *self {}
    }

    pub fn window(&self) -> &Window {
        match *self {}
    }

    pub fn window_mut(&mut self) -> &mut Window {
        match *self {}
    }

    pub fn active(&self) -> Shader {
        match *self {}
    }

    pub fn upscaler(&self) -> Upscaler {
        match *self {}
    }

    pub fn select(
        &mut self,
        _upscaler: Upscaler,
        _shader: Shader,
        _filter: Filter,
    ) -> Result<(), String> {
        match *self {}
    }

    pub fn set_color_mask(&mut self, _on: bool) {
        match *self {}
    }

    pub fn set_crt(&mut self, _crt: CrtSettings) {
        match *self {}
    }

    pub fn set_scale_lines(&mut self, _on: bool) {
        match *self {}
    }

    pub fn present(
        &mut self,
        _screen: &Frame,
        _base: Option<&Frame>,
        _rows: std::ops::Range<usize>,
        _display: (u32, u32),
        _layer: Option<&Layer>,
        _mono: crate::video::mono::Monochrome,
    ) -> Result<(), String> {
        match *self {}
    }

    pub fn share(&self) -> Result<(), String> {
        match *self {}
    }

    pub fn cards(&mut self) -> &mut NoCards {
        match *self {}
    }

    pub fn voodoo_picture(&mut self) -> Option<Frame> {
        match *self {}
    }

    pub fn present_card(
        &mut self,
        _screen: &Frame,
        _base: &Frame,
        _toadforce: Option<&ToadForcePicture>,
        _over: std::ops::Range<usize>,
        _display: (u32, u32),
    ) -> bool {
        match *self {}
    }

    pub fn capture_size(&self, _display: (u32, u32), _plain: bool) -> Option<(u32, u32)> {
        match *self {}
    }

    pub fn capture(
        &mut self,
        _frame: &Frame,
        _base: &Frame,
        _toadforce: Option<&ToadForcePicture>,
        _mono: crate::video::mono::Monochrome,
        _display: (u32, u32),
        _plain: bool,
    ) -> Option<Frame> {
        match *self {}
    }
}

/// What stands in for `rust_dos::render::cards::CardsGl`: no value of it
/// exists either.
pub enum NoCards {}

impl NoCards {
    pub fn wants_compiler(&self, _bus: &Bus, _renderer: Renderer) -> bool {
        match *self {}
    }

    pub fn set_compiler(&mut self, _bus: &mut Bus, _shared: Result<(), String>) {
        match *self {}
    }

    pub fn run_voodoo(
        &mut self,
        _bus: &mut Bus,
        _renderer: Renderer,
        _settings: &VoodooSettings,
        _dir: Option<&std::path::Path>,
    ) -> VoodooRun {
        match *self {}
    }

    pub fn run_toadforce(
        &mut self,
        _bus: &mut Bus,
        _renderer: Renderer,
        _scale: u32,
        _dir: Option<&std::path::Path>,
    ) -> bool {
        match *self {}
    }

    pub fn toadforce_picture(&mut self, _bus: &mut Bus, _wanted: bool) -> Option<ToadForcePicture> {
        match *self {}
    }
}
