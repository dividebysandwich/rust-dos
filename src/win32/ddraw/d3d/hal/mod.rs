//! The HAL: Direct3D's drawing on the emulated card, whichever card it
//! is. Direct3D 7 and earlier, Direct3D 8 and OpenGL all draw through
//! what is here, and none of them knows the card behind it.
//!
//! Two cards have a HAL, and the software devices draw like one:
//!
//! - `voodoo`: a Banshee, a Voodoo3, or a Voodoo Graphics or Voodoo2
//!   add-on card, drawn on through the Glide layer as 3dfx's Direct3D
//!   driver drew.
//! - `toadforce`: the ToadForce (`crate::toadforce`), drawn on with its
//!   level 1 commands.
//! - `software`: the Ramp and RGB devices, which draw on the processor
//!   into any surface, with or without a 3D card.
//!
//! `card` tells which one draws for a DirectDraw object, and with it
//! what the device reports (`Offer`). Before each batch of primitives
//! `bind` puts the device's state on the card, and `Raster` then takes
//! the pipeline's screen vertices. `clear` fills the render target and
//! its depth buffer. `created`, `release` and `process_ended` follow
//! the devices' lives, for the memory a HAL keeps on its card.

pub mod software;
pub mod toadforce;
pub mod voodoo;

use super::super::Format;
use super::device::Device;
use super::draw::Range;
use super::pipeline::{Layout, Rasterizer, ScreenVertex, Setup};
use crate::cpu::Cpu;

pub use toadforce::{Gl, Source};
pub(in crate::win32::ddraw) use voodoo::card_fill;
pub use voodoo::{
    RS_ALPHABLENDENABLE, RS_ALPHAREF, RS_ALPHATESTENABLE, RS_COLORKEYENABLE, RS_DITHERENABLE,
    RS_FOGCOLOR,
};

/// The card a HAL draws on.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Kind {
    #[default]
    Voodoo,
    ToadForce,
    /// The software devices (`software`), on any card.
    Software,
}

impl Kind {
    /// The kind as a number, for what holds only numbers.
    pub fn code(self) -> u32 {
        self as u32
    }

    pub fn from_code(code: u32) -> Kind {
        match code {
            c if c == Kind::ToadForce as u32 => Kind::ToadForce,
            c if c == Kind::Software as u32 => Kind::Software,
            _ => Kind::Voodoo,
        }
    }
}

/// What a card's HAL offers Direct3D: the card, and the textures it
/// draws with at once.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Offer {
    pub kind: Kind,
    pub units: u32,
}

/// The HAL of the card the DirectDraw object `dd` draws on, if Direct3D
/// has one there: the 3dfx device's add-on card, or the display
/// adapter when it is a Banshee, a Voodoo3 or a ToadForce with level 1.
pub fn card(cpu: &mut Cpu, dd: u32) -> Option<Offer> {
    if super::super::voodoo::is_card_object(cpu, dd) {
        return crate::win32::glide::hw::board(cpu).map(|b| Offer {
            kind: Kind::Voodoo,
            units: b.tmus,
        });
    }
    adapter(cpu)
}

/// What a software device offers: one texture at once.
pub fn software() -> Offer {
    Offer {
        kind: Kind::Software,
        units: software::UNITS,
    }
}

/// The HAL of the display adapter, if Direct3D has one there: a
/// Banshee, a Voodoo3 or a ToadForce with level 1. Direct3D 8 has its
/// device here only.
pub fn adapter(cpu: &Cpu) -> Option<Offer> {
    if toadforce::there(cpu) {
        return Some(Offer {
            kind: Kind::ToadForce,
            units: toadforce::UNITS,
        });
    }
    let units = match cpu.bus.vga.adapter.voodoo_board()? {
        crate::voodoo::Board::Banshee => 1,
        _ => 2,
    };
    Some(Offer {
        kind: Kind::Voodoo,
        units,
    })
}

/// Whether this HAL belongs to the Voodoo3 display adapter. The
/// Banshee and add-on 3dfx boards share `Kind::Voodoo`.
pub fn is_voodoo3(cpu: &Cpu, kind: Kind) -> bool {
    kind == Kind::Voodoo && cpu.bus.vga.adapter == crate::video::adapter::Adapter::Voodoo3
}

/// The guard band (left, top, right, bottom) that the HAL device of
/// `kind` reports in Direct3D 6, 7 and 8's caps: the description's,
/// but none on the Voodoo3, whose driver reports zero extents in all
/// three (#3582). Direct3D 9 keeps the description's until measured.
pub fn reported_guard_band(cpu: &Cpu, kind: Kind) -> [f32; 4] {
    if is_voodoo3(cpu, kind) {
        [0.0; 4]
    } else {
        description(kind).guard_band
    }
}

