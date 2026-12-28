//! Logical palettes and the system palette.
//!
//! In a mode of 32, 24 or 16 bits a pixel a palette only says what
//! PALETTEINDEX colors and DIB_PAL_COLORS tables are: realizing one
//! changes nothing on the screen.
//!
//! On a desktop of 256 colours (`windows_color_depth=8`), and in an 8-bit
//! mode DirectDraw set, the screen's pixels are indices into the system
//! palette, which the DAC holds, as with a palette display driver of
//! Windows 3.1 and 95. Its 20 static colors are at its ends (2 with
//! SYSPAL_NOSTATIC), and realizing a logical palette maps each of its
//! entries to an entry of the system palette:
//!
//! - An entry with PC_EXPLICIT is the system palette's entry its low
//!   word names.
//! - In the foreground (the primary palette, the one GDISelectPalette last
//!   selected with wBkg FALSE, as USER's SelectPalette does on a palette
//!   device for a DC of the foreground window without bForceBackground),
//!   every entry but the static ones is the palette's to take, whichever
//!   palette took it before. An entry without PC_RESERVED or PC_NOCOLLAPSE
//!   takes the static entry of its color if there is one, and the others take
//!   entries from the bottom up, in order, each getting the palette's color,
//!   where entries of the same color without those flags share one, or the
//!   entry of an earlier one that isn't PC_RESERVED; the entries it doesn't
//!   use are then free. A free entry that keeps another palette's color, or
//!   one a palette in the background holds, isn't shared. Windows 95 OSR2.5
//!   and 98 SE do this (#2139's probes): a palette realized in the foreground
//!   after another one, kept or deleted, with free entries above it and a
//!   palette in the background holding some, takes the entries from 10 up.
//!   #2024's probe on Windows 95 OSR2.5, which read the mapping from the DDBs
//!   a 16-bit program made, saw the free entries taken first; the same steps
//!   in a Win32 program that read the system palette gave 10 up (#2136).
//! - In the background a palette has two tables. Its mapping is the one it
//!   will have in the foreground, by the same rules, and SetPixel and a DDB
//!   drawn through it take that, so the DDB shows its colors then. Windows
//!   98 SE does this, whatever the palette in front holds in those entries
//!   (fixtures/probe-background-palette). On Windows 95 OSR2.5 a 16-bit
//!   program's DDBs shared the entries of another palette with the same
//!   colors (#2024), which 98 SE doesn't do in the mapping.
//! - The other table is what the screen shows of it for now (`show_behind`,
//!   `Palette::screen`): DIBs, PALETTEINDEX brushes and text in a window go
//!   by it. In order, an entry without PC_RESERVED or PC_NOCOLLAPSE shares
//!   a static entry of its color, or another one that isn't PC_RESERVED,
//!   and the others take the free entries, whose colors change to theirs.
//!   Once none is left, an entry shows the nearest color it can share, and
//!   a PC_RESERVED one has entry 0 (Windows 98 SE, the same probe).
//! - That table holds until a realization in the foreground changes
//!   something or comes after the last realized palette was deleted or got
//!   new colors, or another palette becomes the primary one: realizing the
//!   palette in the background again does nothing until then
//!   (`Palette::placed`). After that, brushes, text and blits of DDBs go by
//!   the mapping, and DIBs still by the table (the same probe, "behind
//!   another now"). Where a third palette was realized behind since, these
//!   go by that one's entries on Windows 98 SE, which this doesn't model
//!   ("two behind with the same colours"). New colors take free entries
//!   too, and the entries the palette had stay taken (the same probe, "new,
//!   other colours").
//! - The primary palette is known by its handle. Once it is deleted, the
//!   next palette made gets that handle and with it the foreground,
//!   whichever window's DC it is realized in, or a memory DC. One made
//!   before that stays in the background (the same probe, "made before the
//!   old one is deleted" and "made after"). On Windows 98 SE another object
//!   made first gets the handle, such as a brush, which this doesn't model.
//!   A mode of more colours ends it (`display_left_palette`).
//! - A PC_RESERVED entry is its palette's alone, and AnimatePalette
//!   changes it, where the screen has it.
//! - When no entry is left for the mapping, a PC_RESERVED entry has entry
//!   0, and any other the entry of the nearest color of the static ones and
//!   those the mapping gave the palette's colors, in the background as in
//!   the foreground.
//! - SetSystemPaletteUse with SYSPAL_NOSTATIC frees every entry but black
//!   and white, those of the palette in front too, at each call. The next
//!   palette realized takes them, in front or behind, but the one realized
//!   last needs UnrealizeObject first, or realizing it does nothing. Going
//!   back to SYSPAL_STATIC frees none. Both leave the mappings as they are,
//!   and an animated palette shows its new colors again only once it has
//!   entries (Windows 98 SE, the same probe's `bgpal5` and `bgpal6`).
//!
//! These rules map a palette the first time it is realized. Later
//! realizations keep that mapping, in the foreground and in the
//! background, even where another palette now holds some of its colors
//! or has made its entries PC_RESERVED: in the foreground its colors go
//! back into its entries. What the screen shows of it in the background is
//! worked out again each time. UnrealizeObject, SetPaletteEntries and
//! ResizePalette make the next realization map it from scratch. So a
//! bitmap drawn through a palette keeps meaning the same entries of it.
//! Windows 95 OSR2.5 does all this (#2038's probes), apart from
//! SetPaletteEntries followed by a realization in the foreground, which
//! kept the entries (#2041).
//!
//! RealizePalette returns how many of the palette's entries have another
//! entry of the system palette on the screen than at its last realization,
//! counting from entry 0 for one that had none, or got a new color from
//! SetPaletteEntries since. A realization in the
//! foreground that maps from scratch counts them all. So a palette in the
//! background still counts none after UnrealizeObject where it gets the
//! same entries (fixtures/probe-enh-metafile, "four colours in the
//! background again"), and one that comes back to the foreground with its
//! entries as they were counts none though its colors go back into all of
//! them (fixtures/probe-ddraw-exclusive-palette, "game realizes" after
//! "behind after one entry"). That is Windows 98 SE; the counts of
//! fixtures/probe-background-palette are the same rule. When the primary
//! palette moved entries or changed colors in a window's DC, USER sends
//! WM_PALETTECHANGED to the top-level windows (as Wine's
//! UserRealizePalette does; no probe has shown whether Windows sends it
//! when only colors changed). Realizing the palette realized last again
//! does nothing until its entries change.
//!
//! On such a device an RGB color takes the nearest static color, with
//! one exception: a solid brush of a color that isn't one of the 20
//! static ones fills with an 8x8 ordered dither of the 16 VGA colors
//! (`dither_levels`), even when the realized palette has the color. So
//! FillRect, PatBlt and the inside of Rectangle dither, on the screen
//! and in a DDB. Pens, text and its opaque background, SetPixel, and
//! PALETTEINDEX and PALETTERGB colors don't, nor anything drawn in a
//! DIB section. The pattern's origin is the DC's (the window's), moved
//! by the brush origin.

use super::{
    DEFAULT_PALETTE, ERROR_INVALID_HANDLE, ERROR_INVALID_PARAMETER, FALSE, Kind, Palette, TRUE,
    add, dc, gdi, init, set_error, static_colors,
};
use crate::cpu::Cpu;
use crate::win32::user32::{read_words, write_words};

pub const PC_RESERVED: u8 = 1;
pub const PC_EXPLICIT: u8 = 2;
pub const PC_NOCOLLAPSE: u8 = 4;
pub const SYSPAL_ERROR: u32 = 0;
pub const SYSPAL_STATIC: u32 = 1;
pub const SYSPAL_NOSTATIC: u32 = 2;
const CLR_INVALID: u32 = 0xFFFF_FFFF;

/// The W32 section's version that saves which entries of a palette
/// share the entry of their nearest color (`Palette::nearest`). An older
/// state's palettes load without, and the first of the entries sharing
/// one gives it its color.
pub const NEAREST_SAVED: u16 = 105;

/// The W32 section's version that saves which entry of the system palette
/// each entry of a palette has on the screen (`Palette::screen`).
pub const SCREEN_SAVED: u16 = 254;
/// `State::last_realized` once that palette was deleted or got new colors.
const LAST_LOST: u32 = u32::MAX;

/// What an entry of the system palette is.
pub const USE_FREE: u8 = 0;
pub const USE_STATIC: u8 = 1;
/// A logical palette's color, which others of the same color share.
pub const USE_SHARED: u8 = 2;
/// A PC_RESERVED entry's, which is its palette's alone.
pub const USE_RESERVED: u8 = 3;

fn entry_of(w: u32) -> [u8; 4] {
    w.to_le_bytes()
}

fn word_of(e: [u8; 4]) -> u32 {
    u32::from_le_bytes(e)
}

/// An entry's color as a COLORREF.
fn rgb(e: [u8; 4]) -> u32 {
    e[0] as u32 | (e[1] as u32) << 8 | (e[2] as u32) << 16
}

/// Whether the system palette's entry `i` is a static color under a
/// SetSystemPaletteUse setting: 20 are with SYSPAL_STATIC, black and
/// white with SYSPAL_NOSTATIC.
fn is_static(static_use: u32, i: usize) -> bool {
    if static_use == SYSPAL_NOSTATIC {
        i == 0 || i == 255
    } else {
        !(10..246).contains(&i)
    }
}

/// What the system palette's entries are with nothing realized.
pub fn static_uses(static_use: u32) -> Vec<u8> {
    (0..256)
        .map(|i| {
            if is_static(static_use, i) {
                USE_STATIC
            } else {
                USE_FREE
            }
        })
        .collect()
}

/// Whether the screen GDI draws on is a palette device, its pixels
/// indices into the system palette: a desktop of 256 colours, or an
/// 8-bit mode DirectDraw set (`screen::gdi_mode`).
pub fn palette_device(cpu: &Cpu) -> bool {
    crate::win32::screen::gdi_mode(cpu).is_some_and(|m| m.bpp == 8)
}

/// The system palette's colors, as COLORREFs: the colors of a desktop of
/// 256 colours.
pub fn system_colors(cpu: &mut Cpu) -> Vec<u32> {
    init(cpu);
    gdi(cpu).system_palette.iter().map(|&e| rgb(e)).collect()
}

/// Put the system palette in the DAC, on a palette device
/// (`palette_device`): in an 8-bit mode DirectDraw set too, as GDI's
/// palette manager on Windows 95 and 98 sets the hardware's palette
/// whatever set the mode.
pub fn show_system_palette(cpu: &mut Cpu) {
    show_system_entries(cpu, 0, 255);
}

/// Put the system palette's entries `first..=last` in the DAC, as
/// `show_system_palette` does.
fn show_system_entries(cpu: &mut Cpu, first: usize, last: usize) {
    if !palette_device(cpu) {
        return;
    }
    let colors = system_colors(cpu);
    crate::win32::screen::set_colors(cpu, first, &colors[first..=last.min(255)]);
}

/// Realize the entries `entries` (red, green, blue and PALETTEENTRY
/// flags) in the foreground, through the logical palette `hpal`, on a
/// palette device: as Windows 98 SE's DirectDraw shows the palette of a
/// primary surface below exclusive mode (#2113). The palette is made
/// the first time (`hpal` 0), and its handle returned: the caller keeps
/// it for the next realization, and lets it go with `entries_gone`.
///
/// The usual rules map the entries the first time (see the module's
/// comment): Bedlam's 255 PC_RESERVED entries with SYSPAL_NOSTATIC take
/// entries 1 to 254, each one above its own index, and its window shows
/// its colors that way on Windows 98 SE; an identity palette (the
/// static colors without flags at the ends, PC_NOCOLLAPSE between)
/// keeps its indices. Later realizations keep that mapping and put the
/// new colors in the same entries, as SetPaletteEntries and a
/// realization in the foreground do on Windows 95 (#2041). Mapping from
/// scratch each time would move entries: the static white at the end
/// of an identity palette would take the entry a white between them got
/// the time before. SetSystemPaletteUse makes it map again. The palette
/// that was the primary one stays so, and nothing tells the windows (no
/// WM_PALETTECHANGED). Entries of the same color don't share one, as they
/// can get different colors later.
pub fn realize_entries(cpu: &mut Cpu, hpal: u32, entries: &[[u8; 4]]) -> u32 {
    if !palette_device(cpu) || entries.is_empty() {
        return hpal;
    }
    init(cpu);
    let kept = match gdi(cpu).get_mut(hpal) {
        Some(super::Object {
            kind: Kind::Palette { palette },
            ..
        }) => {
            if palette.entries.len() != entries.len() {
                palette.clear_mapping();
            }
            palette.entries = entries.to_vec();
            // New colors are realized even where the mapping stays.
            palette.placed.0 = false;
            true
        }
        _ => false,
    };
    let hpal = if kept {
        hpal
    } else {
        let palette = Palette {
            entries: entries.to_vec(),
            ..Palette::default()
        };
        super::add(cpu, Kind::Palette { palette })
    };
    if hpal == 0 {
        return 0;
    }
    unrealize(cpu, hpal);
    let primary = std::mem::replace(&mut gdi(cpu).primary_palette, hpal);
    realize_handle(cpu, hpal, false);
    gdi(cpu).primary_palette = primary;
    hpal
}

/// The palette `hpal` `realize_entries` made goes, with what it was
/// for. Its entries of the system palette stay taken, as no palette's.
pub fn entries_gone(cpu: &mut Cpu, hpal: u32) {
    if hpal != 0 && gdi(cpu).palette(hpal).is_some() {
        super::free(cpu, hpal);
    }
}

/// How colors become the pixels of a palette device (`Surface::device`)
/// in a DC: through its logical palette's entries, mapped to the system
/// palette, and the static colors.
#[derive(Clone, Debug, PartialEq)]
pub struct DeviceMap {
    /// The system palette's index of each of the logical palette's
    /// entries, and their colors.
    pub map: Vec<u8>,
    pub logical: Vec<u32>,
    /// The static colors, and their indices.
    pub statics: Vec<(u32, u8)>,
    /// Whether the logical palette is the stock DEFAULT_PALETTE.
    pub default: bool,
    /// The system palette's colors and indices, when the blit's colors go
    /// to the nearest of them (`on_screen`).
    pub shown: Option<Vec<(u32, u8)>>,
    /// Which of the logical palette's entries have PC_EXPLICIT: their
    /// `logical` color is the index they name.
    explicit: Vec<bool>,
    /// The entries that a palette in the background got on the screen
    /// (`on_screen`), and whether they hold (`Palette::placed`).
    behind: Option<Vec<u8>>,
    placed: bool,
    hpal: u32,
}

impl DeviceMap {
    /// The map of the logical palette `hpal`: as it was realized, or for
    /// one that wasn't, its colors' nearest in the system palette.
    pub fn new(cpu: &mut Cpu, hpal: u32) -> DeviceMap {
        init(cpu);
        let state = gdi(cpu);
        let system = &state.system_palette;
        let uses = &state.system_use;
        let statics: Vec<(u32, u8)> = (0..256)
            .filter(|&i| uses.get(i) == Some(&USE_STATIC))
            .map(|i| (rgb(system[i]), i as u8))
            .collect();
        let default = hpal == state.stock(DEFAULT_PALETTE);
        let (logical, explicit, mut map) = match state.palette(hpal) {
            Some(p) => (
                p.entries.iter().map(|&e| rgb(e)).collect::<Vec<u32>>(),
                p.entries.iter().map(|e| e[3] & PC_EXPLICIT != 0).collect(),
                p.mapping.clone(),
            ),
            None => (Vec::new(), Vec::new(), Vec::new()),
        };
        if map.len() != logical.len() {
            let taken: Vec<(u32, u8)> = (0..256)
                .filter(|&i| uses.get(i).is_some_and(|&u| u != USE_FREE))
                .map(|i| (rgb(system[i]), i as u8))
                .collect();
            map = logical.iter().map(|&c| nearest_of(&taken, c)).collect();
        }
        DeviceMap {
            map,
            logical,
            statics,
            default,
            shown: None,
            explicit,
            behind: None,
            placed: false,
            hpal,
        }
    }

    /// A value of an 8-bit bitmap of GDI's blitted to the screen. With
    /// a logical palette in the background (`on_screen`), a value one of
    /// its entries maps to stands for that entry's color, and where the
    /// system palette shows another color there it takes the entry of
    /// the nearest color shown. Other values, and all of them through a
    /// palette in the foreground or none, are the system palette's
    /// entries as they are. So is a value a PC_EXPLICIT entry names,
    /// whose `logical` color is that index and which stands for the
    /// system palette's entry itself, and one that several entries map
    /// to where one of them has the color shown there (neither case was
    /// measured).
    ///
    /// Windows 95 OSR2.5 does so with a Voodoo 3's driver: a bitmap from
    /// CreateCompatibleBitmap that a DIB was drawn into through a
    /// palette in the background, one CreateBitmap made from its
    /// GetBitmapBits, and one SetBitmapBits filled with them all show
    /// the same pixels. BitBlt to a window whose DC has that palette
    /// selected with bForceBackground and realized shows the nearest
    /// colors to the palette's; with no palette selected it shows the
    /// colors the system palette holds at the values' entries. Memphis
    /// Math draws its toolbar's buttons so, from bitmaps CreateBitmap
    /// made. The bitmap keeps nothing of the palette it was drawn
    /// through.
    pub fn bitmap_value(&self, v: u32) -> u32 {
        let Some(shown) = &self.shown else {
            return v;
        };
        if let Some(behind) = &self.behind {
            // As Windows 98 SE shows it (fixtures/probe-background-palette,
            // "blt"). A static entry stands for itself, whatever maps to it
            // (`bgpal5`, "UnrealizeObject once, another between"). Where
            // several colors map to an entry, the last one that has another
            // entry on the screen counts (`bgpal6`, "no flags, static
            // colours back").
            if self.statics.iter().any(|&(_, i)| i as u32 == v) {
                return v;
            }
            if !self.placed {
                return v;
            }
            let moved = |&k: &usize| {
                self.map[k] as u32 == v
                    && behind[k] as u32 != v
                    && self.explicit.get(k) != Some(&true)
            };
            let last = (0..self.map.len()).rev().find(moved);
            return last.map_or(v, |k| behind[k] as u32);
        }
        let here = shown.get(v as usize).map(|&(c, _)| c);
        let mut first = None;
        for (k, &m) in self.map.iter().enumerate() {
            if m as u32 != v {
                continue;
            }
            if self.explicit.get(k) == Some(&true) || here == Some(self.logical[k]) {
                return v;
            }
            first.get_or_insert(k);
        }
        first.map_or(v, |k| nearest_of(shown, self.logical[k]) as u32)
    }

    /// The map of a blit to the screen. With a logical palette in the
    /// background its entries map to the system palette's entries a
    /// realization in the foreground would give them, which may hold
    /// other colors for now (see the module's comment). What
    /// draws on the screen goes by the entries the palette got there
    /// (`behind`). On Windows 95 OSR2.5 StretchDIBits of DIB_RGB_COLORS
    /// takes the nearest of all the colors the system palette has, which
    /// Windows 98 SE doesn't; that is left for a palette that wasn't
    /// realized yet.
    pub fn on_screen(mut self, cpu: &mut Cpu) -> DeviceMap {
        let state = gdi(cpu);
        if !self.default && self.hpal != state.primary_palette && !self.logical.is_empty() {
            let system = &state.system_palette;
            self.shown = Some((0..256).map(|i| (rgb(system[i]), i as u8)).collect());
            if let Some(p) = state.palette(self.hpal)
                && p.mapping.len() == self.logical.len()
                && p.screen.len() == self.logical.len()
            {
                self.behind = Some(p.screen.0.clone());
                // SetSystemPaletteUse makes the other palettes look for
                // entries again, but what the one realized last has holds
                // (fixtures/probe-background-palette, `bgpal5`, "no
                // UnrealizeObject").
                self.placed = *p.placed || state.last_realized == self.hpal;
            }
        }
        self
    }

