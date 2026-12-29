//! Device contexts: what they draw on and with, their coordinates
//! (mapping modes) and their clipping.
//!
//! A DC's device coordinates have their origin at its surface's
//! `origin`: a window's or its client area's corner on the screen for a
//! DC of USER's, the corner of the bitmap or the screen for the others.
//! What it may draw on is its visible region (USER's, for a window DC),
//! the clip region the program selected and the meta region.

use super::region::{
    COMPLEXREGION, ERROR, NULLREGION, Op, RGN_AND, RGN_COPY, RGN_DIFF, SIMPLEREGION,
};
use super::surface::{self, Surface, Target};
use super::{
    ERROR_INVALID_HANDLE, ERROR_INVALID_PARAMETER, FALSE, GDI_ERROR, Kind, Rect, Region, State,
    TRUE, add, gdi, init, set_error,
};
use crate::cpu::Cpu;
use crate::savestate::Since;
use crate::win32::user32::{read_words, write_words};

/// What a DC is.
pub const DISPLAY: u32 = 0;
pub const WINDOW: u32 = 1;
pub const MEMORY: u32 = 2;
pub const INFO: u32 = 3;
/// A DC or information context of the printer (print.rs).
pub const PRINTER: u32 = 4;

/// On a memory or information DC, the bitmap is the device itself
/// and its bits belong to the caller of Win16 CreateDC or CreateIC.
/// The low word holds the Win16 device module's handle.
pub(super) const PACKED_DIB: u32 = 0x4000_0000;

/// New packed contexts share one reference for each driver name.
/// A context saved before this flag held its own reference.
const PACKED_SHARED: u32 = 0x2000_0000;
const PACKED_DIRDIB: u32 = 0x1000_0000;

pub(super) fn packed(dc: &Dc) -> bool {
    matches!(dc.kind, MEMORY | INFO) && dc.flags & PACKED_DIB != 0
}

/// Record a packed context's driver name. True if another context
/// already holds the reference for that name.
pub(crate) fn share_packed_driver(cpu: &mut Cpu, hdc: u32, dirdib: bool) -> bool {
    let state = gdi(cpu);
    let Some(dc) = state.dc_mut(hdc).filter(|dc| packed(dc)) else {
        return false;
    };
    dc.flags |= PACKED_SHARED | if dirdib { PACKED_DIRDIB } else { 0 };
    let flags = dc.flags;
    shares_packed_driver(state, hdc, flags)
}

fn shares_packed_driver(state: &State, hdc: u32, flags: u32) -> bool {
    state.handles().any(|(handle, object)| {
        handle != hdc
            && matches!(&object.kind, Kind::Dc { dc } if packed(dc) && dc.flags == flags)
    })
}

/// Take the module reference if this is the last context using it.
/// An empty handle still denotes a packed context, with nothing to free.
pub(crate) fn take_packed_driver(cpu: &mut Cpu, hdc: u32) -> Option<u16> {
    let state = gdi(cpu);
    let dc = state.dc_mut(hdc).filter(|dc| packed(dc))?;
    let flags = dc.flags;
    dc.flags &= !u32::from(u16::MAX);
    let shared = flags & PACKED_SHARED != 0 && shares_packed_driver(state, hdc, flags);
    Some(if shared { 0 } else { flags as u16 })
}

/// GetDCEx's flags, which a window DC keeps.
pub const DCX_WINDOW: u32 = 0x0001;
pub const DCX_CACHE: u32 = 0x0002;
pub const DCX_NORESETATTRS: u32 = 0x0004;
pub const DCX_CLIPCHILDREN: u32 = 0x0008;
pub const DCX_CLIPSIBLINGS: u32 = 0x0010;
pub const DCX_PARENTCLIP: u32 = 0x0020;
pub const DCX_EXCLUDERGN: u32 = 0x0040;
pub const DCX_INTERSECTRGN: u32 = 0x0080;
pub const DCX_EXCLUDEUPDATE: u32 = 0x0100;
pub const DCX_INTERSECTUPDATE: u32 = 0x0200;
pub const DCX_USESTYLE: u32 = 0x0001_0000;
/// rust-dos's own mark in a window DC's flags, which no GetDCEx flag
/// uses: a DC of USER's cache that ReleaseDC gave back. Windows 9x keeps
/// the DCs of its cache, so a released handle stays a DC of the display,
/// on which Interstate '76 calls CreateCompatibleDC (#2714), and GetDC
/// hands it out again. The flags are saved, so a state keeps the mark.
pub const DCX_RELEASED: u32 = 0x8000_0000;

/// The modes.
pub const TRANSPARENT: u32 = 1;
pub const OPAQUE: u32 = 2;
pub const ALTERNATE: u32 = 1;
pub const WINDING: u32 = 2;
pub const R2_COPYPEN: u32 = 13;
pub const MM_TEXT: u32 = 1;
pub const MM_LOMETRIC: u32 = 2;
pub const MM_HIMETRIC: u32 = 3;
pub const MM_LOENGLISH: u32 = 4;
pub const MM_HIENGLISH: u32 = 5;
pub const MM_TWIPS: u32 = 6;
pub const MM_ISOTROPIC: u32 = 7;
pub const MM_ANISOTROPIC: u32 = 8;
pub const GM_COMPATIBLE: u32 = 1;
pub const AD_COUNTERCLOCKWISE: u32 = 1;
pub const BLACKONWHITE: u32 = 1;
pub const WHITEONBLACK: u32 = 2;
pub const COLORONCOLOR: u32 = 3;

/// The attributes of a DC that SaveDC keeps.
#[derive(Clone, Debug, Default)]
pub struct Attrs {
    pub pen: u32,
    pub brush: u32,
    pub font: u32,
    pub bitmap: u32,
    pub palette: u32,
    pub text_color: u32,
    pub bk_color: u32,
    pub bk_mode: u32,
    pub rop2: u32,
    pub poly_fill: u32,
    pub stretch: u32,
    pub text_align: u32,
    pub map_mode: u32,
    pub window_org: (i32, i32),
    pub window_ext: (i32, i32),
    pub viewport_org: (i32, i32),
    pub viewport_ext: (i32, i32),
    pub brush_org: (i32, i32),
    pub pos: (i32, i32),
    /// The clip and meta regions, in device coordinates.
    pub clip: Option<Region>,
    pub meta: Option<Region>,
    pub char_extra: i32,
    pub break_extra: i32,
    pub break_count: i32,
    pub arc_dir: u32,
    pub mapper: u32,
    pub graphics_mode: u32,
    /// A memory DC's size, its visible region: the size its bitmap had
    /// when SelectObject put it in the DC. None in a DC saved before
    /// there was one, which goes by the bitmap's size. A bitmap's size
    /// changes only in Windows 3.1's GDI heap, when the program changes
    /// its device BITMAP, and the DC keeps the size it had (#1900).
    pub bitmap_size: crate::savestate::Since<{ BITMAP_SIZE_SAVED }, Option<(i32, i32)>>,
    /// While an enhanced metafile is played into the DC (emf.rs): how
    /// its coordinates become the DC's. A state is never saved then.
    pub playback: Option<Playback>,
}

/// How an enhanced metafile's coordinates become those of the DC it is
/// played into. Its own window and viewport lead from its logical units
/// to pixels of the device it was recorded for, and these to the DC's.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Playback {
    /// From the recording device's pixels to the DC's, across and down.
    pub scale: (f64, f64),
    pub offset: (f64, f64),
    /// The metafile's world transform before its window and viewport:
    /// the scale across and down, then the offset.
    pub world: [f64; 4],
}

/// The world transform that changes nothing.
pub const IDENTITY: [f64; 4] = [1.0, 1.0, 0.0, 0.0];

impl Default for Playback {
    fn default() -> Playback {
        Playback {
            scale: (1.0, 1.0),
            offset: (0.0, 0.0),
            world: IDENTITY,
        }
    }
}

impl Playback {
    /// `v` on the DC, of `units` pixels of the DC's a unit of the
    /// metafile's: to the nearest pixel, and half way down where the
    /// metafile is drawn smaller, as Windows 98 SE rounds (its 25.5 is
    /// 25 at half size, its 76.5 is 77 at one and a half times;
    /// fixtures/probe-enh-metafile).
    fn round(v: f64, units: f64) -> i32 {
        // A scale such as 30 / 100 isn't exact.
        let v = (v * 65536.0).round() / 65536.0;
        if units.abs() < 1.0 {
            (v - 0.5).ceil() as i32
        } else {
            (v + 0.5).floor() as i32
        }
    }

    /// The scale and offset from the metafile's logical units to the
    /// DC's pixels, across and down, with the mapping `a`.
    fn axes(&self, a: &Attrs) -> [(f64, f64); 2] {
        let axis = |world: (f64, f64), wo: i32, we: i32, vo: i32, ve: i32, page: (f64, f64)| {
            let map = if we == 0 { 0.0 } else { ve as f64 / we as f64 };
            let scale = world.0 * map * page.0;
            let offset = ((world.1 - wo as f64) * map + vo as f64) * page.0 + page.1;
            (scale, offset)
        };
        [
            axis(
                (self.world[0], self.world[2]),
                a.window_org.0,
                a.window_ext.0,
                a.viewport_org.0,
                a.viewport_ext.0,
                (self.scale.0, self.offset.0),
            ),
            axis(
                (self.world[1], self.world[3]),
                a.window_org.1,
                a.window_ext.1,
                a.viewport_org.1,
                a.viewport_ext.1,
                (self.scale.1, self.offset.1),
            ),
        ]
    }

    fn to_device(self, a: &Attrs, x: i32, y: i32) -> (i32, i32) {
        let [(sx, ox), (sy, oy)] = self.axes(a);
        (
            Self::round(x as f64 * sx + ox, sx),
            Self::round(y as f64 * sy + oy, sy),
        )
    }

    fn to_logical(self, a: &Attrs, x: i32, y: i32) -> (i32, i32) {
        let back = |v: i32, (scale, offset): (f64, f64)| {
            if scale == 0.0 {
                return 0;
            }
            let v = (v as f64 - offset) / scale;
            // As in `round`: what is meant as half way is.
            let v = (v * 65536.0).round() / 65536.0;
            (v + 0.5).floor() as i32
        };
        let [across, down] = self.axes(a);
        (back(x, across), back(y, down))
    }

    /// A rectangle of the recording device's pixels on the DC.
    pub fn rect(&self, r: &Rect) -> Rect {
        let (scale, offset) = (self.scale, self.offset);
        let x = |v: i32| Self::round(v as f64 * scale.0 + offset.0, scale.0);
        let y = |v: i32| Self::round(v as f64 * scale.1 + offset.1, scale.1);
        Rect::new(x(r.left), y(r.top), x(r.right), y(r.bottom)).ordered()
    }
}

/// The W32 section's version that added `Attrs::bitmap_size`.
pub const BITMAP_SIZE_SAVED: u16 = 107;
/// The W32 version whose DCs first hold `Dc::stretched` and
/// `Dc::sources`, and GDI's state `State::deleted_dcs`.
pub const STRETCHED_SAVED: u16 = 215;

/// Counts a drawing into the memory DC `hdc` as its first stretch, after
/// which StretchDIBits at another size leaves error 87 there
/// (`bitmap::stretch_report`).
pub fn mark_stretched(cpu: &mut Cpu, hdc: u32) {
    first_stretch(cpu, hdc);
}

/// Whether a stretch into `hdc` is the first into a memory DC, which
/// leaves no error where later ones leave 87 (`bitmap::stretch_report`),
/// and counts it.
pub fn first_stretch(cpu: &mut Cpu, hdc: u32) -> bool {
    gdi(cpu)
        .dc_mut(hdc)
        .is_some_and(|dc| dc.kind == MEMORY && !std::mem::replace(&mut *dc.stretched, true))
}