/// Whether the device `id` reports a guard band. A software device does:
/// Direct3D's RGB one clips at a band of its own.
pub fn has_guard_band(cpu: &mut Cpu, id: u32) -> bool {
    let kind = super::device::lend(cpu, id, |cpu, d| (d.model == 0).then(|| kind_of(cpu, d)));
    kind.flatten()
        .is_none_or(|kind| reported_guard_band(cpu, kind) != [0.0; 4])
}

/// The lights a card of `kind` has on at once where it transforms and
/// lights vertices itself, which a card that does has Direct3D 7's T&L
/// HAL device for, beside the HAL one. None on a card that doesn't.
pub fn tnl_lights(kind: Kind) -> Option<u32> {
    match kind {
        Kind::Voodoo | Kind::Software => None,
        Kind::ToadForce => Some(toadforce::TNL_LIGHTS),
    }
}

/// Whether a card of `kind` transforms and lights vertices itself, and
/// so has Direct3D 7's T&L HAL device.
pub fn transforms(kind: Kind) -> bool {
    tnl_lights(kind).is_some()
}

/// The card that draws for the device `d`, or the processor for a
/// software device.
pub fn kind_of(cpu: &mut Cpu, d: &Device) -> Kind {
    if d.model != 0 {
        return Kind::Software;
    }
    card(cpu, d.ddraw).map_or(Kind::Voodoo, |offer| offer.kind)
}

/// D3DPTEXTURECAPS_CUBEMAP.
pub const TEXTURECAPS_CUBEMAP: u32 = 0x800;

/// Whether the card the DirectDraw object `dd` draws on samples cube
/// maps: DirectDraw makes them where it does.
pub fn cube_maps(cpu: &mut Cpu, dd: u32) -> bool {
    card(cpu, dd).is_some_and(|offer| description(offer.kind).texture & TEXTURECAPS_CUBEMAP != 0)
}

/// What a card's device description says that differs from card to
/// card (`caps.rs` writes the descriptions).
#[derive(Clone, Debug, PartialEq)]
pub struct Description {
    /// DDBD_ bits: the depths of render targets and of depth buffers.
    pub target_depths: u32,
    pub z_depths: u32,
    /// The largest width and height of a texture, and the largest ratio
    /// of the two.
    pub texture_max: u32,
    pub texture_aspect: u32,
    /// D3DPRASTERCAPS_, D3DPTEXTURECAPS_, D3DPTFILTERCAPS_ and
    /// D3DPTADDRESSCAPS_ bits a card adds to the ones every HAL has.
    pub raster: u32,
    pub texture: u32,
    pub filter: u32,
    pub address: u32,
    /// Bits a card adds that the caps of one version alone have:
    /// D3DPTEXTURECAPS_ of Direct3D 7 and before (`texture7`), and
    /// D3DPRASTERCAPS_ and D3DTEXOPCAPS_ of Direct3D 8 (`raster8`,
    /// `ops8`: the stage operations Direct3D 8 added, which a device
    /// of an older version has no states for).
    pub texture7: u32,
    pub raster8: u32,
    pub ops8: u32,
    /// D3DPBLENDCAPS_ bits it adds, for the source factor and, those
    /// that are destination factors, for the destination.
    pub blend: u32,
    /// The guard band the device reports: left, top, right, bottom.
    pub guard_band: [f32; 4],
    /// D3DSTENCILCAPS_.
    pub stencil: u32,
    /// D3DTEXOPCAPS_: the stage operations it draws.
    pub ops: u32,
    /// The blend stages it has.
    pub stages: u32,
    /// The largest anisotropy.
    pub anisotropy: u32,
    /// The texture formats and the depth buffer formats.
    pub textures: Vec<Format>,
    pub z_formats: Vec<Format>,
}

/// What `kind`'s device description says.
pub fn description(kind: Kind) -> Description {
    match kind {
        Kind::Voodoo => voodoo::description(),
        Kind::ToadForce => toadforce::description(),
        Kind::Software => software::description(),
    }
}

/// The largest width and height of a texture on a card of `kind`, as
/// its description says (`Description::texture_max`).
pub fn texture_max(kind: Kind) -> u32 {
    match kind {
        Kind::Voodoo => voodoo::TEXTURE_MAX,
        Kind::ToadForce => crate::toadforce::caps::TEXTURE_MAX,
        Kind::Software => software::TEXTURE_MAX,
    }
}

