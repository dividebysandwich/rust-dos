//! GDI32.DLL: device contexts and what they draw with (pens, brushes,
//! fonts, bitmaps, palettes, regions), and the drawing itself, on the
//! screen (the mode USER sets for the desktop), on bitmaps in GDI's
//! memory and on DIB sections in the program's.
//!
//! GDI's objects are the system's, as on Windows 95, in `State`, in
//! `Win32::gdi`; their handles are small numbers, as GDI's 16-bit heap
//! made them. Compatible bitmaps have the depth of the mode GDI draws
//! on: the desktop's, 32 bits a pixel or 16 (5-6-5) on a Banshee or
//! Voodoo3, or that of the mode DirectDraw set. Like Windows 95's GDI
//! it has no world transforms (GM_ADVANCED), and of the Unicode (W)
//! functions only those Windows 95 has.

pub mod bitmap;
mod cjk;
mod convert;
#[cfg(test)]
mod convert_tests;
pub mod dc;
pub mod dither;
pub mod draw;
#[cfg(test)]
mod draw_tests;
pub mod emf;
#[cfg(test)]
mod emf_tests;
#[cfg(test)]
mod get_bits_tests;
#[cfg(test)]
mod high_color_tests;
#[cfg(test)]
mod print_tests;
#[cfg(test)]
mod set_bits_tests;
pub mod fnt;
pub mod font;
mod fot;
mod gamma;
mod japanese;
pub mod metafile;
pub mod outlines;
pub mod palette;
pub mod print;
mod raster_charsets;
pub mod record;
#[cfg(test)]
mod record_tests;
pub mod region;
pub mod rgn;
mod sans;
mod sans8;
mod scan;
mod scan_control;
mod small;
mod system16;
mod truetype;
mod ttf;
mod unhinted;
pub mod surface;
pub(crate) mod upload;
mod upload_costs;

pub use region::{Rect, Region};

use super::opengl32::wgl;
use super::stubs::{Api, Conv, Dll};
use crate::cpu::Cpu;
use crate::savestate::Since;
use crate::win32::task::{Next, Task};

/// The W32 version whose sections have a bitmap's `masks` and `display`.
pub const DDB_FORMAT_SAVED: u16 = 104;
/// The W32 version that added `State::upload_colors`.
pub const UPLOAD_COLORS_SAVED: u16 = 211;
/// The W32 version whose sections have a bitmap's `fresh`.
pub const FRESH_SAVED: u16 = 211;

pub static DLL: Dll = Dll {
    name: "GDI32.DLL",
    base: 0xBFF3_0000,
    apis: APIS,
    vars: &[],
    init: None,
    term: None,
    vtables: &[],
    resources: None,
};

const fn stdcall(
    name: &'static str,
    ordinal: u16,
    args: u8,
    handler: super::stubs::Handler,
) -> Api {
    Api {
        name,
        ordinal,
        args,
        conv: Conv::Stdcall,
        handler,
    }
}

pub const TRUE: u32 = 1;
pub const FALSE: u32 = 0;
/// What functions that return a value of their own return when they
/// fail (GetPixel's CLR_INVALID, GetTextAlign's GDI_ERROR).
pub const CLR_INVALID: u32 = 0xFFFF_FFFF;
pub const GDI_ERROR: u32 = 0xFFFF_FFFF;

pub const ERROR_INVALID_HANDLE: u32 = 6;
pub const ERROR_NOT_ENOUGH_MEMORY: u32 = 8;
pub const ERROR_INVALID_PARAMETER: u32 = 87;
pub const ERROR_CALL_NOT_IMPLEMENTED: u32 = 120;

/// GetObjectType's answers.
pub const OBJ_PEN: u32 = 1;
pub const OBJ_BRUSH: u32 = 2;
pub const OBJ_DC: u32 = 3;
pub const OBJ_METADC: u32 = 4;
pub const OBJ_PAL: u32 = 5;
pub const OBJ_FONT: u32 = 6;
pub const OBJ_BITMAP: u32 = 7;
pub const OBJ_REGION: u32 = 8;
pub const OBJ_METAFILE: u32 = 9;
pub const OBJ_MEMDC: u32 = 10;
pub const OBJ_EXTPEN: u32 = 11;
pub const OBJ_ENHMETAFILE: u32 = 13;
pub const OBJ_COLORSPACE: u32 = 14;

/// Pen styles.
pub const PS_SOLID: u32 = 0;
pub const PS_DASH: u32 = 1;
pub const PS_DOT: u32 = 2;
pub const PS_DASHDOT: u32 = 3;
pub const PS_DASHDOTDOT: u32 = 4;
pub const PS_NULL: u32 = 5;
pub const PS_INSIDEFRAME: u32 = 6;
pub const PS_USERSTYLE: u32 = 7;
pub const PS_ALTERNATE: u32 = 8;
pub const PS_STYLE_MASK: u32 = 0xF;
pub const PS_GEOMETRIC: u32 = 0x0001_0000;
pub const PS_TYPE_MASK: u32 = 0x000F_0000;

/// Brush styles.
pub const BS_SOLID: u32 = 0;
pub const BS_NULL: u32 = 1;
pub const BS_HATCHED: u32 = 2;
pub const BS_PATTERN: u32 = 3;
pub const BS_DIBPATTERN: u32 = 5;
pub const BS_DIBPATTERNPT: u32 = 6;

/// A pen.
#[derive(Clone, Debug, Default)]
pub struct Pen {
    pub style: u32,
    pub width: i32,
    pub color: u32,
    /// Made by ExtCreatePen, with the brush style and hatch it was given.
    pub ext: bool,
    pub brush_style: u32,
    pub hatch: u32,
    /// PS_USERSTYLE's dashes.
    pub dashes: Vec<u32>,
    /// The LOGPEN GetObject gives: lopnStyle, lopnWidth's x and y and
    /// lopnColor as made, which may differ from the pen drawn (`log`).
    /// Empty for a stock pen, and for a pen of a state saved before
    /// version 215, which had no LOGPEN.
    pub log: Since<{ dc::STRETCHED_SAVED }, Vec<u32>>,
}

/// The stock NULL_PEN's LOGPEN on Windows 98 SE: 0 wide and white
/// ("stock NULL_PEN" in
/// fixtures/probe-enh-metafile/results-extpen-win98se-86box.txt).
const NULL_PEN_LOG: [u32; 4] = [PS_NULL, 0, 0, 0xFF_FFFF];

impl Pen {
    /// The LOGPEN GetObject gives. Windows 98 SE gives one for every pen,
    /// an ExtCreatePen one too (fixtures/probe-enh-metafile, EXTPEN.EXE).
    /// A pen of a state saved before 215 has none kept, and gets what
    /// its drawn values give: an ExtCreatePen pen's line style without
    /// its type, end cap and join, and its width both ways, which is 0
    /// for a cosmetic one ("ExtCreatePen cosmetic solid: ... width 0,0").
    pub fn log(&self) -> [u32; 4] {
        match self.log.0[..] {
            [style, x, y, color] => [style, x, y, color],
            _ if self.ext => {
                let geometric = self.style & PS_TYPE_MASK == PS_GEOMETRIC;
                let w = if geometric { self.width as u32 } else { 0 };
                [self.style & PS_STYLE_MASK, w, w, self.color]
            }
            _ => [self.style, self.width as u32, 0, self.color],
        }
    }

    /// `log`, for the stock object `stock` if the pen is one: the stock
    /// NULL_PEN of a state saved before 215 has no LOGPEN kept.
    pub fn log_of(&self, stock: Option<usize>) -> [u32; 4] {
        if self.log.0.is_empty() && stock == Some(NULL_PEN as usize) {
            NULL_PEN_LOG
        } else {
            self.log()
        }
    }
}

/// A brush's pattern: its pixels as colors, or for a monochrome one as
/// 0 and 1, which the DC's text and background colors draw. The colors
/// are `Surface::marked_color`'s.
#[derive(Clone, Debug, Default)]
pub struct Pattern {
    pub width: i32,
    pub height: i32,
    pub pixels: Vec<u32>,
    pub mono: bool,
}

#[derive(Clone, Debug, Default)]
pub struct Brush {
    pub style: u32,
    pub color: u32,
    /// The hatch style, or for a pattern brush what GetObject gives as
    /// lbHatch: the bitmap or the DIB's memory handle.
    pub hatch: u32,
    pub pattern: Option<Pattern>,
    /// A DIB pattern's color usage (DIB_RGB_COLORS, DIB_PAL_COLORS).
    pub usage: u32,
}

/// A font: its LOGFONTA, 60 bytes.
#[derive(Clone, Debug, Default)]
pub struct Font {
    pub log: Vec<u8>,
}

/// A DIB section's own part: where its bits are in the program's memory
/// and how they are laid out.
#[derive(Clone, Debug, Default)]
pub struct Dib {
    pub bits: u32,
    /// Its BITMAPINFOHEADER as it was made.
    pub header: Vec<u8>,
    pub colors: Vec<u32>,
    /// BI_BITFIELDS' masks, red, green, blue.
    pub masks: [u32; 3],
    pub top_down: bool,
    pub compression: u32,
    /// The file mapping its bits are in and their offset, if one was
    /// given, kept only to let the view go when the bitmap is deleted.
    /// GetObject gives 0 for both, as Windows 9x does. The program may
    /// have closed the mapping since, and its number may now be another
    /// handle's, so `section` is never looked up as a handle.
    pub section: u32,
    pub offset: u32,
}

impl Bitmap {
    /// The bytes of all its rows.
    pub fn row_bytes(&self) -> u32 {
        self.stride * self.height as u32
    }
}

#[derive(Clone, Debug, Default)]
pub struct Bitmap {
    pub width: i32,
    pub height: i32,
    pub bpp: u16,
    pub planes: u16,
    /// Bytes a row: a word-aligned row for a bitmap of GDI's, a
    /// doubleword-aligned one for a DIB section.
    pub stride: u32,
    /// A bitmap of GDI's: its rows, the top first.
    pub bits: Vec<u8>,
    /// A bitmap of GDI's: the masks of its pixels, the display's format
    /// for its depth when it was made (`surface::ddb_masks`). Its rows
    /// keep that format when DirectDraw sets or restores a mode. Zeros
    /// in one from a state saved before bitmaps kept them
    /// (`Bitmap::pixel_masks`).
    pub masks: Since<{ DDB_FORMAT_SAVED }, [u32; 3]>,
    /// A bitmap of GDI's made at the display's depth, or used while the
    /// display had its depth (`bitmap::in_display_format`): memory DCs
    /// take it in any mode, as one made before a mode DirectDraw set, or
    /// in it, is the program's drawing on either side of the change.
    pub display: Since<{ DDB_FORMAT_SAVED }, bool>,
    pub dib: Option<Dib>,
    /// The DC it is selected into, or 0. Always 0 for the stock 1x1
    /// bitmap, which is in every memory DC that has no other.
    pub dc: u32,
    /// SetBitmapDimensionEx's size.
    pub dimension: (i32, i32),
    /// Which rows, top first, nothing has drawn into yet of a bitmap of
    /// GDI's made without pixels: Windows 98's first SetDIBits into those
    /// of one of the display's format takes longer, and a second into
    /// the same rows doesn't (`upload::first_write_instructions`).
    /// SetDIBits clears the rows it sets, any other drawing all. Empty
    /// once none is left, and in a state saved before W32 211.
    pub fresh: Since<{ FRESH_SAVED }, Vec<bool>>,
}