    /// The index `i` of a DIB_PAL_COLORS table: the logical palette's
    /// entry, or its first one past its end
    /// (fixtures/probe-dib-explicit-palette). In the background on the
    /// screen, the entry it got there, also where that no longer holds
    /// (fixtures/probe-background-palette, "dibpal").
    pub fn index(&self, i: usize) -> u32 {
        let map = self.behind.as_ref().unwrap_or(&self.map);
        let entry = map.get(i).or(map.first());
        entry.map_or(0, |&e| e as u32)
    }

    /// GetNearestColor of a PALETTEINDEX or PALETTERGB `color`: the
    /// palette's own color, whether the screen shows it or not, and its
    /// first one past its end. Windows 98 SE does so with a palette in
    /// front, behind and never realized, in a window's DC and in a memory
    /// DC (fixtures/probe-background-palette, "nearest"). None for the
    /// default palette and a PC_EXPLICIT entry.
    pub fn own_color(&self, color: u32) -> Option<u32> {
        if self.default || self.logical.is_empty() {
            return None;
        }
        let k = match color >> 24 {
            1 => (color & 0xFFFF) as usize,
            2 => super::surface::nearest(&self.logical, color & 0xFF_FFFF) as usize,
            _ => return None,
        };
        let k = if k < self.logical.len() { k } else { 0 };
        (self.explicit.get(k) != Some(&true)).then(|| self.logical[k])
    }

    /// PALETTEINDEX(`i`) as drawn: on the screen with the palette in the
    /// background (`on_screen`), what a bitmap's value of its entry in the
    /// mapping shows (`bitmap_value`): the entry it has there, or the one in
    /// the mapping once that no longer holds. For a palette not realized yet
    /// whose entry shows another color, the nearest of the colors shown.
    /// Windows 95 OSR2.5 and 98 SE draw so in a window with PALETTEINDEX and
    /// PALETTERGB brushes and pens when a palette in front has taken every
    /// free entry, and SetPixel there puts the entry
    /// (fixtures/probe-enh-metafile, EMF16.EXE, "four colours in the
    /// background"). A PC_EXPLICIT entry draws the system palette's entry it
    /// names: its `logical` color is that index, not a color to look for.
    /// That is main's behaviour, which no probe or document here shows for 98
    /// SE (#4792). An index past the palette's end draws its first entry
    /// (fixtures/probe-mono-mask-palette, "a palette of 16 entries").
    pub fn index_drawn(&self, i: usize) -> u32 {
        match self.map.len() {
            0 => 0,
            n => {
                let k = if i < n { i } else { 0 };
                if self.explicit.get(k) == Some(&true) {
                    return self.map[k] as u32;
                }
                if self.behind.is_some() {
                    return self.bitmap_value(self.map[k] as u32);
                }
                self.through_screen(self.logical[k], self.map[k], self.logical[k])
            }
        }
    }

    /// An RGB color, as pens, brushes and text draw it: the entry of the
    /// nearest of the 20 static colors. With SYSPAL_NOSTATIC it is the
    /// same entry, whatever color the program's palette put there
    /// (fixtures/probe-mono-mask-palette: magenta is 253).
    pub fn solid(&self, color: u32) -> u32 {
        if self.statics.len() < 20 {
            let entry = super::surface::nearest(static_colors(), color);
            return if entry < 10 { entry } else { entry + 236 };
        }
        nearest_of(&self.statics, color) as u32
    }

    /// A solid brush of the RGB color `color`, as Windows 95's display
    /// drivers realize one on a palette device: one of the 20 static
    /// colors is solid (None), any other an 8x8 pattern of the 16 VGA
    /// colors (`dither_levels`), each as its static entry, rows from the
    /// top.
    pub fn dither(&self, color: u32) -> Option<Vec<u32>> {
        if static_colors().contains(&color) {
            return None;
        }
        let level = |l: u8| [0u32, 0x80, 0xFF][l as usize];
        let rgb = |l: [u8; 3]| level(l[0]) | level(l[1]) << 8 | level(l[2]) << 16;
        Some(dither_levels(color).iter().map(|&l| self.solid(rgb(l))).collect())
    }

    /// PALETTERGB: the logical palette's nearest entry, as drawn
    /// (`index_drawn`; "PALETTERGB brushes").
    pub fn palette_rgb(&self, color: u32) -> u32 {
        if self.logical.is_empty() {
            return self.solid(color);
        }
        self.index_drawn(super::surface::nearest(&self.logical, color) as usize)
    }

    /// A DIB's or bitmap's color `color` in a blit: the nearest of the
    /// logical palette's colors and the static ones. `hint` is the
    /// pixel's index in its color table: where the logical palette has
    /// the same color at the same index, that entry, so a DIB whose
    /// table is the palette keeps its indices even where colors repeat.
    /// On the screen with the palette in the background (`on_screen`), the
    /// nearest of the palette's own colors gives the entry it got there, and
    /// the static ones don't count (fixtures/probe-background-palette,
    /// "dibrgb", "diboff" and "static colours"). For a palette not realized
    /// yet, the other colors take the nearest of the system palette's.
    pub fn blit_color(&self, color: u32, hint: Option<u32>) -> u32 {
        if let Some(i) = hint
            && self.logical.get(i as usize) == Some(&color)
        {
            return match &self.behind {
                Some(behind) => behind[i as usize] as u32,
                None => self.through_screen(color, self.map[i as usize], color),
            };
        }
        if let (Some(shown), None) = (&self.shown, &self.behind) {
            return nearest_of(shown, color) as u32;
        }
        let mut best = (u32::MAX, 0);
        let candidates = self
            .logical
            .iter()
            .zip(self.behind.as_ref().unwrap_or(&self.map))
            .map(|(&c, &i)| (c, i))
            .chain(self.statics.iter().copied().filter(|_| self.behind.is_none()));
        for (c, i) in candidates {
            let d = distance(c, color);
            if d < best.0 {
                best = (d, i as u32);
                if d == 0 {
                    break;
                }
            }
        }
        best.1
    }

    /// The system palette's entry `index` of the logical color `chosen`,
    /// picked for the color `color`; on the screen with the palette in
    /// the background (`on_screen`), where the entry shows another
    /// color, the nearest of the colors shown instead.
    fn through_screen(&self, chosen: u32, index: u8, color: u32) -> u32 {
        match &self.shown {
            Some(shown) if shown[index as usize].0 != chosen => nearest_of(shown, color) as u32,
            _ => index as u32,
        }
    }

    /// A pixel of a DIB or bitmap of more than 8 bits a pixel, of the
    /// color `color`, in a blit, StretchDIBits or SetDIBitsToDevice.
    ///
    /// Windows 98 maps these through an inverse color table of 5 bits a
    /// channel: the pixel's color counts as the cell of the 32x32x32
    /// cube its top 5 bits of red, green and blue name, so every color
    /// of a cell draws the same. Each cell takes:
    ///
    /// - with a logical palette selected, the entry nearest (sum of the
    ///   squared differences) to the cell's middle, 8 c + 4 for each
    ///   5-bit channel c; the first entry of those equally near. Only the
    ///   logical palette's entries count, not the static colors.
    /// - with the default palette, one of the 16 VGA colors: the nearest
    ///   to the cell's corner, 8 c, the later of those equally near (in
    ///   the order black, the 6 dark colors, silver, grey, the 6 bright
    ///   ones, white), with 255 in a color's channel counting as 250.
    ///   The four other static colors aren't drawn.
    ///
    /// Read back pixel by pixel on Windows 98 SE, every one of the 32768
    /// cells through the halftone palette, a palette of 64 colors and the
    /// default palette, with StretchDIBits, SetDIBitsToDevice and BitBlt
    /// from a DIB section alike. The 250 is fitted: 249 and 250 give
    /// every cell, 248 and 251 to 255 miss 99 to 456 of them, all near
    /// silver. No rule without a fitted number gives the table: other
    /// metrics (L1, L-infinity, cubes, weighted squares), other points
    /// of the cell (8 c + 1 to 7, 8 c + c / 4), the colors cut to 5 or 6
    /// bits, and other values of grey and silver all miss cells. Adding
    /// 834 to 881 to silver's distance fits as well as the 250 does.
    /// A DIB of 8 bits or fewer goes by `blit_color` instead.
    pub fn deep_color(&self, color: u32) -> u32 {
        let cell = |s: u32| (color >> s) & 0xF8;
        if self.default && self.logical.len() == VGA_OF_DEFAULT.len() + 4 {
            let corner = cell(0) | cell(8) << 8 | cell(16) << 16;
            let full = |c: u32| {
                let ch = |s: u32| match (c >> s) & 0xFF {
                    0xFF => 250,
                    v => v,
                };
                ch(0) | ch(8) << 8 | ch(16) << 16
            };
            let mut best = (u32::MAX, 0);
            for &i in &VGA_OF_DEFAULT {
                let d = distance(full(self.logical[i]), corner);
                if d <= best.0 {
                    best = (d, i);
                }
            }
            return self.map[best.1] as u32;
        }
        if self.logical.is_empty() {
            return self.solid(color);
        }
        let middle = (cell(0) + 4) | (cell(8) + 4) << 8 | (cell(16) + 4) << 16;
        // For a palette in the background that wasn't realized yet the
        // cell's middle takes the nearest color shown, as `blit_color` takes
        // a color. Windows 98 SE draws entry 0 with such a palette, however
        // it draws (fixtures/probe-background-palette, "never realized").
        if let (Some(shown), None) = (&self.shown, &self.behind) {
            return nearest_of(shown, middle) as u32;
        }
        let mut best = (u32::MAX, 0);
        for (i, &c) in self.logical.iter().enumerate() {
            let d = distance(c, middle);
            if d < best.0 {
                best = (d, i);
            }
        }
        // On the screen in the background, the entry it got there
        // (fixtures/probe-background-palette, "dib24").
        self.behind.as_ref().unwrap_or(&self.map)[best.1] as u32
    }
}

/// The default palette's entries of the 16 VGA colors, in their VGA
/// order: all but its entries 8, 9, 10 and 11 (the four colors of the
/// 20 static ones that aren't VGA colors).
const VGA_OF_DEFAULT: [usize; 16] = [0, 1, 2, 3, 4, 5, 6, 7, 12, 13, 14, 15, 16, 17, 18, 19];

/// The color a PC_EXPLICIT entry that names `n` has where no hardware
/// palette holds it, on surfaces of more than 8 bits a pixel and in the
/// tables of DIB sections on such a desktop: the 16 VGA colors, over and
/// over (fixtures/probe-dib-explicit-palette).
pub fn explicit_color(n: u32) -> u32 {
    super::static_colors()[VGA_OF_DEFAULT[n as usize & 15]]
}

/// The ordered dither's thresholds, 0 to 63, rows from the top.
const BAYER: [[u8; 8]; 8] = [
    [0, 32, 8, 40, 2, 34, 10, 42],
    [48, 16, 56, 24, 50, 18, 58, 26],
    [12, 44, 4, 36, 14, 46, 6, 38],
    [60, 28, 52, 20, 62, 30, 54, 22],
    [3, 35, 11, 43, 1, 33, 9, 41],
    [51, 19, 59, 27, 49, 17, 57, 25],
    [15, 47, 7, 39, 13, 45, 5, 37],
    [63, 31, 55, 23, 61, 29, 53, 21],
];

/// The 8x8 pattern Windows 95's display drivers make of a solid brush of
/// `color` on a palette device: for each pixel, rows from the top, its
/// red, green and blue as levels 0, 1 and 2 (0, 0x80 and 0xFF), which
/// make one of the 16 VGA colors.
///
/// A channel `v` counts as `h` = 2 * ((v + 1) / 4) sixty-fourths of
/// 0x80, so 0 to 128. A color with no channel above 64 mixes the dark
/// colors: a pixel's channel is 1 where its threshold is at least
/// 64 - h. Otherwise the brightest channel's excess, k = h - 64, is how
/// many pixels take bright colors (thresholds from 64 - k): each channel
/// gives the dark pixels as much of it as they hold, min(h, 64 - k),
/// and the rest, at half weight (a bright level is two dark ones), to
/// the bright pixels. Measured on Windows 95 OSR2 with a Voodoo 3's
/// driver: this reproduces every pixel of 1075 brushes, among them all
/// 256 levels of red, green, blue and grey.
fn dither_levels(color: u32) -> [[u8; 3]; 64] {
    let h = [0, 8, 16].map(|s| (((color >> s) & 0xFF) + 1) / 4 * 2);
    let k = h.iter().max().unwrap().saturating_sub(64);
    let dark = h.map(|v| v.min(64 - k));
    let bright = [0, 1, 2].map(|c| (h[c] - dark[c]) / 2);
    let mut out = [[0u8; 3]; 64];
    for (i, px) in out.iter_mut().enumerate() {
        let m = BAYER[i / 8][i % 8] as u32;
        *px = if m >= 64 - k {
            bright.map(|b| if m >= 64 - b { 2 } else { 0 })
        } else {
            dark.map(|d| (m >= 64 - k - d) as u8)
        };
    }
    out
}

fn distance(a: u32, b: u32) -> u32 {
    let d = |s: u32| ((a >> s) & 0xFF).abs_diff((b >> s) & 0xFF);
    let (r, g, b) = (d(0), d(8), d(16));
    r * r + g * g + b * b
}

/// The index of the nearest color of `table` (color, index) to `color`.
fn nearest_of(table: &[(u32, u8)], color: u32) -> u8 {
    let mut best = (u32::MAX, 0);
    for &(c, i) in table {
        let d = distance(c, color);
        if d < best.0 {
            best = (d, i);
            if d == 0 {
                break;
            }
        }
    }
    best.1
}

/// The halftone palette's colors: what Windows 98 SE's
/// CreateHalftonePalette gives on a desktop of 256 colours, read back
/// with GetPaletteEntries. The 20 static colors are at its ends, greys
/// and a few other colors at 10 to 28 and 233 to 245, and between them
/// the 6x6x6 cube of the levels 0, 51, ... 255 in Windows' own order,
/// less the four of one channel 0, one 51 and one 255.
#[rustfmt::skip]
pub const HALFTONE: [u32; 256] = [
    0x000000, 0x000080, 0x008000, 0x008080, 0x800000, 0x800080, 0x808000, 0xC0C0C0,
    0xC0DCC0, 0xF0CAA6, 0x040404, 0x080808, 0x0C0C0C, 0x111111, 0x161616, 0x1C1C1C,
    0x222222, 0x292929, 0x555555, 0x4D4D4D, 0x424242, 0x393939, 0x807CFF, 0x5050FF,
    0x9300D6, 0xFFECCC, 0xC6D6EF, 0xD6E7E7, 0x90A9AD, 0x000033, 0x000066, 0x000099,
    0x0000CC, 0x003300, 0x003333, 0x003366, 0x003399, 0x0033CC, 0x0033FF, 0x006600,
    0x006633, 0x006666, 0x006699, 0x0066CC, 0x0066FF, 0x009900, 0x009933, 0x009966,
    0x009999, 0x0099CC, 0x0099FF, 0x00CC00, 0x00CC33, 0x00CC66, 0x00CC99, 0x00CCCC,
    0x00CCFF, 0x00FF66, 0x00FF99, 0x00FFCC, 0x330000, 0x330033, 0x330066, 0x330099,
    0x3300CC, 0x3300FF, 0x333300, 0x333333, 0x333366, 0x333399, 0x3333CC, 0x3333FF,
    0x336600, 0x336633, 0x336666, 0x336699, 0x3366CC, 0x3366FF, 0x339900, 0x339933,
    0x339966, 0x339999, 0x3399CC, 0x3399FF, 0x33CC00, 0x33CC33, 0x33CC66, 0x33CC99,
    0x33CCCC, 0x33CCFF, 0x33FF33, 0x33FF66, 0x33FF99, 0x33FFCC, 0x33FFFF, 0x660000,
    0x660033, 0x660066, 0x660099, 0x6600CC, 0x6600FF, 0x663300, 0x663333, 0x663366,
    0x663399, 0x6633CC, 0x6633FF, 0x666600, 0x666633, 0x666666, 0x666699, 0x6666CC,
    0x669900, 0x669933, 0x669966, 0x669999, 0x6699CC, 0x6699FF, 0x66CC00, 0x66CC33,
    0x66CC99, 0x66CCCC, 0x66CCFF, 0x66FF00, 0x66FF33, 0x66FF99, 0x66FFCC, 0xCC00FF,
    0xFF00CC, 0x999900, 0x993399, 0x990099, 0x9900CC, 0x990000, 0x993333, 0x990066,
    0x9933CC, 0x9900FF, 0x996600, 0x996633, 0x993366, 0x996699, 0x9966CC, 0x9933FF,
    0x999933, 0x999966, 0x999999, 0x9999CC, 0x9999FF, 0x99CC00, 0x99CC33, 0x66CC66,
    0x99CC99, 0x99CCCC, 0x99CCFF, 0x99FF00, 0x99FF33, 0x99CC66, 0x99FF99, 0x99FFCC,
    0x99FFFF, 0xCC0000, 0x990033, 0xCC0066, 0xCC0099, 0xCC00CC, 0x993300, 0xCC3333,
    0xCC3366, 0xCC3399, 0xCC33CC, 0xCC33FF, 0xCC6600, 0xCC6633, 0x996666, 0xCC6699,
    0xCC66CC, 0x9966FF, 0xCC9900, 0xCC9933, 0xCC9966, 0xCC9999, 0xCC99CC, 0xCC99FF,
    0xCCCC00, 0xCCCC33, 0xCCCC66, 0xCCCC99, 0xCCCCCC, 0xCCCCFF, 0xCCFF00, 0xCCFF33,
    0x99FF66, 0xCCFF99, 0xCCFFCC, 0xCCFFFF, 0xCC0033, 0xFF0066, 0xFF0099, 0xCC3300,
    0xFF3333, 0xFF3366, 0xFF3399, 0xFF33CC, 0xFF33FF, 0xFF6600, 0xFF6633, 0xCC6666,
    0xFF6699, 0xFF66CC, 0xCC66FF, 0xFF9900, 0xFF9933, 0xFF9966, 0xFF9999, 0xFF99CC,
    0xFF99FF, 0xFFCC00, 0xFFCC33, 0xFFCC66, 0xFFCC99, 0xFFCCCC, 0xFFCCFF, 0xFFFF33,
    0xCCFF66, 0xFFFF99, 0xFFFFCC, 0x6666FF, 0x66FF66, 0x66FFFF, 0xFF6666, 0xFF66FF,
    0xFFFF66, 0x2100A5, 0x5F5F5F, 0x777777, 0x868686, 0x969696, 0xCBCBCB, 0xB2B2B2,
    0xD7D7D7, 0xDDDDDD, 0xE3E3E3, 0xEAEAEA, 0xF1F1F1, 0xF8F8F8, 0xF0FBFF, 0xA4A0A0,
    0x808080, 0x0000FF, 0x00FF00, 0x00FFFF, 0xFF0000, 0xFF00FF, 0xFFFF00, 0xFFFFFF,
];

/// The halftone palette's colors (`HALFTONE`).
pub fn halftone_colors() -> Vec<u32> {
    HALFTONE.to_vec()
}

/// CreatePalette(logpalette).
pub fn create_palette(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let at = args[0];
    if at == 0 {
        set_error(cpu, ERROR_INVALID_PARAMETER);
        return Some(0);
    }
    let head = cpu.bus.guest_read_32(at);
    let count = (head >> 16) as usize;
    let entries = read_words(cpu, at + 4, count);
    if cpu.bus.guest_faulted() {
        return None;
    }
    let palette = Palette {
        entries: entries.into_iter().map(entry_of).collect(),
        mapping: Vec::new(),
        ..Palette::default()
    };
    Some(add_palette(cpu, Kind::Palette { palette }))
}