/// Whether `kind` can do a stage's operation on a device of
/// Direct3D `version`, for ValidateDevice: Direct3D 8 has operations
/// the versions before it lack (`Description::ops8`).
pub fn can_do(kind: Kind, op: u32, version: u32) -> bool {
    match kind {
        Kind::Voodoo => voodoo::can_do(op),
        Kind::ToadForce => toadforce::can_do(op, version),
        Kind::Software => software::can_do(op),
    }
}

/// The band on the screen the pipeline clips what `kind` draws to:
/// left, top, right and bottom.
pub fn vertex_band(kind: Kind) -> [f32; 4] {
    match kind {
        Kind::Voodoo => voodoo::VERTEX_BAND,
        Kind::ToadForce => toadforce::VERTEX_BAND,
        Kind::Software => software::VERTEX_BAND,
    }
}

/// Whether a surface of `format` in video memory (or, `video` false,
/// elsewhere) can be a render target of the card `kind`, and whether
/// one can be its depth buffer.
pub fn takes_target(cpu: &mut Cpu, kind: Kind, format: &Format, video: bool) -> bool {
    match kind {
        Kind::Voodoo => voodoo::takes_target(cpu, format, video),
        Kind::ToadForce => toadforce::takes_target(format, video),
        Kind::Software => software::takes_target(format),
    }
}

pub fn takes_depth(cpu: &mut Cpu, kind: Kind, format: &Format, video: bool) -> bool {
    match kind {
        Kind::Voodoo => voodoo::takes_depth(cpu, format, video),
        Kind::ToadForce => toadforce::takes_depth(format, video),
        Kind::Software => software::takes_depth(format),
    }
}

/// How a batch of primitives is drawn, as `bind` set the card up.
#[derive(Clone, Copy, Debug)]
pub enum Card {
    Voodoo(voodoo::Card),
    ToadForce(toadforce::Card),
    Software(software::Card),
}

/// Whether the device `d` can be drawn by its card now, and the card's
/// state for it. None draws nothing; the HAL logs why.
pub fn bind(cpu: &mut Cpu, d: &Device, setup: &Setup) -> Option<Card> {
    match kind_of(cpu, d) {
        Kind::Voodoo => voodoo::bind(cpu, d, setup).map(Card::Voodoo),
        Kind::ToadForce => toadforce::bind(cpu, d, setup).map(Card::ToadForce),
        Kind::Software => software::bind(cpu, d, setup).map(Card::Software),
    }
}

/// Draw `kind` primitives of `vertices`, which aren't in screen space,
/// in the order `order` or as they are, on a card that transforms and
/// lights vertices itself. False when the card of `d` doesn't, or
/// can't for this draw: the pipeline then does, and hands the card
/// screen vertices.
pub(super) fn draw_geometry(
    cpu: &mut Cpu,
    d: &Device,
    setup: &Setup,
    layout: &Layout,
    vertices: Range,
    kind: u32,
    order: Option<&[u32]>,
) -> bool {
    match kind_of(cpu, d) {
        Kind::Voodoo | Kind::Software => false,
        Kind::ToadForce => toadforce::draw_geometry(cpu, d, setup, layout, vertices, kind, order),
    }
}

/// Whether the card of the DirectDraw object `dd` transforms and
/// lights vertices itself, and isn't asked to leave it to the
/// processor (`toadforce::pipeline_transforms`).
pub fn transforms_gl(cpu: &mut Cpu, dd: u32) -> Result<(), bool> {
    match card(cpu, dd).map(|offer| offer.kind) {
        Some(Kind::ToadForce) if toadforce::pipeline_transforms() => Err(true),
        Some(Kind::ToadForce) => Ok(()),
        _ => Err(false),
    }
}

/// Draw OpenGL's primitives `lists` of the vertices `packed`, which
/// aren't in screen space and are in the card's layout for `layout`,
/// on a card that transforms and lights vertices itself,
/// with OpenGL's lights and materials `gl` (`toadforce::draw_gl`).
/// False, with nothing drawn, when the card of `d` doesn't, or can't
/// for this draw.
pub fn draw_gl(
    cpu: &mut Cpu,
    d: &Device,
    setup: &Setup,
    gl: &Gl,
    layout: &Layout,
    packed: &[u32],
    lists: &[(u32, Vec<u32>)],
) -> bool {
    match kind_of(cpu, d) {
        Kind::Voodoo | Kind::Software => false,
        Kind::ToadForce => toadforce::draw_gl(cpu, d, setup, gl, layout, packed, lists),
    }
}