#[derive(Clone, Debug, Default)]
pub struct Palette {
    /// The entries: red, green, blue and flags.
    pub entries: Vec<[u8; 4]>,
    /// On a desktop of 256 colours, the system palette's index of each
    /// entry once the palette is in the foreground, which bitmaps drawn
    /// through it hold; empty before it was first realized.
    pub mapping: Vec<u8>,
    /// Which entries had no entry of the system palette left when the
    /// palette was mapped, and share the entry of their nearest color
    /// with the entry that took it. A realization that keeps the mapping
    /// gives such an entry of the system palette the taker's color. Empty
    /// with `mapping`, and in a state saved before W32 105, where the
    /// first of the entries sharing one gives it its color.
    pub nearest: crate::savestate::Since<{ palette::NEAREST_SAVED }, Vec<bool>>,
    /// The system palette's index each entry got on the screen when the
    /// palette was last realized: `mapping`'s in the foreground, others in
    /// the background (`palette::show_behind`). It stays when the mapping
    /// goes, as RealizePalette counts from it (`last_screen_entry`). Empty
    /// before the first realization, and in a state saved before W32 254.
    pub screen: crate::savestate::Since<{ palette::SCREEN_SAVED }, Vec<u8>>,
    /// Whether `screen` still holds: no realization in the foreground
    /// changed anything or came after the last realized palette was lost
    /// (`palette::LAST_LOST`), and no other palette became the primary one,
    /// since the palette was realized. Realizing it in the background then
    /// does nothing.
    pub placed: crate::savestate::Since<{ palette::SCREEN_SAVED }, bool>,
}

impl Palette {
    /// Forget the mapping: the next realization maps the palette from
    /// scratch.
    pub fn clear_mapping(&mut self) {
        self.mapping.clear();
        self.nearest.clear();
        self.placed.0 = false;
    }

    /// The system palette's index that the entry `k` has on the screen;
    /// none while the palette has no mapping.
    pub fn screen_entry(&self, k: usize) -> Option<usize> {
        self.mapping.get(k)?;
        self.last_screen_entry(k)
    }

    /// The index the entry `k` got on the screen at the last realization,
    /// also once UnrealizeObject or new colors took the mapping. A state
    /// saved before W32 254 has only the mapping, by which palettes in the
    /// background showed their colors too then.
    pub fn last_screen_entry(&self, k: usize) -> Option<usize> {
        let known = !self.screen.is_empty();
        let table = if known { &self.screen.0 } else { &self.mapping };
        table.get(k).map(|&i| i as usize)
    }
}

/// What an object is.
#[derive(Clone, Debug)]
pub enum Kind {
    Pen { pen: Pen },
    Brush { brush: Brush },
    Font { font: Font },
    Bitmap { bitmap: Bitmap },
    Palette { palette: Palette },
    Region { region: Region },
    /// Boxed, as a DC is much larger than the other objects.
    Dc { dc: Box<dc::Dc> },
    ColorSpace { data: Vec<u8> },
    /// A Windows metafile's records, header first (metafile.rs).
    MetaFile { data: Vec<u8> },
    /// An enhanced metafile's records, header first, and the full path of
    /// the file it was opened from, if it was (emf.rs).
    EnhMetaFile { data: Vec<u8>, file: String },
    /// A metafile DC: the metafile being recorded (record.rs).
    MetaDc { meta: record::MetaDc },
}

impl Default for Kind {
    fn default() -> Kind {
        Kind::Region {
            region: Region::default(),
        }
    }
}

#[derive(Clone, Debug, Default)]
pub struct Object {
    pub kind: Kind,
    /// A stock object, which DeleteObject leaves.
    pub stock: bool,
    /// The process that made it.
    pub pid: u32,
    /// DeleteObject was called while it was selected into a DC: it goes
    /// when it is deselected.
    pub deleted: bool,
}

impl Object {
    pub fn type_of(&self) -> u32 {
        match &self.kind {
            Kind::Pen { pen } if pen.ext => OBJ_EXTPEN,
            Kind::Pen { .. } => OBJ_PEN,
            Kind::Brush { .. } => OBJ_BRUSH,
            Kind::Font { .. } => OBJ_FONT,
            Kind::Bitmap { .. } => OBJ_BITMAP,
            Kind::Palette { .. } => OBJ_PAL,
            Kind::Region { .. } => OBJ_REGION,
            Kind::Dc { dc } if dc.kind == dc::MEMORY => OBJ_MEMDC,
            Kind::Dc { .. } => OBJ_DC,
            Kind::ColorSpace { .. } => OBJ_COLORSPACE,
            Kind::MetaFile { .. } => OBJ_METAFILE,
            Kind::MetaDc { .. } => OBJ_METADC,
            Kind::EnhMetaFile { .. } => OBJ_ENHMETAFILE,
        }
    }
}

/// Where object handles start, and how far apart they are.
const HANDLE_BASE: u32 = 0x0080;
const HANDLE_STEP: u32 = 4;
const MAX_OBJECTS: usize = ((0x1_0000 - HANDLE_BASE) / HANDLE_STEP) as usize;

/// GDI's state: the system's.
#[derive(Debug, Default)]
pub struct State {
    pub objects: Vec<Option<Object>>,
    /// Where the search for a free place starts.
    pub next: usize,
    /// The system palette: 256 entries, the 20 static colors at its ends.
    pub system_palette: Vec<[u8; 4]>,
    /// What each entry of the system palette is (palette.rs): free,
    /// static, a logical palette's or a PC_RESERVED one's.
    pub system_use: Vec<u8>,
    /// The logical palette whose realization took each entry of the
    /// system palette, 0 for a static or free entry and for one whose
    /// palette was deleted.
    pub system_owner: Vec<u32>,
    /// SetSystemPaletteUse's setting: SYSPAL_STATIC or SYSPAL_NOSTATIC.
    pub static_use: u32,
    /// The palette realized in the foreground (USER's primary palette),
    /// and the one realized last. The first keeps the handle of a palette
    /// that was deleted (`palette::palette_deleted`).
    pub primary_palette: u32,
    /// `palette::LAST_LOST` once that one was deleted or got new colors.
    pub last_realized: u32,
    /// The handles of the memory DCs DeleteDC deleted, until their place
    /// holds an object again: a blit from one fails and counts as its
    /// memory DC's first stretch, where one from a deleted printer or
    /// display DC, or a handle that never was a DC, doesn't
    /// (`draw::blit_marked`).
    pub deleted_dcs: Since<{ dc::STRETCHED_SAVED }, Vec<u32>>,
    /// The installed font files GDI loaded as it started, then those
    /// AddFontResourceA added, and their fonts.
    pub font_files: Vec<fnt::AddedFile>,
    /// The last blit's translation table from a color table onto a
    /// palette device (`draw::Translate::kept`). Not saved: a blit
    /// uses it only when it is of the same colors through the same map.
    pub kept_table: Option<Box<draw::KeptTable>>,
    /// The metafile DCs there may be, None until they are looked for: not
    /// saved, as the objects have them (`State::metafile_dcs`).
    pub metafile_dcs: Option<Vec<u32>>,
    /// The color table of the last DIB SetDIBits or CreateDIBitmap
    /// converted (`upload::new_table`). Saved, as it decides the time of
    /// the next upload: a load, as libretro's run-ahead makes each frame,
    /// would otherwise charge that a new table's.
    pub upload_colors: Since<{ UPLOAD_COLORS_SAVED }, Option<Vec<u32>>>,
}

/// The stock objects, by GetStockObject's index; the default bitmap
/// after them.
pub const WHITE_BRUSH: u32 = 0;
pub const LTGRAY_BRUSH: u32 = 1;
pub const GRAY_BRUSH: u32 = 2;
pub const DKGRAY_BRUSH: u32 = 3;
pub const BLACK_BRUSH: u32 = 4;
pub const NULL_BRUSH: u32 = 5;
pub const WHITE_PEN: u32 = 6;
pub const BLACK_PEN: u32 = 7;
pub const NULL_PEN: u32 = 8;
pub const OEM_FIXED_FONT: u32 = 10;
pub const ANSI_FIXED_FONT: u32 = 11;
pub const ANSI_VAR_FONT: u32 = 12;
pub const SYSTEM_FONT: u32 = 13;
pub const DEVICE_DEFAULT_FONT: u32 = 14;
pub const DEFAULT_PALETTE: u32 = 15;
pub const SYSTEM_FIXED_FONT: u32 = 16;
pub const DEFAULT_GUI_FONT: u32 = 17;
pub const DEFAULT_BITMAP: u32 = 20;
const STOCK_COUNT: usize = 21;

impl State {
    pub fn get(&self, handle: u32) -> Option<&Object> {
        self.objects.get(slot(handle)?)?.as_ref()
    }

    pub fn get_mut(&mut self, handle: u32) -> Option<&mut Object> {
        self.objects.get_mut(slot(handle)?)?.as_mut()
    }

    /// A new object's handle, or None when there are too many.
    pub fn add(&mut self, object: Object) -> Option<u32> {
        let len = self.objects.len();
        // The place of a deleted primary palette is the next palette's
        // (`palette::add_palette`), unless there is no other.
        let kept = slot(self.primary_palette).filter(|&i| i < len && self.objects[i].is_none());
        let free = (0..len)
            .map(|i| (self.next + i) % len.max(1))
            .find(|&i| i >= STOCK_COUNT && self.objects[i].is_none() && Some(i) != kept);
        let i = match free {
            Some(i) if len >= 256 => i,
            _ if len < MAX_OBJECTS => {
                self.objects.push(None);
                len
            }
            Some(i) => i,
            None => kept?,
        };
        self.next = i + 1;
        self.objects[i] = Some(object);
        self.deleted_dcs.retain(|&h| h != handle(i));
        Some(handle(i))
    }

    /// The objects there are, with their handles.
    pub fn handles(&self) -> impl Iterator<Item = (u32, &Object)> {
        self.objects
            .iter()
            .enumerate()
            .filter_map(|(i, o)| Some((handle(i), o.as_ref()?)))
    }

    /// The handles of the metafile DCs that are recording.
    pub fn metafile_dcs(&mut self) -> Vec<u32> {
        let known = match self.metafile_dcs.take() {
            Some(known) => known,
            None => self.handles().map(|(h, _)| h).collect(),
        };
        let open: Vec<u32> = known
            .into_iter()
            .filter(|&h| matches!(self.get(h).map(|o| &o.kind), Some(Kind::MetaDc { .. })))
            .collect();
        self.metafile_dcs = Some(open.clone());
        open
    }

    /// Note that `handle` is a new metafile DC.
    pub fn metafile_dc_made(&mut self, handle: u32) {
        let mut open = self.metafile_dcs();
        if !open.contains(&handle) {
            open.push(handle);
        }
        self.metafile_dcs = Some(open);
    }

    pub fn stock(&self, index: u32) -> u32 {
        handle(index as usize)
    }

    /// The index GetStockObject gives `handle` for, if it is one of the
    /// stock objects.
    pub fn stock_index(&self, handle: u32) -> Option<usize> {
        slot(handle).filter(|&i| i < STOCK_COUNT && self.objects[i].is_some())
    }

    pub fn pen(&self, handle: u32) -> Option<&Pen> {
        match &self.get(handle)?.kind {
            Kind::Pen { pen } => Some(pen),
            _ => None,
        }
    }