#[derive(Clone, Debug, Default)]
pub struct Dc {
    pub kind: u32,
    /// A window DC's window and GetDCEx's flags.
    pub hwnd: u32,
    pub flags: u32,
    /// The region GetDCEx or BeginPaint gave it, on the screen.
    pub extra: Option<Region>,
    /// The region handle GetDCEx was given, which the DC now owns: it is
    /// deleted when the DC lets the region go.
    pub extra_rgn: u32,
    /// A window's own or class DC: it stays when released.
    pub own: bool,
    pub attrs: Attrs,
    pub saved: Vec<Attrs>,
    /// SetBoundsRect's rectangle, in device coordinates, and whether it
    /// gathers.
    pub bounds: Rect,
    pub bounds_on: bool,
    /// The path being made, in device coordinates: its figures' points
    /// and kinds (PT_MOVETO and the rest), and whether it is closed.
    pub path: Vec<(i32, i32, u8)>,
    pub path_state: u32,
    /// A printer DC's printer, None for any other DC.
    pub print: Since<{ super::print::PRINT_SAVED }, Option<super::print::Printing>>,
    /// CreateCompatibleBitmap makes 1-bit bitmaps on this DC: on Windows
    /// 95 and 98, once SetDIBits was given it to put RLE codes into a
    /// 1-bit DIB section, for as long as the DC lasts, which for a DC of
    /// USER's cache is past ReleaseDC (`park_window_dc`;
    /// fixtures/probe-gdi-upload, rows.c and ret2-pii350-w32.txt).
    pub one_bit: Since<{ ONE_BIT_SAVED }, bool>,
    /// Whether something stretched into the DC, after which StretchDIBits
    /// at another size leaves error 87 (`first_stretch`).
    pub stretched: Since<STRETCHED_SAVED, bool>,
    /// The memory DCs that BitBlt or StretchBlt drew from into this one,
    /// failing or not, until they are deleted: DeleteDC of one counts
    /// as this DC's first stretch (`draw::blit_marked`).
    pub sources: Since<STRETCHED_SAVED, Vec<u32>>,
    /// Whether another DC's `sources` took this one in, so that
    /// DeleteDC looks for those DCs only then: a program that makes
    /// and deletes a memory DC for each blit into its window would
    /// otherwise walk every GDI object at each DeleteDC.
    pub a_source: Since<STRETCHED_SAVED, bool>,
}

/// The W32 section's version that added `Dc::one_bit`.
pub const ONE_BIT_SAVED: u16 = 211;

impl Dc {
    pub fn new(kind: u32) -> Dc {
        Dc {
            kind,
            attrs: default_attrs(),
            ..Dc::default()
        }
    }

    /// The window the DC draws in: 0 for none, as for a DC that isn't a
    /// window's and one of the cache whose window went (NO_WINDOW).
    pub fn window(&self) -> u32 {
        match self.hwnd {
            NO_WINDOW => 0,
            hwnd => hwnd,
        }
    }

    /// The device point of the logical point (`x`, `y`).
    pub fn to_device(&self, x: i32, y: i32) -> (i32, i32) {
        let a = &self.attrs;
        if let Some(playback) = a.playback {
            return playback.to_device(a, x, y);
        }
        let map = |v: i32, wo: i32, we: i32, vo: i32, ve: i32| -> i32 {
            if we == ve {
                return v - wo + vo;
            }
            if ve == 0 {
                // An MM_ISOTROPIC fit can leave a viewport extent of 0:
                // Windows 95 and 98 SE map every point to the viewport
                // origin, less 1 with a negative window extent
                // (fixtures/probe-desktop-size; the 1 is #4406's). A
                // printer's DC wasn't probed (#4792).
                return if we < 0 { vo - 1 } else { vo };
            }
            let f = (v as f64 - wo as f64) * ve as f64 / we as f64 + vo as f64;
            (f + 0.5).floor() as i32
        };
        (
            map(
                x,
                a.window_org.0,
                a.window_ext.0,
                a.viewport_org.0,
                a.viewport_ext.0,
            ),
            map(
                y,
                a.window_org.1,
                a.window_ext.1,
                a.viewport_org.1,
                a.viewport_ext.1,
            ),
        )
    }

    /// The logical point of the device point (`x`, `y`).
    pub fn to_logical(&self, x: i32, y: i32) -> (i32, i32) {
        let a = &self.attrs;
        if let Some(playback) = a.playback {
            return playback.to_logical(a, x, y);
        }
        let map = |v: i32, wo: i32, we: i32, vo: i32, ve: i32| -> i32 {
            if we == ve {
                return v - vo + wo;
            }
            if ve == 0 {
                // An MM_ISOTROPIC fit can leave a viewport extent of 0:
                // Windows 95 and 98 SE then give the axis's end, 32767,
                // or -32768 for a point on the negative side
                // (fixtures/probe-desktop-size). A printer's DC wasn't
                // probed (#4792).
                let side = (v as i64 - vo as i64) * we as i64;
                return if side < 0 { -32768 } else { 32767 };
            }
            let f = (v as f64 - vo as f64) * we as f64 / ve as f64 + wo as f64;
            (f + 0.5).floor() as i32
        };
        (
            map(
                x,
                a.window_org.0,
                a.window_ext.0,
                a.viewport_org.0,
                a.viewport_ext.0,
            ),
            map(
                y,
                a.window_org.1,
                a.window_ext.1,
                a.viewport_org.1,
                a.viewport_ext.1,
            ),
        )
    }

    /// A logical rectangle in device coordinates, its corners ordered.
    pub fn rect_to_device(&self, r: &Rect) -> Rect {
        let (l, t) = self.to_device(r.left, r.top);
        let (rr, b) = self.to_device(r.right, r.bottom);
        Rect::new(l, t, rr, b).ordered()
    }

    /// A length along x in device units (pen widths).
    pub fn width_to_device(&self, w: i32) -> i32 {
        let a = &self.attrs;
        if let Some(playback) = a.playback {
            let [(scale, _), _] = playback.axes(a);
            return ((w as f64 * scale).abs() + 0.5).floor() as i32;
        }
        if a.window_ext.0 == a.viewport_ext.0 || a.window_ext.0 == 0 {
            return w;
        }
        ((w as f64 * a.viewport_ext.0 as f64 / a.window_ext.0 as f64).abs() + 0.5).floor() as i32
    }

    /// Whether `handle` is selected in it, now or in a saved state.
    pub fn holds(&self, handle: u32) -> bool {
        std::iter::once(&self.attrs)
            .chain(&self.saved)
            .any(|a| [a.pen, a.brush, a.font, a.bitmap, a.palette].contains(&handle))
    }
}

/// A new DC's attributes, as Windows sets them.
pub fn default_attrs() -> Attrs {
    Attrs {
        pen: super::handle(super::BLACK_PEN as usize),
        brush: super::handle(super::WHITE_BRUSH as usize),
        font: super::handle(super::SYSTEM_FONT as usize),
        bitmap: 0,
        palette: super::handle(super::DEFAULT_PALETTE as usize),
        text_color: 0,
        bk_color: 0xFFFFFF,
        bk_mode: OPAQUE,
        rop2: R2_COPYPEN,
        poly_fill: ALTERNATE,
        stretch: BLACKONWHITE,
        text_align: 0,
        map_mode: MM_TEXT,
        window_org: (0, 0),
        window_ext: (1, 1),
        viewport_org: (0, 0),
        viewport_ext: (1, 1),
        brush_org: (0, 0),
        pos: (0, 0),
        clip: None,
        meta: None,
        char_extra: 0,
        break_extra: 0,
        break_count: 0,
        arc_dir: AD_COUNTERCLOCKWISE,
        mapper: 0,
        graphics_mode: GM_COMPATIBLE,
        bitmap_size: Default::default(),
        playback: None,
    }
}

/// Whether any DC holds `handle`.
pub fn selected_anywhere(state: &State, handle: u32) -> bool {
    state.objects.iter().flatten().any(|o| match &o.kind {
        Kind::Dc { dc } => dc.holds(handle),
        _ => false,
    })
}

/// The DC `hdc`, or None with ERROR_INVALID_HANDLE.
fn get(cpu: &mut Cpu, hdc: u32) -> Option<Dc> {
    match gdi(cpu).dc(hdc) {
        Some(dc) => Some(dc.clone()),
        None => {
            set_error(cpu, ERROR_INVALID_HANDLE);
            None
        }
    }
}

/// Change the DC `hdc` with `f`: what it returns, or None if it isn't a
/// DC.
pub fn with<T>(cpu: &mut Cpu, hdc: u32, f: impl FnOnce(&mut Dc) -> T) -> Option<T> {
    match gdi(cpu).dc_mut(hdc) {
        Some(dc) => Some(f(dc)),
        None => {
            set_error(cpu, ERROR_INVALID_HANDLE);
            None
        }
    }
}

/// What a DC draws on: its surface, where its device origin is there,
/// and the region it may draw on, in the surface's coordinates.
pub struct Place {
    pub target: Target,
    pub origin: (i32, i32),
    pub clip: Region,
}

/// The device's size: the screen's GDI draws on (the desktop's) for all
/// but a memory DC, whose bitmap's it is, as it was when SelectObject
/// put it in the DC.
pub fn device_size(cpu: &Cpu, dc: &Dc) -> (i32, i32) {
    if let Some(p) = dc.print.as_ref() {
        return p.printable();
    }
    if dc.kind == MEMORY
        && let Some(b) = cpu.bus.win32.gdi.bitmap(dc.attrs.bitmap)
    {
        return dc.attrs.bitmap_size.unwrap_or((b.width, b.height));
    }
    let (w, h, _, _) = super::surface::screen(cpu);
    (w, h)
}

/// The visible region of the DC, in device coordinates, and where its
/// device origin is on the surface.
pub fn visible(cpu: &mut Cpu, dc: &Dc) -> (Region, (i32, i32)) {
    match dc.kind {
        WINDOW => {
            let (origin, vis) =
                crate::win32::user32::paint::dc_region(cpu, dc.hwnd, dc.flags, dc.extra.as_ref());
            (vis.offset_by(-origin.0, -origin.1), origin)
        }
        INFO => (Region::new(), (0, 0)),
        _ => {
            let (w, h) = device_size(cpu, dc);
            if (w <= 0 || h <= 0) && packed(dc) {
                return (Region::new(), (0, 0));
            }
            (Region::from_rect(Rect::new(0, 0, w, h)), (0, 0))
        }
    }
}

/// The visible region of the DC `hdc` on its surface, which for a window
/// DC is the screen: what Windows 9x keeps as the DC's visible region,
/// and what GDI's InquireVisRgn gives. None if `hdc` isn't a DC.
pub fn visible_on_surface(cpu: &mut Cpu, hdc: u32) -> Option<Region> {
    let dc = gdi(cpu).dc(hdc)?.clone();
    let (vis, (x, y)) = visible(cpu, &dc);
    Some(vis.offset_by(x, y))
}

/// The region a DC may draw on, in device coordinates: its visible
/// region, clip region and meta region.
pub fn effective_clip(cpu: &mut Cpu, dc: &Dc) -> (Region, (i32, i32)) {
    let (mut region, origin) = visible(cpu, dc);
    if let Some(clip) = &dc.attrs.clip {
        region = region.and(clip);
    }
    if let Some(meta) = &dc.attrs.meta {
        region = region.and(meta);
    }
    (region, origin)
}

/// Where the DC `hdc` draws: None if it can't (an information DC, or a
/// memory DC without its bitmap).
pub fn place(cpu: &mut Cpu, hdc: u32) -> Option<Place> {
    let dc = gdi(cpu).dc(hdc)?.clone();
    let target = match dc.kind {
        DISPLAY | WINDOW => {
            crate::win32::user32::paint::ensure_desktop(cpu);
            Target::Screen
        }
        MEMORY => {
            gdi(cpu).bitmap(dc.attrs.bitmap)?;
            Target::Bitmap(dc.attrs.bitmap)
        }
        PRINTER if dc.print.as_ref().is_some_and(|p| !p.info) => {
            gdi(cpu).bitmap(dc.attrs.bitmap)?;
            Target::Bitmap(dc.attrs.bitmap)
        }
        _ => return None,
    };
    let (clip, origin) = effective_clip(cpu, &dc);
    Some(Place {
        target,
        origin,
        clip: clip.offset_by(origin.0, origin.1),
    })
}