/// Draw `kind` primitives of the device `d`'s transformed vertices of
/// `layout`, which are at `from` in the program's memory, on a card
/// that takes them from there: the triangles drawn. None when the card
/// of `d` doesn't, or can't for this draw, with nothing drawn: the
/// pipeline then reads them, and hands the card what it makes of them.
pub fn draw_screen(
    cpu: &mut Cpu,
    d: &Device,
    setup: &Setup,
    layout: &Layout,
    kind: u32,
    from: &Source,
) -> Option<u32> {
    match kind_of(cpu, d) {
        Kind::Voodoo | Kind::Software => None,
        Kind::ToadForce => toadforce::draw_screen(cpu, d, setup, layout, kind, from),
    }
}

/// The card as the pipeline's rasterizer.
pub enum Raster<'a> {
    Voodoo(voodoo::Raster<'a>),
    ToadForce(toadforce::Raster<'a>),
    Software(software::Raster<'a>),
}

impl Raster<'_> {
    /// The card as the rasterizer of a batch, as `bind` set it up.
    pub fn new(cpu: &mut Cpu, card: Card) -> Raster<'_> {
        match card {
            Card::Voodoo(card) => Raster::Voodoo(voodoo::Raster::new(cpu, card)),
            Card::ToadForce(card) => Raster::ToadForce(toadforce::Raster::new(cpu, card)),
            Card::Software(card) => Raster::Software(software::Raster::new(cpu, card)),
        }
    }

    /// The end of the batch.
    pub fn finish(self) {
        match self {
            Raster::Voodoo(raster) => raster.finish(),
            Raster::ToadForce(raster) => raster.finish(),
            Raster::Software(raster) => raster.finish(),
        }
    }
}

impl Rasterizer for Raster<'_> {
    fn triangle(&mut self, v: &[ScreenVertex; 3]) {
        match self {
            Raster::Voodoo(raster) => raster.triangle(v),
            Raster::ToadForce(raster) => raster.triangle(v),
            Raster::Software(raster) => raster.triangle(v),
        }
    }

    fn line(&mut self, v: &[ScreenVertex; 2]) {
        match self {
            Raster::Voodoo(raster) => raster.line(v),
            Raster::ToadForce(raster) => raster.line(v),
            Raster::Software(raster) => raster.line(v),
        }
    }

    fn point(&mut self, v: &ScreenVertex) {
        match self {
            Raster::Voodoo(raster) => raster.point(v),
            Raster::ToadForce(raster) => raster.point(v),
            Raster::Software(raster) => raster.point(v),
        }
    }
}

/// What `clear` fills: the render target with a color (ARGB), the depth
/// buffer with a depth, the stencil buffer with a value.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Fill {
    pub target: Option<u32>,
    pub depth: Option<f32>,
    pub stencil: Option<u32>,
}

/// Fill rectangles (left, top, right, bottom) of the device `d`'s render
/// target and of its depth buffer as `fill` says, or the whole target
/// with no rectangles. The depth buffer is filled where it is under the
/// target.
pub fn clear(cpu: &mut Cpu, d: &Device, rects: &[[i32; 4]], fill: Fill) {
    match kind_of(cpu, d) {
        Kind::Voodoo => voodoo::clear(cpu, d, rects, fill.target, fill.depth),
        Kind::ToadForce => toadforce::clear(cpu, d, rects, fill),
        Kind::Software => software::clear(cpu, d, rects, fill),
    }
}

/// A device of the DirectDraw object `dd` is made.
pub fn created(cpu: &mut Cpu, dd: u32) {
    match card(cpu, dd).map(|offer| offer.kind) {
        Some(Kind::ToadForce) => toadforce::created(cpu),
        _ => voodoo::created(cpu),
    }
}

/// The device `gone` goes: what the HALs kept for the devices goes with
/// the last of them.
pub fn release(cpu: &mut Cpu, gone: u32) {
    voodoo::release(cpu, gone);
    toadforce::release(cpu, gone);
    software::release(cpu, gone);
}

/// A process ended: the HALs give back the video memory they kept for
/// it.
pub fn process_ended(cpu: &mut Cpu, pid: u32) {
    voodoo::process_ended(cpu, pid);
    toadforce::process_ended(cpu, pid);
}

/// The surface `id` goes: the HALs drop their copies of it.
pub fn surface_destroyed(cpu: &mut Cpu, id: u32) {
    toadforce::surface_destroyed(cpu, id);
}

/// Video memory was lost (a mode was set): the blocks the HALs took
/// from it are gone, and other surfaces may have them now.
pub fn video_memory_lost(cpu: &mut Cpu) {
    voodoo::video_memory_lost(cpu);
    toadforce::video_memory_lost(cpu);
}