    pub fn brush(&self, handle: u32) -> Option<&Brush> {
        match &self.get(handle)?.kind {
            Kind::Brush { brush } => Some(brush),
            _ => None,
        }
    }

    pub fn font(&self, handle: u32) -> Option<&Font> {
        match &self.get(handle)?.kind {
            Kind::Font { font } => Some(font),
            _ => None,
        }
    }

    pub fn bitmap(&self, handle: u32) -> Option<&Bitmap> {
        match &self.get(handle)?.kind {
            Kind::Bitmap { bitmap } => Some(bitmap),
            _ => None,
        }
    }

    pub fn bitmap_mut(&mut self, handle: u32) -> Option<&mut Bitmap> {
        match &mut self.get_mut(handle)?.kind {
            Kind::Bitmap { bitmap } => Some(bitmap),
            _ => None,
        }
    }

    pub fn palette(&self, handle: u32) -> Option<&Palette> {
        match &self.get(handle)?.kind {
            Kind::Palette { palette } => Some(palette),
            _ => None,
        }
    }

    pub fn region(&self, handle: u32) -> Option<&Region> {
        match &self.get(handle)?.kind {
            Kind::Region { region } => Some(region),
            _ => None,
        }
    }

    pub fn region_mut(&mut self, handle: u32) -> Option<&mut Region> {
        match &mut self.get_mut(handle)?.kind {
            Kind::Region { region } => Some(region),
            _ => None,
        }
    }

    pub fn dc(&self, handle: u32) -> Option<&dc::Dc> {
        match &self.get(handle)?.kind {
            Kind::Dc { dc } => Some(dc),
            _ => None,
        }
    }

    pub fn dc_mut(&mut self, handle: u32) -> Option<&mut dc::Dc> {
        match &mut self.get_mut(handle)?.kind {
            Kind::Dc { dc } => Some(dc),
            _ => None,
        }
    }
}

fn slot(handle: u32) -> Option<usize> {
    let offset = handle.checked_sub(HANDLE_BASE)?;
    (offset % HANDLE_STEP == 0 && handle < 0x1_0000).then_some((offset / HANDLE_STEP) as usize)
}

fn handle(slot: usize) -> u32 {
    HANDLE_BASE + HANDLE_STEP * slot as u32
}

/// GDI's state.
pub fn gdi(cpu: &mut Cpu) -> &mut State {
    &mut cpu.bus.win32.gdi
}

const ERROR_NOACCESS: u32 = 998;

pub fn set_error(cpu: &mut Cpu, code: u32) {
    super::set_last_error(cpu, code);
}

fn current_pid(cpu: &Cpu) -> u32 {
    super::running(cpu).map_or(0, |p| p.id)
}

/// Add `kind` as an object of the running process: its handle, or 0
/// with ERROR_NOT_ENOUGH_MEMORY when GDI's table is full. A bitmap joins
/// the views of Windows 3.1's GDI heap it belongs in (`Shim::Win31GdiHeap`,
/// shims/win31/gdi_heap.rs).
pub fn add(cpu: &mut Cpu, kind: Kind) -> u32 {
    init(cpu);
    let pid = current_pid(cpu);
    let is_bitmap = matches!(kind, Kind::Bitmap { .. });
    let object = Object {
        kind,
        stock: false,
        pid,
        deleted: false,
    };
    match gdi(cpu).add(object) {
        Some(h) => {
            if is_bitmap {
                crate::win32::shims::win31::gdi_heap::bitmap_added(cpu, h, pid);
            }
            h
        }
        None => {
            set_error(cpu, ERROR_NOT_ENOUGH_MEMORY);
            0
        }
    }
}

/// Add `kind` as an object of the system's, which DeleteObject leaves
/// (USER's brushes of the system colors).
pub fn add_stock(cpu: &mut Cpu, kind: Kind) -> u32 {
    init(cpu);
    let object = Object {
        kind,
        stock: true,
        pid: 0,
        deleted: false,
    };
    gdi(cpu).add(object).unwrap_or(0)
}

/// Add `kind` as an object the system makes for its own drawing (an
/// MCI device's palette): no process owns it, so it stays when the
/// process that was running ends, until its maker deletes it.
pub fn add_system(cpu: &mut Cpu, kind: Kind) -> u32 {
    init(cpu);
    let object = Object {
        kind,
        stock: false,
        pid: 0,
        deleted: false,
    };
    gdi(cpu).add(object).unwrap_or(0)
}

/// The colors of the stock brushes and the static colors of the system
/// palette, as COLORREFs.
const STATIC_COLORS: [u32; 20] = [
    0x000000, 0x000080, 0x008000, 0x008080, 0x800000, 0x800080, 0x808000, 0xC0C0C0, 0xC0DCC0,
    0xF0CAA6, 0xF0FBFF, 0xA4A0A0, 0x808080, 0x0000FF, 0x00FF00, 0x00FFFF, 0xFF0000, 0xFF00FF,
    0xFFFF00, 0xFFFFFF,
];

/// The stock objects and the system palette, made on GDI's first use,
/// and the installed fonts loaded (`font::load_installed`).
pub fn init(cpu: &mut Cpu) {
    // The stock fonts are in the system locale's character set, Terminal
    // in its OEM one.
    let sys = crate::win32::nls::current(cpu).charset;
    // The Japanese Windows' Courier and MS Sans Serif are in ANSI_CHARSET,
    // its DEFAULT_GUI_FONT is MS UI Gothic, and its DEVICE_DEFAULT_FONT has
    // a fixed pitch (fixtures/probe-japanese-faces).
    let japanese = sys == crate::win32::nls::SHIFTJIS_CHARSET;
    let raster = match japanese {
        true => crate::win32::nls::ANSI_CHARSET,
        false => sys,
    };
    // Courier is Western in the Baltic Windows as well
    // (fixtures/probe-raster-charsets).
    let courier = match sys {
        crate::win32::nls::BALTIC_CHARSET => crate::win32::nls::ANSI_CHARSET,
        _ => raster,
    };
    let gui = match japanese {
        true => (-12, "MS UI Gothic"),
        false => (-11, "MS Sans Serif"),
    };
    let state = gdi(cpu);
    if !state.objects.is_empty() {
        return;
    }
    let solid = |color: u32| Kind::Brush {
        brush: Brush {
            style: BS_SOLID,
            color,
            ..Brush::default()
        },
    };
    let pen = |style: u32, color: u32| Kind::Pen {
        pen: Pen {
            style,
            width: 0,
            color,
            ..Pen::default()
        },
    };
    let font =
        |height: i32, width: i32, weight: i32, charset: u8, pitch: u8, face: &str| Kind::Font {
            font: Font {
                log: font::logfont(height, width, weight, charset, pitch, face),
            },
        };
    let mut stock: Vec<Option<Kind>> = vec![
        Some(solid(0xFFFFFF)),
        Some(solid(0xC0C0C0)),
        Some(solid(0x808080)),
        Some(solid(0x404040)),
        Some(solid(0x000000)),
        Some(Kind::Brush {
            brush: Brush {
                style: BS_NULL,
                ..Brush::default()
            },
        }),
        Some(pen(PS_SOLID, 0xFFFFFF)),
        Some(pen(PS_SOLID, 0x000000)),
        // Windows's null pen is 1 wide. GetObject gives it as 0 wide
        // and white on Windows 98 SE ("stock NULL_PEN" in
        // fixtures/probe-enh-metafile/results-extpen-win98se-86box.txt).
        Some(Kind::Pen {
            pen: Pen {
                style: PS_NULL,
                width: 1,
                log: Since(NULL_PEN_LOG.to_vec()),
                ..Pen::default()
            },
        }),
        None,
        Some(font(12, 8, 400, 255, 0x31, "Terminal")),
        Some(font(12, 9, 400, courier, 0x31, "Courier")),
        Some(font(12, 9, 400, raster, 0x22, "MS Sans Serif")),
        Some(font(16, 7, 700, sys, 0x22, "System")),
        // DEVICE_DEFAULT_FONT (fixtures/probe-japanese-faces).
        Some(if japanese {
            font(16, 0, 400, sys, 1, "")
        } else {
            font(0, 0, 0, sys, 1, "Courier New")
        }),
        None,
        Some(font(16, 8, 400, sys, 0x31, "Fixedsys")),
        Some(font(gui.0, 0, 400, sys, 0x00, gui.1)),
        None,
        None,
        Some(Kind::Bitmap {
            bitmap: Bitmap {
                width: 1,
                height: 1,
                bpp: 1,
                planes: 1,
                stride: 2,
                bits: vec![0; 2],
                ..Bitmap::default()
            },
        }),
    ];
    // GetObject of the dialog fallback font on Windows 98 SE.
    // Output and clip precisions, then quality.
    if let Some(Kind::Font { font }) = &mut stock[SYSTEM_FONT as usize] {
        font.log[24..27].copy_from_slice(&[1, 2, 2]);
    }
    stock[DEFAULT_PALETTE as usize] = Some(Kind::Palette {
        palette: Palette {
            entries: STATIC_COLORS
                .iter()
                .map(|&c| [c as u8, (c >> 8) as u8, (c >> 16) as u8, 0])
                .collect(),
            mapping: (0..10).chain(246..=255).collect(),
            ..Palette::default()
        },
    });
    let state = gdi(cpu);
    state.objects = stock
        .into_iter()
        .map(|k| {
            k.map(|kind| Object {
                kind,
                stock: true,
                pid: 0,
                deleted: false,
            })
        })
        .collect();
    state.next = STOCK_COUNT;
    // The system palette: the first ten static colors, black for the
    // rest, the last ten static colors.
    let mut system = vec![[0u8; 4]; 256];
    for (i, &c) in STATIC_COLORS.iter().enumerate() {
        let at = if i < 10 { i } else { 236 + i };
        system[at] = [c as u8, (c >> 8) as u8, (c >> 16) as u8, 0];
    }
    state.system_palette = system;
    state.static_use = palette::SYSPAL_STATIC;
    state.system_use = palette::static_uses(palette::SYSPAL_STATIC);
    state.system_owner = vec![0; 256];
    font::load_installed(cpu);
}

/// The static colors of the system palette as COLORREFs, for the
/// default palette and the halftone one.
pub fn static_colors() -> &'static [u32; 20] {
    &STATIC_COLORS
}

/// The color that `color` stands for in the default palette, as Windows 98
/// SE keeps a system color: PALETTEINDEX's entry (the first for an index
/// past its end) and PALETTERGB's nearest one
/// (fixtures/probe-win16-sys-colors).
pub fn in_default_palette(color: u32) -> u32 {
    let colors = static_colors();
    match color >> 24 {
        1 => *colors.get(color as u16 as usize).unwrap_or(&colors[0]),
        2 => colors[surface::nearest(colors, color & 0xFF_FFFF) as usize],
        _ => color & 0xFF_FFFF,
    }
}

/// A small TrueType font file of the family `family`, for the tests of
/// the functions that take one (`ttf::sample` says what it has).
#[doc(hidden)]
pub fn sample_truetype(family: &str) -> Vec<u8> {
    ttf::sample(family, false)
}

/// The .FOT file of the TrueType file `ttf` named `ttf_name`, as
/// CreateScalableFontResourceA writes it, for the tests of the fonts
/// that name one.
#[doc(hidden)]
pub fn sample_fot(ttf_name: &str, ttf: &[u8]) -> Vec<u8> {
    fot::for_truetype(ttf_name, ttf, false).expect("a TrueType font")
}