/// Add the device rectangle `r` to the DC's bounds, if it gathers them.
pub fn accumulate(cpu: &mut Cpu, hdc: u32, r: Rect) {
    if let Some(dc) = gdi(cpu).dc_mut(hdc)
        && dc.bounds_on
        && !r.is_empty()
    {
        dc.bounds = dc.bounds.union(&r);
    }
}

/// A new DC of `kind`, its handle (0 when GDI's table is full).
pub fn new_dc(cpu: &mut Cpu, kind: u32) -> u32 {
    init(cpu);
    let mut dc = Dc::new(kind);
    if kind == MEMORY {
        dc.attrs.bitmap = super::handle(super::DEFAULT_BITMAP as usize);
    }
    add(cpu, Kind::Dc { dc: Box::new(dc) })
}

/// A DC of USER's for `hwnd`, with GetDCEx's flags and region (on the
/// screen).
pub fn new_window_dc(
    cpu: &mut Cpu,
    hwnd: u32,
    flags: u32,
    extra: Option<Region>,
    own: bool,
) -> u32 {
    let hdc = new_dc(cpu, WINDOW);
    with(cpu, hdc, |dc| {
        dc.hwnd = hwnd;
        dc.flags = flags;
        dc.extra = extra;
        dc.own = own;
    });
    hdc
}

/// A window's own DC (CS_OWNDC) goes with it.
pub fn free_window_dc(cpu: &mut Cpu, hdc: u32) {
    release_objects(cpu, hdc);
    super::free(cpu, hdc);
}

/// The window of a cache DC whose window went: none, so that the DC
/// draws nowhere and WindowFromDC gives 0, even once a new window takes
/// the old one's handle. Wine's USER clears the window of its cache's
/// DCs when the window is destroyed too. 0 can't stand for none, as a
/// window DC's 0 is the desktop, and no window ever has this handle.
pub const NO_WINDOW: u32 = u32::MAX;

/// Whether `dc` is one of USER's cache.
pub fn is_cache_dc(dc: &Dc) -> bool {
    dc.kind == WINDOW && !dc.own
}

/// The window `hwnd` went: the cache DCs still out for it go back to the
/// cache, as ReleaseDC would put them, and those of the cache for it
/// lose it (NO_WINDOW). Class DCs stay for the other windows of the
/// class.
pub fn window_gone(cpu: &mut Cpu, hwnd: u32) {
    let list: Vec<u32> = gdi(cpu)
        .objects
        .iter()
        .enumerate()
        .filter_map(|(i, o)| match &o.as_ref()?.kind {
            Kind::Dc { dc } if is_cache_dc(dc) && dc.hwnd == hwnd => Some(super::handle(i)),
            _ => None,
        })
        .collect();
    for hdc in list {
        return_to_cache(cpu, hdc);
        if let Some(dc) = gdi(cpu).dc_mut(hdc) {
            dc.hwnd = NO_WINDOW;
        }
    }
}

/// Give the cache DC `hdc` back to the cache if it is still out, and
/// delete the region it owned.
pub fn return_to_cache(cpu: &mut Cpu, hdc: u32) {
    if !gdi(cpu)
        .dc(hdc)
        .is_some_and(|dc| is_cache_dc(dc) && dc.flags & DCX_RELEASED == 0)
    {
        return;
    }
    let region = park_window_dc(cpu, hdc);
    if region != 0 {
        super::delete_object_now(cpu, region);
    }
}

/// Give the cache DC `hdc` back to USER's cache: it keeps its handle and
/// its window, and everything else goes back to what a new DC has, as
/// Windows 9x resets a cache DC on ReleaseDC. Returns the region handle
/// the DC owned, which the caller deletes.
pub fn park_window_dc(cpu: &mut Cpu, hdc: u32) -> u32 {
    release_objects(cpu, hdc);
    with(cpu, hdc, |dc| {
        let region = dc.extra_rgn;
        let (hwnd, flags, one_bit) = (dc.hwnd, dc.flags, dc.one_bit);
        *dc = Dc::new(WINDOW);
        dc.hwnd = hwnd;
        dc.flags = flags | DCX_RELEASED;
        dc.one_bit = one_bit;
        region
    })
    .unwrap_or(0)
}

/// Hand the released cache DC `hdc` out again, for `hwnd`, with `flags`
/// and the region `extra`, whose handle `handle` it then owns. The
/// process that takes it holds it now, so that its end, and no other
/// process's, gives it back to the cache (`super::process_ended`).
pub fn take_parked(
    cpu: &mut Cpu,
    hdc: u32,
    hwnd: u32,
    flags: u32,
    extra: Option<Region>,
    handle: u32,
) {
    let pid = super::current_pid(cpu);
    if let Some(o) = gdi(cpu).get_mut(hdc) {
        o.pid = pid;
    }
    with(cpu, hdc, |dc| {
        dc.hwnd = hwnd;
        dc.flags = flags;
        dc.extra = extra;
        dc.extra_rgn = handle;
    });
}

/// A DC of USER's cache that ReleaseDC gave back, for GetDC to hand out
/// again: one last used for `hwnd` if there is one, so a window that
/// asks again gets a handle it released.
pub fn parked_window_dc(cpu: &mut Cpu, hwnd: u32) -> Option<u32> {
    let mut any = None;
    for (i, o) in gdi(cpu).objects.iter().enumerate() {
        let Some(Kind::Dc { dc }) = o.as_ref().map(|o| &o.kind) else {
            continue;
        };
        if !is_cache_dc(dc) || dc.flags & DCX_RELEASED == 0 {
            continue;
        }
        if dc.hwnd == hwnd {
            return Some(super::handle(i));
        }
        any.get_or_insert(super::handle(i));
    }
    any
}

/// Free what a DC that goes held and DeleteObject deleted meanwhile.
fn release_objects(cpu: &mut Cpu, hdc: u32) {
    let Some(dc) = gdi(cpu).dc(hdc).cloned() else {
        return;
    };
    let mut held: Vec<u32> = Vec::new();
    for a in std::iter::once(&dc.attrs).chain(&dc.saved) {
        held.extend([a.pen, a.brush, a.font, a.bitmap, a.palette]);
    }
    if let Some(dc) = gdi(cpu).dc_mut(hdc) {
        dc.attrs = Attrs::default();
        dc.saved.clear();
    }
    for h in held {
        if let Some(b) = gdi(cpu).bitmap_mut(h)
            && b.dc == hdc
        {
            b.dc = 0;
        }
        free_if_deleted(cpu, h);
    }
}

/// Free the object `handle` if DeleteObject deleted it and no DC holds
/// it any more.
pub fn free_if_deleted(cpu: &mut Cpu, handle: u32) {
    let deleted = gdi(cpu).get(handle).is_some_and(|o| o.deleted);
    if deleted && !selected_anywhere(gdi(cpu), handle) {
        super::free(cpu, handle);
    }
}

/// CreateDCA(driver, device, output, devmode): the display, or the
/// printer (print.rs).
pub fn create_dc(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    create(cpu, args, DISPLAY)
}

/// CreateICA: a DC that only gives information.
pub fn create_ic(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    create(cpu, args, INFO)
}

fn create(cpu: &mut Cpu, args: &[u32], kind: u32) -> Option<u32> {
    let string = |cpu: &mut Cpu, at: u32| match at {
        0 => Some(String::new()),
        at => crate::win32::user32::string_at(cpu, at),
    };
    let (Some(driver), Some(device)) = (string(cpu, args[0]), string(cpu, args[1])) else {
        return None;
    };
    if super::print::names_printer(&driver, &device) {
        return Some(super::print::create(cpu, kind == INFO, args[3]));
    }
    let driver = if args[0] != 0 {
        crate::win32::user32::string_at(cpu, args[0])?
    } else if args[1] != 0 {
        crate::win32::user32::string_at(cpu, args[1])?
    } else {
        String::new()
    };
    let name = driver.trim_start_matches("\\\\.\\").to_ascii_uppercase();
    if !(name == "DISPLAY" || name == "DISPLAY1") {
        set_error(cpu, ERROR_INVALID_PARAMETER);
        return Some(0);
    }
    Some(new_dc(cpu, kind))
}

/// CreateCompatibleDC(hdc): a memory DC, its bitmap the 1x1 monochrome
/// one.
pub fn create_compatible_dc(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    init(cpu);
    if args[0] != 0 && gdi(cpu).dc(args[0]).is_none() {
        set_error(cpu, ERROR_INVALID_HANDLE);
        return Some(0);
    }
    Some(new_dc(cpu, MEMORY))
}

/// DeleteDC(hdc). A window DC stays and DeleteDC returns TRUE: a
/// window's own or class DC while the window does, and a DC of USER's
/// cache in the cache, released or still out for its window or the
/// screen. Windows 98 SE keeps the cache's DC a DC, ReleaseDC takes it
/// back and GetDC hands it out again (DCPROBE,
/// tests/win32/data/win98-deletedc-cache.c).
pub fn delete_dc(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    Some(delete(cpu, args[0], "DeleteDC"))
}

/// Delete the DC `hdc` as DeleteDC does, for the API `call` (DeleteDC
/// or DeleteObject), which the log names: the first few calls on a
/// cache DC are logged.
pub fn delete(cpu: &mut Cpu, hdc: u32, call: &str) -> u32 {
    let Some(dc) = get(cpu, hdc) else {
        return FALSE;
    };
    let (kind, own) = (dc.kind, dc.own);
    if kind == WINDOW {
        if !own {
            cpu.bus.log_limited("cache DC deleted", || {
                format!("[W32] {call}({hdc:08X}): a DC of USER's cache, which stays")
            });
        }
        return TRUE;
    }
    if kind == PRINTER {
        super::print::dc_deleted(cpu, hdc);
    }
    if packed(&dc) {
        // Discard the private bitmap without freeing the caller's rows.
        super::delete_object_now(cpu, dc.attrs.bitmap);
        if let Some(driver) = take_packed_driver(cpu, hdc).filter(|&driver| driver != 0) {
            crate::win16::module::release(cpu, driver);
        }
    }
    release_objects(cpu, hdc);
    super::free(cpu, hdc);
    if kind == MEMORY {
        gdi(cpu).deleted_dcs.push(hdc);
    }
    if kind == MEMORY && *dc.a_source {
        // The DCs a blit drew into from this one count it now as their
        // first stretch, whether the blit counted or failed: the
        // StretchDIBits at another size after it leaves error 87 where,
        // with the source kept, it leaves none ("rule26 BitBlt from a
        // monochrome bitmap, then the source DC deleted" against "then
        // nothing", "then its bitmap deselected and deleted"; "rule27 a
        // failing StretchBlt past its edge, the source deleted", "BitBlt
        // from A and from B, B deleted", in results-new-win98se-86box.txt
        // and results-new-trio64-win98se-86box.txt).
        let targets: Vec<u32> = gdi(cpu)
            .handles()
            .filter_map(|(h, o)| match &o.kind {
                super::Kind::Dc { dc } if dc.sources.contains(&hdc) => Some(h),
                _ => None,
            })
            .collect();
        for target in targets {
            if let Some(dc) = gdi(cpu).dc_mut(target) {
                dc.sources.retain(|&h| h != hdc);
            }
            mark_stretched(cpu, target);
        }
    }
    TRUE
}

/// ResetDCA: a display DC stays as it is; a printer DC takes the
/// DEVMODE's orientation (print.rs).
pub fn reset_dc(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    if super::print::is_printer_dc(cpu, args[0]) {
        return Some(super::print::reset(cpu, args[0], args[1]));
    }
    Some(if gdi(cpu).dc(args[0]).is_some() {
        args[0]
    } else {
        0
    })
}