/// Add the palette `kind` a program made. After the primary palette was
/// deleted it gets that one's handle, and so is the primary one: Windows 98
/// SE gives a new palette the handle freed last
/// (fixtures/probe-background-palette, "made after the old one is deleted").
fn add_palette(cpu: &mut Cpu, kind: Kind) -> u32 {
    init(cpu);
    let pid = super::current_pid(cpu);
    let state = gdi(cpu);
    let primary = state.primary_palette;
    if let Some(place) = super::slot(primary).and_then(|i| state.objects.get_mut(i))
        && place.is_none()
    {
        *place = Some(super::Object {
            kind,
            stock: false,
            pid,
            deleted: false,
        });
        return primary;
    }
    add(cpu, kind)
}

/// CreateHalftonePalette(hdc): a palette of the halftone colors for no DC
/// and for a DC of a palette device. For a DC of another device it is the
/// default palette, the stock one of 20 colors, and for a handle that
/// isn't a DC there is none, with the last error as it was (Windows 98 SE
/// at 8, 16 and 24 bits a pixel, fixtures/probe-win16-wing-palette).
pub fn create_halftone_palette(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    super::init(cpu);
    if args[0] != 0 {
        if gdi(cpu).dc(args[0]).is_none() {
            return Some(0);
        }
        if !palette_device(cpu) {
            return Some(gdi(cpu).stock(DEFAULT_PALETTE));
        }
    }
    Some(add_halftone(cpu, &HALFTONE, 10..246))
}

/// The colors of WinG's halftone palette, as COLORREFs: GDI's but for
/// eight, where GDI has colors for the system's own pictures and WinG has
/// ones beside the dark static colors and the light grey (Windows 98 SE,
/// fixtures/probe-win16-wing-palette).
pub fn wing_halftone_colors() -> [u32; 256] {
    let mut colors = HALFTONE;
    colors[22..29].copy_from_slice(&[
        0x818181, 0x000081, 0x008100, 0x008181, 0x810000, 0x810081, 0x818100,
    ]);
    colors[233] = 0xC1C1C1;
    colors
}

/// A new palette of the halftone colors `colors`. The entries `flagged` are
/// PC_NOCOLLAPSE, as Windows 98 SE has them in both GDI's and WinG's at 8
/// bits a pixel, where realizing either keeps each entry at its index
/// (fixtures/probe-win16-wing-palette). The flag puts a color in an unused
/// entry of the system palette and doesn't match it to one there (Windows
/// GDI documentation, PALETTEENTRY, peFlags), so the indices stay right
/// also when a palette in front holds the same colors at other ones.
pub fn add_halftone(cpu: &mut Cpu, colors: &[u32; 256], flagged: std::ops::Range<usize>) -> u32 {
    super::init(cpu);
    let mut kind = palette_of(colors);
    if let Kind::Palette { palette } = &mut kind {
        for entry in &mut palette.entries[flagged] {
            entry[3] = PC_NOCOLLAPSE;
        }
    }
    add_palette(cpu, kind)
}

/// A palette of the colors `colors` (as COLORREFs), with no flags.
fn palette_of(colors: &[u32]) -> Kind {
    let palette = Palette {
        entries: colors
            .iter()
            .map(|&c| [c as u8, (c >> 8) as u8, (c >> 16) as u8, 0])
            .collect(),
        mapping: Vec::new(),
        ..Palette::default()
    };
    Kind::Palette { palette }
}

/// A new palette of the colors `colors` for the system's own drawing
/// (`gdi32::add_system`): the end of the process running when it is
/// made leaves it, and its maker deletes it.
pub fn system_palette_of(cpu: &mut Cpu, colors: &[u32]) -> u32 {
    let handle = add_palette(cpu, palette_of(colors));
    if let Some(o) = gdi(cpu).get_mut(handle) {
        o.pid = 0;
    }
    handle
}

/// GetPaletteEntries(hpal, start, count, entries): how many it copied,
/// or with no `entries` how many the palette has.
pub fn get_palette_entries(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let (handle, start, count, out) = (args[0], args[1] as usize, args[2] as usize, args[3]);
    let Some(p) = gdi(cpu).palette(handle).cloned() else {
        set_error(cpu, ERROR_INVALID_HANDLE);
        return Some(0);
    };
    let n = p.entries.len();
    if out == 0 {
        return Some(n as u32);
    }
    if start >= n {
        return Some(0);
    }
    let end = (start + count).min(n);
    let words: Vec<u32> = p.entries[start..end].iter().map(|&e| word_of(e)).collect();
    write_words(cpu, out, &words);
    Some(words.len() as u32)
}

/// The palette `handle` changed or went: realizing it maps it again.
pub fn unrealize(cpu: &mut Cpu, handle: u32) {
    let state = gdi(cpu);
    if state.last_realized == handle {
        state.last_realized = 0;
    }
}

/// The palette `handle` gives up its mapping: its next realization maps
/// it from scratch, as its first did. UnrealizeObject does so on Windows
/// 95 OSR2.5, and so does SetPaletteEntries for a realization in the
/// background. One in the foreground after SetPaletteEntries kept the
/// entries the palette had there, which this doesn't model (#2041).
pub fn forget_mapping(cpu: &mut Cpu, handle: u32) {
    if let Some(super::Object {
        kind: Kind::Palette { palette },
        ..
    }) = gdi(cpu).get_mut(handle)
    {
        palette.clear_mapping();
    }
    unrealize(cpu, handle);
}

/// SetPaletteEntries(hpal, start, count, entries).
pub fn set_palette_entries(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let (handle, start, count, at) = (args[0], args[1] as usize, args[2] as usize, args[3]);
    init(cpu);
    if handle == gdi(cpu).stock(DEFAULT_PALETTE) {
        return Some(0);
    }
    let Some(n) = gdi(cpu).palette(handle).map(|p| p.entries.len()) else {
        set_error(cpu, ERROR_INVALID_HANDLE);
        return Some(0);
    };
    if start >= n {
        return Some(0);
    }
    let end = (start + count).min(n);
    let words = read_words(cpu, at, end - start);
    if cpu.bus.guest_faulted() {
        return None;
    }
    if let Some(super::Object {
        kind: Kind::Palette { palette },
        ..
    }) = gdi(cpu).get_mut(handle)
    {
        for (i, w) in words.iter().enumerate() {
            palette.entries[start + i] = entry_of(*w);
        }
        // RealizePalette counts these from entry 0.
        for i in palette.screen.iter_mut().take(end).skip(start) {
            *i = 0;
        }
    }
    let last = gdi(cpu).last_realized == handle;
    forget_mapping(cpu, handle);
    if last {
        gdi(cpu).last_realized = LAST_LOST;
    }
    Some(words.len() as u32)
}

/// ResizePalette(hpal, entries). A palette made smaller keeps the entries
/// it had: Windows 98 SE's RealizePalette returns 0 then, and it draws with
/// the same ones (fixtures/probe-background-palette, "resized to 40"). One
/// made larger maps from scratch, which wasn't probed.
pub fn resize_palette(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let n = args[1] as usize;
    if n == 0 || n > 0x1000 {
        return Some(FALSE);
    }
    match gdi(cpu).get_mut(args[0]) {
        Some(super::Object {
            kind: Kind::Palette { palette },
            ..
        }) => {
            if n <= palette.entries.len() {
                palette.entries.truncate(n);
                palette.mapping.truncate(n);
                palette.nearest.truncate(n);
                palette.screen.truncate(n);
                return Some(TRUE);
            }
            palette.entries.resize(n, [0; 4]);
            palette.clear_mapping();
            unrealize(cpu, args[0]);
            Some(TRUE)
        }
        _ => {
            set_error(cpu, ERROR_INVALID_HANDLE);
            Some(FALSE)
        }
    }
}

/// A palette is deleted: it is no longer the one realized last. The primary
/// one's handle stays the primary one, for the next palette that gets it
/// (`add_palette`), unless the display has more than 256 colours.
pub fn palette_deleted(cpu: &mut Cpu, handle: u32) {
    let on_palette = palette_device(cpu);
    let state = gdi(cpu);
    if state.primary_palette == handle && !on_palette {
        state.primary_palette = 0;
    }
    // Its entries stay taken until the next foreground realization that
    // changes something, or the next one if it was the last one realized.
    for o in state.system_owner.iter_mut().filter(|o| **o == handle) {
        *o = 0;
    }
    if state.last_realized == handle {
        state.last_realized = LAST_LOST;
    }
}

/// The display went from 256 colours to more: the handle of a primary
/// palette that was deleted is no longer the primary one's. On Windows 98 SE
/// neither of the next two palettes made is in front after a mode of 16 bits
/// a pixel and back (fixtures/probe-background-palette, "deleted, 16 bits
/// and back, then made").
pub fn display_left_palette(cpu: &mut Cpu) {
    let state = gdi(cpu);
    if state.primary_palette != 0 && state.get(state.primary_palette).is_none() {
        state.primary_palette = 0;
    }
}

/// What each palette has on the screen no longer holds: its next
/// realization in the background works it out again (`Palette::placed`).
fn displace(state: &mut super::State) {
    for o in state.objects.iter_mut().flatten() {
        if let Kind::Palette { palette } = &mut o.kind {
            palette.placed.0 = false;
        }
    }
}

/// AnimatePalette(hpal, start, count, entries): only the entries that
/// are PC_RESERVED change. On a palette device, the entries of the
/// system palette they took change with them, and the screen at once.
pub fn animate_palette(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let (handle, start, count, at) = (args[0], args[1] as usize, args[2] as usize, args[3]);
    let Some(n) = gdi(cpu).palette(handle).map(|p| p.entries.len()) else {
        set_error(cpu, ERROR_INVALID_HANDLE);
        return Some(FALSE);
    };
    if start >= n {
        return Some(FALSE);
    }
    let end = (start + count).min(n);
    let words = read_words(cpu, at, end - start);
    // The system palette's entries that changed, lowest and highest.
    let mut changed: Option<(usize, usize)> = None;
    let state = gdi(cpu);
    let mut system = std::mem::take(&mut state.system_palette);
    let uses = std::mem::take(&mut state.system_use);
    let owners = std::mem::take(&mut state.system_owner);
    if let Some(super::Object {
        kind: Kind::Palette { palette },
        ..
    }) = state.get_mut(handle)
    {
        for (i, w) in words.iter().enumerate() {
            let shown = palette.screen_entry(start + i);
            let e = &mut palette.entries[start + i];
            if e[3] & PC_RESERVED == 0 {
                continue;
            }
            *e = entry_of(*w);
            if let Some(m) = shown
                && uses.get(m) == Some(&USE_RESERVED)
                && owners.get(m) == Some(&handle)
            {
                system[m][..3].copy_from_slice(&e[..3]);
                changed = Some(changed.map_or((m, m), |(lo, hi)| (lo.min(m), hi.max(m))));
            }
        }
    }
    state.system_palette = system;
    state.system_use = uses;
    state.system_owner = owners;
    if let Some((first, last)) = changed {
        show_system_entries(cpu, first, last);
    }
    Some(TRUE)
}

/// Whether the DC `hdc` holds the primary palette, the one
/// GDISelectPalette last selected in the foreground: Windows 3.1's and
/// 98's IsDCCurrentPalette (GDI.412), which compares the DC's palette
/// with that one. False for a handle that isn't a DC. Windows 98's
/// doesn't ask what the display is: on one that isn't a palette device
/// USER's SelectPalette selects no palette in the foreground
/// (`select_palette`), so there only GDISelectPalette called with wBkg
/// FALSE, or a palette selected in an 8-bit mode before, makes it TRUE.
pub fn is_dc_current_palette(cpu: &mut Cpu, hdc: u32) -> bool {
    let state = gdi(cpu);
    let primary = state.primary_palette;
    primary != 0 && state.dc(hdc).is_some_and(|d| d.attrs.palette == primary)
}

/// SelectPalette(hdc, hpal, bForceBackground): the palette it had.
/// Windows 98 SE's GDI32 jumps through a pointer that is set at run time
/// (Wine's calls USER32's function the same way, pfnSelectPalette), and
/// USER's SelectPalette (USER.EXE segment 13 at 1EAEh) calls
/// GDISelectPalette (`gdi_select_palette`) with wBkg FALSE only when the
/// display is a palette device (the RC_PALETTE bit of
/// GetDeviceCaps(RASTERCAPS), which USER keeps for each display), the
/// palette isn't DEFAULT_PALETTE, bForceBackground is FALSE, and the DC
/// belongs to the foreground window or one of its children; otherwise
/// with TRUE. So on a desktop of more than 256 colours a palette never
/// becomes the primary one, and after a switch to an 8-bit mode the
/// palettes selected before it realize in the background until one is
/// selected again. On a palette device, any palette but DEFAULT_PALETTE
/// selected into a window's DC, in the foreground or not, marks the
/// window's top-level window as one with a palette
/// (`user32::palette::selected`).
pub fn select_palette(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let (hdc, handle, force_background) = (args[0], args[1], args[2] & 0xFFFF != 0);
    let own = palette_device(cpu) && handle != gdi(cpu).stock(DEFAULT_PALETTE);
    if own && let Some(hwnd) = gdi(cpu).dc(hdc).map(|d| d.window()) {
        crate::win32::user32::palette::selected(cpu, hwnd);
    }
    let foreground = own && !force_background && in_foreground_window(cpu, hdc);
    gdi_select_palette(cpu, hdc, handle, !foreground)
}

/// Whether the DC `hdc` belongs to the foreground window or one of its
/// children.
fn in_foreground_window(cpu: &mut Cpu, hdc: u32) -> bool {
    let hwnd = gdi(cpu).dc(hdc).map_or(0, |d| d.window());
    let user = &cpu.bus.win32.user;
    let foreground = user.foreground_window();
    hwnd != 0 && foreground != 0 && (foreground == hwnd || user.is_descendant(foreground, hwnd))
}

/// GDISelectPalette(hdc, hpal, wBkg), GDI.361, which USER's SelectPalette
/// calls: select the palette into the DC, and return the one it had, or
/// 0 for a handle that isn't a palette or a DC. With wBkg FALSE the
/// palette becomes the primary one, whatever the display and the DC's
/// window: Windows 98 SE's (GDI.EXE segment 2 at 50Ch) then keeps it as
/// its device's foreground palette (PDEVICE+A4h), which RealizePalette
/// realizes in the foreground.
pub fn gdi_select_palette(cpu: &mut Cpu, hdc: u32, handle: u32, background: bool) -> Option<u32> {
    if gdi(cpu).palette(handle).is_none() {
        set_error(cpu, ERROR_INVALID_HANDLE);
        return Some(0);
    }
    let old = dc::with(cpu, hdc, |d| {
        std::mem::replace(&mut d.attrs.palette, handle)
    });
    let Some(old) = old else {
        set_error(cpu, ERROR_INVALID_HANDLE);
        return Some(0);
    };
    if !background && gdi(cpu).primary_palette != handle {
        // A palette realized last in the background is realized again,
        // in the foreground.
        // The others look for entries again at their next realization. No
        // probe shows whether they do before this one is realized.
        gdi(cpu).primary_palette = handle;
        displace(gdi(cpu));
        unrealize(cpu, handle);
    }
    dc::free_if_deleted(cpu, old);
    Some(old)
}

/// RealizeDefaultPalette(hdc), GDI.365: `realize_default` for a DC. It
/// returns 0 on a palette device. On another one Windows 98's returns
/// what AX happens to hold (GDI's data segment), and this returns 0.
pub fn realize_default_palette(cpu: &mut Cpu, hdc: u32) -> u32 {
    if gdi(cpu).dc(hdc).is_some() {
        realize_default(cpu);
    }
    0
}

/// Make DEFAULT_PALETTE the primary palette and realize it, on a palette
/// device, as USER does on the screen's DC when no window is left to keep
/// a palette in the foreground (`user32::palette`).
///
/// Windows 98 SE's RealizeDefaultPalette (GDI.EXE segment 2 at 1942h)
/// does nothing on a device without RC_PALETTE. On a palette device it
/// marks every entry of the system palette between the static colors as
/// no palette's (bit 20h of its flags), counts a change of the palettes
/// (PDEVICE+A0h, so that each maps again when it is next realized),
/// makes DEFAULT_PALETTE the last realized palette (+A2h) and the
/// foreground one (+A4h), and realizes it (2:15FEh), which for
/// DEFAULT_PALETTE only sets the driver's translation to none. No color
/// of the system palette changes, nor any in the DAC: the entries keep
/// the colors other palettes put there until a palette takes them again.
///
/// Here each palette is realized again at its next RealizePalette, and
/// keeps the mapping it had, as the realizations #2038 probed do.
/// Whether Windows 95 maps it from scratch after this instead wasn't
/// probed (#2048).
pub fn realize_default(cpu: &mut Cpu) {
    if !palette_device(cpu) {
        return;
    }
    init(cpu);
    let state = gdi(cpu);
    for i in 0..state.system_use.len() {
        if state.system_use[i] != USE_STATIC {
            state.system_use[i] = USE_FREE;
            if let Some(o) = state.system_owner.get_mut(i) {
                *o = 0;
            }
        }
    }
    displace(state);
    let default = state.stock(DEFAULT_PALETTE);
    state.primary_palette = default;
    // No other palette is the one realized last: each is realized again.
    state.last_realized = default;
}

/// Realize the palette of the DC `hdc` on a palette device: what
/// RealizePalette returns, and whether the other windows are to be told, as
/// it is the primary palette and moved entries or changed colors.
pub(super) fn realize(cpu: &mut Cpu, hdc: u32) -> (u32, bool) {
    let hpal = gdi(cpu).dc(hdc).map_or(0, |d| d.attrs.palette);
    realize_handle(cpu, hpal, true)
}

/// The mapping of a palette of `entries` from scratch: the entry of the
/// system palette each has in the foreground, and which entries share the
/// one of their nearest color, as none was left for them, or with
/// `collapse` that of the same color (fixtures/probe-background-palette,
/// "shared and repeated colours").
fn map_entries(
    entries: &[[u8; 4]],
    system: &[[u8; 4]],
    uses: &[u8],
    collapse: bool,
) -> (Vec<u8>, Vec<bool>) {
    let mut mapping = vec![0u8; entries.len()];
    let mut nearest = vec![false; entries.len()];
    // Which entries of the system palette this mapping took, the color each
    // has with the palette in the foreground, and which of them another
    // entry of the same color can share.
    let mut assigned = [false; 256];
    let mut given: Vec<u32> = system.iter().map(|&e| rgb(e)).collect();
    let mut sharable: [bool; 256] = std::array::from_fn(|i| uses[i] == USE_STATIC);
    // An entry that shares none takes one of the system palette from the
    // bottom up, all but the static ones, free or not and whichever palette
    // took them, its PC_RESERVED ones included.
    let mut left = (0..256).filter(|&i| uses[i] != USE_STATIC);
    for (k, &e) in entries.iter().enumerate() {
        if e[3] & PC_EXPLICIT != 0 {
            mapping[k] = e[0];
            continue;
        }
        let color = rgb(e);
        if e[3] & (PC_RESERVED | PC_NOCOLLAPSE) == 0
            && let Some(i) = (0..256).find(|&i| sharable[i] && given[i] == color)
        {
            mapping[k] = i as u8;
            nearest[k] = assigned[i];
            continue;
        }
        let Some(i) = left.next() else {
            // None left: a PC_RESERVED one gets entry 0, as on the screen
            // (fixtures/probe-background-palette, `bgpal5`), and any other
            // the entry of the nearest color of the static ones and those
            // the mapping gave the palette's colors, in the background as
            // in the foreground, whatever color the entry shows for now.
            nearest[k] = true;
            if e[3] & PC_RESERVED != 0 {
                continue;
            }
            let taken: Vec<(u32, u8)> = (0..256)
                .filter(|&i| uses[i] == USE_STATIC || assigned[i])
                .map(|i| (given[i], i as u8))
                .collect();
            mapping[k] = nearest_of(&taken, color);
            continue;
        };
        mapping[k] = i as u8;
        assigned[i] = true;
        given[i] = color;
        sharable[i] = collapse && e[3] & PC_RESERVED == 0;
    }
    (mapping, nearest)
}