/// The region of the region object `handle`, if it is one.
pub fn region_of(cpu: &mut Cpu, handle: u32) -> Option<Region> {
    gdi(cpu).region(handle).cloned()
}

/// Make the region object `handle` hold `region`: false if it isn't a
/// region.
pub fn set_region(cpu: &mut Cpu, handle: u32, region: Region) -> bool {
    match gdi(cpu).region_mut(handle) {
        Some(r) => {
            *r = region;
            true
        }
        None => false,
    }
}

/// Delete the object `handle` whatever holds it (a region SetWindowRgn
/// took).
pub fn delete_object_now(cpu: &mut Cpu, handle: u32) {
    if let Some(i) = slot(handle)
        && let Some(o) = gdi(cpu).objects.get_mut(i)
        && o.as_ref().is_some_and(|o| !o.stock)
        && let Some(object) = o.take()
        && let Kind::Bitmap { bitmap } = &object.kind
    {
        crate::win32::shims::win31::gdi_heap::bitmap_freed(cpu, handle);
        crate::win16::bitmap_freed(cpu, handle, bitmap.row_bytes());
    }
}

/// GetStockObject(index).
pub fn get_stock_object(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    init(cpu);
    let index = args[0];
    if index as usize >= STOCK_COUNT || index == DEFAULT_BITMAP {
        return Some(0);
    }
    let state = gdi(cpu);
    Some(if state.objects[index as usize].is_some() {
        state.stock(index)
    } else {
        0
    })
}

/// GetObjectType(handle). An extended pen is OBJ_PEN, as on Windows 98
/// SE (fixtures/probe-enh-metafile, "its type").
pub fn get_object_type(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    init(cpu);
    match gdi(cpu).get(args[0]) {
        Some(o) if o.type_of() == OBJ_EXTPEN => Some(OBJ_PEN),
        Some(o) => Some(o.type_of()),
        None => {
            set_error(cpu, ERROR_INVALID_HANDLE);
            Some(0)
        }
    }
}

/// DeleteObject(handle): an object selected into a DC goes when it is
/// deselected; stock objects stay. A program's DeleteObject of a palette
/// that a DC has does nothing (`record.rs`), this one of the system's own
/// lets it go like the others. A DC goes as DeleteDC deletes it, its
/// bitmap free to be selected into another, and a window DC stays, as
/// it does for DeleteDC. Both return TRUE. Windows 98 SE does so for a
/// memory DC, a window's GetDC DC and the screen's (#2161), and Beetle
/// Crazy Cup's CD launcher frees the memory DC of every paint with
/// DeleteObject.
pub fn delete_object(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let handle = args[0];
    let Some(object) = gdi(cpu).get(handle) else {
        if handle != 0 {
            set_error(cpu, ERROR_INVALID_HANDLE);
        }
        return Some(FALSE);
    };
    if object.stock {
        return Some(TRUE);
    }
    if let Kind::Dc { .. } = &object.kind {
        return Some(dc::delete(cpu, handle, "DeleteObject"));
    }
    // Only DeleteEnhMetaFile deletes an enhanced metafile: Windows 98 SE
    // fails without an error (fixtures/probe-enh-metafile).
    if let Kind::EnhMetaFile { .. } = &object.kind {
        return Some(FALSE);
    }
    if dc::selected_anywhere(gdi(cpu), handle) {
        if let Some(o) = gdi(cpu).get_mut(handle) {
            o.deleted = true;
        }
        return Some(TRUE);
    }
    free(cpu, handle);
    Some(TRUE)
}

/// Free the object `handle` and what it holds: a DIB section's memory,
/// and a bitmap's place in Windows 3.1's GDI heap (`Shim::Win31GdiHeap`,
/// shims/win31/gdi_heap.rs).
pub fn free(cpu: &mut Cpu, handle: u32) {
    let Some(i) = slot(handle) else {
        return;
    };
    let Some(Some(object)) = gdi(cpu).objects.get_mut(i).map(|o| o.take()) else {
        return;
    };
    if let Kind::Bitmap { bitmap } = &object.kind {
        crate::win32::shims::win31::gdi_heap::bitmap_freed(cpu, handle);
        crate::win16::bitmap_freed(cpu, handle, bitmap.row_bytes());
    }
    if let Kind::Palette { .. } = object.kind {
        palette::palette_deleted(cpu, handle);
    }
    if let Kind::Bitmap { bitmap } = object.kind
        && let Some(dib) = bitmap.dib
        && dib.bits != 0
        && object.pid == current_pid(cpu)
    {
        bitmap::free_dib_bits(cpu, dib.bits, dib.section, dib.offset);
    }
}

/// The objects of the process `pid`, which ended, go. A document one of
/// its printer DCs was printing is aborted first, as AbortDoc does, so
/// that its pages are written now and the next program's document is
/// a print job of its own. The DCs of USER's cache it held last stay,
/// back in the cache, as GetDC hands them to any process: a launcher's
/// released DC can be the one the program it started draws with.
pub fn process_ended(cpu: &mut Cpu, pid: u32) {
    let cache: Vec<u32> = gdi(cpu)
        .objects
        .iter()
        .enumerate()
        .filter_map(|(i, o)| match o {
            Some(Object {
                pid: owner,
                kind: Kind::Dc { dc },
                ..
            }) if *owner == pid && dc::is_cache_dc(dc) => Some(handle(i)),
            _ => None,
        })
        .collect();
    for hdc in cache {
        dc::return_to_cache(cpu, hdc);
    }
    let printing: Vec<u32> = gdi(cpu)
        .objects
        .iter()
        .enumerate()
        .filter_map(|(i, o)| match o {
            Some(Object {
                pid: owner,
                kind: Kind::Dc { dc },
                ..
            }) if *owner == pid && dc.print.as_ref().is_some_and(|p| p.doc.is_some()) => {
                Some(handle(i))
            }
            _ => None,
        })
        .collect();
    for hdc in printing {
        print::abort_doc(cpu, hdc);
    }
    let mut bitmaps = Vec::new();
    let mut palettes = Vec::new();
    for (i, o) in gdi(cpu).objects.iter_mut().enumerate() {
        let goes = o.as_ref().is_some_and(|o| {
            let cache = matches!(&o.kind, Kind::Dc { dc } if dc::is_cache_dc(dc));
            o.pid == pid && !o.stock && !cache
        });
        if goes {
            if let Some(Object {
                kind: Kind::Bitmap { bitmap },
                ..
            }) = o
            {
                bitmaps.push((handle(i), bitmap.row_bytes()));
            }
            if let Some(Object {
                kind: Kind::Palette { .. },
                ..
            }) = o
            {
                palettes.push(handle(i));
            }
            *o = None;
        }
    }
    for palette in palettes {
        palette::palette_deleted(cpu, palette);
    }
    for (bitmap, size) in bitmaps {
        crate::win32::shims::win31::gdi_heap::bitmap_freed(cpu, bitmap);
        crate::win16::bitmap_freed(cpu, bitmap, size);
    }
}

/// Write `bytes` to the buffer at `at` of `size` bytes, as GetObjectA
/// does: as much as fits. How many it wrote.
fn write_object(cpu: &mut Cpu, at: u32, size: u32, bytes: &[u8]) -> u32 {
    let n = bytes.len().min(size as usize);
    if !super::kernel32::virtual_memory::allows(cpu, at, n as u32, true) {
        set_error(cpu, ERROR_NOACCESS);
        return 0;
    }
    cpu.bus.guest_write_bytes(at, &bytes[..n]);
    n as u32
}

fn le(values: &[u32]) -> Vec<u8> {
    values.iter().flat_map(|v| v.to_le_bytes()).collect()
}

/// GetObjectA(handle, size, buffer): the object's LOG structure; with no
/// buffer, its size.
pub fn get_object(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    get_object_as(cpu, args, false)
}

/// GetObjectW: the same, but a font's LOGFONTW.
pub fn get_object_w(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    get_object_as(cpu, args, true)
}

fn get_object_as(cpu: &mut Cpu, args: &[u32], wide: bool) -> Option<u32> {
    let (handle, size, at) = (args[0], args[1], args[2]);
    init(cpu);
    // A bitmap in Windows 3.1's GDI heap: the size its device BITMAP
    // says, which the program may have changed.
    crate::win32::shims::win31::gdi_heap::refresh(cpu, handle);
    let Some(object) = gdi(cpu).get(handle).cloned() else {
        if handle != 0 {
            set_error(cpu, ERROR_INVALID_HANDLE);
        }
        return Some(0);
    };
    let bytes: Vec<u8> = match &object.kind {
        // Every pen, an ExtCreatePen one too, is a LOGPEN of 16 bytes on
        // Windows 98 SE: GetObjectA writes as much of it as the buffer
        // takes and gives back that many bytes (4 to 16 were probed), and
        // an EXTLOGPEN's buffer gets the LOGPEN; GetObjectW of a pen fails
        // with error 120, without a buffer too ("GetObjectA 12: 12 err 0
        // wrote 12", "GetObjectA 28: 16 err 0 wrote 16", "GetObjectW 16: 0
        // err 120" for each pen in
        // fixtures/probe-enh-metafile/results-extpen-win98se-86box.txt).
        Kind::Pen { pen } => {
            if wide {
                set_error(cpu, ERROR_CALL_NOT_IMPLEMENTED);
                return Some(0);
            }
            le(&pen.log_of(gdi(cpu).stock_index(handle)))
        }
        Kind::Brush { brush } => le(&[brush.style, brush.color, brush.hatch]),
        Kind::Font { font } => {
            if wide {
                let mut b = font.log[..28].to_vec();
                let face: Vec<u8> = font.log[28..60].iter().flat_map(|&c| [c, 0]).collect();
                b.extend(face);
                b
            } else {
                font.log.clone()
            }
        }
        Kind::Bitmap { bitmap } => {
            let mut b = bitmap::bitmap_struct(bitmap);
            if let Some(dib) = &bitmap.dib
                && (size as usize) >= 84
            {
                // DIBSECTION: the BITMAP, the header, the masks, then
                // dshSection and dsOffset, which Windows 95 and 98 set
                // to 0 even for a DIB section made in a file mapping
                // (fixtures/probe-dibsection-handle). A program that
                // closes dshSection after DeleteObject, as Magic: The
                // Gathering does, would otherwise close a handle it had
                // closed, which by then may be another of its own.
                let mut header = dib.header.clone();
                header.resize(40, 0);
                b.extend(header);
                b.extend(le(&dib.masks));
                b.extend(le(&[0, 0]));
            }
            b
        }
        Kind::Palette { palette } => (palette.entries.len() as u16).to_le_bytes().to_vec(),
        Kind::ColorSpace { data } => data.clone(),
        Kind::Region { .. }
        | Kind::Dc { .. }
        | Kind::MetaFile { .. }
        | Kind::MetaDc { .. } => {
            set_error(cpu, ERROR_INVALID_HANDLE);
            return Some(0);
        }
        Kind::EnhMetaFile { .. } => {
            set_error(cpu, ERROR_INVALID_PARAMETER);
            return Some(0);
        }
    };
    if at == 0 {
        return Some(bytes.len() as u32);
    }
    Some(write_object(cpu, at, size, &bytes))
}