/// SaveDC(hdc): how many states are saved now.
pub fn save_dc(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    Some(
        with(cpu, args[0], |dc| {
            dc.saved.push(dc.attrs.clone());
            dc.saved.len() as u32
        })
        .unwrap_or(0),
    )
}

/// RestoreDC(hdc, level): the state saved at `level`, or the one
/// `-level` back.
pub fn restore_dc(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let (hdc, level) = (args[0], args[1] as i32);
    let Some(dc) = get(cpu, hdc) else {
        return Some(FALSE);
    };
    let count = dc.saved.len() as i32;
    let level = if level < 0 { count + level + 1 } else { level };
    if level <= 0 || level > count {
        return Some(FALSE);
    }
    let old_bitmap = dc.attrs.bitmap;
    let mut released = Vec::new();
    with(cpu, hdc, |dc| {
        let attrs = dc.saved[level as usize - 1].clone();
        let gone = dc.saved.split_off(level as usize - 1);
        for a in std::iter::once(&dc.attrs).chain(&gone) {
            released.extend([a.pen, a.brush, a.font, a.bitmap, a.palette]);
        }
        dc.attrs = attrs;
    });
    let new_bitmap = gdi(cpu).dc(hdc).map_or(0, |d| d.attrs.bitmap);
    if old_bitmap != new_bitmap {
        if let Some(b) = gdi(cpu).bitmap_mut(old_bitmap) {
            b.dc = 0;
        }
        // The stock bitmap is in every memory DC at once (`select_object`).
        let stock = gdi(cpu).get(new_bitmap).is_some_and(|o| o.stock);
        if !stock && let Some(b) = gdi(cpu).bitmap_mut(new_bitmap) {
            b.dc = hdc;
        }
    }
    for h in released {
        free_if_deleted(cpu, h);
    }
    Some(TRUE)
}

/// GetDeviceCaps(hdc, index): the display's, the screen's size at 96
/// pixels an inch, with the depth of the mode GDI draws on: the
/// desktop's, 32 bits a pixel, 24 on an S3 ViRGE, or 16 on a Banshee or
/// Voodoo3, or that of the mode DirectDraw set. A mode of 256 colours
/// is a palette device: 8 bits a pixel, RC_PALETTE, a palette of 256
/// entries with 20 static colors, and 6 bits a channel in the DAC.
pub fn get_device_caps(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let Some(dc) = get(cpu, args[0]) else {
        return Some(0);
    };
    if let Some(p) = dc.print.as_ref() {
        return Some(super::print::device_cap(p, args[1]));
    }
    if packed(&dc) {
        let bitmap = gdi(cpu).bitmap(dc.attrs.bitmap)?;
        return Some(match args[1] {
            // DIRDIB capabilities measured on Windows 98 SE.
            // See more.c in fixtures/probe-win16-dib-driver.
            0 => 0x300,
            2 | 14 => 1,
            4 => 240,
            6 => 180,
            8 => (*dc.attrs.bitmap_size)?.0 as u32,
            10 => (*dc.attrs.bitmap_size)?.1 as u32,
            BITSPIXEL => bitmap.bpp as u32,
            16 => u32::MAX,
            18 => 1280,
            NUMCOLORS => 256,
            26 => 48,
            32 => 8,
            34 => 8196,
            RASTERCAPS => 9913,
            40 | 42 => 36,
            44 => 51,
            88 | 90 => 96,
            _ => 0,
        });
    }
    let bpp = device_depth(cpu);
    match args[1] {
        BITSPIXEL => return Some(bpp),
        // COLORRES: the bits of a color the display shows.
        COLORRES if bpp == 16 => return Some(16),
        _ if bpp != 8 => {}
        NUMCOLORS => return Some(20),
        RASTERCAPS => return Some(device_cap(cpu, RASTERCAPS) | RC_PALETTE),
        SIZEPALETTE => return Some(256),
        NUMRESERVED => return Some(20),
        COLORRES => return Some(18),
        _ => {}
    }
    Some(device_cap(cpu, args[1]))
}

/// GetDeviceCaps' indices.
const BITSPIXEL: u32 = 12;
const NUMCOLORS: u32 = 24;
const RASTERCAPS: u32 = 38;
const SIZEPALETTE: u32 = 104;
const NUMRESERVED: u32 = 106;
const COLORRES: u32 = 108;
const RC_PALETTE: u32 = 0x0100;

/// The depth of the display's bitmaps (compatible bitmaps, and those a
/// display DC's memory DCs take): that of the mode GDI draws on, the
/// desktop's or the one DirectDraw set, as GetDeviceCaps reports it. On
/// Windows 98 a mode DirectDraw sets is the display's for GDI too: the
/// DirectShow base classes' CImageDisplay reads the display's format
/// from a compatible bitmap's GetDIBits, and a video renderer then
/// takes only pictures no deeper than the display. Omikron's renderer
/// copies 16-bit pictures into its 16-bit mode; told the display had
/// the 32-bit desktop's depth, it took RGB24 from the MPEG decoder and
/// showed its bytes as 16-bit pixels.
pub fn device_depth(cpu: &Cpu) -> u32 {
    super::surface::screen_mode(cpu).bpp
}

/// The display's capability `index`, the depth that of the pixels GDI
/// works on (32 bits), the size the screen's.
pub fn device_cap(cpu: &Cpu, index: u32) -> u32 {
    screen_cap(index, crate::win32::user32::sysparams::screen_size(cpu))
}

/// The display's pixels an inch, LOGPIXELSX and LOGPIXELSY.
const DPI: u32 = 96;

/// The display's capability `index` on a screen of `w` x `h`.
fn screen_cap(index: u32, (w, h): (i32, i32)) -> u32 {
    // Millimeters at DPI pixels an inch, rounded down: Windows 95 gives
    // 211 by 158 at 800x600 and 270 by 203 at 1024x768
    // (fixtures/probe-desktop-size).
    let mm = |pixels: i32| (pixels.max(0) as u32 * 254) / (DPI * 10);
    match index {
        0 => 0x400,
        2 => 1,
        4 => mm(w),
        6 => mm(h),
        8 => w as u32,
        10 => h as u32,
        12 => 32,
        14 => 1,
        16 | 18 => 0xFFFF_FFFF,
        20 | 22 => 0,
        24 => 0xFFFF_FFFF,
        26 => 0,
        28 => 0xFF,
        30 => 0xFE,
        32 => 0xFF,
        34 => 0x7807,
        36 => 1,
        38 => 0x7E99,
        40 | 42 => 36,
        44 => 51,
        88 | 90 => DPI,
        104 | 106 => 0,
        108 => 24,
        116 => 60,
        117 => h as u32,
        118 => w as u32,
        _ => 0,
    }
}

/// GetDCOrgEx(hdc, point): where the DC's device origin is on the
/// screen.
pub fn get_dc_org_ex(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let Some(dc) = get(cpu, args[0]) else {
        return Some(FALSE);
    };
    let (_, origin) = visible(cpu, &dc);
    write_words(cpu, args[1], &[origin.0 as u32, origin.1 as u32]);
    Some(TRUE)
}

/// Set an attribute of the DC with `f`, which returns the old value;
/// `fail` if it isn't a DC.
fn set_attr(cpu: &mut Cpu, hdc: u32, fail: u32, f: impl FnOnce(&mut Attrs) -> u32) -> Option<u32> {
    Some(with(cpu, hdc, |dc| f(&mut dc.attrs)).unwrap_or(fail))
}

fn get_attr(cpu: &mut Cpu, hdc: u32, fail: u32, f: impl FnOnce(&Attrs) -> u32) -> Option<u32> {
    Some(get(cpu, hdc).map_or(fail, |dc| f(&dc.attrs)))
}

pub fn set_bk_color(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let c = args[1];
    set_attr(cpu, args[0], super::CLR_INVALID, |a| {
        std::mem::replace(&mut a.bk_color, c)
    })
}

pub fn get_bk_color(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    get_attr(cpu, args[0], super::CLR_INVALID, |a| a.bk_color)
}

pub fn set_bk_mode(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    // Windows 98 takes the low word: 2 is OPAQUE, and any other mode,
    // 0 included, is TRANSPARENT, without an error
    // (fixtures/probe-enh-metafile). Skipper & Skito's worksheets have
    // SETBKMODE 0 records.
    let mode = if args[1] as u16 == OPAQUE as u16 {
        OPAQUE
    } else {
        TRANSPARENT
    };
    set_attr(cpu, args[0], 0, |a| std::mem::replace(&mut a.bk_mode, mode))
}

pub fn get_bk_mode(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    get_attr(cpu, args[0], 0, |a| a.bk_mode)
}

pub fn set_text_color(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let c = args[1];
    set_attr(cpu, args[0], super::CLR_INVALID, |a| {
        std::mem::replace(&mut a.text_color, c)
    })
}

pub fn get_text_color(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    get_attr(cpu, args[0], super::CLR_INVALID, |a| a.text_color)
}

pub fn set_rop2(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let mode = args[1];
    if !(1..=16).contains(&mode) {
        set_error(cpu, ERROR_INVALID_PARAMETER);
        return Some(0);
    }
    set_attr(cpu, args[0], 0, |a| std::mem::replace(&mut a.rop2, mode))
}

pub fn get_rop2(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    get_attr(cpu, args[0], 0, |a| a.rop2)
}

pub fn set_poly_fill_mode(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let mode = args[1];
    if !(ALTERNATE..=WINDING).contains(&mode) {
        set_error(cpu, ERROR_INVALID_PARAMETER);
        return Some(0);
    }
    set_attr(cpu, args[0], 0, |a| {
        std::mem::replace(&mut a.poly_fill, mode)
    })
}

pub fn get_poly_fill_mode(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    get_attr(cpu, args[0], 0, |a| a.poly_fill)
}

pub fn set_stretch_blt_mode(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let mode = args[1];
    if !(1..=4).contains(&mode) {
        set_error(cpu, ERROR_INVALID_PARAMETER);
        return Some(0);
    }
    set_attr(cpu, args[0], 0, |a| std::mem::replace(&mut a.stretch, mode))
}

pub fn get_stretch_blt_mode(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    get_attr(cpu, args[0], 0, |a| a.stretch)
}

pub fn set_text_align(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let align = args[1];
    set_attr(cpu, args[0], GDI_ERROR, |a| {
        std::mem::replace(&mut a.text_align, align)
    })
}

pub fn get_text_align(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    get_attr(cpu, args[0], GDI_ERROR, |a| a.text_align)
}

pub fn set_text_character_extra(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let extra = args[1] as i32;
    set_attr(cpu, args[0], 0x8000_0000, |a| {
        std::mem::replace(&mut a.char_extra, extra) as u32
    })
}

pub fn get_text_character_extra(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    get_attr(cpu, args[0], 0x8000_0000, |a| a.char_extra as u32)
}

/// SetTextJustification(hdc, extra, count).
pub fn set_text_justification(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let (extra, count) = (args[1] as i32, args[2] as i32);
    Some(
        with(cpu, args[0], |dc| {
            dc.attrs.break_extra = if count > 0 { extra } else { 0 };
            dc.attrs.break_count = count.max(0);
            TRUE
        })
        .unwrap_or(FALSE),
    )
}

pub fn set_arc_direction(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let dir = args[1];
    if dir != 1 && dir != 2 {
        set_error(cpu, ERROR_INVALID_PARAMETER);
        return Some(0);
    }
    set_attr(cpu, args[0], 0, |a| std::mem::replace(&mut a.arc_dir, dir))
}

pub fn get_arc_direction(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    get_attr(cpu, args[0], 0, |a| a.arc_dir)
}