/// What an entry of the system palette is once the logical palette's entry
/// `e` took it.
fn use_of(e: [u8; 4]) -> u8 {
    if e[3] & PC_RESERVED != 0 {
        USE_RESERVED
    } else {
        USE_SHARED
    }
}

/// Show the palette `hpal`, of `entries`, in the background: the entry of
/// the system palette each has on the screen. In order, an entry without
/// PC_RESERVED or PC_NOCOLLAPSE takes a static or shared one of its color,
/// and any other a free one, with its color. Once none is free, a
/// PC_RESERVED entry has entry 0 and any other the one of the nearest
/// color it can share.
fn show_behind(
    entries: &[[u8; 4]],
    hpal: u32,
    system: &mut [[u8; 4]],
    uses: &mut [u8],
    owners: &mut [u32],
) -> Vec<u8> {
    let mut screen = vec![0u8; entries.len()];
    let sharable = |u: u8| u == USE_STATIC || u == USE_SHARED;
    let mut free = (0..256).filter(|&i| uses[i] == USE_FREE).collect::<Vec<_>>().into_iter();
    for (k, &e) in entries.iter().enumerate() {
        if e[3] & PC_EXPLICIT != 0 {
            screen[k] = e[0];
            continue;
        }
        let same = if e[3] & (PC_RESERVED | PC_NOCOLLAPSE) != 0 {
            None
        } else {
            (0..256).find(|&i| sharable(uses[i]) && rgb(system[i]) == rgb(e))
        };
        if let Some(i) = same {
            screen[k] = i as u8;
        } else if let Some(i) = free.next() {
            uses[i] = use_of(e);
            owners[i] = hpal;
            system[i] = [e[0], e[1], e[2], 0];
            screen[k] = i as u8;
        } else if e[3] & PC_RESERVED == 0 {
            let shown: Vec<(u32, u8)> = (0..256)
                .filter(|&i| sharable(uses[i]))
                .map(|i| (rgb(system[i]), i as u8))
                .collect();
            screen[k] = nearest_of(&shown, rgb(e));
        }
    }
    screen
}

/// Realize the palette `hpal`, as `realize` does a DC's. With `collapse`,
/// its entries of the same color share one (`map_entries`).
fn realize_handle(cpu: &mut Cpu, hpal: u32, collapse: bool) -> (u32, bool) {
    let state = gdi(cpu);
    if hpal == state.stock(DEFAULT_PALETTE) {
        return (0, false);
    }
    let Some(palette) = state.palette(hpal).cloned() else {
        return (0, false);
    };
    // A palette keeps the mapping its first realization gave it, in the
    // foreground and in the background, until UnrealizeObject or new
    // colors make it map again (see the module's comment).
    let kept = palette.mapping.len() == palette.entries.len();
    if state.last_realized == hpal && kept {
        return (0, false);
    }
    let last_lost = state.last_realized == LAST_LOST;
    state.last_realized = hpal;
    // Nothing changed since it was realized. In front too that leaves the
    // palettes behind their entries, unless the last palette realized was
    // deleted or got new colors: then those behind lose theirs, as after a
    // change (Windows 98 SE, fixtures/probe-background-palette, "the one in
    // front realized again", "two behind, the last one deleted" and "last
    // one with new colours, then front").
    let primary = hpal == state.primary_palette;
    let same = palette.screen.0 == palette.mapping && !last_lost;
    if kept && *palette.placed && (!primary || same) {
        return (0, false);
    }
    let mut uses = std::mem::take(&mut state.system_use);
    let mut owners = std::mem::take(&mut state.system_owner);
    owners.resize(256, 0);
    let mut system = std::mem::take(&mut state.system_palette);
    let before = system.clone();
    let free = uses.clone();
    let (mapping, nearest) = if kept {
        (palette.mapping.clone(), palette.nearest.0.clone())
    } else {
        map_entries(&palette.entries, &system, &uses, collapse)
    };
    let screen = if primary {
        // The palette's colors go into the entries it maps to. An entry
        // that shares another's shows the taker's color, so the takers go
        // first (in a state saved before W32 105, the first sharer's).
        let shares = |k: &usize| nearest.get(*k) == Some(&true);
        let all = 0..palette.entries.len();
        let takers = all.clone().filter(|k| !shares(k));
        let mut assigned = [false; 256];
        for k in takers.chain(all.filter(shares)) {
            let (e, i) = (palette.entries[k], mapping[k] as usize);
            if e[3] & PC_EXPLICIT != 0 || uses[i] == USE_STATIC || assigned[i] {
                continue;
            }
            assigned[i] = true;
            uses[i] = use_of(e);
            owners[i] = hpal;
            system[i] = [e[0], e[1], e[2], 0];
        }
        // The entries the primary palette doesn't use are free, and keep
        // their colors.
        for i in 0..256 {
            if uses[i] != USE_STATIC && !assigned[i] {
                uses[i] = USE_FREE;
                owners[i] = 0;
            }
        }
        mapping.clone()
    } else {
        show_behind(&palette.entries, hpal, &mut system, &mut uses, &mut owners)
    };
    // How many entries have another entry of the system palette on the
    // screen than at the last realization, where one that had none counts
    // as entry 0. Mapping from scratch in the foreground counts them all.
    let changed = if primary && !kept {
        palette.entries.len() as u32
    } else {
        screen
            .iter()
            .enumerate()
            .filter(|&(k, &i)| palette.last_screen_entry(k).unwrap_or(0) != i as usize)
            .count() as u32
    };
    // Windows 98 SE, with an S3 ViRGE's driver, puts the whole system
    // palette in the DAC, over the colors a DirectDraw palette put
    // there, when a color of it changes, and when a palette that maps
    // from scratch takes entries of it, even with the colors they had.
    // A realization that does neither, such as one that only shares
    // entries or static colors, leaves the DAC alone, in exclusive mode
    // or not (fixtures/probe-ddraw-exclusive-palette).
    let recolored = system.iter().zip(&before).any(|(&new, &old)| rgb(new) != rgb(old));
    let took = !kept && (0..256).any(|i| owners[i] == hpal && (primary || free[i] == USE_FREE));
    let shown = recolored || took;
    let state = gdi(cpu);
    state.system_use = uses;
    state.system_owner = owners;
    state.system_palette = system;
    if primary {
        displace(state);
    }
    if let Some(super::Object {
        kind: Kind::Palette { palette },
        ..
    }) = state.get_mut(hpal)
    {
        palette.mapping = mapping;
        palette.nearest.0 = nearest;
        palette.screen.0 = screen;
        palette.placed.0 = true;
    }
    if shown {
        show_system_palette(cpu);
    }
    // After the last one realized was lost, the windows are told if the
    // primary palette has a PC_RESERVED entry, whatever the deleted one had
    // (the same probe, "gone, behind with flags" and "10 reserved in front").
    let reserved = palette.entries.iter().any(|e| e[3] & PC_RESERVED != 0);
    let told = changed != 0 || recolored || (last_lost && reserved);
    (changed, primary && told)
}

/// RealizePalette(hdc): how many entries of its palette moved on the
/// screen (see the module's comment). On a screen without a palette, none.
/// When the primary palette moved entries or changed colors in a window's
/// DC, or the last palette realized was deleted (`realize_handle`), the
/// top-level windows get WM_PALETTECHANGED. The printer (print.rs), which
/// has no palette, leaves the system palette as it is.
pub fn realize_palette(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let hdc = args[0];
    let Some(hwnd) = gdi(cpu).dc(hdc).map(|d| d.window()) else {
        set_error(cpu, ERROR_INVALID_HANDLE);
        return Some(0xFFFF_FFFF);
    };
    if !palette_device(cpu) || super::print::is_printer_dc(cpu, hdc) {
        return Some(0);
    }
    let (changed, told) = realize(cpu, hdc);
    if !told || hwnd == 0 {
        return Some(changed);
    }
    let vars = vec![super::CB_PALETTE_CHANGED, changed, hwnd, 0];
    crate::win32::task::start(cpu, super::TASK_CALLBACK, vars, 0)
}

/// RealizePalette for the system's own drawing, which runs outside any
/// call of the program's (as MCIAVI's drawing runs in a thread of its
/// own) or can't call into it (an enhanced metafile's REALIZEPALETTE
/// record, emf.rs): the top-level windows get WM_PALETTECHANGED in their
/// queues. The printer leaves the system palette as it is. Returns
/// what RealizePalette does.
pub fn realize_posted(cpu: &mut Cpu, hdc: u32) -> u32 {
    let Some(hwnd) = gdi(cpu).dc(hdc).map(|d| d.window()) else {
        return 0;
    };
    if !palette_device(cpu) || super::print::is_printer_dc(cpu, hdc) {
        return 0;
    }
    let (changed, told) = realize(cpu, hdc);
    if told && hwnd != 0 {
        use crate::win32::user32::message::{HWND_BROADCAST, WM_PALETTECHANGED, post_message};
        post_message(cpu, &[HWND_BROADCAST, WM_PALETTECHANGED, hwnd, 0]);
    }
    changed
}

/// Whether the display has a system palette, as RC_PALETTE of
/// GetDeviceCaps says (`dc::device_depth`). It has one also while a raw VGA
/// mode has the screen, where GDI draws nowhere and `palette_device` is
/// false; no probe has checked that.
fn has_system_palette(cpu: &Cpu) -> bool {
    dc::device_depth(cpu) == 8
}

/// GetSystemPaletteEntries(hdc, start, count, entries): how many entries
/// it copied, or with no `entries` how many the palette selected in the DC
/// has: 20 for the stock one.
///
/// A desktop without a palette has the halftone palette's colors here,
/// with PC_NOCOLLAPSE on those that aren't static
/// (fixtures/probe-system-palette-entries).
pub fn get_system_palette_entries(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    const PC_NOCOLLAPSE: u8 = 4;
    let (start, count, out) = (args[1] as usize, args[2] as usize, args[3]);
    init(cpu);
    let Some(palette) = gdi(cpu).dc(args[0]).map(|d| d.attrs.palette) else {
        return Some(0);
    };
    if out == 0 {
        let entries = gdi(cpu).palette(palette).map_or(20, |p| p.entries.len());
        return Some(entries as u32);
    }
    let system = if has_system_palette(cpu) {
        gdi(cpu).system_palette.clone()
    } else {
        let mut colors: Vec<[u8; 4]> = HALFTONE.iter().map(|&c| entry_of(c)).collect();
        for e in &mut colors[10..246] {
            e[3] = PC_NOCOLLAPSE;
        }
        colors
    };
    if start >= system.len() {
        return Some(0);
    }
    let end = (start + count).min(system.len());
    let words: Vec<u32> = system[start..end].iter().map(|&e| word_of(e)).collect();
    write_words(cpu, out, &words);
    Some(words.len() as u32)
}

/// GetSystemPaletteUse(hdc): SYSPAL_ERROR on a desktop without a palette
/// and for no DC, as on Windows 98 SE
/// (fixtures/probe-system-palette-entries).
pub fn get_system_palette_use(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    init(cpu);
    if gdi(cpu).dc(args[0]).is_none() || !has_system_palette(cpu) {
        return Some(SYSPAL_ERROR);
    }
    Some(gdi(cpu).static_use)
}

/// SetSystemPaletteUse(hdc, use): the use it had, also for a value that
/// it doesn't know, which changes nothing here. SYSPAL_ERROR on a screen without
/// a palette, which keeps its static colors, and for no DC, as on Windows
/// 98 SE (fixtures/probe-system-palette-entries). On a palette device,
/// SYSPAL_NOSTATIC leaves black and white the only static colors, and
/// SYSPAL_STATIC puts the 20 back.
pub fn set_system_palette_use(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    init(cpu);
    if gdi(cpu).dc(args[0]).is_none() || !has_system_palette(cpu) {
        return Some(SYSPAL_ERROR);
    }
    let new = args[1];
    let known = palette_device(cpu) && matches!(new, SYSPAL_STATIC | SYSPAL_NOSTATIC);
    let state = gdi(cpu);
    let old = state.static_use;
    if !known {
        return Some(old);
    }
    if old == new && new == SYSPAL_STATIC {
        return Some(old);
    }
    state.static_use = new;
    // SYSPAL_NOSTATIC frees every entry but black and white, also those of
    // the palette in front and also when it is set already (`bgpal6`), while
    // SYSPAL_STATIC takes only the static ones.
    // Each palette keeps its mapping until UnrealizeObject, and looks for
    // entries on the screen again at its next realization, except the one
    // realized last: realizing that again does nothing (Windows 98 SE,
    // fixtures/probe-background-palette, `bgpal5`). The one in front keeps
    // its place too where the use was set already (`bgpal6`, "in front,
    // SYSPAL_NOSTATIC twice, no UnrealizeObject").
    for i in 0..256 {
        let (was, now) = (is_static(old, i), is_static(new, i));
        if new == SYSPAL_NOSTATIC && !now {
            state.system_use[i] = USE_FREE;
            state.system_owner[i] = 0;
        } else if now && !was {
            let c = static_colors()[if i < 10 { i } else { i - 236 }];
            state.system_palette[i] = entry_of(c);
            state.system_use[i] = USE_STATIC;
            state.system_owner[i] = 0;
        }
    }
    let front = state.primary_palette;
    let stays = old == new && state.palette(front).is_some_and(|p| *p.placed);
    displace(state);
    if stays
        && let Some(super::Object {
            kind: Kind::Palette { palette },
            ..
        }) = state.get_mut(front)
    {
        palette.placed.0 = true;
    }
    // DirectDraw's palettes map again at SetEntries (`bgpal6`,
    // "DirectDraw"). They do at SetPalette here too, on Windows 98 SE not.
    for hpal in crate::win32::ddraw::palette::gdi_palettes(cpu) {
        forget_mapping(cpu, hpal);
    }
    show_system_palette(cpu);
    Some(old)
}