/// GetCurrentObject(hdc, type).
pub fn get_current_object(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let Some(dc) = gdi(cpu).dc(args[0]) else {
        if args[0] != 0 {
            set_error(cpu, ERROR_INVALID_HANDLE);
        }
        return Some(0);
    };
    let a = &dc.attrs;
    Some(match args[1] {
        OBJ_PEN | OBJ_EXTPEN => a.pen,
        OBJ_BRUSH => a.brush,
        OBJ_FONT => a.font,
        OBJ_BITMAP => a.bitmap,
        OBJ_PAL => a.palette,
        _ => 0,
    })
}

/// UnrealizeObject(handle): TRUE for a brush or palette.
pub fn unrealize_object(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    match gdi(cpu).get(args[0]).map(Object::type_of) {
        Some(OBJ_PAL) => {
            palette::forget_mapping(cpu, args[0]);
            Some(TRUE)
        }
        Some(_) => Some(TRUE),
        None => {
            if args[0] != 0 {
                set_error(cpu, ERROR_INVALID_HANDLE);
            }
            Some(FALSE)
        }
    }
}

/// CreatePen(style, width, color). Windows 98 SE makes a new pen of
/// every style, PS_NULL's too, and GetObject gives the style's low 16
/// bits, the width and the color as they were passed and a lopnWidth.y of
/// 0 ("CreatePen null: ... stock-null 0", "CreatePen geometric flat dash:
/// ... LOGPEN style 00000201 width 3,0", "CreatePen width -3 solid: ...
/// width -3,0", "CreatePen style 9: ... style 00000009" in
/// fixtures/probe-enh-metafile/results-extpen-win98se-86box.txt). A pen
/// of PS_USERSTYLE, PS_ALTERNATE or a style past them draws nothing 3
/// wide, as PS_NULL ("CreatePen style 7 width 3: pen 1 rows 3 to 5
/// ...", the same for styles 8, 9, 10 and 15 in
/// results-pass-win98se-86box.txt). At width 1 the probe drew on white
/// with a white background, where a pen that draws only its gaps looks
/// the same, so it settles nothing there. `make_pen` maps these styles
/// to PS_NULL for every width and target and for each of its callers
/// (CreatePenIndirect, Win16's CreatePen and CreatePenIndirect, EMF
/// CREATEPEN and META_CREATEPENINDIRECT records), which only this
/// CreatePen case at width 3 on a memory DC has shown (#4792).
pub fn create_pen(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    make_pen(cpu, args[0], args[1], 0, args[2])
}

/// A pen of CreatePen or CreatePenIndirect, its LOGPEN's lopnWidth.y
/// `y`.
fn make_pen(cpu: &mut Cpu, style: u32, width: u32, y: u32, color: u32) -> Option<u32> {
    let line = style & PS_STYLE_MASK;
    Some(add(
        cpu,
        Kind::Pen {
            pen: Pen {
                style: if line >= PS_USERSTYLE { PS_NULL } else { line },
                width: (width as i32).abs(),
                color: color & 0x03FF_FFFF,
                log: Since(vec![style & 0xFFFF, width, y, color]),
                ..Pen::default()
            },
        },
    ))
}

/// CreatePenIndirect(logpen): CreatePen's pen, with the lopnWidth.y it
/// was given ("CreatePenIndirect 2,7 solid: ... LOGPEN style 00000000
/// width 2,7").
pub fn create_pen_indirect(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let w = super::user32::read_words(cpu, args[0], 4);
    if cpu.bus.guest_faulted() {
        return None;
    }
    make_pen(cpu, w[0], w[1], w[2], w[3])
}

/// ExtCreatePen(style, width, logbrush, count, styles). Windows 98 SE
/// makes a LOGPEN of it: the line style alone, without its type, end cap
/// or join, as wide as `width` both ways for a geometric pen and 0 wide
/// for a cosmetic one, which every type but PS_GEOMETRIC makes, in the
/// brush's color; dashes passed for another style than PS_USERSTYLE are
/// ignored. It fails without an error for PS_USERSTYLE, PS_ALTERNATE and
/// the styles past them, for a brush that isn't BS_SOLID, PS_NULL's pen
/// too, and for a geometric width below 0 (fixtures/probe-enh-metafile,
/// results-extpen-win98se-86box.txt: "ExtCreatePen cosmetic userstyle:
/// no pen, err 0", "geometric alternate", "style 9", "geometric hatched
/// solid", "hollow brush", "geometric null hatched", "geometric width
/// -3"; "ExtCreatePen geometric square miter dash: ... LOGPEN style
/// 00000001 width 4,4", "cosmetic width 2: ... width 0,0", "type 2: ...
/// width 0,0", "geometric dashes without userstyle: type 1"). A PS_NULL
/// pen is a new one ("ExtCreatePen geometric null: ... stock-null 0").
/// The pen keeps its type, end cap and join, which WidenPath uses.
pub fn ext_create_pen(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let (style, width, brush) = (args[0], args[1], args[2]);
    let b = super::user32::read_words(cpu, brush, 3);
    if cpu.bus.guest_faulted() {
        return None;
    }
    let line = style & PS_STYLE_MASK;
    let geometric = style & PS_TYPE_MASK == PS_GEOMETRIC;
    if line >= PS_USERSTYLE || b[0] != BS_SOLID || geometric && (width as i32) < 0 {
        return Some(0);
    }
    let width = if geometric { width } else { 0 };
    Some(add(
        cpu,
        Kind::Pen {
            pen: Pen {
                style,
                width: width as i32,
                color: b[1],
                ext: true,
                brush_style: b[0],
                hatch: b[2],
                dashes: Vec::new(),
                log: Since(vec![line, width, width, b[1]]),
            },
        },
    ))
}

/// CreateSolidBrush(color).
pub fn create_solid_brush(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    Some(add(
        cpu,
        Kind::Brush {
            brush: Brush {
                style: BS_SOLID,
                color: args[0],
                ..Brush::default()
            },
        },
    ))
}

/// CreateHatchBrush(hatch, color).
pub fn create_hatch_brush(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    if args[0] > 5 {
        return create_solid_brush(cpu, &[args[1]]);
    }
    Some(add(
        cpu,
        Kind::Brush {
            brush: Brush {
                style: BS_HATCHED,
                color: args[1],
                hatch: args[0],
                pattern: Some(draw::hatch_pattern(args[0])),
                ..Brush::default()
            },
        },
    ))
}

/// CreatePatternBrush(bitmap): a copy of the bitmap's pixels.
pub fn create_pattern_brush(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let Some(pattern) = bitmap::pattern_of(cpu, args[0]) else {
        set_error(cpu, ERROR_INVALID_HANDLE);
        return Some(0);
    };
    Some(add(
        cpu,
        Kind::Brush {
            brush: Brush {
                style: BS_PATTERN,
                color: 0,
                hatch: args[0],
                pattern: Some(pattern),
                ..Brush::default()
            },
        },
    ))
}

/// CreateDIBPatternBrushPt(packed DIB, usage).
pub fn create_dib_pattern_brush_pt(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    dib_pattern(cpu, args[0], args[0], args[1], BS_DIBPATTERNPT)
}

/// CreateDIBPatternBrush(global handle, usage).
pub fn create_dib_pattern_brush(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    // A global handle of a fixed block is its address; a moveable one's
    // memory is what GlobalLock gives, which the handle is close to.
    let at = crate::win32::kernel32::global_address(cpu, args[0]);
    dib_pattern(cpu, at, args[0], args[1], BS_DIBPATTERN)
}

fn dib_pattern(cpu: &mut Cpu, at: u32, handle: u32, usage: u32, style: u32) -> Option<u32> {
    if at == 0 {
        set_error(cpu, ERROR_INVALID_PARAMETER);
        return Some(0);
    }
    let Some(pattern) = bitmap::pattern_of_packed_dib(cpu, at, usage) else {
        set_error(cpu, ERROR_INVALID_PARAMETER);
        return Some(0);
    };
    Some(add(
        cpu,
        Kind::Brush {
            brush: Brush {
                style,
                color: usage,
                hatch: handle,
                pattern: Some(pattern),
                usage,
            },
        },
    ))
}

/// CreateBrushIndirect(logbrush).
pub fn create_brush_indirect(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let w = super::user32::read_words(cpu, args[0], 3);
    if cpu.bus.guest_faulted() {
        return None;
    }
    let (style, color, hatch) = (w[0], w[1], w[2]);
    match style {
        BS_SOLID => create_solid_brush(cpu, &[color]),
        BS_HATCHED => create_hatch_brush(cpu, &[hatch, color]),
        BS_PATTERN | 4 => create_pattern_brush(cpu, &[hatch]),
        BS_DIBPATTERN => create_dib_pattern_brush(cpu, &[hatch, color]),
        BS_DIBPATTERNPT => create_dib_pattern_brush_pt(cpu, &[hatch, color]),
        _ => Some(add(
            cpu,
            Kind::Brush {
                brush: Brush {
                    style: BS_NULL,
                    ..Brush::default()
                },
            },
        )),
    }
}

/// CreateColorSpaceA(logcolorspace): kept as given.
pub fn create_color_space(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let mut data = vec![0u8; 328];
    cpu.bus.guest_read_bytes(args[0], &mut data);
    if cpu.bus.guest_faulted() {
        return None;
    }
    Some(add(cpu, Kind::ColorSpace { data }))
}

/// GetLogColorSpaceA(colorspace, buffer, size).
pub fn get_log_color_space(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let Some(Kind::ColorSpace { data }) = gdi(cpu).get(args[0]).map(|o| o.kind.clone()) else {
        set_error(cpu, ERROR_INVALID_HANDLE);
        return Some(FALSE);
    };
    if args[2] < data.len() as u32 {
        set_error(cpu, ERROR_INVALID_PARAMETER);
        return Some(FALSE);
    }
    cpu.bus.guest_write_bytes(args[1], &data);
    Some(TRUE)
}

/// GetColorSpace(hdc): none is selected.
pub fn get_color_space(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    if gdi(cpu).dc(args[0]).is_none() {
        set_error(cpu, ERROR_INVALID_HANDLE);
    }
    Some(0)
}

/// The variables of a callback's enumeration: its kind, the callback,
/// its argument, the next item's place, then the items.
const CB_KIND: usize = 0;
const CB_PROC: usize = 1;
const CB_PARAM: usize = 2;
const CB_AT: usize = 3;
const CB_LIST: usize = 4;

pub const CB_OBJECTS: u32 = 0;
pub const CB_FONTS: u32 = 1;
pub const CB_LINE_DDA: u32 = 2;
/// WM_PALETTECHANGED broadcast to the top-level windows after
/// RealizePalette: the variables are its result and the window.
pub const CB_PALETTE_CHANGED: u32 = 3;
/// EndPage's or EndDoc's call of the printer DC's abort procedure
/// (print.rs): the procedure, the DC as the parameter, and 1 at
/// `CB_LIST` for EndDoc.
pub const CB_ABORT_PROC: u32 = 4;

pub const TASK_CALLBACK: u16 = 14;