pub fn set_mapper_flags(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let flags = args[1];
    set_attr(cpu, args[0], GDI_ERROR, |a| {
        std::mem::replace(&mut a.mapper, flags)
    })
}

/// GetAspectRatioFilterEx(hdc, size): the aspect ratio of the fonts the
/// font mapper takes while SetMapperFlags' ASPECT_FILTERING (bit 0) is
/// on, the device's pixels an inch across and down; 0 by 0 while it is
/// off.
pub fn get_aspect_ratio_filter_ex(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let Some(dc) = get(cpu, args[0]) else {
        return Some(FALSE);
    };
    let size = if dc.attrs.mapper & 1 != 0 { DPI } else { 0 };
    if args[1] != 0 {
        write_words(cpu, args[1], &[size, size]);
    }
    Some(TRUE)
}

/// SetGraphicsMode(hdc, mode): Windows 95 has only GM_COMPATIBLE.
pub fn set_graphics_mode(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let mode = args[1];
    if get(cpu, args[0]).is_none() {
        return Some(0);
    }
    if mode != GM_COMPATIBLE {
        set_error(cpu, ERROR_INVALID_PARAMETER);
        return Some(0);
    }
    Some(GM_COMPATIBLE)
}

pub fn get_graphics_mode(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    get_attr(cpu, args[0], 0, |a| a.graphics_mode)
}

/// GetNearestColor(hdc, color): on a 32-bit display, the color itself;
/// on a palette device, the system palette's color the DC draws it with.
/// A plain RGB gives its nearest static color with SYSPAL_NOSTATIC too,
/// where the entry it draws with has a color of the program's
/// (fixtures/probe-mono-mask-palette). In a DIB section with a color
/// table it is the table's nearest color
/// (fixtures/probe-dib-explicit-palette).
pub fn get_nearest_color(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let Some(dc) = get(cpu, args[0]) else {
        return Some(super::CLR_INVALID);
    };
    let device = match dc.kind {
        MEMORY => gdi(cpu)
            .bitmap(dc.attrs.bitmap)
            .is_some_and(|b| b.dib.is_none() && b.bpp == 8),
        // The printer has 24 bits a pixel, whatever the screen has.
        PRINTER => false,
        _ => super::palette::palette_device(cpu),
    };
    if device {
        if !matches!(args[1] >> 24, 1 | 2) {
            let statics = super::static_colors();
            let index = super::surface::nearest(statics, args[1] & 0xFF_FFFF);
            return Some(statics[index as usize]);
        }
        let map = super::palette::DeviceMap::new(cpu, dc.attrs.palette);
        if let Some(color) = map.own_color(args[1]) {
            return Some(color);
        }
        let index = super::draw::device_value(&map, args[1]);
        return Some(super::palette::system_colors(cpu)[index as usize & 0xFF]);
    }
    let color = resolve_color(cpu, &dc, args[1]);
    if dc.kind == MEMORY
        && let Some(b) = gdi(cpu).bitmap(dc.attrs.bitmap)
    {
        if b.bpp == 1 && b.dib.is_none() {
            let sum = (color & 0xFF) + ((color >> 8) & 0xFF) + ((color >> 16) & 0xFF);
            return Some(if sum >= 384 { 0xFFFFFF } else { 0 });
        }
        if let Some(dib) = &b.dib
            && b.bpp <= 8
            && !dib.colors.is_empty()
        {
            let index = super::surface::nearest(&dib.colors, color);
            return Some(dib.colors[index as usize]);
        }
    }
    // At 16 bits a pixel, the color GetPixel gives of the pixel that a
    // SetPixel of this one makes (fixtures/probe-dib-to-16bit,
    // `GetNearestColor`).
    let (bpp, masks) = pixel_format(cpu, &dc);
    if bpp == 16 {
        let s = Surface::memory(1, 1, 16, Vec::new(), masks);
        return Some(s.color_ref_of(s.value_of(color)));
    }
    Some(color & 0xFFFFFF)
}

/// The bits a pixel of what the DC draws on, and at 16 of them the masks
/// of its colors. A printer has 0 bits here.
pub fn pixel_format(cpu: &mut Cpu, dc: &Dc) -> (u32, [u32; 3]) {
    match dc.kind {
        MEMORY => surface::format(cpu, dc.attrs.bitmap).unwrap_or_default(),
        PRINTER => (0, [0; 3]),
        _ => (device_depth(cpu), surface::ddb_masks(cpu, 16)),
    }
}

/// The entry of the DC's palette that a PALETTEINDEX color means: its
/// first for an index past its end (fixtures/probe-dib-explicit-palette).
fn palette_entry(cpu: &mut Cpu, dc: &Dc, color: u32) -> Option<[u8; 4]> {
    if color >> 24 != 1 {
        return None;
    }
    let entries = &gdi(cpu).palette(dc.attrs.palette)?.entries;
    let index = (color & 0xFFFF) as usize;
    entries.get(index).or(entries.first()).copied()
}

/// The number that `color` names in the DC when it is the PALETTEINDEX of
/// a PC_EXPLICIT entry. A DIB section's pixels get the number itself,
/// whatever its color table has there. Brandish 4 draws its characters
/// that way, in a section whose table has black twice.
pub fn explicit_index(cpu: &mut Cpu, dc: &Dc, color: u32) -> Option<u32> {
    let e = palette_entry(cpu, dc, color)?;
    let explicit = e[3] & super::palette::PC_EXPLICIT != 0;
    explicit.then(|| u16::from_le_bytes([e[0], e[1]]) as u32)
}

/// The RGB color a COLORREF means in the DC: PALETTEINDEX takes the
/// entry of its palette, PALETTERGB the color.
pub fn resolve_color(cpu: &mut Cpu, dc: &Dc, color: u32) -> u32 {
    match color >> 24 {
        1 => {
            let entry = palette_entry(cpu, dc, color).unwrap_or([0; 4]);
            if entry[3] & super::palette::PC_EXPLICIT != 0 {
                let n = u16::from_le_bytes([entry[0], entry[1]]);
                return super::palette::explicit_color(n as u32);
            }
            entry[0] as u32 | (entry[1] as u32) << 8 | (entry[2] as u32) << 16
        }
        _ => color & 0xFFFFFF,
    }
}

/// GetCurrentPositionEx(hdc, point).
pub fn get_current_position_ex(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let Some(dc) = get(cpu, args[0]) else {
        return Some(FALSE);
    };
    let (x, y) = dc.attrs.pos;
    if args[1] != 0 {
        write_words(cpu, args[1], &[x as u32, y as u32]);
    }
    Some(TRUE)
}

/// SetBrushOrgEx(hdc, x, y, old).
pub fn set_brush_org_ex(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let (x, y) = (args[1] as i32, args[2] as i32);
    let Some(old) = with(cpu, args[0], |dc| {
        std::mem::replace(&mut dc.attrs.brush_org, (x, y))
    }) else {
        return Some(FALSE);
    };
    if args[3] != 0 {
        write_words(cpu, args[3], &[old.0 as u32, old.1 as u32]);
    }
    Some(TRUE)
}

pub fn get_brush_org_ex(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let Some(dc) = get(cpu, args[0]) else {
        return Some(FALSE);
    };
    let (x, y) = dc.attrs.brush_org;
    write_words(cpu, args[1], &[x as u32, y as u32]);
    Some(TRUE)
}

/// SelectObject(hdc, object): the object it replaced, or for a region
/// what the clip region is now.
pub fn select_object(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let (hdc, handle) = (args[0], args[1]);
    init(cpu);
    let Some(dc) = gdi(cpu).dc(hdc).cloned() else {
        set_error(cpu, ERROR_INVALID_HANDLE);
        return Some(0);
    };
    let Some(object) = gdi(cpu).get(handle).cloned() else {
        // No object, as against a wrong one, sets no error.
        if handle != 0 {
            set_error(cpu, ERROR_INVALID_HANDLE);
        }
        return Some(0);
    };
    if object.deleted {
        set_error(cpu, ERROR_INVALID_HANDLE);
        return Some(0);
    }
    let old = match &object.kind {
        Kind::Pen { .. } => with(cpu, hdc, |d| std::mem::replace(&mut d.attrs.pen, handle)),
        Kind::Brush { .. } => with(cpu, hdc, |d| std::mem::replace(&mut d.attrs.brush, handle)),
        Kind::Font { .. } => with(cpu, hdc, |d| std::mem::replace(&mut d.attrs.font, handle)),
        Kind::Region { region } => {
            return Some(select_clip(cpu, hdc, Some(region.clone()), RGN_COPY));
        }
        Kind::Bitmap { bitmap } => {
            if dc.kind != MEMORY || packed(&dc) {
                return Some(0);
            }
            // A bitmap goes into one DC at a time, except the stock 1x1
            // bitmap every new memory DC starts with, which is in all of
            // them. A program that selects it back into two DCs to free
            // its own bitmaps gets it in both (Civilization II's
            // Civilopedia).
            if !object.stock && bitmap.dc != 0 && bitmap.dc != hdc {
                return Some(0);
            }
            // A bitmap of GDI's must be monochrome or in the display's
            // format; a DIB section may be any.
            let mono = bitmap.bpp as u32 * bitmap.planes as u32 == 1;
            let formatted = bitmap.dib.is_none() && !mono;
            let display = formatted && super::bitmap::in_display_format(cpu, bitmap);
            if formatted && !display {
                return Some(0);
            }
            let old = dc.attrs.bitmap;
            if let Some(b) = gdi(cpu).bitmap_mut(old) {
                b.dc = 0;
            }
            // In Windows 3.1's GDI heap, the size its device BITMAP says
            // now, which the DC keeps if the program changes it later.
            crate::win32::shims::win31::gdi_heap::refresh(cpu, handle);
            let mut size = None;
            if let Some(b) = gdi(cpu).bitmap_mut(handle) {
                if !object.stock {
                    b.dc = hdc;
                }
                // It keeps to the display from now on.
                *b.display |= display;
                size = Some((b.width, b.height));
            }
            with(cpu, hdc, |d| {
                d.attrs.bitmap = handle;
                *d.attrs.bitmap_size = size;
                // The clip region goes with the old bitmap.
                d.attrs.clip = None;
            })
            .map(|_| old)
        }
        _ => {
            set_error(cpu, ERROR_INVALID_HANDLE);
            return Some(0);
        }
    };
    let old = old.unwrap_or(0);
    if old != handle {
        free_if_deleted(cpu, old);
    }
    Some(old)
}

/// The DC's clip region becomes `region` (device coordinates) combined
/// by `mode` with what it is: the kind of region it may draw on then.
pub fn select_clip(cpu: &mut Cpu, hdc: u32, region: Option<Region>, mode: u32) -> u32 {
    let Some(dc) = gdi(cpu).dc(hdc).cloned() else {
        set_error(cpu, ERROR_INVALID_HANDLE);
        return ERROR;
    };
    let (w, h) = device_size(cpu, &dc);
    let whole = Region::from_rect(Rect::new(0, 0, w, h));
    let current = dc.attrs.clip.clone();
    let new = match (region, mode) {
        (None, RGN_COPY) => None,
        (None, _) => {
            set_error(cpu, ERROR_INVALID_PARAMETER);
            return ERROR;
        }
        (Some(r), RGN_COPY) => Some(r),
        (Some(r), m) => {
            let base = current.unwrap_or_else(|| whole.clone());
            let op = match m {
                RGN_AND => Op::And,
                2 => Op::Or,
                3 => Op::Xor,
                RGN_DIFF => Op::Diff,
                _ => {
                    set_error(cpu, ERROR_INVALID_PARAMETER);
                    return ERROR;
                }
            };
            Some(base.combine(&r, op))
        }
    };
    with(cpu, hdc, |d| d.attrs.clip = new);
    clip_kind(cpu, hdc)
}

/// What the region the DC may draw on is.
pub fn clip_kind(cpu: &mut Cpu, hdc: u32) -> u32 {
    let Some(dc) = gdi(cpu).dc(hdc).cloned() else {
        return ERROR;
    };
    let (region, _) = effective_clip(cpu, &dc);
    region.kind()
}