/// GetNearestPaletteIndex(hpal, color).
pub fn get_nearest_palette_index(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let Some(p) = gdi(cpu).palette(args[0]).cloned() else {
        set_error(cpu, ERROR_INVALID_HANDLE);
        return Some(CLR_INVALID);
    };
    let colors: Vec<u32> = p.entries.iter().map(|&e| rgb(e)).collect();
    if colors.is_empty() {
        return Some(CLR_INVALID);
    }
    Some(super::surface::nearest(&colors, args[1] & 0xFF_FFFF))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn halftone_palette_has_the_static_colors_and_the_cube() {
        let c = halftone_colors();
        let statics = static_colors();
        assert_eq!(c[..10], statics[..10]);
        assert_eq!(c[246..], statics[10..]);
        let cube = (0..216u32)
            .map(|i| (i % 6 * 51) | (i / 6 % 6 * 51) << 8 | (i / 36 * 51) << 16)
            .filter(|color| c.contains(color))
            .count();
        assert_eq!(cube, 212);
        // Windows 98's own order: greys, then other colours, then the
        // cube from (51, 0, 0).
        assert_eq!(c[10..14], [0x040404, 0x080808, 0x0C0C0C, 0x111111]);
        assert_eq!(c[22], 0x807CFF);
        assert_eq!(c[29], 0x000033);
        // WinG's has the same places for the cube.
        let wing = wing_halftone_colors();
        let other: Vec<usize> = (0..256).filter(|&i| wing[i] != c[i]).collect();
        assert_eq!(other, [22, 23, 24, 25, 26, 27, 28, 233]);
        assert_eq!(wing[23], 0x000081);
    }

    /// A halftone palette realized in the background takes the entries of
    /// the system palette with its own indices, also where the palette in
    /// front holds its colors at others. Without PC_NOCOLLAPSE it would
    /// share those entries, and its indices would be mixed up. That is what
    /// the flag is documented to do; the probe didn't try this case.
    #[test]
    fn a_halftone_palette_is_an_identity_palette() {
        for colors in [HALFTONE, wing_halftone_colors()] {
            let (mut cpu, hdc) = palette_machine();
            let cpu = &mut cpu;
            let mut front = colors[10..246].to_vec();
            front.reverse();
            let taken = realize_colors(cpu, hdc, &front, true);
            assert_eq!(taken, (10..246).collect::<Vec<u8>>());
            let hpal = add_halftone(cpu, &colors, 10..246);
            select(cpu, hdc, hpal);
            let (_, primary) = realize(cpu, hdc);
            assert!(!primary);
            let mapping = gdi(cpu).palette(hpal).unwrap().mapping.clone();
            assert_eq!(mapping, (0..=255).collect::<Vec<u8>>());
        }
    }

    /// The map of the palette `colors`, realized on a
    /// desktop of 256 colours, or of the default palette with none.
    fn map_of(colors: Option<&[u32]>) -> DeviceMap {
        let (mut cpu, hdc) = palette_machine();
        init(&mut cpu);
        let hpal = match colors {
            Some(colors) => add(&mut cpu, palette_of(colors)),
            None => gdi(&mut cpu).stock(DEFAULT_PALETTE),
        };
        select(&mut cpu, hdc, hpal);
        realize(&mut cpu, hdc);
        DeviceMap::new(&mut cpu, hpal)
    }

    /// A 24-bit pixel's colour, through `map`, as a colour.
    fn deep(map: &DeviceMap, colors: &[u32], color: u32) -> u32 {
        let i = map.deep_color(color) as usize;
        colors[map.map.iter().position(|&m| m as usize == i).unwrap()]
    }

    /// Windows 98 draws grey 127 of a 24-bit DIB as the halftone
    /// palette's grey 128 and grey 128 as 134, the entries nearest to
    /// their cells' middles (124 and 132).
    #[test]
    fn a_deep_pixel_takes_the_entry_nearest_its_cells_middle() {
        let colors = halftone_colors();
        let map = map_of(Some(&colors));
        let grey = |v: u32| v | v << 8 | v << 16;
        assert_eq!(deep(&map, &colors, grey(127)), grey(128));
        assert_eq!(deep(&map, &colors, grey(128)), grey(134));
        assert_eq!(deep(&map, &colors, grey(0)), grey(4));
        assert_eq!(deep(&map, &colors, 0x40FF40), 0x33FF33);
    }

    /// With the default palette Windows 98 draws a 24-bit DIB in the 16
    /// VGA colours: grey 64 to 167 as grey 128 (64 and 160 are as near
    /// black and silver), (168, 248, 248) as white though silver is
    /// nearer, and never the four other static colours.
    #[test]
    fn a_deep_pixel_takes_a_vga_colour_with_the_default_palette() {
        let colors = static_colors().to_vec();
        let map = map_of(None);
        let grey = |v: u32| v | v << 8 | v << 16;
        for (v, want) in [(63, 0), (64, 128), (167, 128), (168, 192), (224, 255)] {
            assert_eq!(deep(&map, &colors, grey(v)), grey(want), "grey {v}");
        }
        assert_eq!(deep(&map, &colors, 0xF8F8A8), 0xFFFFFF);
        assert_eq!(deep(&map, &colors, 0xF0FBFF), 0xFFFFFF);
        assert_eq!(deep(&map, &colors, 0xA4A0A0), 0x808080);
    }

    /// A machine with a desktop of 256 colours and a memory DC, which
    /// realizes its palette in the background.
    fn palette_machine() -> (Box<Cpu>, u32) {
        let mut cpu = Cpu::new(std::path::PathBuf::from("."));
        cpu.bus.win32.desktop_depth = crate::config::DesktopDepth::Palette;
        let hdc = dc::create_compatible_dc(&mut cpu, &[0]).unwrap();
        (cpu, hdc)
    }

    /// A palette of PC_RESERVED entries of the colors `colors`.
    fn reserved_palette(cpu: &mut Cpu, colors: impl Iterator<Item = u32>) -> u32 {
        let entries = colors.map(|c| entry_of(c | (PC_RESERVED as u32) << 24));
        let palette = Palette {
            entries: entries.collect(),
            mapping: Vec::new(),
            ..Palette::default()
        };
        add_palette(cpu, Kind::Palette { palette })
    }

    fn select(cpu: &mut Cpu, hdc: u32, hpal: u32) {
        dc::with(cpu, hdc, |d| d.attrs.palette = hpal);
    }

    /// Deselect a palette from `hdc`, as ReleaseDC does, and delete it.
    fn delete(cpu: &mut Cpu, hdc: u32, hpal: u32) {
        let default = gdi(cpu).stock(DEFAULT_PALETTE);
        select(cpu, hdc, default);
        super::super::delete_object(cpu, &[hpal]);
        assert!(gdi(cpu).palette(hpal).is_none());
    }

    /// A's colors: 236 of them, none static. The probes below ran with
    /// these on Windows 95 OSR2.5 at 256 colours.
    fn a_color(i: u32) -> u32 {
        (i + 10) | (245 - i) << 8 | 100 << 16
    }

    /// B's colors: 236 others, none of them A's.
    fn b_color(i: u32) -> u32 {
        (245 - i) | 37 << 8 | (i + 10) << 16
    }

    /// Realize a palette of `colors` in the foreground or the
    /// background: its mapping.
    fn realize_colors(cpu: &mut Cpu, hdc: u32, colors: &[u32], primary: bool) -> Vec<u8> {
        let hpal = add(cpu, palette_of(colors));
        if primary {
            gdi(cpu).primary_palette = hpal;
        }
        select(cpu, hdc, hpal);
        realize(cpu, hdc);
        gdi(cpu).palette(hpal).unwrap().mapping.clone()
    }

    fn colors(f: fn(u32) -> u32, range: std::ops::Range<u32>) -> Vec<u32> {
        range.map(f).collect()
    }

    /// With A in the foreground holding every free entry, B in the
    /// background takes the entries from the bottom up, as it will in
    /// the foreground, and they keep A's colors until then.
    #[test]
    fn a_background_palette_maps_as_it_will_in_the_foreground() {
        let (mut cpu, hdc) = palette_machine();
        let cpu = &mut cpu;
        let a = realize_colors(cpu, hdc, &colors(a_color, 0..236), true);
        assert_eq!(a, (10..246).collect::<Vec<u8>>());
        let b = colors(b_color, 0..236);
        let back = realize_colors(cpu, hdc, &b, false);
        assert_eq!(back, a);
        assert_eq!(system_colors(cpu)[10], a_color(0));
        let front = realize_colors(cpu, hdc, &b, true);
        assert_eq!(front, back);
        assert_eq!(system_colors(cpu)[10], b_color(0));
    }

    /// Once the palette in front is deleted, the next one made gets its
    /// handle and is in front, though nothing selected it there, and the one
    /// after that is in the background. Deadlock (1996) makes a new palette
    /// in its main window behind its dialogs each time, and showed their
    /// pictures in the 20 static colors (Windows 98 SE,
    /// fixtures/probe-background-palette, "made after the old one is
    /// deleted").
    #[test]
    fn a_palette_with_a_deleted_ones_handle_is_in_front() {
        let (mut cpu, hdc) = palette_machine();
        let cpu = &mut cpu;
        let a = reserved_palette(cpu, colors(a_color, 0..236).into_iter());
        assert_eq!(realize_handle(cpu, hdc, a, true)[0], 10);
        delete(cpu, hdc, a);
        // Another object doesn't take the handle.
        assert_ne!(dc::create_compatible_dc(cpu, &[0]), Some(a));
        let b = reserved_palette(cpu, colors(b_color, 0..236).into_iter());
        assert_eq!(b, a);
        select(cpu, hdc, b);
        assert_eq!(realize(cpu, hdc), (236, true));
        let map = gdi(cpu).palette(b).unwrap().mapping.clone();
        assert_eq!(map, (10..246).collect::<Vec<u8>>());
        assert_eq!(system_colors(cpu)[10..246], colors(b_color, 0..236));
        let c = reserved_palette(cpu, colors(a_color, 0..236).into_iter());
        select(cpu, hdc, c);
        assert!(!realize(cpu, hdc).1);
        assert_eq!(system_colors(cpu)[10..246], colors(b_color, 0..236));
    }

    /// A palette made before the one in front is deleted stays behind,
    /// realized before the deletion or not, and the next one made is in
    /// front (Windows 98 SE, fixtures/probe-background-palette, "made before
    /// the old one is deleted" and "realized behind, then the old one is
    /// deleted").
    #[test]
    fn a_palette_made_before_the_deletion_stays_behind() {
        for realized_first in [false, true] {
            let (mut cpu, hdc) = palette_machine();
            let cpu = &mut cpu;
            let a = reserved_palette(cpu, colors(a_color, 0..236).into_iter());
            realize_handle(cpu, hdc, a, true);
            let b = reserved_palette(cpu, colors(b_color, 0..236).into_iter());
            if realized_first {
                assert_eq!(count(cpu, hdc, b, false), 0);
            }
            delete(cpu, hdc, a);
            select(cpu, hdc, b);
            assert_eq!(realize(cpu, hdc), (0, false), "{realized_first}");
            assert_eq!(system_colors(cpu)[10..246], colors(a_color, 0..236));
            let c = reserved_palette(cpu, colors(t_color, 0..236).into_iter());
            select(cpu, hdc, c);
            assert_eq!(realize(cpu, hdc), (236, true), "{realized_first}");
            assert_eq!(count(cpu, hdc, b, false), 0, "{realized_first}");
            assert_eq!(system_colors(cpu)[10..246], colors(t_color, 0..236));
        }
    }

    /// What "two behind 100 colours" and "shared and repeated colours behind
    /// 100" of fixtures/probe-background-palette show on Windows 98 SE: two
    /// palettes behind another each keep their free entries, new colors take
    /// further ones, and a DIB, a brush and SetPixel draw with the entries
    /// that the log has.
    #[test]
    fn palettes_behind_another_keep_their_entries() {
        for (flags, moved, lost) in [(5u8, 36, 0), (0, 50, 245)] {
            let (mut cpu, hdc) = palette_machine();
            let cpu = &mut cpu;
            let make = |cpu: &mut Cpu, n: usize, tag: u32| {
                let entry = |i| entry_of(probe_color(i, tag) | (flags as u32) << 24);
                let palette = Palette {
                    entries: (0..n).map(entry).collect(),
                    ..Palette::default()
                };
                add_palette(cpu, Kind::Palette { palette })
            };
            let old = make(cpu, 100, 0x11);
            count(cpu, hdc, old, true);
            let (new, third) = (make(cpu, 50, 0x77), make(cpu, 50, 0x33));
            let counts = [new, third, new, third].map(|p| count(cpu, hdc, p, false));
            assert_eq!(counts, [50, 50, 0, 0], "flags {flags}");
            for i in 0..50 {
                let color = probe_color(i, 0x44) | (flags as u32) << 24;
                cpu.bus.guest_write_32(0x8_0000 + 4 * i as u32, color);
            }
            set_palette_entries(cpu, &[new, 0, 50, 0x8_0000]);
            assert_eq!(count(cpu, hdc, new, false), moved, "flags {flags}");
            let map = DeviceMap::new(cpu, new).on_screen(cpu);
            let want: Vec<u32> = (210..246).chain([lost; 14]).collect();
            let drawn = |f: &dyn Fn(usize) -> u32| (0..50).map(f).collect::<Vec<u32>>();
            assert_eq!(drawn(&|i| map.index(i)), want, "dibpal, flags {flags}");
            assert_eq!(drawn(&|i| map.index_drawn(i)), want, "brush, flags {flags}");
            let dib = |i| map.blit_color(probe_color(i, 0x44), None);
            assert_eq!(drawn(&dib), want, "dibrgb, flags {flags}");
            assert_eq!(map.map, (10..60).collect::<Vec<u8>>(), "ddb, flags {flags}");
            assert_eq!(map.own_color(0x0100_0030), Some(0x5A_4430));
            assert_eq!(map.own_color(0x0100_0032), Some(0x5A_4400));
            assert_eq!(map.own_color(0x5A_4430), None);
            let system = system_colors(cpu);
            for (at, tag) in [(110, 0x77), (160, 0x33), (210, 0x44)] {
                assert_eq!(system[at], probe_color(0, tag), "flags {flags}");
            }
            assert_eq!(count(cpu, hdc, new, true), 50, "flags {flags}");
        }
    }

    /// "UnrealizeObject behind 100 colours", "some new colours behind 100"
    /// and "drawn without realizing" of bgpal3.c in the same probe: what
    /// RealizePalette returns, and the entries that each way of drawing uses
    /// while the palette's place on the screen holds and after another
    /// palette was realized in front.
    #[test]
    fn a_palette_behind_counts_and_draws_as_the_probe_logs() {
        for (flags, unrealized, new_colors, fits) in
            [(5u8, [50, 50, 36, 0], 50, 136), (0, [0; 4], 5, 150)]
        {
            let (mut cpu, hdc) = palette_machine();
            let cpu = &mut cpu;
            let make = |cpu: &mut Cpu, n: usize, tag: u32| {
                let entry = |i| entry_of(probe_color(i, tag) | (flags as u32) << 24);
                let palette = Palette {
                    entries: (0..n).map(entry).collect(),
                    ..Palette::default()
                };
                add_palette(cpu, Kind::Palette { palette })
            };
            let old = make(cpu, 100, 0x11);
            count(cpu, hdc, old, true);
            let new = make(cpu, 50, 0x77);
            assert_eq!(count(cpu, hdc, new, false), 50);
            let counts = [(); 4].map(|_| {
                super::super::unrealize_object(cpu, &[new]);
                count(cpu, hdc, new, false)
            });
            assert_eq!(counts, unrealized, "flags {flags}");

            let (mut cpu, hdc) = palette_machine();
            let cpu = &mut cpu;
            let old = make(cpu, 100, 0x11);
            count(cpu, hdc, old, true);
            let new = make(cpu, 50, 0x77);
            count(cpu, hdc, new, false);
            // The one in front realized again without a change.
            select(cpu, hdc, old);
            assert_eq!(realize(cpu, hdc), (0, false));
            let third = make(cpu, 10, 0x33);
            count(cpu, hdc, third, false);
            assert_eq!(system_colors(cpu)[110], probe_color(0, 0x77));
            assert_eq!(system_colors(cpu)[160], probe_color(0, 0x33));
            assert_eq!(count(cpu, hdc, new, false), 0, "flags {flags}");
            for i in 0..5 {
                let color = probe_color(i, 0x44) | (flags as u32) << 24;
                cpu.bus.guest_write_32(0x8_0000 + 4 * i as u32, color);
            }
            set_palette_entries(cpu, &[new, 10, 5, 0x8_0000]);
            assert_eq!(count(cpu, hdc, new, false), new_colors, "flags {flags}");
            let screen = gdi(cpu).palette(new).unwrap().screen.0.clone();
            assert_eq!(resize_palette(cpu, &[new, 40]), Some(TRUE));
            assert_eq!(count(cpu, hdc, new, false), 0, "resized, flags {flags}");
            let resized = gdi(cpu).palette(new).unwrap();
            assert_eq!(resized.screen.0, screen[..40]);
            assert_eq!(resized.mapping, (10..50).collect::<Vec<u8>>());

            let (mut cpu, hdc) = palette_machine();
            let cpu = &mut cpu;
            let old = make(cpu, 100, 0x11);
            count(cpu, hdc, old, true);
            let new = make(cpu, 150, 0x77);
            assert_eq!(count(cpu, hdc, new, false), fits, "flags {flags}");
            let lost = if flags == 0 { 245 } else { 0 };
            let behind: Vec<u32> = (110..246).chain([lost; 14]).collect();
            let mapped: Vec<u32> = (10..160).collect();
            let drawn = |f: &dyn Fn(usize) -> u32| (0..150).map(f).collect::<Vec<u32>>();
            for third in [false, true] {
                if third {
                    let third = make(cpu, 120, 0x33);
                    count(cpu, hdc, third, true);
                }
                let map = DeviceMap::new(cpu, new).on_screen(cpu);
                let case = format!("flags {flags}, another in front {third}");
                let entry = if third { &mapped } else { &behind };
                assert_eq!(drawn(&|i| map.index_drawn(i)), *entry, "brush, {case}");
                assert_eq!(drawn(&|i| map.bitmap_value(i as u32 + 10)), *entry, "blt, {case}");
                assert_eq!(drawn(&|i| map.index(i)), behind, "dibpal, {case}");
                let off = |i| map.blit_color(probe_color(i, 0x77) + 0x1_0000, None);
                assert_eq!(drawn(&off), behind, "diboff, {case}");
                for color in [0xFF_FFFF, 0xFF, 0xC0_C0C0] {
                    let last = behind[149];
                    assert_eq!(map.blit_color(color, None), last, "static, {case}");
                }
                assert_eq!(map.deep_color(probe_color(7, 0x77)), 114, "dib24, {case}");
                assert_eq!(map.deep_color(probe_color(8, 0x77)), 122, "dib24, {case}");
            }
        }
    }

    /// An entry without flags shares an earlier one of its color that isn't
    /// PC_RESERVED, and an entry with a flag shares none (Windows 98 SE, "50
    /// entries, flags ..., repeats ..." in the same probe). DirectDraw's
    /// palettes share none.
    #[test]
    fn repeated_colours_share_by_their_flags() {
        let plain: Vec<u8> = (10..60).collect();
        let shared = |two: &[u8], rest: std::ops::Range<u8>| {
            let mut want: Vec<u8> = (10..31).collect();
            want.extend([30; 4]);
            want.extend(31..36);
            want.extend(two);
            want.extend(rest);
            want
        };
        for (flags, repeats, want) in [
            (0, 0, shared(&[12; 3], 36..53)),
            (4, 0, shared(&[12; 3], 36..53)),
            (1, 0, shared(&[36; 3], 37..54)),
            (1, 1, plain.clone()),
            (4, 4, plain.clone()),
            (5, 5, plain.clone()),
            (0, 4, plain.clone()),
            (0, 1, plain.clone()),
        ] {
            let (mut cpu, hdc) = palette_machine();
            let cpu = &mut cpu;
            let entry = |i| {
                let (color, flags) = match i {
                    20..25 => (20, repeats),
                    30..33 => (2, repeats),
                    _ => (i, flags),
                };
                entry_of(probe_color(color, 0x77) | flags << 24)
            };
            let entries: Vec<[u8; 4]> = (0..50).map(entry).collect();
            let palette = Palette {
                entries: entries.clone(),
                ..Palette::default()
            };
            let hpal = add_palette(cpu, Kind::Palette { palette });
            let mapping = realize_handle(cpu, hdc, hpal, true);
            assert_eq!(mapping, want, "flags {flags}, repeats {repeats}");
            let ddraw = realize_entries(cpu, 0, &entries);
            assert_eq!(gdi(cpu).palette(ddraw).unwrap().mapping, plain);
        }
    }

    /// New colors of a DirectDraw palette show at once, in the entries it
    /// has, though it was the last one realized and its mapping stays.
    #[test]
    fn a_directdraw_palettes_new_colors_show_in_its_entries() {
        let (mut cpu, _) = palette_machine();
        let cpu = &mut cpu;
        let mut entries: Vec<[u8; 4]> = colors(a_color, 0..50).into_iter().map(entry_of).collect();
        let hpal = realize_entries(cpu, 0, &entries);
        let mapping = gdi(cpu).palette(hpal).unwrap().mapping.clone();
        entries[7] = entry_of(b_color(7));
        assert_eq!(realize_entries(cpu, hpal, &entries), hpal);
        assert_eq!(gdi(cpu).palette(hpal).unwrap().mapping, mapping);
        assert_eq!(system_colors(cpu)[mapping[7] as usize], b_color(7));
    }

    /// DeleteObject of a palette that a DC has leaves it: its handle is
    /// still the primary palette's, so a new one stays behind, until another
    /// DeleteObject once no DC has it. The system's own deletes, as of a
    /// metafile's palette, free it once no DC has it. And a mode of more
    /// colours ends the place of a deleted one (Windows 98 SE, the same
    /// probe, "deleted while selected, then released" and "deleted, 16 bits
    /// and back").
    #[test]
    fn a_selected_palette_isnt_deleted_and_a_deep_mode_ends_its_place() {
        use crate::config::DesktopDepth;
        use crate::win32::gdi32::record;
        use crate::win32::user32::{init, sysparams};
        let (mut cpu, hdc) = palette_machine();
        let cpu = &mut cpu;
        init(cpu);
        let a = reserved_palette(cpu, colors(a_color, 0..236).into_iter());
        realize_handle(cpu, hdc, a, true);
        assert_eq!(record::delete(cpu, &[a]), Some(TRUE));
        let b = reserved_palette(cpu, colors(b_color, 0..236).into_iter());
        assert_eq!(count(cpu, hdc, b, false), 0);
        assert!(gdi(cpu).palette(a).is_some(), "released");
        record::delete(cpu, &[a]);
        let c = reserved_palette(cpu, colors(t_color, 0..60).into_iter());
        assert_eq!(c, a);
        select(cpu, hdc, c);
        assert_eq!(realize(cpu, hdc), (60, true));
        for deleted_first in [true, false] {
            let a = reserved_palette(cpu, colors(a_color, 0..236).into_iter());
            realize_handle(cpu, hdc, a, true);
            if deleted_first {
                delete(cpu, hdc, a);
            }
            for depth in [DesktopDepth::TrueColor32, DesktopDepth::Palette] {
                let old = sysparams::display_mode(cpu);
                cpu.bus.win32.desktop_depth = depth;
                sysparams::display_changed(cpu, old);
                if !deleted_first && depth == DesktopDepth::TrueColor32 {
                    delete(cpu, hdc, a);
                }
            }
            for _ in 0..2 {
                let b = reserved_palette(cpu, colors(b_color, 0..236).into_iter());
                select(cpu, hdc, b);
                assert!(!realize(cpu, hdc).1, "deleted first: {deleted_first}");
            }
            assert_eq!(system_colors(cpu)[10..246], colors(a_color, 0..236));
        }
    }

    /// Entries of the same color without flags share one, in front and
    /// behind (Windows 98 SE, the same probe): behind, colors the palette in
    /// front has are its entries, though the mapping doesn't share them.
    #[test]
    fn repeated_colours_share_an_entry() {
        let (mut cpu, hdc) = palette_machine();
        let cpu = &mut cpu;
        let old: Vec<u32> = (0..100).map(|i| probe_color(i, 0x11)).collect();
        realize_colors(cpu, hdc, &old, true);
        let mut odd: Vec<u32> = (0..50).map(|i| probe_color(i, 0x77)).collect();
        odd[..5].copy_from_slice(&old[50..55]);
        let twenty = odd[20];
        odd[20..25].fill(twenty);
        let odd = add(cpu, palette_of(&odd));
        let runs = |first: u8, repeated: u8, last: std::ops::Range<u8>| {
            let mut want: Vec<u8> = (first..repeated).collect();
            want.extend([repeated; 5]);
            want.extend(last);
            want
        };
        assert_eq!(count(cpu, hdc, odd, false), 50);
        let palette = gdi(cpu).palette(odd).unwrap().clone();
        assert_eq!(palette.mapping, runs(10, 30, 31..56));
        let mut behind: Vec<u8> = (60..65).collect();
        behind.extend(runs(110, 125, 126..151));
        assert_eq!(palette.screen.0, behind);
        assert_eq!(count(cpu, hdc, odd, true), 50);
        assert_eq!(gdi(cpu).palette(odd).unwrap().mapping, palette.mapping);
        assert_eq!(system_colors(cpu)[55], probe_color(49, 0x77));
        assert_eq!(system_colors(cpu)[56], old[46]);
    }

    /// A palette that was in front counts 1 behind the default palette, and
    /// EBh behind another one: the counts of "launcher realizes" and
    /// "launcher realizes again" on Windows 98 SE
    /// (fixtures/probe-ddraw-exclusive-palette), where a game set a mode and
    /// showed its window in between.
    #[test]
    fn a_palette_no_longer_in_front_looks_for_entries_again() {
        let (mut cpu, hdc) = palette_machine();
        let cpu = &mut cpu;
        let ramp = |cpu: &mut Cpu, unit: u32| {
            let entry = |v: u32| entry_of((v * unit) | ((PC_NOCOLLAPSE as u32) << 24));
            let palette = Palette {
                entries: (10..246).map(entry).collect(),
                ..Palette::default()
            };
            add_palette(cpu, Kind::Palette { palette })
        };
        let (green, blue) = (ramp(cpu, 0x100), ramp(cpu, 0x1_0000));
        gdi_select_palette(cpu, hdc, green, false);
        assert_eq!(realize(cpu, hdc).0, 0xEC);
        let default = gdi(cpu).stock(DEFAULT_PALETTE);
        gdi_select_palette(cpu, hdc, default, false);
        unrealize(cpu, green);
        assert_eq!(count(cpu, hdc, green, false), 1, "launcher realizes");
        gdi_select_palette(cpu, hdc, blue, false);
        assert_eq!(realize(cpu, hdc).0, 0xEC);
        assert_eq!(count(cpu, hdc, green, false), 0xEB, "and again");
    }

    /// The palette in front goes with its process like one that is deleted:
    /// the next palette has its handle and is in front (Windows 98 SE,
    /// fixtures/probe-background-palette, "a child that leaves its palette,
    /// flags 0"). Where USER realizes the default palette as the program's
    /// window goes, that one is in front, and the next palette takes the
    /// free entries behind it ("flags 5").
    #[test]
    fn a_palette_that_goes_with_its_process_leaves_its_handle_in_front() {
        let (mut cpu, hdc) = palette_machine();
        let cpu = &mut cpu;
        let a = reserved_palette(cpu, colors(a_color, 0..236).into_iter());
        realize_handle(cpu, hdc, a, true);
        gdi(cpu).get_mut(a).unwrap().pid = 77;
        super::super::process_ended(cpu, 77);
        assert!(gdi(cpu).palette(a).is_none());
        assert!(gdi(cpu).system_owner.iter().all(|&o| o != a));
        let b = reserved_palette(cpu, colors(b_color, 0..236).into_iter());
        assert_eq!(b, a);
        select(cpu, hdc, b);
        assert_eq!(realize(cpu, hdc), (236, true));
        gdi(cpu).get_mut(b).unwrap().pid = 77;
        super::super::process_ended(cpu, 77);
        realize_default(cpu);
        let c = reserved_palette(cpu, colors(a_color, 0..236).into_iter());
        select(cpu, hdc, c);
        assert_eq!(realize(cpu, hdc), (236, false));
        assert_eq!(system_colors(cpu)[10..246], colors(a_color, 0..236));
    }

    /// The color `i` of the set `tag` in fixtures/probe-background-palette.
    fn probe_color(i: usize, tag: u32) -> u32 {
        i as u32 | tag << 8 | 0x5A << 16
    }

    /// A palette of that probe: 256 entries, the static colors at the ends
    /// and between them `n` colors of the set `tag` with `flags`, then black
    /// ones.
    fn probe_palette(cpu: &mut Cpu, n: usize, tag: u32, flags: u32) -> u32 {
        let system = system_colors(cpu);
        let entries = (0..256).map(|i| match i {
            10..246 if i - 10 < n => entry_of(probe_color(i, tag) | flags << 24),
            10..246 => [0; 4],
            _ => entry_of(system[i]),
        });
        let palette = Palette {
            entries: entries.collect(),
            ..Palette::default()
        };
        add_palette(cpu, Kind::Palette { palette })
    }

    /// What RealizePalette returns for a palette behind another one and
    /// then in front, its mapping, and the colors on the screen meanwhile,
    /// as Windows 98 SE has them ("old kept" and "old 100 colours, kept" in
    /// fixtures/probe-background-palette). With 100 colors in front, the
    /// first 136 of the one behind are on the screen, at the free entries,
    /// though it maps to the entries from 10 up.
    #[test]
    fn a_palette_behind_another_shows_what_the_free_entries_hold() {
        for (old_flags, new_flags, n, behind, front) in [
            (5, 5, 236, 19, 236),
            (1, 1, 236, 19, 236),
            (4, 4, 236, 255, 213),
            (0, 0, 236, 255, 213),
            (5, 0, 236, 255, 236),
            (0, 5, 236, 19, 236),
            (5, 5, 100, 155, 236),
            (1, 1, 100, 155, 236),
            (4, 4, 100, 255, 235),
            (0, 0, 100, 255, 235),
            (5, 0, 100, 255, 235),
            (0, 5, 100, 155, 236),
        ] {
            let case = format!("old flags {old_flags}, new {new_flags}, {n} colors");
            let (mut cpu, hdc) = palette_machine();
            let cpu = &mut cpu;
            let old = probe_palette(cpu, n, 0x11, old_flags);
            assert_eq!(count(cpu, hdc, old, true), 256, "{case}: old");
            let new = probe_palette(cpu, 236, 0x77, new_flags);
            assert_eq!(count(cpu, hdc, new, false), behind, "{case}: behind");
            let mut want: Vec<u32> = (10..10 + n).map(|i| probe_color(i, 0x11)).collect();
            want.extend((10..246 - n).map(|i| probe_color(i, 0x77)));
            assert_eq!(system_colors(cpu)[10..246], want, "{case}: behind");
            assert_eq!(count(cpu, hdc, new, true), front, "{case}: front");
            let want: Vec<u32> = (10..246).map(|i| probe_color(i, 0x77)).collect();
            assert_eq!(system_colors(cpu)[10..246], want, "{case}: front");
            let mapping = &gdi(cpu).palette(new).unwrap().mapping;
            assert_eq!(*mapping, (0..=255).collect::<Vec<u8>>(), "{case}");
        }
    }

    /// The same for the palettes of "old deleted, then a third": the second
    /// one gets the deleted one's handle, the third is behind it, and then
    /// each is in front in turn.
    #[test]
    fn palettes_in_front_in_turn_count_the_entries_that_move() {
        for (flags, behind, third, back) in [
            (5, 19, 236, 236),
            (1, 19, 236, 236),
            (4, 255, 64, 157),
            (0, 255, 64, 157),
        ] {
            let (mut cpu, hdc) = palette_machine();
            let cpu = &mut cpu;
            let old = probe_palette(cpu, 236, 0x11, flags);
            count(cpu, hdc, old, true);
            delete(cpu, hdc, old);
            let new = probe_palette(cpu, 236, 0x77, flags);
            assert_eq!(count(cpu, hdc, new, false), 256, "flags {flags}");
            let last = probe_palette(cpu, 236, 0x33, flags);
            let counts = [
                count(cpu, hdc, last, false),
                count(cpu, hdc, new, false),
                count(cpu, hdc, last, true),
                count(cpu, hdc, new, false),
                count(cpu, hdc, new, true),
            ];
            assert_eq!(counts, [behind, 0, third, back, back], "flags {flags}");
        }
    }

    /// The counts of fixtures/probe-ddraw-exclusive-palette on Windows 98
    /// SE. Behind another palette each entry goes to its nearest color, of
    /// which entry 0 counts as none. A palette that comes back to the front
    /// with its entries as they were counts none, though its colors go back
    /// into them and the windows are to be told.
    #[test]
    fn a_palette_back_in_front_with_its_entries_counts_none() {
        let (mut cpu, hdc) = palette_machine();
        let cpu = &mut cpu;
        let ramp = |cpu: &mut Cpu, unit: u32| {
            let entry = |v: u32| entry_of((v * unit) | ((PC_NOCOLLAPSE as u32) << 24));
            let entries = (10..246).map(entry).collect();
            let palette = Palette {
                entries,
                ..Palette::default()
            };
            add_palette(cpu, Kind::Palette { palette })
        };
        let (green, blue) = (ramp(cpu, 0x100), ramp(cpu, 0x1_0000));
        let yellow = ramp(cpu, 0x101);
        assert_eq!(count(cpu, hdc, green, true), 236);
        assert_eq!(count(cpu, hdc, yellow, false), 236, "yellow behind green");
        assert_eq!(count(cpu, hdc, blue, true), 236);
        assert_eq!(count(cpu, hdc, yellow, false), 0x41, "yellow behind blue");
        let new_green = ramp(cpu, 0x100);
        assert_eq!(count(cpu, hdc, new_green, false), 0xB5, "a new green");
        let one = reserved_palette(cpu, [0x63_214D].into_iter());
        assert_eq!(count(cpu, hdc, one, true), 1);
        let new_yellow = ramp(cpu, 0x101);
        assert_eq!(count(cpu, hdc, new_yellow, false), 236, "the free entries");
        gdi(cpu).primary_palette = blue;
        unrealize(cpu, blue);
        select(cpu, hdc, blue);
        assert_eq!(realize(cpu, hdc), (0, true), "blue in front again");
        let blues: Vec<u32> = (10..246).map(|v| v << 16).collect();
        assert_eq!(system_colors(cpu)[10..246], blues);
    }

    /// Windows 98 SE and 95 OSR2.5, fixtures/probe-enh-metafile, "four
    /// colours in the background": two of the eight entries are at entry 0,
    /// and UnrealizeObject doesn't make the others count again. In the
    /// foreground all eight count.
    #[test]
    fn unrealize_object_leaves_the_count_in_the_background() {
        let (mut cpu, hdc) = palette_machine();
        let cpu = &mut cpu;
        let color = |i: u32| (10 + i) | 0x55 << 8 | (245 - i) << 16;
        let fill = add(cpu, palette_of(&(0..236).map(color).collect::<Vec<u32>>()));
        let four = [
            0x10_2030, 0x40_5060, 0x70_8090, 0xA0_B0C0, 0, 0xFF_FFFF, 0xFF, 0x80_8080,
        ];
        let four = add(cpu, palette_of(&four));
        assert_eq!(count(cpu, hdc, fill, true), 236);
        assert_eq!(count(cpu, hdc, four, false), 6);
        super::super::unrealize_object(cpu, &[four]);
        assert_eq!(count(cpu, hdc, fill, true), 0);
        assert_eq!(count(cpu, hdc, four, false), 0, "after UnrealizeObject");
        super::super::unrealize_object(cpu, &[four]);
        assert_eq!(count(cpu, hdc, four, true), 8);
    }

    /// A palette behind one whose PC_RESERVED entries fill the system
    /// palette maps to those entries, not to the static colors: they
    /// keep the colors of the one in front, and get its own once it is
    /// in front (Windows 98 SE, fixtures/probe-background-palette).
    #[test]
    fn a_palette_behind_reserved_entries_shows_its_colors_in_front() {
        let (mut cpu, hdc) = palette_machine();
        let cpu = &mut cpu;
        let a = reserved_palette(cpu, colors(a_color, 0..236).into_iter());
        realize_handle(cpu, hdc, a, true);
        let b = reserved_palette(cpu, colors(b_color, 0..236).into_iter());
        let back = realize_handle(cpu, hdc, b, false);
        assert_eq!(back, (10..246).collect::<Vec<u8>>());
        assert_eq!(system_colors(cpu)[10..246], colors(a_color, 0..236));
        unrealize(cpu, b);
        assert_eq!(realize_handle(cpu, hdc, b, true), back);
        assert_eq!(system_colors(cpu)[10..246], colors(b_color, 0..236));
    }

    /// On the screen, PALETTEINDEX of a palette in the background whose
    /// entry shows another palette's color draws the nearest color
    /// shown, and one that shows its own color that entry: with A
    /// holding every free entry, B's F0F0F0 draws the static FFFBF0 at
    /// 246, and its red, a static color, entry 249 (EMF16.EXE, "four
    /// colours in the background").
    #[test]
    fn palette_index_in_the_background_draws_the_nearest_color_shown() {
        let (mut cpu, hdc) = palette_machine();
        let cpu = &mut cpu;
        realize_colors(cpu, hdc, &colors(a_color, 0..236), true);
        let hpal = add(cpu, palette_of(&[0xF0_F0F0, 0x00_00FF]));
        select(cpu, hdc, hpal);
        realize(cpu, hdc);
        let map = DeviceMap::new(cpu, hpal);
        assert_eq!(map.index_drawn(0), map.index(0), "before on_screen");
        let map = map.on_screen(cpu);
        assert_eq!(system_colors(cpu)[246], 0xF0_FBFF);
        assert_eq!(map.index_drawn(0), 246);
        assert_eq!(system_colors(cpu)[249], 0x00_00FF);
        assert_eq!(map.index_drawn(1), 249);
    }

    /// PALETTEINDEX of a PC_EXPLICIT entry of a palette in the
    /// background draws the system palette's entry it names, as it does
    /// in the foreground, not the color nearest RGB(index, 0, 0).
    #[test]
    fn palette_index_of_an_explicit_entry_in_the_background_draws_its_entry() {
        let (mut cpu, hdc) = palette_machine();
        let cpu = &mut cpu;
        realize_colors(cpu, hdc, &colors(a_color, 0..236), true);
        let explicit = entry_of(100 | (PC_EXPLICIT as u32) << 24);
        let palette = Palette {
            entries: vec![entry_of(0xF0_F0F0), explicit],
            mapping: Vec::new(),
            ..Palette::default()
        };
        let hpal = add(cpu, Kind::Palette { palette });
        select(cpu, hdc, hpal);
        realize(cpu, hdc);
        let map = DeviceMap::new(cpu, hpal).on_screen(cpu);
        assert_eq!(system_colors(cpu)[100], a_color(90));
        assert_eq!(map.index_drawn(1), 100);
    }

    /// A DIB's colors through a palette of PC_EXPLICIT entries behind: entry
    /// n counts as RGB(n, 0, 0) (Windows 98 SE,
    /// fixtures/probe-background-palette, "explicit, behind").
    #[test]
    fn a_dibs_colors_behind_find_explicit_entries_as_shades_of_red() {
        let (mut cpu, hdc) = palette_machine();
        let cpu = &mut cpu;
        realize_colors(cpu, hdc, &colors(a_color, 0..236), true);
        let entries = (0..256u32).map(|i| entry_of(i | (PC_EXPLICIT as u32) << 24));
        let palette = Palette {
            entries: entries.collect(),
            ..Palette::default()
        };
        let hpal = add(cpu, Kind::Palette { palette });
        select(cpu, hdc, hpal);
        realize(cpu, hdc);
        let map = DeviceMap::new(cpu, hpal).on_screen(cpu);
        let drawn = [0xFF_FFFF, 0xFF, 0, 0xC0_C0C0, 0x01_01FE, 0x5A_7703];
        let drawn = drawn.map(|color| map.blit_color(color, None));
        assert_eq!(drawn, [255, 255, 0, 192, 254, 3]);
    }

    /// A program that shows picture after picture behind the palette in
    /// front, each with a palette of its own that it deletes: realizing the
    /// one in front frees the entries, though nothing changed there (Windows
    /// 98 SE, the same probe, "deleted behind, the one in front realized
    /// again").
    #[test]
    fn the_front_palette_realized_again_frees_deleted_ones_entries() {
        for flags in [PC_RESERVED, 0] {
            let (mut cpu, hdc) = palette_machine();
            let cpu = &mut cpu;
            let make = |cpu: &mut Cpu, colors: Vec<u32>| {
                let entry = |c| entry_of(c | (flags as u32) << 24);
                let entries = colors.into_iter().map(entry).collect();
                let palette = Palette {
                    entries,
                    ..Palette::default()
                };
                add_palette(cpu, Kind::Palette { palette })
            };
            let front = make(cpu, colors(a_color, 0..100));
            realize_handle(cpu, hdc, front, true);
            for i in 0..6 {
                let picture = colors(b_color, 10 * i..10 * i + 50);
                let behind = make(cpu, picture.clone());
                select(cpu, hdc, behind);
                assert_eq!(realize(cpu, hdc), (50, false), "flags {flags}");
                assert_eq!(system_colors(cpu)[110..160], picture);
                select(cpu, hdc, front);
                super::super::delete_object(cpu, &[behind]);
                assert_eq!(realize(cpu, hdc), (0, flags != 0), "flags {flags}");
            }
        }
    }

    /// Two palettes behind share their entries, and the one that took them is
    /// deleted: the other one keeps them (the same probe, "two behind with the
    /// same colours, the first deleted").
    #[test]
    fn a_palette_keeps_the_entries_it_shares_with_a_deleted_one() {
        let (mut cpu, hdc) = palette_machine();
        let cpu = &mut cpu;
        let front = add(cpu, palette_of(&colors(a_color, 0..100)));
        realize_handle(cpu, hdc, front, true);
        let first = add(cpu, palette_of(&colors(b_color, 0..50)));
        let second = add(cpu, palette_of(&colors(b_color, 0..50)));
        for hpal in [first, second] {
            select(cpu, hdc, hpal);
            assert_eq!(realize(cpu, hdc), (50, false));
        }
        super::super::delete_object(cpu, &[first]);
        select(cpu, hdc, front);
        assert_eq!(realize(cpu, hdc), (0, false));
        let third = add(cpu, palette_of(&colors(t_color, 0..60)));
        select(cpu, hdc, third);
        realize(cpu, hdc);
        assert_eq!(system_colors(cpu)[110..160], colors(b_color, 0..50));
        assert_eq!(system_colors(cpu)[160..220], colors(t_color, 0..60));
    }

    /// Two palettes behind, and the last one realized is deleted: realizing
    /// the one in front frees the other one's entries too, which gets new ones
    /// when it is realized again. If the other one of the two is deleted, all
    /// stay taken, also those that nothing shows (the same probe, "two
    /// behind, the last one deleted" and "nearest colours beside a deleted
    /// one").
    #[test]
    fn deleting_the_last_realized_palette_frees_all_entries_behind() {
        for last in [true, false] {
            let (mut cpu, hdc) = palette_machine();
            let cpu = &mut cpu;
            let front = add(cpu, palette_of(&colors(a_color, 0..100)));
            realize_handle(cpu, hdc, front, true);
            let first = add(cpu, palette_of(&colors(b_color, 0..50)));
            let second = add(cpu, palette_of(&colors(b_color, 50..100)));
            for hpal in [first, second] {
                select(cpu, hdc, hpal);
                assert_eq!(realize(cpu, hdc), (50, false));
            }
            let (gone, left) = if last { (second, first) } else { (first, second) };
            delete(cpu, hdc, gone);
            select(cpu, hdc, front);
            assert_eq!(realize(cpu, hdc), (0, false));
            let third = add(cpu, palette_of(&colors(t_color, 0..60)));
            select(cpu, hdc, third);
            realize(cpu, hdc);
            select(cpu, hdc, left);
            let again = realize(cpu, hdc);
            let system = system_colors(cpu);
            if last {
                assert_eq!(system[110..170], colors(t_color, 0..60));
                assert_eq!(system[170..220], colors(b_color, 0..50));
                assert_eq!(again, (50, false));
            } else {
                assert_eq!(system[110..210], colors(b_color, 0..100));
                assert_eq!(again, (0, false));
            }
        }
    }

    /// The palette behind gets new colors again and again, with the one in
    /// front realized between: that frees its old entries, so it has the same
    /// ones each time (the same probe, "last one with new colours, then
    /// front").
    #[test]
    fn new_colors_behind_take_the_old_ones_entries_after_the_front_one() {
        let (mut cpu, hdc) = palette_machine();
        let cpu = &mut cpu;
        let front = add(cpu, palette_of(&colors(a_color, 0..100)));
        realize_handle(cpu, hdc, front, true);
        let behind = add(cpu, palette_of(&colors(b_color, 0..50)));
        select(cpu, hdc, behind);
        assert_eq!(realize(cpu, hdc), (50, false));
        for i in 1..5 {
            let new = colors(b_color, 30 * i..30 * i + 50);
            for (k, &color) in new.iter().enumerate() {
                cpu.bus.guest_write_32(0x8_0000 + 4 * k as u32, color);
            }
            assert_eq!(
                set_palette_entries(cpu, &[behind, 0, 50, 0x8_0000]),
                Some(50)
            );
            select(cpu, hdc, front);
            assert_eq!(realize(cpu, hdc), (0, false));
            select(cpu, hdc, behind);
            assert_eq!(realize(cpu, hdc), (50, false));
            assert_eq!(system_colors(cpu)[110..160], new);
        }
    }

    /// A blit from an 8-bit bitmap to a monochrome one sets the pixels
    /// whose value SetPixel stores for the source DC's background color,
    /// where the palette has a color twice too: Hell Cab makes its
    /// pictures' masks with PALETTEINDEX(255), a white its palette has at
    /// two entries. The values are Windows 98 SE's and 3.11's
    /// (fixtures/probe-mono-mask-palette).
    #[test]
    fn a_mask_blit_matches_the_entry_the_background_color_draws_with() {
        use crate::win32::gdi32::{bitmap, draw};
        let (mut cpu, src) = palette_machine();
        let cpu = &mut cpu;
        // The probe's palette: the static colors at the ends, and white,
        // black and a color of its own twice between them.
        let system = system_colors(cpu);
        let entries = (0..256).map(|i| match i {
            20 => entry_of(0xFF_FFFF | (PC_NOCOLLAPSE as u32) << 24),
            30 => entry_of((PC_NOCOLLAPSE as u32) << 24),
            40 | 41 => entry_of(0x4D_C80A | (PC_NOCOLLAPSE as u32) << 24),
            10..246 => entry_of(a_color(i as u32 - 10) | (PC_NOCOLLAPSE as u32) << 24),
            _ => entry_of(system[i]),
        });
        let palette = Palette {
            entries: entries.collect(),
            mapping: Vec::new(),
            ..Palette::default()
        };
        let hpal = add(cpu, Kind::Palette { palette });
        gdi(cpu).primary_palette = hpal;
        select(cpu, src, hpal);
        realize(cpu, src);

        let dst = dc::create_compatible_dc(cpu, &[0]).unwrap();
        let mono = bitmap::create_bitmap(cpu, &[256, 1, 1, 1, 0]).unwrap();
        dc::select_object(cpu, &[dst, mono]);
        // A bitmap of 8 bits a pixel, its values 0 to 255.
        let color = bitmap::create_bitmap(cpu, &[256, 1, 1, 8, 0]).unwrap();
        dc::select_object(cpu, &[src, color]);
        let fill = |cpu: &mut Cpu| {
            let row: Vec<u8> = (0..=255).collect();
            match gdi(cpu).get_mut(color).map(|o| &mut o.kind) {
                Some(Kind::Bitmap { bitmap }) => bitmap.bits[..256].copy_from_slice(&row),
                _ => panic!("no bitmap"),
            }
        };
        fill(cpu);
        let matches = |cpu: &mut Cpu, bk: u32| {
            dc::set_bk_color(cpu, &[src, bk]);
            draw::bit_blt(cpu, &[dst, 0, 0, 256, 1, src, 0, 0, 0x00CC_0020]);
            (0..256)
                .filter(|&x| draw::get_pixel(cpu, &[dst, x, 0]) == Some(0xFF_FFFF))
                .collect::<Vec<u32>>()
        };
        for (bk, value) in [
            (0x0100_0014, 20),
            (0x0100_001E, 30),
            (0x0100_0028, 40),
            (0x0100_0029, 41),
            (0xFF_FFFF, 255),
            (0, 0),
            (0xFF, 249),
            (0x4D_C80A, 6),
            (0x02FF_FFFF, 20),
            (0x024D_C80A, 40),
        ] {
            assert_eq!(matches(cpu, bk), [value], "background {bk:08X}");
        }
        // An index past the end of a short palette is its first entry.
        let short = Palette {
            entries: (0..16).map(|i| entry_of(a_color(200 + i))).collect(),
            mapping: (10..26).collect(),
            ..Palette::default()
        };
        let short = add(cpu, Kind::Palette { palette: short });
        select(cpu, src, short);
        for (index, value) in [(0, 10), (3, 13), (15, 25), (16, 10), (19, 10), (200, 10)] {
            assert_eq!(matches(cpu, 0x0100_0000 | index), [value], "index {index}");
        }
        select(cpu, src, hpal);
        // WHITENESS, BLACKNESS and their ROP2s store the last and the
        // first entry, which the masks for white and black match.
        for (rop, bk) in [(0x00FF_0062, 0xFF_FFFF), (0x42, 0)] {
            draw::pat_blt(cpu, &[src, 7, 0, 1, 1, rop]);
            let set = matches(cpu, bk);
            assert!(set.contains(&7), "{rop:08X}: {set:?}");
        }
        fill(cpu);
        // With only black and white kept by the system, a color draws with
        // the entry it has in the system's 20.
        gdi(cpu).system_use = static_uses(SYSPAL_NOSTATIC);
        for (bk, value) in [
            (0xFF_FFFF, 255),
            (0, 0),
            (0xFF, 249),
            (0x4D_C80A, 6),
            (0xFF_00FF, 253),
            (0xC0_C0C0, 7),
            (0x024D_C80A, 40),
        ] {
            assert_eq!(matches(cpu, bk), [value], "SYSPAL_NOSTATIC, background {bk:08X}");
        }
        // GetNearestColor still gives the static color, whatever color the
        // entry has.
        gdi(cpu).system_palette[253] = entry_of(0x63_02FD);
        for (color, near) in [
            (0xFF_00FF, 0xFF_00FF),
            (0x4D_C80A, 0x80_8000),
            (0x024D_C80A, 0x4D_C80A),
        ] {
            assert_eq!(dc::get_nearest_color(cpu, &[src, color]), Some(near));
        }
        gdi(cpu).system_use = static_uses(SYSPAL_STATIC);
        // The default palette has 20 entries.
        let default = gdi(cpu).stock(DEFAULT_PALETTE);
        select(cpu, src, default);
        for bk in [0x0100_0014, 0x0100_001E, 0x0100_00FF] {
            assert_eq!(matches(cpu, bk), [0], "background {bk:08X}");
        }
    }

    /// In the foreground a palette takes the entries from 10 up, those
    /// the palette before it holds included, though others are free; an
    /// entry of a free entry's old color doesn't take it. Windows 95
    /// OSR2.5 and 98 SE do so (#2139's probes palprob3 and palprob4).
    #[test]
    fn a_foreground_palette_takes_the_entries_from_the_bottom() {
        let (mut cpu, hdc) = palette_machine();
        let cpu = &mut cpu;
        realize_colors(cpu, hdc, &colors(a_color, 0..236), true);
        // A2, A's first 100 colors: 110 to 245 are free, with A's colors.
        realize_colors(cpu, hdc, &colors(a_color, 0..100), true);
        let mut g = colors(a_color, 150..153);
        g.extend(colors(b_color, 3..236));
        let front = realize_colors(cpu, hdc, &g, true);
        assert_eq!(front, (10..246).collect::<Vec<u8>>());
        let system = system_colors(cpu);
        assert_eq!((system[10], system[160]), (a_color(150), b_color(150)));
    }

    /// Baku Baku Animal realizes palettes of 134 PC_RESERVED entries in
    /// the foreground one after another, deleting some, and draws with
    /// the system palette's entries 10 to 143 for the last one's. On
    /// Windows 98 SE each takes 10 to 143, though 144 to 245 are free.
    #[test]
    fn each_new_foreground_palette_takes_ten_up() {
        let (mut cpu, hdc) = palette_machine();
        let cpu = &mut cpu;
        init(cpu);
        let black = || std::iter::repeat_n(0, 134);
        let want = (10..144).collect::<Vec<u8>>();
        let a = reserved_palette(cpu, black());
        assert_eq!(realize_handle(cpu, hdc, a, true), want);
        delete(cpu, hdc, a);
        let b = reserved_palette(cpu, black());
        assert_eq!(realize_handle(cpu, hdc, b, true), want);
        let c = reserved_palette(cpu, black());
        assert_eq!(realize_handle(cpu, hdc, c, true), want, "b kept");
        delete(cpu, hdc, c);
        delete(cpu, hdc, b);
        let d = reserved_palette(cpu, black());
        assert_eq!(realize_handle(cpu, hdc, d, true), want);
    }

    /// A palette in the background shows its colors in the free entries,
    /// where AnimatePalette changes them, though it maps to the entries from
    /// 10 up. One realized in the foreground takes those the one in the
    /// background holds, and puts its colors there; the entries it doesn't
    /// take keep their colors. Windows 98 SE does both (#2139's palprobe,
    /// "background palette of another window": the marks at 110 to 159).
    #[test]
    fn a_foreground_palette_takes_a_background_palettes_entries() {
        let (mut cpu, hdc) = palette_machine();
        let cpu = &mut cpu;
        init(cpu);
        let shade = |g: u32| (0..236).map(move |i| i | g << 8);
        let r1 = reserved_palette(cpu, shade(1));
        realize_handle(cpu, hdc, r1, true);
        let r2 = reserved_palette(cpu, shade(2).take(100));
        realize_handle(cpu, hdc, r2, true);
        let bg = reserved_palette(cpu, shade(3).take(50));
        let behind = realize_handle(cpu, hdc, bg, false);
        assert_eq!(behind, (10..60).collect::<Vec<u8>>());
        let own: Vec<u32> = shade(3).take(50).collect();
        assert_eq!(system_colors(cpu)[110..160], own);
        let marks: Vec<u32> = shade(5).take(50).collect();
        let reserved = |c: &u32| c | (PC_RESERVED as u32) << 24;
        let entries: Vec<u32> = marks.iter().map(reserved).collect();
        write_words(cpu, 0x1_0000, &entries);
        assert_eq!(animate_palette(cpu, &[bg, 0, 50, 0x1_0000]), Some(TRUE));
        assert_eq!(system_colors(cpu)[110..160], marks);
        assert_eq!(system_colors(cpu)[10], 2 << 8, "the front palette's entry");
        let r3 = reserved_palette(cpu, shade(4).take(134));
        let front = realize_handle(cpu, hdc, r3, true);
        assert_eq!(front, (10..144).collect::<Vec<u8>>());
        let system = system_colors(cpu);
        assert_eq!((system[110], system[143]), (100 | 4 << 8, 133 | 4 << 8));
        assert_eq!((system[144], system[159]), (34 | 5 << 8, 49 | 5 << 8));
    }

    /// In the background the free entries get the palette's first colors,
    /// as on Windows 95 OSR2.5 and 98 SE (#2136's palprob4); the others
    /// keep theirs. It maps to the entries from 10 up all the same.
    #[test]
    fn a_background_palette_fills_the_free_entries_with_its_first_colors() {
        let (mut cpu, hdc) = palette_machine();
        let cpu = &mut cpu;
        realize_colors(cpu, hdc, &colors(a_color, 0..236), true);
        // A4, A's last 136 colors, at 10 to 145: 146 to 245 are free.
        realize_colors(cpu, hdc, &colors(a_color, 100..236), true);
        let back = realize_colors(cpu, hdc, &colors(b_color, 0..236), false);
        assert_eq!(back, (10..246).collect::<Vec<u8>>());
        let system = system_colors(cpu);
        assert_eq!(system[10], a_color(100));
        assert_eq!(system[145], a_color(235));
        assert_eq!(system[146], b_color(0));
        assert_eq!(system[245], b_color(99));
    }

    /// T's colors, a toolbar's 63, none static, A's or B's.
    fn t_color(i: u32) -> u32 {
        200 | (4 * i) << 8 | 50 << 16
    }

    /// Realize the palette `hpal` in the foreground or the background, as
    /// GDISelectPalette and RealizePalette do: its mapping.
    fn realize_handle(cpu: &mut Cpu, hdc: u32, hpal: u32, primary: bool) -> Vec<u8> {
        count(cpu, hdc, hpal, primary);
        gdi(cpu).palette(hpal).unwrap().mapping.clone()
    }

    /// The same: what RealizePalette returns.
    fn count(cpu: &mut Cpu, hdc: u32, hpal: u32, primary: bool) -> u32 {
        if primary {
            if gdi(cpu).primary_palette != hpal {
                gdi(cpu).primary_palette = hpal;
                displace(gdi(cpu));
            }
            unrealize(cpu, hpal);
        }
        select(cpu, hdc, hpal);
        realize(cpu, hdc).0
    }

    /// A palette of T's colors with B in front, B holding T's 5 to 7 at
    /// its entries 30 to 32 (40 to 42): it shares those on the screen, but
    /// not in its mapping.
    fn t_with_b_in_front(cpu: &mut Cpu, hdc: u32) -> u32 {
        realize_colors(cpu, hdc, &colors(a_color, 0..236), true);
        let mut b = colors(b_color, 0..236);
        b[30..33].copy_from_slice(&colors(t_color, 5..8));
        realize_colors(cpu, hdc, &b, true);
        let t = add(cpu, palette_of(&colors(t_color, 0..63)));
        let mapping = realize_handle(cpu, hdc, t, false);
        assert_eq!(mapping, (10..73).collect::<Vec<u8>>());
        assert_eq!(gdi(cpu).palette(t).unwrap().screen[5..8], [40, 41, 42]);
        t
    }

    /// A palette realized again keeps the entries its first realization
    /// gave it, in the background and in the foreground, where its colors
    /// then go; UnrealizeObject makes it map from scratch. Windows 95
    /// OSR2.5 does so (probes X6a, X6b and X6d of #2038).
    #[test]
    fn a_palette_keeps_its_entries_until_unrealized() {
        let (mut cpu, hdc) = palette_machine();
        let cpu = &mut cpu;
        let t = t_with_b_in_front(cpu, hdc);
        let first = gdi(cpu).palette(t).unwrap().mapping.clone();
        realize_colors(cpu, hdc, &colors(a_color, 0..236), true);
        assert_eq!(
            realize_handle(cpu, hdc, t, false),
            first,
            "in the background"
        );
        assert_eq!(
            realize_handle(cpu, hdc, t, true),
            first,
            "in the foreground"
        );
        let system = system_colors(cpu);
        assert_eq!((system[10], system[15]), (t_color(0), t_color(5)));
        realize_colors(cpu, hdc, &colors(a_color, 0..236), true);
        super::super::unrealize_object(cpu, &[t]);
        let again = realize_handle(cpu, hdc, t, false);
        assert_eq!(again, (10..73).collect::<Vec<u8>>(), "unrealized");
    }

    /// Realized again in the background, a palette keeps entries another
    /// palette has made PC_RESERVED since, which keep that one's colors
    /// (probe X6f of #2038).
    #[test]
    fn a_palette_keeps_entries_another_reserved() {
        let (mut cpu, hdc) = palette_machine();
        let cpu = &mut cpu;
        realize_colors(cpu, hdc, &colors(a_color, 0..236), true);
        let t = add(cpu, palette_of(&colors(t_color, 0..63)));
        let first = realize_handle(cpu, hdc, t, false);
        let reserved = reserved_palette(cpu, (0..40).map(|i| 7 | i << 8 | 9 << 16));
        realize_handle(cpu, hdc, reserved, true);
        assert_eq!(realize_handle(cpu, hdc, t, false), first);
        assert_eq!(system_colors(cpu)[10], 7 | 9 << 16);
    }

    /// After SetPaletteEntries a palette realized in the background maps
    /// from scratch: a static color among the new ones takes the static
    /// entry, and the others move down (probe X7a of #2038 for the moving).
    #[test]
    fn new_colors_map_a_background_palette_again() {
        let (mut cpu, hdc) = palette_machine();
        let cpu = &mut cpu;
        realize_colors(cpu, hdc, &colors(a_color, 0..236), true);
        let t = add(cpu, palette_of(&colors(t_color, 0..63)));
        realize_handle(cpu, hdc, t, false);
        cpu.bus.guest_write_32(0x8_0000, 0xFF);
        assert_eq!(set_palette_entries(cpu, &[t, 0, 1, 0x8_0000]), Some(1));
        let mut want = vec![249];
        want.extend(10..72);
        assert_eq!(realize_handle(cpu, hdc, t, false), want);
    }

    /// A palette that kept its mapping counts the entries that moved on
    /// the screen: in the background behind B, none; in the foreground, all
    /// 63, as B's entries 40 to 42 aren't those of the mapping.
    #[test]
    fn a_kept_mapping_counts_the_entries_that_moved() {
        let (mut cpu, hdc) = palette_machine();
        let cpu = &mut cpu;
        let t = t_with_b_in_front(cpu, hdc);
        realize_colors(cpu, hdc, &colors(b_color, 0..10), false);
        select(cpu, hdc, t);
        assert_eq!(realize(cpu, hdc), (0, false), "in the background");
        gdi(cpu).primary_palette = t;
        unrealize(cpu, t);
        assert_eq!(realize(cpu, hdc), (63, true), "in the foreground");
    }

    /// SetSystemPaletteUse leaves a palette its mapping. After
    /// UnrealizeObject the colors that had no entry left get entries of
    /// their own with SYSPAL_NOSTATIC.
    #[test]
    fn after_set_system_palette_use_unrealize_object_maps_a_palette_again() {
        let (mut cpu, hdc) = palette_machine();
        let cpu = &mut cpu;
        let mut p = colors(a_color, 0..236);
        p.extend(colors(t_color, 0..10));
        let p = add(cpu, palette_of(&p));
        let first = realize_handle(cpu, hdc, p, true);
        assert!(first[236..].iter().all(|m| (10..246).contains(m)));
        set_system_palette_use(cpu, &[hdc, SYSPAL_NOSTATIC]);
        assert_eq!(realize_handle(cpu, hdc, p, true), first, "kept");
        forget_mapping(cpu, p);
        let mut again = realize_handle(cpu, hdc, p, true);
        again.sort_unstable();
        again.dedup();
        assert_eq!(again.len(), 246, "an entry each");
    }

    /// The palette of fixtures/probe-background-palette's `bgpal5`: black,
    /// 254 PC_RESERVED colors of the set 0x11, and white.
    fn hell_cab_palette(cpu: &mut Cpu) -> u32 {
        bgpal5_palette(cpu, PC_RESERVED)
    }

    /// The same with `flags` for the 254 colors.
    fn bgpal5_palette(cpu: &mut Cpu, flags: u8) -> u32 {
        let entries = (0..256).map(|i| match i {
            0 => [0; 4],
            255 => [255, 255, 255, 0],
            _ => entry_of(probe_color(i, 0x11) | (flags as u32) << 24),
        });
        let palette = Palette {
            entries: entries.collect(),
            ..Palette::default()
        };
        add_palette(cpu, Kind::Palette { palette })
    }

    /// Hell Cab's calls (#5583): its palette is realized behind another
    /// one, and again after SYSPAL_NOSTATIC and UnrealizeObject. All its
    /// colors are on the screen then, also where the palette in front had
    /// the entries. Unrealized once more it finds none free, and going back
    /// to SYSPAL_STATIC frees none. The counts are Windows 98 SE's
    /// (`bgpal5`, "behind another palette of 236"). There the shell can take
    /// the entries first when it repaints, as after the game's SetSysColors
    /// ("as Hell Cab"); the built-in Windows has no such palette.
    #[test]
    fn syspal_nostatic_frees_the_entries_for_a_palette_behind() {
        let (mut cpu, hdc) = palette_machine();
        let cpu = &mut cpu;
        realize_colors(cpu, hdc, &colors(a_color, 0..236), true);
        let p = hell_cab_palette(cpu);
        assert_eq!(count(cpu, hdc, p, false), 1);
        set_system_palette_use(cpu, &[hdc, SYSPAL_NOSTATIC]);
        forget_mapping(cpu, p);
        assert_eq!(count(cpu, hdc, p, false), 254);
        let own: Vec<u32> = (1..255).map(|i| probe_color(i, 0x11)).collect();
        assert_eq!(system_colors(cpu)[1..255], own);
        let all: Vec<u8> = (0..=255).collect();
        assert_eq!(gdi(cpu).palette(p).unwrap().screen.0, all);
        assert_eq!(gdi(cpu).palette(p).unwrap().mapping, all);
        forget_mapping(cpu, p);
        assert_eq!(count(cpu, hdc, p, false), 254);
        assert_eq!(gdi(cpu).palette(p).unwrap().screen[1..255], [0; 254]);
        set_system_palette_use(cpu, &[hdc, SYSPAL_STATIC]);
        assert_eq!(system_colors(cpu)[10..246], own[9..245]);
        forget_mapping(cpu, p);
        assert_eq!(count(cpu, hdc, p, false), 0);
    }

    /// SYSPAL_NOSTATIC frees the entries at each call, so a program that
    /// calls it before each picture has all its colors in each. The palette
    /// gets the entries it had, and counts none (`bgpal6`, "SYSPAL_NOSTATIC
    /// twice").
    #[test]
    fn syspal_nostatic_frees_the_entries_again() {
        let (mut cpu, hdc) = palette_machine();
        let cpu = &mut cpu;
        realize_colors(cpu, hdc, &colors(a_color, 0..236), true);
        let p = hell_cab_palette(cpu);
        let all: Vec<u8> = (0..=255).collect();
        for want in [255, 0] {
            set_system_palette_use(cpu, &[hdc, SYSPAL_NOSTATIC]);
            forget_mapping(cpu, p);
            assert_eq!(count(cpu, hdc, p, false), want);
            assert_eq!(gdi(cpu).palette(p).unwrap().screen.0, all);
        }
    }

    /// Without UnrealizeObject, once another palette took 10 of the entries
    /// that a second SYSPAL_NOSTATIC freed, a palette behind moves to those
    /// left. One in front does nothing, and has those 10 no more (`bgpal6`,
    /// "SYSPAL_NOSTATIC twice, no UnrealizeObject", and in front).
    #[test]
    fn syspal_nostatic_again_moves_only_a_palette_behind() {
        for front in [false, true] {
            let (mut cpu, hdc) = palette_machine();
            let cpu = &mut cpu;
            if !front {
                realize_colors(cpu, hdc, &colors(a_color, 0..236), true);
            }
            set_system_palette_use(cpu, &[hdc, SYSPAL_NOSTATIC]);
            let p = hell_cab_palette(cpu);
            count(cpu, hdc, p, front);
            set_system_palette_use(cpu, &[hdc, SYSPAL_NOSTATIC]);
            let between: Vec<u32> = (0..10).map(|i| probe_color(i, 0x44)).collect();
            let other = add(cpu, palette_of(&between));
            assert_eq!(count(cpu, hdc, other, false), 10);
            assert_eq!(count(cpu, hdc, p, front), if front { 0 } else { 254 });
            let system = system_colors(cpu);
            assert_eq!(system[1..11], between);
            let first = if front { 11 } else { 1 };
            assert_eq!(system[11], probe_color(first, 0x11));
        }
    }

    /// Colors without flags that had no entry left in the mapping share
    /// one, and behind, that entry draws as the last of them that has
    /// another on the screen: 236 to 254 map to 245, and brushes and pens
    /// draw them all as 244 (`bgpal6`, "no flags, static colours back,
    /// whole rows").
    #[test]
    fn a_shared_entry_behind_draws_as_its_last_color() {
        let (mut cpu, hdc) = palette_machine();
        let cpu = &mut cpu;
        realize_colors(cpu, hdc, &colors(a_color, 0..236), true);
        let p = bgpal5_palette(cpu, 0);
        set_system_palette_use(cpu, &[hdc, SYSPAL_NOSTATIC]);
        count(cpu, hdc, p, false);
        set_system_palette_use(cpu, &[hdc, SYSPAL_STATIC]);
        forget_mapping(cpu, p);
        assert_eq!(count(cpu, hdc, p, false), 18);
        let palette = gdi(cpu).palette(p).unwrap();
        assert_eq!(palette.mapping[236..255], [245; 19]);
        assert_eq!(palette.screen[236..246], (236..=245).collect::<Vec<u8>>());
        let map = DeviceMap::new(cpu, p).on_screen(cpu);
        assert_eq!(map.index_drawn(235), 235);
        assert!((236..255).all(|i| map.index_drawn(i) == 244));
    }

    /// Without UnrealizeObject, SetSystemPaletteUse changes nothing for the
    /// palette realized last, which still draws as entry 0 where it got no
    /// entry. Once another one was realized behind, it takes the entries
    /// that one left, and keeps its mapping. Brushes and copies of a DDB go
    /// through that: the 18 PC_RESERVED colors that have entry 0 there draw
    /// as it, though 8 of them got an entry, which DIBs draw with
    /// (`bgpal5`, "no UnrealizeObject" and "no UnrealizeObject, another
    /// between").
    #[test]
    fn a_palette_keeps_its_mapping_after_set_system_palette_use() {
        let (mut cpu, hdc) = palette_machine();
        let cpu = &mut cpu;
        realize_colors(cpu, hdc, &colors(a_color, 0..236), true);
        let p = hell_cab_palette(cpu);
        assert_eq!(count(cpu, hdc, p, false), 1);
        let kept = gdi(cpu).palette(p).unwrap().mapping.clone();
        assert_eq!(kept[1..237], (10..246).collect::<Vec<u8>>());
        set_system_palette_use(cpu, &[hdc, SYSPAL_NOSTATIC]);
        assert_eq!(count(cpu, hdc, p, false), 0);
        assert_eq!(system_colors(cpu)[10..246], colors(a_color, 0..236));
        let map = DeviceMap::new(cpu, p).on_screen(cpu);
        assert!((1..255).all(|i| map.index_drawn(i) == 0), "brush");
        assert!((10..246).all(|v| map.bitmap_value(v) == 0), "blt");
        let between: Vec<u32> = (0..10).map(|i| probe_color(i, 0x44)).collect();
        let other = add(cpu, palette_of(&between));
        assert_eq!(count(cpu, hdc, other, false), 10);
        assert_eq!(count(cpu, hdc, p, false), 244);
        let system = system_colors(cpu);
        assert_eq!(system[1..11], between);
        assert_eq!(system[11], probe_color(1, 0x11));
        assert_eq!(system[254], probe_color(244, 0x11));
        assert_eq!(gdi(cpu).palette(p).unwrap().mapping, kept);
        assert_eq!(kept[237..255], [0; 18]);
        let map = DeviceMap::new(cpu, p).on_screen(cpu);
        assert!((1..237).all(|i| map.index_drawn(i) == i as u32 + 10), "brush");
        assert!((237..255).all(|i| map.index_drawn(i) == 0), "brush");
        assert!((10..246).all(|v| map.bitmap_value(v) == v + 1), "blt");
        assert!((1..245).all(|i| map.index(i) == i as u32 + 10), "dibpal");
    }

    /// A mapping from SYSPAL_NOSTATIC, entries 1 to 254, stays when the
    /// static colors come back. Behind, the static entries then stand for
    /// themselves in it, and the others for the entry 0 that its colors have
    /// where none is free (`bgpal5`, "UnrealizeObject once, another
    /// between").
    #[test]
    fn static_entries_stand_for_themselves_behind() {
        let (mut cpu, hdc) = palette_machine();
        let cpu = &mut cpu;
        realize_colors(cpu, hdc, &colors(a_color, 0..236), true);
        set_system_palette_use(cpu, &[hdc, SYSPAL_NOSTATIC]);
        let p = hell_cab_palette(cpu);
        assert_eq!(count(cpu, hdc, p, false), 255, "white too");
        set_system_palette_use(cpu, &[hdc, SYSPAL_STATIC]);
        let other = add(cpu, palette_of(&[probe_color(0, 0x55)]));
        count(cpu, hdc, other, false);
        assert_eq!(count(cpu, hdc, p, false), 254);
        let all: Vec<u8> = (0..=255).collect();
        assert_eq!(gdi(cpu).palette(p).unwrap().mapping, all);
        let map = DeviceMap::new(cpu, p).on_screen(cpu);
        for i in 0..256 {
            let want = if (10..246).contains(&i) { 0 } else { i as u32 };
            assert_eq!(map.index_drawn(i), want, "brush {i}");
            assert_eq!(map.bitmap_value(i as u32), want, "blt {i}");
        }
    }

    /// In front, SYSPAL_NOSTATIC takes the palette's entries away as well:
    /// AnimatePalette no longer shows, also after RealizePalette, which
    /// does nothing, until UnrealizeObject and a realization (`bgpal5`, "in
    /// front, no UnrealizeObject" and "without bForceBackground").
    #[test]
    fn a_palette_in_front_animates_again_after_unrealize_object() {
        let (mut cpu, hdc) = palette_machine();
        let cpu = &mut cpu;
        let p = hell_cab_palette(cpu);
        count(cpu, hdc, p, true);
        let at = 0x10000;
        let set = |cpu: &mut Cpu, tag| {
            let reserved = (PC_RESERVED as u32) << 24;
            write_words(cpu, at, &[probe_color(1, tag) | reserved]);
            animate_palette(cpu, &[p, 1, 1, at]);
            system_colors(cpu)
        };
        assert_eq!(set(cpu, 0x22)[10], probe_color(1, 0x22));
        set_system_palette_use(cpu, &[hdc, SYSPAL_NOSTATIC]);
        assert_eq!(set(cpu, 0x33)[10], probe_color(1, 0x22));
        assert_eq!(realize(cpu, hdc).0, 0);
        assert_eq!(set(cpu, 0x33)[10], probe_color(1, 0x22));
        forget_mapping(cpu, p);
        assert_eq!(realize(cpu, hdc).0, 256);
        assert_eq!(system_colors(cpu)[1], probe_color(1, 0x33));
        assert_eq!(set(cpu, 0x44)[1], probe_color(1, 0x44));
    }

    /// In front, a PC_RESERVED color with no entry left has entry 0, so
    /// RealizePalette counts only the 236 that got one after the palette
    /// was realized behind (`bgpal5`, "without bForceBackground").
    #[test]
    fn a_reserved_color_without_an_entry_has_entry_0_in_front() {
        let (mut cpu, hdc) = palette_machine();
        let cpu = &mut cpu;
        realize_colors(cpu, hdc, &colors(a_color, 0..236), true);
        let p = hell_cab_palette(cpu);
        assert_eq!(count(cpu, hdc, p, false), 1);
        assert_eq!(count(cpu, hdc, p, true), 236);
        assert_eq!(gdi(cpu).palette(p).unwrap().screen[237..255], [0; 18]);
    }

    /// An entry that had none left shares the entry of its nearest color,
    /// and the palette realized again in the foreground puts the color of
    /// the entry that took it there, though the sharer comes first, as it
    /// can in a mapping of a state saved before W32 254.
    #[test]
    fn a_kept_mapping_gives_a_shared_entry_its_takers_color() {
        let (mut cpu, hdc) = palette_machine();
        let cpu = &mut cpu;
        let palette = Palette {
            entries: vec![entry_of(a_color(30) + 1), entry_of(a_color(30))],
            mapping: vec![40, 40],
            nearest: crate::savestate::Since(vec![true, false]),
            ..Palette::default()
        };
        let p = add(cpu, Kind::Palette { palette });
        assert_eq!(realize_handle(cpu, hdc, p, true), [40, 40]);
        assert_eq!(system_colors(cpu)[40], a_color(30));
    }

    /// AnimatePalette changes the system entries a palette took only
    /// while they are still its own. Windows 95 and 98 SE write into
    /// entries other palettes took too, each in its own way (#2137).
    #[test]
    fn animate_palette_leaves_another_palettes_entries() {
        let (mut cpu, hdc) = palette_machine();
        let a = reserved_palette(&mut cpu, [0x010101, 0x020202].into_iter());
        let b = reserved_palette(&mut cpu, (0..236).map(|i| 0x030303 + i));
        select(&mut cpu, hdc, a);
        realize(&mut cpu, hdc);
        let taken = gdi(&mut cpu).palette(a).unwrap().mapping.clone();
        // B becomes primary: it takes the entries from 10 up, A's first.
        gdi(&mut cpu).primary_palette = b;
        select(&mut cpu, hdc, b);
        realize(&mut cpu, hdc);
        assert_eq!(gdi(&mut cpu).palette(b).unwrap().mapping[..2], taken);
        let at = 0x10000;
        write_words(&mut cpu, at, &[0x0105_0505, 0x0106_0606]);
        assert_eq!(animate_palette(&mut cpu, &[a, 0, 2, at]), Some(TRUE));
        let colors = system_colors(&mut cpu);
        let shown: Vec<u32> = taken.iter().map(|&m| colors[m as usize]).collect();
        assert_eq!(shown, [0x030303, 0x030304]);
        assert_eq!(animate_palette(&mut cpu, &[b, 0, 2, at]), Some(TRUE));
        let colors = system_colors(&mut cpu);
        let shown: Vec<u32> = taken.iter().map(|&m| colors[m as usize]).collect();
        assert_eq!(shown, [0x050505, 0x060606]);
    }

    #[test]
    fn the_static_colors_are_at_the_ends() {
        let u = static_uses(SYSPAL_STATIC);
        assert_eq!(u.iter().filter(|&&x| x == USE_STATIC).count(), 20);
        assert_eq!(
            (u[9], u[10], u[245], u[246]),
            (USE_STATIC, USE_FREE, USE_FREE, USE_STATIC)
        );
        let u = static_uses(SYSPAL_NOSTATIC);
        assert_eq!(u.iter().filter(|&&x| x == USE_STATIC).count(), 2);
    }

    /// The system palette's indices Windows 95 (OSR2, a Voodoo 3's
    /// driver, 640x480 in 256 colours) filled an 8x8 cell with, from a
    /// FillRect with a solid brush, read back with GetDIBits.
    const MEASURED_0_0_200: [[u8; 8]; 4] = [
        [4, 252, 4, 252, 4, 252, 4, 252],
        [252, 4, 252, 4, 252, 4, 252, 4],
        [4, 252, 4, 252, 4, 252, 4, 252],
        [252, 252, 252, 4, 252, 252, 252, 4],
    ];
    const MEASURED_200_100_50: [[u8; 8]; 8] = [
        [3, 249, 248, 249, 3, 249, 248, 249],
        [249, 248, 251, 248, 249, 248, 251, 248],
        [248, 249, 248, 249, 248, 249, 248, 249],
        [251, 249, 249, 248, 251, 249, 251, 248],
        [3, 249, 248, 249, 3, 249, 248, 249],
        [249, 248, 251, 248, 249, 248, 251, 248],
        [248, 249, 248, 249, 248, 249, 248, 249],
        [251, 249, 251, 248, 251, 249, 251, 248],
    ];

    #[test]
    fn a_brush_dithers_as_windows_95_draws_it() {
        let (mut cpu, _) = palette_machine();
        let map = DeviceMap::new(&mut cpu, 0);
        let blue = map.dither(0xC8_0000).unwrap();
        for (i, &v) in blue.iter().enumerate() {
            assert_eq!(v, MEASURED_0_0_200[i / 8 % 4][i % 8] as u32, "(0,0,200) at {i}");
        }
        let brown = map.dither(0x32_64C8).unwrap();
        for (i, &v) in brown.iter().enumerate() {
            assert_eq!(v, MEASURED_200_100_50[i / 8][i % 8] as u32, "(200,100,50) at {i}");
        }
    }

    #[test]
    fn the_static_colors_and_the_extremes_are_solid() {
        let (mut cpu, _) = palette_machine();
        let map = DeviceMap::new(&mut cpu, 0);
        for &c in static_colors() {
            assert_eq!(map.dither(c), None, "{c:06X}");
        }
        // A grey of 254 isn't static: 62 pixels white, the 2 of the
        // lowest thresholds grey.
        let near_white = map.dither(0xFE_FEFE).unwrap();
        assert_eq!(near_white.iter().filter(|&&v| v == 255).count(), 62);
        assert_eq!(near_white.iter().filter(|&&v| v == 248).count(), 2);
        assert_eq!(dither_levels(0x01_0101), [[0, 0, 0]; 64]);
    }

    #[test]
    fn a_dark_grey_lights_its_share_of_pixels() {
        // (64, 64, 64): h = 32 of 64, so half the pixels are 0x80 grey.
        let lit = dither_levels(0x40_4040).iter().filter(|&&l| l == [1, 1, 1]).count();
        assert_eq!(lit, 32);
    }

    /// The 256 entries on a desktop of 16 bits are the halftone
    /// palette's, the 236 that aren't static with PC_NOCOLLAPSE, as
    /// Windows 98 SE gives them (fixtures/probe-system-palette-entries).
    /// With no buffer the count is 20, at 8 bits too, and with no DC
    /// everything is 0.
    #[test]
    fn a_desktop_without_a_palette_has_256_system_colors() {
        use crate::config::DesktopDepth;
        const OUT: u32 = 0x0010_0000;
        for depth in [DesktopDepth::HighColor, DesktopDepth::Palette] {
            let mut cpu = Cpu::new(std::path::PathBuf::from("."));
            cpu.bus.win32.desktop_depth = depth;
            crate::win32::user32::paint::ensure_desktop(&mut cpu);
            let screen = crate::win32::user32::paint::get_dc(&mut cpu, &[0]).unwrap();
            let mut get = |args: [u32; 4]| get_system_palette_entries(&mut cpu, &args);
            assert_eq!(get([screen, 0, 256, 0]), Some(20));
            assert_eq!(get([0, 0, 256, 0]), Some(0));
            assert_eq!(get([0, 0, 256, OUT]), Some(0));
            assert_eq!(get([screen, 250, 20, OUT]), Some(6));
            assert_eq!(get([screen, 256, 1, OUT]), Some(0));
            assert_eq!(get([screen, 0, 256, OUT]), Some(256));
            let uses = [screen, 0].map(|dc| get_system_palette_use(&mut cpu, &[dc]));
            if depth == DesktopDepth::Palette {
                assert_eq!(uses, [Some(SYSPAL_STATIC), Some(SYSPAL_ERROR)]);
                continue;
            }
            assert_eq!(uses, [Some(SYSPAL_ERROR); 2]);
            for (i, &color) in HALFTONE.iter().enumerate() {
                let flags = if (10..246).contains(&i) { 4 } else { 0 };
                let entry = cpu.bus.guest_read_32(OUT + 4 * i as u32);
                assert_eq!(entry, color | flags << 24, "entry {i}");
            }
        }
    }

    /// A desktop of 256 colours keeps its system palette while DISPDIB's
    /// VGA mode shows, as RC_PALETTE of GetDeviceCaps says.
    #[test]
    fn a_256_colour_desktop_keeps_its_system_palette_behind_a_vga_mode() {
        const OUT: u32 = 0x0010_0000;
        let (mut cpu, hdc) = palette_machine();
        gdi(&mut cpu).system_palette[10] = entry_of(0x12_3456);
        let display = &mut cpu.bus.win32.ddraw.display;
        display.mode = (320, 200, 8);
        display.mode_owner = crate::win32::ddraw::display::DISPDIB;
        assert!(!palette_device(&cpu));
        let entries = get_system_palette_entries(&mut cpu, &[hdc, 10, 1, OUT]);
        assert_eq!(entries, Some(1));
        assert_eq!(cpu.bus.guest_read_32(OUT), 0x12_3456);
        let uses = get_system_palette_use(&mut cpu, &[hdc]);
        assert_eq!(uses, Some(SYSPAL_STATIC));
    }

    /// Without a buffer the call gives the size of the DC's palette.
    #[test]
    fn without_a_buffer_it_counts_the_dcs_palette() {
        let (mut cpu, hdc) = palette_machine();
        let ask = |cpu: &mut Cpu| get_system_palette_entries(cpu, &[hdc, 5, 3, 0]);
        assert_eq!(ask(&mut cpu), Some(20));
        let palette = reserved_palette(&mut cpu, 0..236);
        select_palette(&mut cpu, &[hdc, palette, 0]);
        assert_eq!(ask(&mut cpu), Some(236));
    }
}