/// The callbacks of GDI's enumerations (EnumObjects, EnumFontFamiliesA,
/// LineDDA): each item in turn until the callback returns 0. And
/// RealizePalette's WM_PALETTECHANGED to each top-level window.
pub fn callback_step(cpu: &mut Cpu, t: &mut Task, value: u32) -> Next {
    if t.step == 1 && value == 0 {
        return Next::Done(0);
    }
    let at = t.var(CB_AT) as usize;
    match t.var(CB_KIND) {
        CB_OBJECTS => {
            // Items: the LOGPEN or LOGBRUSH, 16 bytes each, which go to
            // the scratch space.
            let Some(item) = t.vars.get(CB_LIST + 4 * at..CB_LIST + 4 * at + 4) else {
                return Next::Done(value.max(1));
            };
            let item = item.to_vec();
            t.set(CB_AT, at as u32 + 1);
            super::user32::write_words(cpu, t.scratch, &item);
            Next::call(t.var(CB_PROC), &[t.scratch, t.var(CB_PARAM)], 1)
        }
        CB_FONTS => font::enum_callback(cpu, t, at),
        CB_PALETTE_CHANGED => {
            if at != 0 {
                return Next::Done(t.var(CB_PROC));
            }
            t.set(CB_AT, 1);
            t.step = 2;
            let send = super::user32::address_of(cpu, "SendMessageA");
            let msg = super::user32::message::WM_PALETTECHANGED;
            let to = super::user32::message::HWND_BROADCAST;
            Next::call(send, &[to, msg, t.var(CB_PARAM), 0], 2)
        }
        CB_LINE_DDA => {
            let Some(&p) = t.vars.get(CB_LIST + at) else {
                return Next::Done(TRUE);
            };
            t.set(CB_AT, at as u32 + 1);
            let (x, y) = (p as i16 as i32, (p >> 16) as i16 as i32);
            // LineDDA's callback's result doesn't stop it.
            t.step = 2;
            Next::call(t.var(CB_PROC), &[x as u32, y as u32, t.var(CB_PARAM)], 2)
        }
        CB_ABORT_PROC => {
            let hdc = t.var(CB_PARAM);
            if at != 0 {
                let ending = t.var(CB_LIST) != 0;
                return Next::Done(print::abort_proc_returned(cpu, hdc, ending, value));
            }
            t.set(CB_AT, 1);
            t.step = 2;
            Next::call(t.var(CB_PROC), &[hdc, 0], 2)
        }
        _ => Next::Done(0),
    }
}

/// EnumObjects(hdc, type, proc, param): the stock pens or the solid
/// brushes of the standard colors.
pub fn enum_objects(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let (hdc, kind, proc, param) = (args[0], args[1], args[2], args[3]);
    if gdi(cpu).dc(hdc).is_none() {
        set_error(cpu, ERROR_INVALID_HANDLE);
        return Some(0);
    }
    let colors = &STATIC_COLORS[..];
    let mut vars = vec![CB_OBJECTS, proc, param, 0];
    match kind {
        OBJ_PEN => {
            for style in [PS_SOLID, PS_DASH, PS_DOT, PS_DASHDOT, PS_DASHDOTDOT] {
                for &c in colors {
                    vars.extend([style, 1, 0, c]);
                }
            }
        }
        OBJ_BRUSH => {
            for &c in colors {
                vars.extend([BS_SOLID, c, 0, 0]);
            }
            for hatch in 0..6 {
                for &c in colors {
                    vars.extend([BS_HATCHED, c, hatch, 0]);
                }
            }
        }
        _ => {
            set_error(cpu, ERROR_INVALID_PARAMETER);
            return Some(0);
        }
    }
    crate::win32::task::start(cpu, TASK_CALLBACK, vars, 16)
}

/// LineDDA(x1, y1, x2, y2, proc, param): the callback for each point of
/// the line but its last.
pub fn line_dda(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let (x1, y1, x2, y2) = (
        args[0] as i32,
        args[1] as i32,
        args[2] as i32,
        args[3] as i32,
    );
    let mut vars = vec![CB_LINE_DDA, args[4], args[5], 0];
    let points = draw::line_points(x1, y1, x2, y2);
    for (x, y) in points.into_iter().take(0x4000) {
        vars.push(super::user32::make_long(x, y));
    }
    crate::win32::task::start(cpu, TASK_CALLBACK, vars, 0)
}

/// A function GDI32 of Windows 95 has only as a stub that fails.
pub fn not_implemented(cpu: &mut Cpu, _: &[u32]) -> Option<u32> {
    set_error(cpu, ERROR_CALL_NOT_IMPLEMENTED);
    Some(FALSE)
}

/// The address of `name` in the process's OPENGL32.DLL when that is a
/// DLL of its own rather than the built-in one (`windows_replaced_dlls`,
/// such as 3dfx's Voodoo2 OpenGL driver), unless the call comes from
/// that DLL itself.
///
/// GDI32's pixel format functions and SwapBuffers are the loaded
/// OpenGL32's wgl functions: Windows' GDI32 calls them. A guest
/// OpenGL32 keeps its own pixel formats, and its wglCreateContext fails
/// (ERROR_INVALID_PIXEL_FORMAT) on a DC whose format only the built-in
/// one knows. A driver that calls GDI32's function itself gets GDI32's
/// own answer, as it would otherwise call itself for ever. A file mapped
/// as data (LOAD_LIBRARY_AS_DATAFILE) isn't the loaded OpenGL32: it is
/// neither relocated nor bound, and GetModuleHandle doesn't find it.
fn guest_wgl(cpu: &mut Cpu, name: &str) -> Option<u32> {
    use super::loader::{BUILTIN, DATAFILE};
    let caller = super::peek_32(cpu, cpu.esp())?;
    let p = super::running(cpu)?;
    let gl = p.modules.iter().find(|m| {
        m.name.eq_ignore_ascii_case("OPENGL32.DLL") && m.flags & (BUILTIN | DATAFILE) == 0
    })?;
    if (gl.base..gl.base.saturating_add(gl.size)).contains(&caller) {
        return None;
    }
    let (base, wanted) = (gl.base, super::loader::Wanted::Name(name.to_string()));
    super::with_process(cpu, |p, bus| super::loader::find_export(bus, p, base, &wanted))
}

/// Go on in the guest OpenGL32's `name` if there is one (`guest_wgl`),
/// with the caller's stack as it is: its arguments are GDI32's, and it
/// returns to GDI32's caller. Otherwise `own`.
fn or_guest_wgl(
    cpu: &mut Cpu,
    args: &[u32],
    name: &str,
    own: fn(&mut Cpu, &[u32]) -> Option<u32>,
) -> Option<u32> {
    match guest_wgl(cpu, name) {
        Some(target) => {
            cpu.set_eip(target);
            None
        }
        None => own(cpu, args),
    }
}

fn choose_pixel_format(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    or_guest_wgl(cpu, args, "wglChoosePixelFormat", wgl::choose_pixel_format)
}

fn set_pixel_format(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    or_guest_wgl(cpu, args, "wglSetPixelFormat", wgl::set_pixel_format)
}

fn get_pixel_format(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    or_guest_wgl(cpu, args, "wglGetPixelFormat", wgl::get_pixel_format)
}

fn describe_pixel_format(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    or_guest_wgl(cpu, args, "wglDescribePixelFormat", wgl::describe_pixel_format)
}

/// SwapBuffers(hdc): the ICD shows what OpenGL drew in the DC's
/// window, or a guest OpenGL32's wglSwapBuffers does (`guest_wgl`).
fn swap_buffers(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    or_guest_wgl(cpu, args, "wglSwapBuffers", wgl::swap_buffers)
}

fn nothing(_: &mut Cpu, _: &[u32]) -> Option<u32> {
    Some(0)
}

fn succeed(_: &mut Cpu, _: &[u32]) -> Option<u32> {
    Some(TRUE)
}

/// GdiSetBatchLimit and GdiGetBatchLimit: GDI doesn't batch; 1.
fn batch_limit(_: &mut Cpu, _: &[u32]) -> Option<u32> {
    Some(1)
}