/// SelectClipRgn(hdc, region).
pub fn select_clip_rgn(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    ext_select_clip_rgn(cpu, &[args[0], args[1], RGN_COPY])
}

/// ExtSelectClipRgn(hdc, region, mode).
pub fn ext_select_clip_rgn(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let (hdc, hrgn, mode) = (args[0], args[1], args[2]);
    let region = if hrgn == 0 {
        None
    } else {
        match gdi(cpu).region(hrgn) {
            Some(r) => Some(r.clone()),
            None => {
                set_error(cpu, ERROR_INVALID_HANDLE);
                return Some(ERROR);
            }
        }
    };
    Some(select_clip(cpu, hdc, region, mode))
}

/// IntersectClipRect(hdc, left, top, right, bottom), in logical units.
pub fn intersect_clip_rect(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    clip_rect(cpu, args, RGN_AND)
}

/// ExcludeClipRect(hdc, left, top, right, bottom).
pub fn exclude_clip_rect(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    clip_rect(cpu, args, RGN_DIFF)
}

fn clip_rect(cpu: &mut Cpu, args: &[u32], mode: u32) -> Option<u32> {
    let Some(dc) = get(cpu, args[0]) else {
        return Some(ERROR);
    };
    let r = Rect::new(
        args[1] as i32,
        args[2] as i32,
        args[3] as i32,
        args[4] as i32,
    );
    let r = dc.rect_to_device(&r);
    Some(select_clip(cpu, args[0], Some(Region::from_rect(r)), mode))
}

/// OffsetClipRgn(hdc, x, y), in logical units.
pub fn offset_clip_rgn(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let Some(dc) = get(cpu, args[0]) else {
        return Some(ERROR);
    };
    // In 16 bits, as Windows 98 SE's regions are (`Region::offset_16`):
    // an offset of 0x7FFF0000 moves the clip by 0.
    let (x0, y0) = dc.to_device(0, 0);
    let (x1, y1) = dc.to_device(args[1] as i16 as i32, args[2] as i16 as i32);
    let (dx, dy) = (x1.wrapping_sub(x0), y1.wrapping_sub(y0));
    with(cpu, args[0], |d| {
        if let Some(clip) = &mut d.attrs.clip {
            clip.offset_16(dx, dy);
        }
    });
    Some(clip_kind(cpu, args[0]))
}

/// GetClipBox(hdc, rect): the bounds of what it may draw on, in logical
/// units.
pub fn get_clip_box(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let Some(dc) = get(cpu, args[0]) else {
        return Some(ERROR);
    };
    // DIRDIB reports a signed bottom even when no rows are drawable.
    if dc.kind == MEMORY
        && packed(&dc)
        && dc.attrs.clip.is_none()
        && let Some((w, h)) = *dc.attrs.bitmap_size
        && w > 0
        && h <= 0
    {
        Rect::new(0, 0, w, h).write(cpu, args[1]);
        return Some(SIMPLEREGION);
    }
    let (region, _) = effective_clip(cpu, &dc);
    let b = region.bounds();
    let (l, t) = dc.to_logical(b.left, b.top);
    let (r, bt) = dc.to_logical(b.right, b.bottom);
    Rect::new(l, t, r, bt).ordered().write(cpu, args[1]);
    Some(region.kind())
}

/// GetClipRgn(hdc, region): 1 with the clip region copied, 0 if there is
/// none, -1 on error.
pub fn get_clip_rgn(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let Some(dc) = get(cpu, args[0]) else {
        return Some(-1i32 as u32);
    };
    let Some(clip) = dc.attrs.clip else {
        return Some(0);
    };
    if !super::set_region(cpu, args[1], clip) {
        set_error(cpu, ERROR_INVALID_HANDLE);
        return Some(-1i32 as u32);
    }
    Some(1)
}

/// GetMetaRgn(hdc, region).
pub fn get_meta_rgn(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let Some(dc) = get(cpu, args[0]) else {
        return Some(0);
    };
    let Some(meta) = dc.attrs.meta else {
        return Some(0);
    };
    Some(super::set_region(cpu, args[1], meta) as u32)
}

/// SetMetaRgn(hdc): the meta region becomes what it and the clip region
/// let through, and the clip region goes.
pub fn set_meta_rgn(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let Some(dc) = get(cpu, args[0]) else {
        return Some(ERROR);
    };
    let meta = match (dc.attrs.meta, dc.attrs.clip) {
        (Some(m), Some(c)) => Some(m.and(&c)),
        (m, c) => m.or(c),
    };
    with(cpu, args[0], |d| {
        d.attrs.meta = meta;
        d.attrs.clip = None;
    });
    Some(clip_kind(cpu, args[0]))
}

/// GetRandomRgn(hdc, region, which): SYSRGN (4) is the visible region,
/// on Windows 9x in the DC's device coordinates; 1 the clip region.
pub fn get_random_rgn(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let Some(dc) = get(cpu, args[0]) else {
        return Some(-1i32 as u32);
    };
    let region = match args[2] {
        1 => dc.attrs.clip.clone(),
        2 => dc.attrs.meta.clone(),
        3 => match (dc.attrs.meta.clone(), dc.attrs.clip.clone()) {
            (Some(m), Some(c)) => Some(m.and(&c)),
            (m, c) => m.or(c),
        },
        4 => {
            let (vis, _) = visible(cpu, &dc);
            Some(vis)
        }
        _ => return Some(-1i32 as u32),
    };
    let Some(region) = region else {
        return Some(0);
    };
    if !super::set_region(cpu, args[1], region) {
        return Some(-1i32 as u32);
    }
    Some(1)
}

/// PtVisible(hdc, x, y).
pub fn pt_visible(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let Some(dc) = get(cpu, args[0]) else {
        return Some(-1i32 as u32);
    };
    let (x, y) = dc.to_device(args[1] as i32, args[2] as i32);
    let (region, _) = effective_clip(cpu, &dc);
    Some(region.contains(x, y) as u32)
}

/// RectVisible(hdc, rect).
pub fn rect_visible(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let Some(dc) = get(cpu, args[0]) else {
        return Some(FALSE);
    };
    let r = Rect::read(cpu, args[1]);
    let r = dc.rect_to_device(&r);
    let (region, _) = effective_clip(cpu, &dc);
    Some(region.overlaps(&r) as u32)
}

/// SetBoundsRect(hdc, rect, flags): the state it had.
pub fn set_bounds_rect(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let (hdc, at, flags) = (args[0], args[1], args[2]);
    let Some(dc) = get(cpu, hdc) else {
        return Some(0);
    };
    let mut ret = if dc.bounds_on { 4 } else { 8 };
    if dc.bounds.is_empty() {
        ret |= 1;
    } else {
        ret |= 2;
    }
    let r = if at != 0 && flags & 2 != 0 {
        Some(dc.rect_to_device(&Rect::read(cpu, at)))
    } else {
        None
    };
    with(cpu, hdc, |d| {
        if flags & 1 != 0 {
            d.bounds = Rect::default();
        }
        if let Some(r) = r {
            d.bounds = d.bounds.union(&r);
        }
        if flags & 4 != 0 {
            d.bounds_on = true;
        }
        if flags & 8 != 0 {
            d.bounds_on = false;
        }
    });
    Some(ret)
}

/// GetBoundsRect(hdc, rect, flags): DCB_RESET if the bounds are empty,
/// DCB_SET if not.
pub fn get_bounds_rect(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let (hdc, at, flags) = (args[0], args[1], args[2]);
    let Some(dc) = get(cpu, hdc) else {
        return Some(0);
    };
    let b = dc.bounds;
    let ret = if b.is_empty() { 1 } else { 3 };
    if at != 0 {
        if b.is_empty() {
            Rect::default().write(cpu, at);
        } else {
            let (l, t) = dc.to_logical(b.left, b.top);
            let (r, bt) = dc.to_logical(b.right, b.bottom);
            Rect::new(l, t, r, bt).ordered().write(cpu, at);
        }
    }
    if flags & 1 != 0 {
        with(cpu, hdc, |d| d.bounds = Rect::default());
    }
    Some(ret)
}

/// The window and viewport extents a mapping mode sets, as Windows 98
/// SE has them: the viewport is an inch of LOGPIXELSX by LOGPIXELSY,
/// the window that inch in the mode's units, with y going up. On the
/// screen and a memory DC the window's height is negative, on a printer
/// the viewport's, and `dpi` is the device's: the screen's, or the
/// printer's dots an inch, not its HORZSIZE and HORZRES. MM_ISOTROPIC
/// from MM_TEXT takes MM_LOMETRIC's extents, and MM_ANISOTROPIC keeps
/// the extents it finds (PASS.EXE in fixtures/probe-enh-metafile: "map
/// the screen lometric: set 1 window 254,-254 viewport 96,96", "map
/// printer "Probe printer" lometric: set 1 window 254,254 viewport
/// 300,-300 1000,1000 to 1181,-1181" with HORZSIZE 203 and HORZRES
/// 2400, the Canon's "viewport 360,-360", "isotropic: set 1 window
/// 254,254", "anisotropic: set 1 window 1,1 viewport 1,1"). MM_ISOTROPIC
/// takes MM_LOMETRIC's extents from every other mode too, which was
/// probed only from MM_TEXT, and from MM_LOMETRIC, whose extents are
/// the same and settle nothing (#4792).
fn extents_of(mode: u32, dpi: u32, printer: bool) -> Option<((i32, i32), (i32, i32))> {
    let dpi = dpi as i32;
    let units = match mode {
        MM_TEXT => return Some(((1, 1), (1, 1))),
        MM_LOMETRIC | MM_ISOTROPIC => 254,
        MM_HIMETRIC => 2540,
        MM_LOENGLISH => 100,
        MM_HIENGLISH => 1000,
        MM_TWIPS => 1440,
        _ => return None,
    };
    Some(if printer {
        ((units, units), (dpi, -dpi))
    } else {
        ((units, -units), (dpi, dpi))
    })
}

/// SetMapMode(hdc, mode): the old mode.
pub fn set_map_mode(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let mode = args[1];
    if !(MM_TEXT..=MM_ANISOTROPIC).contains(&mode) {
        set_error(cpu, ERROR_INVALID_PARAMETER);
        return Some(0);
    }
    Some(
        with(cpu, args[0], |d| {
            let old = d.attrs.map_mode;
            // Only CreateDC and CreateIC give a DC a printer: a memory DC
            // compatible with a printer's takes the screen's extents,
            // unprobed (#4792).
            let printer = d.print.0.as_ref();
            let dpi = printer.map_or(DPI, |p| p.dpi);
            if let Some((w, v)) = extents_of(mode, dpi, printer.is_some()) {
                d.attrs.window_ext = w;
                d.attrs.viewport_ext = v;
            }
            d.attrs.map_mode = mode;
            old
        })
        .unwrap_or(0),
    )
}

pub fn get_map_mode(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    get_attr(cpu, args[0], 0, |a| a.map_mode)
}

/// Write a point to `at`, if it isn't 0.
fn write_point(cpu: &mut Cpu, at: u32, p: (i32, i32)) {
    if at != 0 {
        write_words(cpu, at, &[p.0 as u32, p.1 as u32]);
    }
}

/// Change a point of the DC's mapping with `f`, writing the old one to
/// `out`.
fn change_point(
    cpu: &mut Cpu,
    hdc: u32,
    out: u32,
    f: impl FnOnce(&mut Attrs) -> (i32, i32),
) -> Option<u32> {
    let Some(old) = with(cpu, hdc, |d| f(&mut d.attrs)) else {
        return Some(FALSE);
    };
    write_point(cpu, out, old);
    Some(TRUE)
}