/// The functions. Append only (see `stubs`).
static APIS: &[Api] = &[
    // Objects.
    stdcall("GetStockObject", 297, 1, get_stock_object),
    stdcall("SelectObject", 371, 2, record::select_object),
    stdcall("DeleteObject", 176, 1, record::delete),
    stdcall("GetObjectA", 282, 3, get_object),
    stdcall("GetObjectW", 284, 3, get_object_w),
    stdcall("GetObjectType", 283, 1, get_object_type),
    stdcall("GetCurrentObject", 245, 2, get_current_object),
    stdcall("UnrealizeObject", 431, 1, unrealize_object),
    stdcall("EnumObjects", 197, 4, enum_objects),
    stdcall("CreatePen", 161, 3, create_pen),
    stdcall("CreatePenIndirect", 162, 1, create_pen_indirect),
    stdcall("ExtCreatePen", 201, 5, ext_create_pen),
    stdcall("CreateSolidBrush", 170, 1, create_solid_brush),
    stdcall("CreateHatchBrush", 154, 2, create_hatch_brush),
    stdcall("CreatePatternBrush", 160, 1, create_pattern_brush),
    stdcall("CreateBrushIndirect", 133, 1, create_brush_indirect),
    stdcall("CreateDIBPatternBrush", 140, 2, create_dib_pattern_brush),
    stdcall(
        "CreateDIBPatternBrushPt",
        141,
        2,
        create_dib_pattern_brush_pt,
    ),
    stdcall("SetBrushOrgEx", 380, 4, dc::set_brush_org_ex),
    stdcall("GetBrushOrgEx", 228, 2, dc::get_brush_org_ex),
    // Device contexts.
    stdcall("CreateDCA", 138, 4, dc::create_dc),
    stdcall("CreateICA", 155, 4, dc::create_ic),
    stdcall("CreateCompatibleDC", 137, 1, dc::create_compatible_dc),
    stdcall("DeleteDC", 173, 1, dc::delete_dc),
    stdcall("SaveDC", 366, 1, record::save_dc),
    stdcall("RestoreDC", 364, 2, record::restore_dc),
    stdcall("GetDeviceCaps", 250, 2, record::get_device_caps),
    stdcall("ResetDCA", 361, 2, dc::reset_dc),
    stdcall("GetDCOrgEx", 247, 2, dc::get_dc_org_ex),
    stdcall("SetBkColor", 377, 2, record::set_bk_color),
    stdcall("GetBkColor", 225, 1, dc::get_bk_color),
    stdcall("SetBkMode", 378, 2, record::set_bk_mode),
    stdcall("GetBkMode", 226, 1, dc::get_bk_mode),
    stdcall("SetTextColor", 412, 2, record::set_text_color),
    stdcall("GetTextColor", 305, 1, dc::get_text_color),
    stdcall("SetROP2", 406, 2, record::set_rop2),
    stdcall("GetROP2", 292, 1, dc::get_rop2),
    stdcall("SetPolyFillMode", 405, 2, record::set_poly_fill_mode),
    stdcall("GetPolyFillMode", 291, 1, dc::get_poly_fill_mode),
    stdcall("SetStretchBltMode", 408, 2, record::set_stretch_blt_mode),
    stdcall("GetStretchBltMode", 298, 1, dc::get_stretch_blt_mode),
    stdcall("SetTextAlign", 410, 2, record::set_text_align),
    stdcall("GetTextAlign", 301, 1, dc::get_text_align),
    stdcall("SetMapMode", 395, 2, record::set_map_mode),
    stdcall("GetMapMode", 274, 1, dc::get_map_mode),
    stdcall("SetWindowOrgEx", 418, 4, record::set_window_org),
    stdcall("GetWindowOrgEx", 320, 2, dc::get_window_org_ex),
    stdcall("SetWindowExtEx", 417, 4, record::set_window_ext),
    stdcall("GetWindowExtEx", 319, 2, dc::get_window_ext_ex),
    stdcall("SetViewportOrgEx", 415, 4, record::set_viewport_org),
    stdcall("GetViewportOrgEx", 317, 2, dc::get_viewport_org_ex),
    stdcall("SetViewportExtEx", 414, 4, record::set_viewport_ext),
    stdcall("GetViewportExtEx", 316, 2, dc::get_viewport_ext_ex),
    stdcall("OffsetWindowOrgEx", 333, 4, record::offset_window_org),
    stdcall("OffsetViewportOrgEx", 332, 4, record::offset_viewport_org),
    stdcall("ScaleWindowExtEx", 368, 6, record::scale_window_ext),
    stdcall("ScaleViewportExtEx", 367, 6, record::scale_viewport_ext),
    stdcall("LPtoDP", 324, 3, dc::lp_to_dp),
    stdcall("DPtoLP", 171, 3, dc::dp_to_lp),
    stdcall("SetGraphicsMode", 389, 2, dc::set_graphics_mode),
    stdcall("GetGraphicsMode", 265, 1, dc::get_graphics_mode),
    stdcall("SetWorldTransform", 419, 2, not_implemented),
    stdcall("GetWorldTransform", 321, 2, not_implemented),
    stdcall("ModifyWorldTransform", 328, 3, not_implemented),
    stdcall("GetCurrentPositionEx", 246, 2, dc::get_current_position_ex),
    stdcall("SetBoundsRect", 379, 3, dc::set_bounds_rect),
    stdcall("GetBoundsRect", 227, 3, dc::get_bounds_rect),
    stdcall("SetArcDirection", 374, 2, dc::set_arc_direction),
    stdcall("GetArcDirection", 221, 1, dc::get_arc_direction),
    stdcall("SetMapperFlags", 396, 2, record::set_mapper_flags),
    stdcall("GetNearestColor", 280, 2, dc::get_nearest_color),
    // Clipping.
    stdcall("SelectClipRgn", 370, 2, record::select_clip_rgn),
    stdcall("ExtSelectClipRgn", 205, 3, dc::ext_select_clip_rgn),
    stdcall("IntersectClipRect", 322, 5, record::intersect_clip_rect),
    stdcall("ExcludeClipRect", 200, 5, record::exclude_clip_rect),
    stdcall("OffsetClipRgn", 330, 3, record::offset_clip_rgn),
    stdcall("GetClipBox", 241, 2, dc::get_clip_box),
    stdcall("GetClipRgn", 242, 2, dc::get_clip_rgn),
    stdcall("GetRandomRgn", 293, 3, dc::get_random_rgn),
    stdcall("PtVisible", 354, 3, dc::pt_visible),
    stdcall("RectVisible", 357, 2, dc::rect_visible),
    stdcall("SetMetaRgn", 398, 1, dc::set_meta_rgn),
    stdcall("GetMetaRgn", 278, 2, dc::get_meta_rgn),
    stdcall("SelectClipPath", 369, 2, draw::select_clip_path),
    // Regions.
    stdcall("CreateRectRgn", 165, 4, rgn::create_rect_rgn_16),
    stdcall(
        "CreateRectRgnIndirect",
        166,
        1,
        rgn::create_rect_rgn_indirect,
    ),
    stdcall("CreateEllipticRgn", 145, 4, rgn::create_elliptic_rgn),
    stdcall(
        "CreateEllipticRgnIndirect",
        146,
        1,
        rgn::create_elliptic_rgn_indirect,
    ),
    stdcall("CreateRoundRectRgn", 167, 6, rgn::create_round_rect_rgn),
    stdcall("CreatePolygonRgn", 164, 3, rgn::create_polygon_rgn),
    stdcall("CreatePolyPolygonRgn", 163, 4, rgn::create_poly_polygon_rgn),
    stdcall("ExtCreateRegion", 202, 3, rgn::ext_create_region),
    stdcall("CombineRgn", 125, 4, rgn::combine_rgn),
    stdcall("EqualRgn", 198, 2, rgn::equal_rgn),
    stdcall("OffsetRgn", 331, 3, rgn::offset_rgn),
    stdcall("GetRgnBox", 296, 2, rgn::get_rgn_box),
    stdcall("GetRegionData", 295, 3, rgn::get_region_data),
    stdcall("PtInRegion", 353, 3, rgn::pt_in_region),
    stdcall("RectInRegion", 356, 2, rgn::rect_in_region),
    stdcall("SetRectRgn", 407, 5, rgn::set_rect_rgn),
    stdcall("FillRgn", 209, 3, record::fill_rgn),
    stdcall("FrameRgn", 213, 5, draw::frame_rgn),
    stdcall("InvertRgn", 323, 2, record::invert_rgn),
    stdcall("PaintRgn", 334, 2, record::paint_rgn),
    // Drawing.
    stdcall("MoveToEx", 329, 4, record::move_to),
    stdcall("LineTo", 326, 3, record::line_to),
    stdcall("Polyline", 351, 3, record::polyline),
    stdcall("PolylineTo", 352, 3, draw::polyline_to),
    stdcall("Polygon", 350, 3, record::polygon),
    stdcall("PolyPolygon", 346, 4, record::poly_polygon),
    stdcall("PolyPolyline", 347, 4, draw::poly_polyline),
    stdcall("Rectangle", 358, 5, record::rectangle),
    stdcall("RoundRect", 365, 7, record::round_rect),
    stdcall("Ellipse", 182, 5, record::ellipse),
    stdcall("Arc", 111, 9, record::arc),
    stdcall("Pie", 337, 9, record::pie),
    stdcall("Chord", 119, 9, record::chord),
    stdcall("PatBlt", 335, 6, record::pat_blt),
    stdcall("BitBlt", 114, 9, record::bit_blt),
    stdcall("StretchBlt", 423, 11, record::stretch_blt),
    stdcall("MaskBlt", 327, 12, not_implemented),
    stdcall("PlgBlt", 342, 10, not_implemented),
    stdcall("SetPixel", 402, 4, record::set_pixel),
    stdcall("SetPixelV", 404, 4, record::set_pixel_v),
    stdcall("GetPixel", 289, 3, draw::get_pixel),
    stdcall("FloodFill", 212, 4, record::flood_fill),
    stdcall("ExtFloodFill", 204, 5, record::ext_flood_fill),
    stdcall("LineDDA", 325, 6, line_dda),
    stdcall("PolyBezier", 343, 3, draw::poly_bezier),
    stdcall("PolyBezierTo", 344, 3, draw::poly_bezier_to),
    stdcall("GdiFlush", 215, 0, succeed),
    stdcall("GdiSetBatchLimit", 220, 1, batch_limit),
    stdcall("GdiGetBatchLimit", 216, 0, batch_limit),
    // Bitmaps.
    stdcall("CreateBitmap", 131, 5, bitmap::create_bitmap),
    stdcall(
        "CreateBitmapIndirect",
        132,
        1,
        bitmap::create_bitmap_indirect,
    ),
    stdcall(
        "CreateCompatibleBitmap",
        136,
        3,
        bitmap::create_compatible_bitmap,
    ),
    stdcall(
        "CreateDiscardableBitmap",
        144,
        3,
        bitmap::create_compatible_bitmap,
    ),
    stdcall("CreateDIBitmap", 143, 6, bitmap::create_di_bitmap),
    stdcall("CreateDIBSection", 142, 6, bitmap::create_dib_section),
    stdcall("GetBitmapBits", 223, 3, bitmap::get_bitmap_bits),
    stdcall("SetBitmapBits", 375, 3, bitmap::set_bitmap_bits),
    stdcall("GetDIBits", 249, 7, bitmap::get_di_bits),
    stdcall("SetDIBits", 384, 7, bitmap::set_di_bits),
    stdcall("SetDIBitsToDevice", 385, 12, record::set_di_bits_to_device),
    stdcall("StretchDIBits", 424, 13, record::stretch_di_bits),
    stdcall("GetDIBColorTable", 248, 4, bitmap::get_dib_color_table),
    stdcall("SetDIBColorTable", 383, 4, bitmap::set_dib_color_table),
    stdcall(
        "GetBitmapDimensionEx",
        224,
        2,
        bitmap::get_bitmap_dimension_ex,
    ),
    stdcall(
        "SetBitmapDimensionEx",
        376,
        4,
        bitmap::set_bitmap_dimension_ex,
    ),
    // Text.
    stdcall("CreateFontA", 149, 14, font::create_font),
    stdcall("CreateFontIndirectA", 150, 1, font::create_font_indirect),
    stdcall("GetTextMetricsA", 314, 2, font::get_text_metrics),
    stdcall(
        "GetTextExtentPoint32A",
        308,
        4,
        font::get_text_extent_point32,
    ),
    stdcall("GetTextExtentPointA", 310, 4, font::get_text_extent_point32),
    stdcall(
        "GetTextExtentExPointA",
        306,
        7,
        font::get_text_extent_ex_point,
    ),
    stdcall("TextOutA", 428, 5, record::text_out),
    stdcall("ExtTextOutA", 206, 8, record::ext_text_out),
    stdcall("GetCharWidthA", 235, 4, font::get_char_width),
    stdcall("GetCharWidth32A", 233, 4, font::get_char_width),
    stdcall("GetCharABCWidthsA", 229, 4, font::get_char_abc_widths),
    stdcall("GetTextFaceA", 312, 3, font::get_text_face),
    stdcall("EnumFontFamiliesA", 188, 4, font::enum_font_families),
    stdcall("EnumFontFamiliesExA", 189, 5, font::enum_font_families_ex),
    stdcall("EnumFontsA", 192, 4, font::enum_font_families),
    stdcall(
        "SetTextCharacterExtra",
        411,
        2,
        record::set_text_character_extra,
    ),
    stdcall(
        "GetTextCharacterExtra",
        302,
        1,
        dc::get_text_character_extra,
    ),
    stdcall("SetTextJustification", 413, 3, record::set_text_justification),
    stdcall("GetTextCharset", 303, 1, font::get_text_charset),
    stdcall("GetTextCharsetInfo", 304, 3, font::get_text_charset_info),
    stdcall("AddFontResourceA", 107, 1, font::add_font_resource),
    stdcall(
        "CreateScalableFontResourceA",
        168,
        4,
        font::create_scalable_font_resource,
    ),
    stdcall("RemoveFontResourceA", 359, 1, font::remove_font_resource),
    stdcall("GetOutlineTextMetricsA", 285, 3, font::get_outline_text_metrics),
    stdcall("GetKerningPairsA", 269, 3, font::get_kerning_pairs),
    stdcall("GetFontData", 259, 5, font::get_font_data),
    stdcall("GetGlyphOutlineA", 263, 7, font::get_glyph_outline),
    stdcall("TranslateCharsetInfo", 430, 3, font::translate_charset_info),
    stdcall(
        "GetCharacterPlacementA",
        239,
        6,
        font::get_character_placement,
    ),
    stdcall("TextOutW", 429, 5, record::text_out_w),
    stdcall("ExtTextOutW", 207, 8, record::ext_text_out_w),
    stdcall(
        "GetTextExtentPoint32W",
        309,
        4,
        font::get_text_extent_point32_w,
    ),
    stdcall(
        "GetTextExtentPointW",
        311,
        4,
        font::get_text_extent_point32_w,
    ),
    stdcall("GetCharWidthW", 238, 4, font::get_char_width_w),
    stdcall("GetCharWidth32W", 234, 4, font::get_char_width_w),
    stdcall("CreateFontW", 152, 14, not_implemented),
    stdcall("CreateFontIndirectW", 151, 1, not_implemented),
    stdcall("GetTextMetricsW", 315, 2, not_implemented),
    stdcall("GetTextFaceW", 313, 3, not_implemented),
    stdcall("EnumFontFamiliesW", 191, 4, not_implemented),
    stdcall("EnumFontFamiliesExW", 190, 5, not_implemented),
    stdcall("GetRasterizerCaps", 294, 2, font::get_rasterizer_caps),
    // Palettes.
    stdcall("CreatePalette", 159, 1, palette::create_palette),
    stdcall(
        "CreateHalftonePalette",
        153,
        1,
        palette::create_halftone_palette,
    ),
    stdcall("GetPaletteEntries", 287, 4, palette::get_palette_entries),
    stdcall("SetPaletteEntries", 401, 4, palette::set_palette_entries),
    stdcall("ResizePalette", 363, 2, palette::resize_palette),
    stdcall("AnimatePalette", 110, 4, palette::animate_palette),
    stdcall("SelectPalette", 372, 3, record::select_palette),
    stdcall("RealizePalette", 355, 1, record::realize_palette),
    stdcall(
        "GetSystemPaletteEntries",
        299,
        4,
        palette::get_system_palette_entries,
    ),
    stdcall(
        "GetSystemPaletteUse",
        300,
        1,
        palette::get_system_palette_use,
    ),
    stdcall(
        "SetSystemPaletteUse",
        409,
        2,
        palette::set_system_palette_use,
    ),
    stdcall(
        "GetNearestPaletteIndex",
        281,
        2,
        palette::get_nearest_palette_index,
    ),
    stdcall("UpdateColors", 432, 1, succeed),
    // Color spaces, printing, OpenGL and the rest.
    stdcall("CreateColorSpaceA", 134, 1, create_color_space),
    stdcall("GetColorSpace", 244, 1, get_color_space),
    stdcall("GetLogColorSpaceA", 272, 3, get_log_color_space),
    stdcall("SetColorSpace", 382, 2, nothing),
    stdcall("DeleteColorSpace", 172, 1, delete_object),
    stdcall("SetICMMode", 390, 2, nothing),
    stdcall("GetDeviceGammaRamp", 251, 2, gamma::get_device_gamma_ramp),
    stdcall("SetDeviceGammaRamp", 386, 2, gamma::set_device_gamma_ramp),
    stdcall("StartDocA", 420, 2, print::start_doc_a),
    stdcall("EndDoc", 184, 1, print::end_doc_api),
    stdcall("StartPage", 422, 1, print::start_page_api),
    stdcall("EndPage", 185, 1, print::end_page_api),
    stdcall("AbortDoc", 105, 1, print::abort_doc_api),
    stdcall("SetAbortProc", 373, 2, print::set_abort_proc_api),
    stdcall("Escape", 199, 5, record::escape_api),
    stdcall("ExtEscape", 203, 6, nothing),
    stdcall("ChoosePixelFormat", 118, 2, choose_pixel_format),
    stdcall("SetPixelFormat", 403, 3, set_pixel_format),
    stdcall("GetPixelFormat", 290, 1, get_pixel_format),
    stdcall("DescribePixelFormat", 177, 4, describe_pixel_format),
    stdcall("SwapBuffers", 427, 1, swap_buffers),
    stdcall("GdiComment", 214, 3, succeed),
    stdcall("CombineTransform", 126, 3, not_implemented),
    // Paths.
    stdcall("BeginPath", 113, 1, draw::begin_path),
    stdcall("EndPath", 186, 1, draw::end_path),
    stdcall("AbortPath", 106, 1, draw::abort_path),
    stdcall("CloseFigure", 121, 1, draw::close_figure),
    stdcall("FillPath", 208, 1, draw::fill_path),
    stdcall("StrokePath", 426, 1, draw::stroke_path),
    stdcall("StrokeAndFillPath", 425, 1, draw::stroke_and_fill_path),
    stdcall("FlattenPath", 211, 1, draw::flatten_path),
    stdcall("WidenPath", 435, 1, draw::widen_path),
    stdcall("PathToRegion", 336, 1, draw::path_to_region),
    stdcall("GetPath", 288, 4, draw::get_path),
    stdcall("SetMetaFileBitsEx", 397, 2, metafile::set_meta_file_bits_ex),
    stdcall("GetMetaFileBitsEx", 276, 3, metafile::get_meta_file_bits_ex),
    stdcall("DeleteMetaFile", 175, 1, metafile::delete_meta_file),
    stdcall("PlayMetaFile", 340, 2, record::play_meta_file),
    stdcall("GetAspectRatioFilterEx", 222, 2, dc::get_aspect_ratio_filter_ex),
    stdcall("GetFontLanguageInfo", 260, 1, font::get_font_language_info),
    // Stubs on Windows 98 SE, which fail with ERROR_CALL_NOT_IMPLEMENTED
    // for every font and range and leave the buffer as it was
    // (fixtures/probe-get-char-abc-widths-float). Smart Steps 3rd Grade
    // calls the A one on its title screen.
    stdcall("GetCharABCWidthsFloatA", 230, 4, not_implemented),
    stdcall("GetCharABCWidthsFloatW", 231, 4, not_implemented),
    // A stub on Windows 98 SE, for every font
    // (fixtures/probe-get-char-abc-widths-w). Disney's Magic Artist
    // Studio calls it as it lays out text.
    stdcall("GetCharABCWidthsW", 232, 4, not_implemented),
    stdcall("GetEnhMetaFileA", 252, 1, emf::get_enh_meta_file),
    stdcall("SetEnhMetaFileBits", 387, 2, emf::set_enh_meta_file_bits),
    stdcall("GetEnhMetaFileBits", 253, 3, emf::get_enh_meta_file_bits),
    stdcall("GetEnhMetaFileHeader", 256, 3, emf::get_enh_meta_file_header),
    stdcall("PlayEnhMetaFile", 338, 3, emf::play_enh_meta_file),
    stdcall("DeleteEnhMetaFile", 174, 1, emf::delete_enh_meta_file),
    stdcall("CreateMetaFileA", 157, 1, record::create_meta_file),
    stdcall("CloseMetaFile", 122, 1, record::close_meta_file),
    stdcall("CopyMetaFileA", 129, 2, record::copy_meta_file),
    stdcall("CloseEnhMetaFile", 120, 1, record::close_enh_meta_file),
    stdcall(
        "GetEnhMetaFilePaletteEntries",
        257,
        3,
        record::get_enh_meta_file_palette_entries,
    ),
    stdcall("SetWinMetaFileBits", 416, 4, convert::set_win_meta_file_bits),
    stdcall("CreateEnhMetaFileA", 147, 4, record::create_enh_meta_file),
];

crate::state_fields!(Pen {
    style,
    width,
    color,
    ext,
    brush_style,
    hatch,
    dashes,
    log
});
crate::state_fields!(Pattern {
    width,
    height,
    pixels,
    mono
});
crate::state_fields!(Brush {
    style,
    color,
    hatch,
    pattern,
    usage
});
crate::state_fields!(Font { log });
crate::state_fields!(Dib {
    bits,
    header,
    colors,
    masks,
    top_down,
    compression,
    section,
    offset
});
crate::state_fields!(Bitmap {
    width,
    height,
    bpp,
    planes,
    stride,
    bits,
    masks,
    display,
    dib,
    dc,
    dimension,
    fresh
});
crate::state_fields!(Palette {
    entries,
    mapping,
    nearest,
    screen,
    placed
});
crate::state_fields!(Object {
    kind,
    stock,
    pid,
    deleted
});
crate::state_fields!(State {
    objects,
    next,
    system_palette,
    font_files,
    system_use,
    system_owner,
    static_use,
    primary_palette,
    last_realized,
    upload_colors,
    deleted_dcs
} skip {
    kept_table,
    metafile_dcs
});
super::state_variants!(Kind {
    Pen { pen },
    Brush { brush },
    Font { font },
    Bitmap { bitmap },
    Palette { palette },
    Region { region },
    Dc { dc },
    ColorSpace { data },
    MetaFile { data },
    EnhMetaFile { data, file },
    MetaDc { meta },
});

#[cfg(test)]
mod state_tests {
    use super::*;
    use crate::savestate::{Reader, State, Writer};

    /// A pen in a W32 section of a version before 215, which had no
    /// LOGPEN: its fields without `log`.
    fn pen_before_215(w: &mut Writer, style: u32, width: i32, color: u32) {
        style.save(w);
        width.save(w);
        color.save(w);
        false.save(w);
        0u32.save(w);
        0u32.save(w);
        Vec::<u32>::new().save(w);
    }

    /// Pens of a state saved before 215 (at 212, before the Winsock
    /// stream handles, or at 214, the last version before 215) load
    /// without a LOGPEN, and the bytes after one are the next pen's: read
    /// as a LOGPEN, the second pen's style would be the first's LOGPEN
    /// length.
    #[test]
    fn pens_of_a_state_before_215_load_without_a_logpen() {
        for version in [212, 214] {
            let mut w = Writer::new();
            w.section(b"TEST", version, |w| {
                pen_before_215(w, PS_SOLID, 3, 0x12_3456);
                pen_before_215(w, PS_DOT, 1, 0xFF);
            });
            let mut r = Reader::new(&w.buf);
            let mut r = r.section_of(b"TEST", &[version, 215]).unwrap();
            let (mut a, mut b) = (Pen::default(), Pen::default());
            a.load(&mut r).unwrap();
            b.load(&mut r).unwrap();
            assert!(r.is_empty(), "version {version}");
            assert_eq!(a.log(), [PS_SOLID, 3, 0, 0x12_3456]);
            assert_eq!(b.log(), [PS_DOT, 1, 0, 0xFF]);
        }
    }

    /// The pens of a state before 215 whose LOGPEN differs from their
    /// drawn values get 98 SE's: the stock NULL_PEN 0 wide and white,
    /// not the 1 wide and black it draws with, and an ExtCreatePen pen
    /// its line style alone, as wide both ways ("stock NULL_PEN",
    /// "ExtCreatePen geometric square miter dash: ... LOGPEN style
    /// 00000001 width 4,4" in results-extpen-win98se-86box.txt).
    #[test]
    fn stock_and_ext_pens_of_a_state_before_215_give_98_ses_logpen() {
        let null = Pen {
            style: PS_NULL,
            width: 1,
            ..Pen::default()
        };
        assert_eq!(null.log_of(Some(NULL_PEN as usize)), [PS_NULL, 0, 0, 0xFF_FFFF]);
        assert_eq!(null.log_of(None), [PS_NULL, 1, 0, 0]);
        let ext = Pen {
            style: PS_GEOMETRIC | PS_DASH | 0x200 | 0x2000,
            width: 4,
            color: 0x12_3456,
            ext: true,
            ..Pen::default()
        };
        assert_eq!(ext.log_of(None), [PS_DASH, 4, 4, 0x12_3456]);
        let cosmetic = Pen {
            style: PS_SOLID,
            width: 1,
            color: 0x56_3412,
            ext: true,
            ..Pen::default()
        };
        assert_eq!(cosmetic.log_of(None), [PS_SOLID, 0, 0, 0x56_3412]);
    }
}