/// The point or extent of a program's SetWindowOrgEx, SetViewportOrgEx,
/// SetWindowExtEx or SetViewportExtEx call, (hdc, x, y, old), as Windows
/// 9x's 16-bit GDI keeps it: each value cut to 16 bits, so that 1000000
/// is 16960 and -2000000000 is 27648, and the call succeeds
/// (fixtures/probe-enh-metafile, "SetViewportExtEx 1000000" and the
/// three after it). The emulator's own callers keep 32 bits.
fn cut_to_16(args: &[u32]) -> [u32; 4] {
    let cut = |v: u32| v as i16 as i32 as u32;
    [args[0], cut(args[1]), cut(args[2]), args[3]]
}

/// A value of a program's mapping as Windows 9x's 16-bit GDI keeps it:
/// its low 16 bits, so that 40000 is -25536 and 70000 is 4464.
fn cut16(v: i32) -> i32 {
    v as i16 as i32
}

/// OffsetWindowOrgEx as a program calls it: the origin moved keeps 16
/// bits, so that 30000 moved by 30000 is -5536 (fixtures/
/// probe-enh-metafile, "OffsetWindowOrgEx 40000", "OffsetViewportOrgEx
/// 30000 from 30000").
pub fn offset_window_org_16(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let (dx, dy) = (args[1] as i32, args[2] as i32);
    change_point(cpu, args[0], args[3], |a| {
        let old = a.window_org;
        a.window_org = (cut16(old.0.wrapping_add(dx)), cut16(old.1.wrapping_add(dy)));
        old
    })
}

/// OffsetViewportOrgEx as a program calls it (`offset_window_org_16`).
pub fn offset_viewport_org_16(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let (dx, dy) = (args[1] as i32, args[2] as i32);
    change_point(cpu, args[0], args[3], |a| {
        let old = a.viewport_org;
        a.viewport_org = (cut16(old.0.wrapping_add(dx)), cut16(old.1.wrapping_add(dy)));
        old
    })
}

/// ScaleWindowExtEx as a program calls it: its factors keep 16 bits, so
/// that 1 by 40000 is -25536 and 3 by 65540/2 is 6, and the extent
/// scaled stays in 16 bits ("ScaleWindowExtEx 1 by 40000", EMF16.EXE's
/// "ScaleWindowExtEx of 3 by 65540/2").
pub fn scale_window_ext_16(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    scale_extent_16(cpu, args, true)
}

/// ScaleViewportExtEx as a program calls it (`scale_window_ext_16`).
pub fn scale_viewport_ext_16(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    scale_extent_16(cpu, args, false)
}

fn scale_extent_16(cpu: &mut Cpu, args: &[u32], window: bool) -> Option<u32> {
    scale_extent(cpu, args, window, true)
}

/// SetWindowOrgEx as a program calls it (`cut_to_16`).
pub fn set_window_org_16(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    set_window_org_ex(cpu, &cut_to_16(args))
}

/// SetViewportOrgEx as a program calls it (`cut_to_16`).
pub fn set_viewport_org_16(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    set_viewport_org_ex(cpu, &cut_to_16(args))
}

/// SetWindowExtEx as a program calls it (`cut_to_16`).
pub fn set_window_ext_16(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    set_window_ext_ex(cpu, &cut_to_16(args))
}

/// SetViewportExtEx as a program calls it (`cut_to_16`).
pub fn set_viewport_ext_16(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    set_viewport_ext_ex(cpu, &cut_to_16(args))
}

pub fn set_window_org_ex(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let p = (args[1] as i32, args[2] as i32);
    change_point(cpu, args[0], args[3], |a| {
        std::mem::replace(&mut a.window_org, p)
    })
}

pub fn set_viewport_org_ex(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let p = (args[1] as i32, args[2] as i32);
    change_point(cpu, args[0], args[3], |a| {
        std::mem::replace(&mut a.viewport_org, p)
    })
}

pub fn offset_window_org_ex(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let (dx, dy) = (args[1] as i32, args[2] as i32);
    change_point(cpu, args[0], args[3], |a| {
        let old = a.window_org;
        a.window_org = (old.0.wrapping_add(dx), old.1.wrapping_add(dy));
        old
    })
}

pub fn offset_viewport_org_ex(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let (dx, dy) = (args[1] as i32, args[2] as i32);
    change_point(cpu, args[0], args[3], |a| {
        let old = a.viewport_org;
        a.viewport_org = (old.0.wrapping_add(dx), old.1.wrapping_add(dy));
        old
    })
}

fn get_point(
    cpu: &mut Cpu,
    hdc: u32,
    out: u32,
    f: impl FnOnce(&Attrs) -> (i32, i32),
) -> Option<u32> {
    let Some(dc) = get(cpu, hdc) else {
        return Some(FALSE);
    };
    write_point(cpu, out, f(&dc.attrs));
    Some(TRUE)
}

pub fn get_window_org_ex(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    get_point(cpu, args[0], args[1], |a| a.window_org)
}

pub fn get_viewport_org_ex(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    get_point(cpu, args[0], args[1], |a| a.viewport_org)
}

pub fn get_window_ext_ex(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    get_point(cpu, args[0], args[1], |a| a.window_ext)
}

pub fn get_viewport_ext_ex(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    get_point(cpu, args[0], args[1], |a| a.viewport_ext)
}

/// MM_ISOTROPIC keeps a unit as long along x as along y: the viewport's
/// extent shrinks along the axis where it is longer. A pixel is as wide
/// as it is tall (LOGPIXELSX and LOGPIXELSY), whatever the screen's size
/// in millimeters: Windows 95 and 98 SE make a 1000 by 1000 window on an
/// 800 by 600 viewport 600 by 600 at 640x480, 800x600 and 1024x768 alike
/// (fixtures/probe-desktop-size).
fn fix_isotropic(a: &mut Attrs) {
    if a.map_mode != MM_ISOTROPIC || a.window_ext.0 == 0 || a.window_ext.1 == 0 {
        return;
    }
    let (wx, wy) = ((a.window_ext.0 as i64).abs(), (a.window_ext.1 as i64).abs());
    let (vx, vy) = (a.viewport_ext.0 as i64, a.viewport_ext.1 as i64);
    // The longer axis takes the other's units: |vy| * |wx| / |wy| along
    // x, keeping its sign. Rounded half away from zero, in integers so a
    // tie stays one (7.5 for a 14 by 5 viewport on a 3 by 2 window), and
    // nothing keeps it from 0: a 1 by 1000 viewport on a 3 by 1 window is
    // 1 by 0, -100 by 5 on 1 by 2 -3 by 5.
    let fit = |sign: i64, n: i64, d: i64| (sign.signum() * ((2 * n + d) / (2 * d))) as i32;
    if vx.abs() * wy > vy.abs() * wx {
        a.viewport_ext.0 = fit(vx, vy.abs() * wx, wy);
    } else {
        a.viewport_ext.1 = fit(vy, vx.abs() * wy, wx);
    }
}

/// Set an extent: only MM_ISOTROPIC and MM_ANISOTROPIC change it, and
/// never to 0.
fn set_extent(cpu: &mut Cpu, args: &[u32], window: bool) -> Option<u32> {
    let (x, y) = (args[1] as i32, args[2] as i32);
    let Some(dc) = get(cpu, args[0]) else {
        return Some(FALSE);
    };
    let old = if window {
        dc.attrs.window_ext
    } else {
        dc.attrs.viewport_ext
    };
    write_point(cpu, args[3], old);
    let mode = dc.attrs.map_mode;
    if mode != MM_ISOTROPIC && mode != MM_ANISOTROPIC {
        return Some(TRUE);
    }
    if x == 0 || y == 0 {
        return Some(FALSE);
    }
    // The window's own extent again changes nothing, with no new
    // MM_ISOTROPIC fit: on a 3 by 1 window with a 1 by 0 viewport,
    // SetWindowExtEx(3, 1) leaves 1 by 0 where (3, 2) fits it to 0 by 0
    // (fixtures/probe-desktop-size).
    if window && old == (x, y) {
        return Some(TRUE);
    }
    with(cpu, args[0], |d| {
        if window {
            d.attrs.window_ext = (x, y);
        } else {
            d.attrs.viewport_ext = (x, y);
        }
        fix_isotropic(&mut d.attrs);
    });
    Some(TRUE)
}

pub fn set_window_ext_ex(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    set_extent(cpu, args, true)
}

pub fn set_viewport_ext_ex(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    set_extent(cpu, args, false)
}

/// ScaleWindowExtEx(hdc, xnum, xdenom, ynum, ydenom, old) and the
/// viewport's; `sixteen` for a program's call (`scale_window_ext_16`).
fn scale_extent(cpu: &mut Cpu, args: &[u32], window: bool, sixteen: bool) -> Option<u32> {
    let [xn, xd, yn, yd] = [args[1], args[2], args[3], args[4]]
        .map(|v| if sixteen { cut16(v as i32) } else { v as i32 });
    let Some(dc) = get(cpu, args[0]) else {
        return Some(FALSE);
    };
    let old = if window {
        dc.attrs.window_ext
    } else {
        dc.attrs.viewport_ext
    };
    write_point(cpu, args[5], old);
    let mode = dc.attrs.map_mode;
    if mode != MM_ISOTROPIC && mode != MM_ANISOTROPIC {
        return Some(TRUE);
    }
    if !sixteen && (xd == 0 || yd == 0) {
        return Some(FALSE);
    }
    // Rounded half away from zero, as MulDiv does; a result of 0 leaves
    // the extents as they were and succeeds (Windows 95 and 98 SE,
    // fixtures/probe-desktop-size).
    let scale = |v: i32, n: i32, d: i32| {
        let (p, d) = (v as i64 * n as i64, d as i64);
        let half = if (p < 0) != (d < 0) { -d / 2 } else { d / 2 };
        ((p + half) / d) as i32
    };
    // In 16 bits, as Windows 9x's MulDiv: past them, or over 0, the end
    // of their range on the side of the product's sign, 0's counting as
    // positive (EMF16.EXE, "ScaleWindowExtEx of 3 by 20000/1" to "of -3
    // by 32767/3").
    let scale16 = |v: i32, n: i32, d: i32| {
        let p = v as i64 * n as i64;
        if d == 0 {
            return if p < 0 { -32768 } else { 32767 };
        }
        scale(v, n, d).clamp(-32768, 32767)
    };
    let new = if sixteen {
        (scale16(old.0, xn, xd), scale16(old.1, yn, yd))
    } else {
        (scale(old.0, xn, xd), scale(old.1, yn, yd))
    };
    if new.0 == 0 || new.1 == 0 {
        return Some(TRUE);
    }
    with(cpu, args[0], |d| {
        if window {
            d.attrs.window_ext = new;
        } else {
            d.attrs.viewport_ext = new;
        }
        fix_isotropic(&mut d.attrs);
    });
    Some(TRUE)
}

pub fn scale_window_ext_ex(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    scale_extent(cpu, args, true, false)
}

pub fn scale_viewport_ext_ex(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    scale_extent(cpu, args, false, false)
}

/// LPtoDP(hdc, points, count) and DPtoLP.
fn convert_points(cpu: &mut Cpu, args: &[u32], to_device: bool) -> Option<u32> {
    let (hdc, at, count) = (args[0], args[1], args[2] as i32);
    let Some(dc) = get(cpu, hdc) else {
        return Some(FALSE);
    };
    if count < 0 {
        return Some(FALSE);
    }
    for i in 0..count as u32 {
        let w = read_words(cpu, at + 8 * i, 2);
        let (x, y) = (w[0] as i32, w[1] as i32);
        let (x, y) = if to_device {
            dc.to_device(x, y)
        } else {
            dc.to_logical(x, y)
        };
        write_words(cpu, at + 8 * i, &[x as u32, y as u32]);
    }
    if cpu.bus.guest_faulted() {
        return None;
    }
    Some(TRUE)
}

pub fn lp_to_dp(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    convert_points(cpu, args, true)
}

pub fn dp_to_lp(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    convert_points(cpu, args, false)
}

/// The kinds of regions, for what clip functions return.
pub const _KINDS: [u32; 3] = [NULLREGION, SIMPLEREGION, COMPLEXREGION];

crate::state_fields!(Attrs {
    pen,
    brush,
    font,
    bitmap,
    palette,
    text_color,
    bk_color,
    bk_mode,
    rop2,
    poly_fill,
    stretch,
    text_align,
    map_mode,
    window_org,
    window_ext,
    viewport_org,
    viewport_ext,
    brush_org,
    pos,
    clip,
    meta,
    char_extra,
    break_extra,
    break_count,
    arc_dir,
    mapper,
    graphics_mode,
    bitmap_size
} skip {
    playback
});
crate::state_fields!(Dc {
    kind,
    hwnd,
    flags,
    extra,
    extra_rgn,
    own,
    attrs,
    saved,
    bounds,
    bounds_on,
    path,
    path_state,
    print,
    one_bit,
    stretched,
    sources,
    a_source
});

#[cfg(test)]
mod tests {
    use super::*;

    const AT: u32 = 0x0008_0000;

    fn screen() -> (Box<Cpu>, u32) {
        let mut cpu = Cpu::new(std::path::PathBuf::from("."));
        crate::win32::user32::paint::ensure_desktop(&mut cpu);
        let dc = crate::win32::user32::paint::get_dc(&mut cpu, &[0]).unwrap();
        (cpu, dc)
    }

    /// The window's extent and the viewport's.
    fn extents(cpu: &mut Cpu, dc: u32) -> ((i32, i32), (i32, i32)) {
        get_window_ext_ex(cpu, &[dc, AT]);
        get_viewport_ext_ex(cpu, &[dc, AT + 8]);
        let w: Vec<i32> = read_words(cpu, AT, 4)
            .into_iter()
            .map(|v| v as i32)
            .collect();
        ((w[0], w[1]), (w[2], w[3]))
    }

    /// LPtoDP or DPtoLP of `points`: what it returns and the points.
    fn map(
        cpu: &mut Cpu,
        dc: u32,
        points: &[(i32, i32)],
        to_device: bool,
    ) -> (u32, Vec<(i32, i32)>) {
        for (i, &(x, y)) in points.iter().enumerate() {
            write_words(cpu, AT + 8 * i as u32, &[x as u32, y as u32]);
        }
        let args = [dc, AT, points.len() as u32];
        let ok = if to_device {
            lp_to_dp(cpu, &args)
        } else {
            dp_to_lp(cpu, &args)
        }
        .unwrap();
        let w = read_words(cpu, AT, 2 * points.len());
        (
            ok,
            w.chunks(2).map(|p| (p[0] as i32, p[1] as i32)).collect(),
        )
    }

    /// Windows 95 and 98 SE refit an MM_ISOTROPIC viewport whenever the
    /// window's extent changes, shrinking it only, but not for the extent
    /// the window already has; a fit to 0 sticks, and DPtoLP still
    /// succeeds on it, giving the axis's end (fixtures/probe-desktop-size).
    #[test]
    fn an_isotropic_viewport_refits_as_windows_does() {
        let (mut cpu, dc) = screen();
        let n = |v: i32| v as u32;
        set_map_mode(&mut cpu, &[dc, MM_ISOTROPIC]);
        assert_eq!(extents(&mut cpu, dc), ((254, -254), (96, 96)));
        set_viewport_ext_ex(&mut cpu, &[dc, 800, 600, 0]);
        assert_eq!(extents(&mut cpu, dc), ((254, -254), (600, 600)));
        for (window, viewport) in [
            ((1000, 1000), (600, 600)),
            ((1000, 500), (600, 300)),
            ((1000, 1000), (300, 300)),
        ] {
            set_window_ext_ex(&mut cpu, &[dc, n(window.0), n(window.1), 0]);
            assert_eq!(extents(&mut cpu, dc), (window, viewport));
        }
        for (args, window, viewport) in [
            ([3, 2, 1, 1], (1000, 1000), (300, 300)),
            ([1, 1, 1, 2], (1000, 1000), (150, 150)),
        ] {
            assert_eq!(
                scale_viewport_ext_ex(&mut cpu, &[dc, args[0], args[1], args[2], args[3], 0]),
                Some(TRUE)
            );
            assert_eq!(extents(&mut cpu, dc), (window, viewport));
        }
        scale_window_ext_ex(&mut cpu, &[dc, 1, 1, 1, 3, 0]);
        assert_eq!(extents(&mut cpu, dc), ((1000, 333), (150, 50)));
        set_window_ext_ex(&mut cpu, &[dc, 1000, 1000, 0]);
        assert_eq!(extents(&mut cpu, dc), ((1000, 1000), (50, 50)));
        scale_window_ext_ex(&mut cpu, &[dc, 2, 3, 1, 1, 0]);
        assert_eq!(extents(&mut cpu, dc), ((667, 1000), (33, 50)));

        set_map_mode(&mut cpu, &[dc, MM_TEXT]);
        set_map_mode(&mut cpu, &[dc, MM_ISOTROPIC]);
        set_window_ext_ex(&mut cpu, &[dc, 3, 1, 0]);
        set_viewport_ext_ex(&mut cpu, &[dc, 1, 1000, 0]);
        assert_eq!(extents(&mut cpu, dc), ((3, 1), (1, 0)));
        assert_eq!(
            map(&mut cpu, dc, &[(3, 1), (-6, 7)], true),
            (TRUE, vec![(1, 0), (-2, 0)])
        );
        assert_eq!(
            map(&mut cpu, dc, &[(3, 1), (-6, 7)], false),
            (TRUE, vec![(9, 32767), (-18, 32767)])
        );
        assert_eq!(
            map(&mut cpu, dc, &[(-3, -1), (0, 0)], false),
            (TRUE, vec![(-9, -32768), (0, 32767)])
        );
        set_window_ext_ex(&mut cpu, &[dc, 3, 1, 0]);
        assert_eq!(extents(&mut cpu, dc), ((3, 1), (1, 0)));
        set_window_ext_ex(&mut cpu, &[dc, 3, 2, 0]);
        assert_eq!(extents(&mut cpu, dc), ((3, 2), (0, 0)));

        set_window_ext_ex(&mut cpu, &[dc, 1, 3, 0]);
        set_viewport_ext_ex(&mut cpu, &[dc, 1000, 1, 0]);
        assert_eq!(extents(&mut cpu, dc), ((1, 3), (0, 1)));
        assert_eq!(
            map(&mut cpu, dc, &[(5, 5), (-5, -5)], false),
            (TRUE, vec![(32767, 15), (-32768, -15)])
        );

        // The 0 axis with origins and a window extent of -1.
        set_map_mode(&mut cpu, &[dc, MM_TEXT]);
        set_map_mode(&mut cpu, &[dc, MM_ISOTROPIC]);
        set_window_ext_ex(&mut cpu, &[dc, 3, n(-1), 0]);
        set_viewport_ext_ex(&mut cpu, &[dc, 1, 1000, 0]);
        set_window_org_ex(&mut cpu, &[dc, 10, 20, 0]);
        set_viewport_org_ex(&mut cpu, &[dc, 4, 5, 0]);
        assert_eq!(
            map(&mut cpu, dc, &[(9, 9), (1, 1)], false),
            (TRUE, vec![(25, -32768), (1, 32767)])
        );
        assert_eq!(
            map(&mut cpu, dc, &[(4, 5), (9, 9)], true),
            (TRUE, vec![(2, 4), (4, 4)])
        );
        set_window_ext_ex(&mut cpu, &[dc, 3, 1, 0]);
        set_viewport_ext_ex(&mut cpu, &[dc, 1, 1000, 0]);
        assert_eq!(map(&mut cpu, dc, &[(4, 5), (9, 9)], true).1[1], (4, 5));
    }

    /// ScaleWindowExtEx and ScaleViewportExtEx round half away from zero,
    /// and leave the extents alone where one comes to 0, succeeding
    /// (Windows 95 and 98 SE, fixtures/probe-desktop-size).
    #[test]
    fn scaled_extents_round_half_away_from_zero() {
        let (mut cpu, dc) = screen();
        let n = |v: i32| v as u32;
        set_map_mode(&mut cpu, &[dc, MM_ANISOTROPIC]);
        assert_eq!(extents(&mut cpu, dc), ((1, 1), (1, 1)));
        set_window_ext_ex(&mut cpu, &[dc, 5, n(-5), 0]);
        set_viewport_ext_ex(&mut cpu, &[dc, 7, n(-7), 0]);
        for (window, args, after) in [
            (true, [1, 2, 1, 2], ((3, -3), (7, -7))),
            (false, [2, 3, 2, 3], ((3, -3), (5, -5))),
            (true, [1, -2, -1, 2], ((-2, 2), (5, -5))),
            (false, [1, 100, 1, 100], ((-2, 2), (5, -5))),
        ] {
            let args = [dc, n(args[0]), n(args[1]), n(args[2]), n(args[3]), 0];
            let ok = if window {
                scale_window_ext_ex(&mut cpu, &args)
            } else {
                scale_viewport_ext_ex(&mut cpu, &args)
            };
            assert_eq!(ok, Some(TRUE), "{args:?}");
            assert_eq!(extents(&mut cpu, dc), after, "{args:?}");
        }
    }

    /// MM_ISOTROPIC as Windows 95 and 98 SE fit a viewport to a window,
    /// at every screen size (fixtures/probe-desktop-size): the window's
    /// extent, the viewport's set, the viewport's read back.
    #[test]
    fn an_isotropic_viewport_shrinks_to_square_pixels() {
        for (window, viewport, fitted) in [
            ((1000, 1000), (800, 600), (600, 600)),
            ((1000, 1000), (600, 800), (600, 600)),
            ((1000, 1000), (1000, 1000), (1000, 1000)),
            ((100, 100), (-640, 480), (-480, 480)),
            ((1000, 500), (300, 300), (300, 150)),
            ((1, 2), (100, 5), (3, 5)),
            ((1, 2), (-100, 5), (-3, 5)),
            ((2, 1), (5, 100), (5, 3)),
            ((3, 1), (1, 1000), (1, 0)),
            ((3, 2), (14, 5), (8, 5)),
            ((5, 10), (2, 3), (2, 3)),
            ((5, 2), (11, 3), (8, 3)),
            ((320, 200), (4, 81), (4, 3)),
            ((1000, 1000), (300, -200), (200, -200)),
            ((1000, -1000), (800, 600), (600, 600)),
            ((-1000, 1000), (600, 800), (600, 600)),
            ((1, -2), (100, -5), (3, -5)),
            ((3, 2), (-14, -5), (-8, -5)),
        ] {
            let mut a = Attrs {
                map_mode: MM_ISOTROPIC,
                window_ext: window,
                viewport_ext: viewport,
                ..Default::default()
            };
            fix_isotropic(&mut a);
            assert_eq!(a.viewport_ext, fitted, "{window:?} {viewport:?}");
        }
    }

    /// HORZSIZE and VERTSIZE as Windows 95 gives them at each desktop
    /// size and in DirectDraw's 320x240, 640x400 and 320x200
    /// (fixtures/probe-desktop-size): millimeters at 96 pixels an inch,
    /// rounded down.
    #[test]
    fn the_screen_s_size_in_millimeters_is_rounded_down() {
        for (screen, mm) in [
            ((640, 480), (169, 127)),
            ((800, 600), (211, 158)),
            ((1024, 768), (270, 203)),
            ((1152, 864), (304, 228)),
            ((1280, 1024), (338, 270)),
            ((320, 240), (84, 63)),
            ((640, 400), (169, 105)),
            ((320, 200), (84, 52)),
        ] {
            assert_eq!(
                (screen_cap(4, screen), screen_cap(6, screen)),
                mm,
                "{screen:?}"
            );
        }
    }
}
