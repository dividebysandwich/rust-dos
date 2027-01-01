//! Fonts and text. GDI's own raster faces are drawn from the glyphs of
//! the VGA's ROM fonts (8x8, 8x14, 8x16), scaled to the size a font asks
//! for. The fonts of files a program adds are drawn from the files:
//! raster ones from their glyphs (`fnt`), TrueType ones from their
//! outlines (`ttf`). A font of variable pitch has each glyph as wide as its
//! lit columns and a column between glyphs. The ROM's glyphs are code
//! page 437's; the characters of the other code pages the built-in
//! Windows has (Central European, Cyrillic, Greek, Turkish, Baltic) are
//! drawn with glyphs of FreeDOS's CPIDOS fonts in the same three sizes
//! (`CPIDOS_glyphs.bin`, from tools/gen_cpi_glyphs.py). A character none
//! of them has is drawn as a look-alike, its letter without the accent, or
//! a question mark.
//!
//! A font's bytes are those of its character set's code page. Each face
//! has the character sets Windows 98 has it in: the raster faces the
//! system locale's (Terminal its OEM one), and Arial, Times New Roman and
//! Courier New those of WGL4, as the TrueType fonts of Windows 98 with
//! multilanguage support have them. Choosing a font weighs the character
//! set over the face, as Windows does: DEFAULT_CHARSET is the system
//! locale's, and a face without the character set asked for gives way to
//! one with it. The W functions draw Unicode text in the selected font's
//! code page.
//!
//! System, MS Sans Serif, MS Serif and Small Fonts move on as far as
//! Windows 98's own raster fonts do instead: each character has the width
//! it has in VGASYS.FON, SSERIFE.FON, SERIFE.FON or SMALLE.FON, and its ROM
//! glyph is squeezed or stretched to fit. Dialogs size themselves from
//! these widths (GdiGetCharDimensions), so a dialog's size and the way its
//! text wraps come out as on Windows. MS Sans Serif's 8-point size, too
//! narrow for a squeezed ROM glyph to stay legible, has glyphs drawn for it
//! in `sans8`, and its larger sizes and MS Serif's are drawn from the
//! Liberation fonts' outlines (`sans`). The small sizes of MS Serif and
//! Small Fonts have glyphs of their own too (`small`). System's 16-pixel
//! size, VGASYS.FON's, is drawn with the glyphs of Wine's System font
//! (`system16`), which has VGASYS.FON's widths: squeezed into them and made
//! bold, the ROM's serifs and slashed zero ran together.
//!
//! Arial, Times New Roman and Courier New, the TrueType faces, take
//! metrics and widths that roughly match the real fonts' dimensions
//! (`truetype`): the size a height gets, the TEXTMETRIC, and each
//! character's hinted width at that size, in the regular, bold, italic or
//! bold italic font the weight and slant pick. Programs that size their
//! controls for the text in them, measured or not, then have it fit
//! about as on Windows. Their characters are drawn from the outlines of
//! the real fonts where the machine has them, else of the Liberation
//! fonts, which have the same advances (`outlines`).

use std::borrow::Cow;
use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::rc::Rc;

use super::cjk;
use super::dc::{self, Dc, OPAQUE};
use super::fnt::{AddedFile, Fnt};
use super::japanese;
use super::outlines::{self, Outline};
use super::raster_charsets::RASTER_CHARSETS;
use super::sans;
use super::ttf::{self, Ttf};
use super::draw::{Canvas, Fill, value_drawn};
use super::sans8;
use super::small;
use super::system16;
use super::truetype;
use super::{CB_AT, CB_LIST, CB_PARAM, CB_PROC};
use super::{
    ERROR_INVALID_HANDLE, ERROR_INVALID_PARAMETER, FALSE, Font, GDI_ERROR, Kind, Rect, TRUE, add,
    gdi, init, set_error,
};
use crate::cpu::Cpu;
use crate::win32::convert::decompose;
use crate::win32::nls::{self, CodePage};
use crate::win32::task::{Next, Task};
use crate::win32::user32::{read_words, write_words};

static GLYPHS_8: &[u8] = include_bytes!("../../video/assets/IBM_VGA_8x8.bin");
static GLYPHS_14: &[u8] = include_bytes!("../../video/assets/IBM_EGA_8x14.bin");
static GLYPHS_16: &[u8] = include_bytes!("../../video/assets/IBM_VGA_8x16.bin");

/// The glyphs of the characters code page 437 has none of, from CPIDOS:
/// each the character (16 bits) and its 8x8, 8x14 and 8x16 glyphs, sorted
/// by character.
static CPIDOS_GLYPHS: &[u8] = include_bytes!("../../video/assets/CPIDOS_glyphs.bin");
const CPIDOS_ENTRY: usize = 2 + 8 + 14 + 16;

/// Glyphs of ANSI characters that code page 437 has none of, drawn 8x16
/// in the VGA font's style, after its 256: the copyright and registered
/// signs, which programs put in their title screens and about boxes.
const EXTRA_GLYPHS: &[(u16, [u8; 16])] = &[
    (
        0xA9,
        [
            0, 0, 0x3C, 0x42, 0x99, 0xA5, 0xA1, 0xA1, 0xA5, 0x99, 0x42, 0x3C, 0, 0, 0, 0,
        ],
    ),
    (
        0xAE,
        [
            0, 0, 0x3C, 0x42, 0xB9, 0xA5, 0xA5, 0xB9, 0xA9, 0xA5, 0x42, 0x3C, 0, 0, 0, 0,
        ],
    ),
];

pub use crate::win32::nls::{ANSI_CHARSET, DEFAULT_CHARSET, OEM_CHARSET, SYMBOL_CHARSET};

const FIXED_PITCH: u8 = 1;
const VARIABLE_PITCH: u8 = 2;
const FF_ROMAN: u8 = 0x10;
const FF_SWISS: u8 = 0x20;
const FF_MODERN: u8 = 0x30;
const FF_FAMILY: u8 = 0xF0;

const TA_UPDATECP: u32 = 1;
const TA_RIGHT: u32 = 2;
const TA_CENTER: u32 = 6;
const TA_BOTTOM: u32 = 8;
const TA_BASELINE: u32 = 24;

const ETO_OPAQUE: u32 = 2;
const ETO_CLIPPED: u32 = 4;
/// The text is glyph indices, a word each.
const ETO_GLYPH_INDEX: u32 = 0x10;

const RASTER_FONTTYPE: u32 = 1;
const TRUETYPE_FONTTYPE: u32 = 4;
/// TEXTMETRIC's tmPitchAndFamily bits of a TrueType font.
const TMPF_VECTOR: u8 = 0x02;
const TMPF_TRUETYPE: u8 = 0x04;

/// GetRasterizerCaps' wFlags.
const TT_AVAILABLE: u8 = 1;
const TT_ENABLED: u8 = 2;

/// The character sets a face has.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Sets {
    /// The system locale's: the raster fonts of a localized Windows 98.
    System,
    /// The OEM one, its code page the system locale's OEM code page.
    Oem,
    /// Those of WGL4 (Western, Central European, Cyrillic, Greek,
    /// Turkish and Baltic), as Windows 98's TrueType fonts have them.
    Wgl4,
    /// Shift-JIS, on a Japanese Windows alone: the face of this index in
    /// `japanese`. Another Windows doesn't have the face.
    Japanese(usize),
}

/// In the order Windows 98 SE lists them in
/// (fixtures/probe-rasterizer-caps).
const WGL4: [u8; 6] = [
    ANSI_CHARSET,
    nls::GREEK_CHARSET,
    nls::TURKISH_CHARSET,
    nls::BALTIC_CHARSET,
    nls::EASTEUROPE_CHARSET,
    nls::RUSSIAN_CHARSET,
];

/// A face GDI has: its name, pitch and family, character sets, the cell
/// height that enumerating the faces gives it, its weight, and for one of
/// Windows 98's TrueType faces its family in `truetype`. A font with no
/// height asked for has that cell height too, but for MS Serif and Small
/// Fonts (`raster_of`).
struct Face {
    name: &'static str,
    pitch_family: u8,
    charset: Sets,
    cell: i32,
    weight: i32,
    truetype: Option<usize>,
}

/// What a font of the system locale is made of: the character set of
/// its raster fonts and DEFAULT_CHARSET, and its OEM code page.
#[derive(Clone, Copy)]
struct System {
    charset: u8,
    oem: CodePage,
}

impl System {
    /// The US Windows'.
    #[cfg(test)]
    const WESTERN: System = System {
        charset: ANSI_CHARSET,
        oem: CodePage::US_OEM,
    };

    fn of(cpu: &Cpu) -> System {
        let l = nls::current(cpu);
        System {
            charset: l.charset,
            oem: l.oem(),
        }
    }

    /// The character sets of the face `fi`, its own first.
    fn sets(&self, fi: usize) -> Vec<u8> {
        match FACES[fi].charset {
            Sets::System if self.western_raster(fi) => vec![ANSI_CHARSET],
            Sets::System if self.japanese() && fi == SMALL_FACE => {
                vec![ANSI_CHARSET, nls::SHIFTJIS_CHARSET]
            }
            Sets::System if self.japanese() => vec![nls::SHIFTJIS_CHARSET, ANSI_CHARSET],
            Sets::System => vec![self.charset],
            Sets::Oem => vec![OEM_CHARSET],
            Sets::Japanese(_) if self.japanese() => vec![nls::SHIFTJIS_CHARSET],
            Sets::Japanese(_) => Vec::new(),
            // Not an East Asian system's (the Japanese Windows 98 SE lists
            // Arial in ANSI_CHARSET first and never in SHIFTJIS_CHARSET,
            // fixtures/probe-rasterizer-caps), though without faces of
            // its own for them the font mapper gives such a font those
            // characters (`has`).
            Sets::Wgl4 => {
                let own = WGL4.iter().filter(|&&c| c == self.charset);
                let others = WGL4.iter().filter(|&&c| c != self.charset);
                own.chain(others).copied().collect()
            }
        }
    }

    /// Whether the face `fi` has the character set `charset`: `sets`
    /// without making the list, for the font mapper, which asks it of
    /// every face each time a font is realized.
    fn has(&self, fi: usize, charset: u8) -> bool {
        match FACES[fi].charset {
            Sets::System if self.western_raster(fi) => charset == ANSI_CHARSET,
            Sets::System => {
                charset == self.charset || self.japanese() && charset == ANSI_CHARSET
            }
            Sets::Oem => charset == OEM_CHARSET,
            Sets::Wgl4 => charset == self.charset && !self.japanese() || WGL4.contains(&charset),
            Sets::Japanese(_) => self.japanese() && charset == nls::SHIFTJIS_CHARSET,
        }
    }

    /// Whether `fi` is one of the raster faces that the Japanese Windows
    /// 98 SE has in ANSI_CHARSET alone (fixtures/probe-japanese-faces).
    /// Small Fonts, System and Fixedsys have SHIFTJIS_CHARSET there too.
    /// Courier is Western in the Baltic one as well
    /// (fixtures/probe-raster-charsets).
    fn western_raster(&self, fi: usize) -> bool {
        self.japanese() && (SANS_FACE..=COURIER_FACE).contains(&fi)
            || self.charset == nls::BALTIC_CHARSET && fi == COURIER_FACE
    }

    /// Whether this Windows has the face `fi` at all: another than the
    /// Japanese one doesn't know the Japanese faces.
    fn knows(&self, fi: usize) -> bool {
        self.japanese() || !matches!(FACES[fi].charset, Sets::Japanese(_))
    }

    /// Whether it is the Japanese Windows, which has the faces of
    /// `japanese`.
    fn japanese(&self) -> bool {
        self.charset == nls::SHIFTJIS_CHARSET
    }

    /// The code page of the character set `charset`'s bytes.
    fn code_page(&self, charset: u8) -> CodePage {
        if charset == OEM_CHARSET {
            return self.oem;
        }
        nls::charset(charset)
            .and_then(|c| CodePage::by_number(c.code_page))
            .unwrap_or(CodePage::WESTERN)
    }
}

const FACES: &[Face] = &[
    Face {
        name: "System",
        pitch_family: FF_SWISS | VARIABLE_PITCH,
        charset: Sets::System,
        cell: 16,
        weight: 700,
        truetype: None,
    },
    Face {
        name: "Fixedsys",
        pitch_family: FF_MODERN | FIXED_PITCH,
        charset: Sets::System,
        cell: 15,
        weight: 400,
        truetype: None,
    },
    Face {
        name: "Terminal",
        pitch_family: FF_MODERN | FIXED_PITCH,
        charset: Sets::Oem,
        cell: 12,
        weight: 400,
        truetype: None,
    },
    Face {
        name: "MS Sans Serif",
        pitch_family: FF_SWISS | VARIABLE_PITCH,
        charset: Sets::System,
        cell: 13,
        weight: 400,
        truetype: None,
    },
    Face {
        name: "MS Serif",
        pitch_family: FF_ROMAN | VARIABLE_PITCH,
        charset: Sets::System,
        cell: 13,
        weight: 400,
        truetype: None,
    },
    Face {
        name: "Courier",
        pitch_family: FF_MODERN | FIXED_PITCH,
        charset: Sets::System,
        cell: 13,
        weight: 400,
        truetype: None,
    },
    Face {
        name: "Small Fonts",
        pitch_family: FF_SWISS | VARIABLE_PITCH,
        charset: Sets::System,
        cell: 3,
        weight: 400,
        truetype: None,
    },
    Face {
        name: "Arial",
        pitch_family: FF_SWISS | VARIABLE_PITCH,
        charset: Sets::Wgl4,
        cell: 16,
        weight: 400,
        truetype: Some(truetype::ARIAL),
    },
    Face {
        name: "Times New Roman",
        pitch_family: FF_ROMAN | VARIABLE_PITCH,
        charset: Sets::Wgl4,
        cell: 16,
        weight: 400,
        truetype: Some(truetype::TIMES_NEW_ROMAN),
    },
    Face {
        name: "Courier New",
        pitch_family: FF_MODERN | FIXED_PITCH,
        charset: Sets::Wgl4,
        cell: 16,
        weight: 400,
        truetype: Some(truetype::COURIER_NEW),
    },
    japanese_face(0),
    japanese_face(1),
    japanese_face(2),
    japanese_face(3),
    japanese_face(4),
];

/// The entry of the Japanese face `i` (of `japanese::FACES`).
const fn japanese_face(i: usize) -> Face {
    let face = &japanese::FACES[i];
    Face {
        name: face.name,
        pitch_family: face.pitch_family,
        charset: Sets::Japanese(i),
        cell: 16,
        weight: 400,
        truetype: None,
    }
}

pub(super) const SYSTEM_FACE: usize = 0;
pub(super) const FIXEDSYS_FACE: usize = 1;
const TERMINAL_FACE: usize = 2;
pub(super) const SANS_FACE: usize = 3;
pub(super) const SERIF_FACE: usize = 4;
pub(super) const COURIER_FACE: usize = 5;
pub(super) const SMALL_FACE: usize = 6;
const ARIAL_FACE: usize = 7;
const TIMES_FACE: usize = 8;
const COURIER_NEW_FACE: usize = 9;
/// lfOutPrecision's OUT_TT_PRECIS and OUT_TT_ONLY_PRECIS: a TrueType font
/// where there is one.
const OUT_TT_PRECIS: u8 = 4;
const OUT_TT_ONLY_PRECIS: u8 = 7;
/// The first of `japanese`'s faces.
const JAPANESE_FACE: usize = 10;

/// A size of a face that Windows 98 has as a raster font: its metrics in
/// pixels and how far each character from 20h to FFh moves on, as
/// VGASYS.FON, SSERIFE.FON, SERIFE.FON and SMALLE.FON have them at 96 dots
/// an inch (fixtures/probe-raster-widths has the last two's), and those of
/// Fixedsys and Courier (fixtures/probe-japanese-faces).
/// Those of the other code pages are in `raster_charsets`.
pub(super) struct Raster {
    /// The code page of its characters.
    pub(super) page: u32,
    pub(super) face: usize,
    pub(super) height: i32,
    pub(super) ascent: i32,
    pub(super) internal: i32,
    /// tmAveCharWidth.
    pub(super) average: i32,
    /// tmMaxCharWidth, where it was logged; else the widest character's.
    pub(super) max: Option<i32>,
    /// The character drawn for a byte the font doesn't have.
    pub(super) default: u8,
    pub(super) widths: [u8; 224],
}

/// The height of the Japanese Windows' Fixedsys in SHIFTJIS_CHARSET.
const FIXEDSYS_JAPANESE: i32 = 18;

#[rustfmt::skip]
const RASTERS: &[Raster] = &[
    // System 10 (16 pixels).
    Raster {
        page: 1252,
        face: SYSTEM_FACE,
        height: 16,
        ascent: 13,
        internal: 3,
        average: 7,
        max: None,
        default: 128,
        widths: [
            4, 4, 6, 8, 8, 11, 9, 4, 4, 4, 6, 8, 4, 4, 4, 4,
            8, 8, 8, 8, 8, 8, 8, 8, 8, 8, 4, 4, 8, 8, 8, 8,
            14, 8, 10, 9, 10, 9, 8, 10, 10, 4, 7, 9, 8, 12, 10, 10,
            9, 10, 10, 9, 8, 10, 8, 14, 9, 10, 9, 4, 4, 4, 5, 8,
            5, 8, 8, 7, 8, 8, 4, 8, 8, 4, 4, 7, 4, 12, 8, 8,
            8, 8, 5, 8, 4, 8, 8, 10, 8, 8, 8, 5, 4, 5, 5, 4,
            4, 4, 4, 4, 4, 4, 4, 4, 4, 4, 4, 4, 4, 4, 4, 4,
            4, 4, 4, 4, 4, 4, 4, 4, 4, 4, 4, 4, 4, 4, 4, 4,
            9, 4, 8, 8, 8, 8, 4, 8, 5, 10, 5, 7, 8, 4, 10, 8,
            5, 8, 4, 4, 5, 8, 7, 4, 5, 4, 5, 7, 11, 11, 11, 8,
            8, 8, 8, 8, 8, 8, 13, 9, 9, 9, 9, 9, 4, 4, 4, 4,
            10, 10, 10, 10, 10, 10, 10, 8, 10, 10, 10, 10, 10, 10, 9, 8,
            8, 8, 8, 8, 8, 8, 12, 7, 8, 8, 8, 8, 4, 4, 4, 4,
            8, 8, 8, 8, 8, 8, 8, 6, 8, 8, 8, 8, 8, 8, 8, 8,
        ],
    },
    // MS Sans Serif 8 (13 pixels).
    Raster {
        page: 1252,
        face: SANS_FACE,
        height: 13,
        ascent: 11,
        internal: 2,
        average: 5,
        max: None,
        default: 129,
        widths: [
            3, 3, 5, 7, 6, 8, 6, 2, 3, 3, 4, 6, 3, 3, 3, 5,
            6, 6, 6, 6, 6, 6, 6, 6, 6, 6, 3, 3, 6, 6, 6, 6,
            11, 7, 7, 7, 8, 7, 6, 8, 8, 3, 5, 7, 6, 9, 8, 8,
            7, 8, 8, 7, 7, 8, 7, 11, 7, 7, 7, 3, 5, 3, 6, 6,
            3, 6, 6, 6, 6, 6, 3, 6, 6, 2, 2, 6, 2, 8, 6, 6,
            6, 6, 3, 5, 3, 6, 6, 8, 5, 5, 5, 4, 2, 4, 7, 3,
            6, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3,
            3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3,
            3, 3, 6, 6, 6, 6, 2, 6, 3, 9, 4, 6, 6, 3, 8, 6,
            4, 6, 3, 3, 3, 6, 6, 3, 3, 3, 4, 6, 8, 8, 8, 6,
            7, 7, 7, 7, 7, 7, 10, 7, 7, 7, 7, 7, 3, 3, 3, 3,
            8, 8, 8, 8, 8, 8, 8, 6, 8, 8, 8, 8, 8, 7, 7, 6,
            6, 6, 6, 6, 6, 6, 10, 6, 6, 6, 6, 6, 2, 4, 4, 4,
            6, 6, 6, 6, 6, 6, 6, 6, 6, 6, 6, 6, 6, 5, 6, 5,
        ],
    },
    // MS Sans Serif 10 (16 pixels).
    Raster {
        page: 1252,
        face: SANS_FACE,
        height: 16,
        ascent: 13,
        internal: 3,
        average: 7,
        max: None,
        default: 129,
        widths: [
            3, 3, 5, 7, 7, 12, 9, 3, 4, 4, 5, 7, 3, 4, 3, 4,
            7, 7, 7, 7, 7, 7, 7, 7, 7, 7, 3, 3, 7, 7, 7, 7,
            14, 9, 9, 9, 10, 9, 8, 10, 10, 3, 7, 8, 7, 11, 10, 10,
            9, 10, 10, 9, 9, 10, 9, 13, 8, 9, 8, 4, 4, 4, 7, 7,
            4, 8, 8, 7, 8, 8, 3, 8, 7, 3, 3, 7, 3, 11, 7, 8,
            8, 8, 4, 7, 3, 7, 7, 9, 6, 7, 6, 5, 3, 5, 9, 4,
            7, 4, 4, 4, 4, 4, 4, 4, 4, 4, 4, 4, 4, 4, 4, 4,
            4, 3, 3, 4, 4, 4, 4, 4, 4, 4, 4, 4, 4, 4, 4, 4,
            3, 3, 7, 7, 7, 7, 3, 7, 4, 8, 5, 7, 7, 4, 8, 7,
            4, 7, 4, 4, 4, 7, 7, 3, 4, 4, 5, 7, 9, 9, 9, 7,
            9, 9, 9, 9, 9, 9, 13, 9, 9, 9, 9, 9, 3, 3, 3, 3,
            9, 10, 10, 10, 10, 10, 10, 7, 10, 10, 10, 10, 10, 9, 9, 8,
            8, 8, 8, 8, 8, 8, 13, 7, 8, 8, 8, 8, 3, 3, 3, 3,
            8, 7, 8, 8, 8, 8, 8, 7, 8, 7, 7, 7, 7, 7, 8, 7,
        ],
    },
    // MS Sans Serif 12 (20 pixels).
    Raster {
        page: 1252,
        face: SANS_FACE,
        height: 20,
        ascent: 16,
        internal: 4,
        average: 8,
        max: None,
        default: 129,
        widths: [
            4, 4, 6, 9, 9, 14, 11, 3, 5, 5, 6, 9, 4, 5, 4, 4,
            9, 9, 9, 9, 9, 9, 9, 9, 9, 9, 4, 4, 9, 9, 9, 9,
            16, 11, 11, 11, 12, 11, 10, 13, 12, 5, 8, 10, 9, 13, 11, 12,
            10, 12, 12, 11, 9, 12, 11, 15, 11, 11, 10, 4, 4, 4, 7, 9,
            5, 9, 9, 8, 9, 9, 5, 9, 9, 3, 3, 8, 3, 13, 9, 9,
            9, 9, 5, 8, 5, 9, 7, 11, 7, 7, 8, 5, 5, 5, 9, 5,
            9, 5, 5, 5, 5, 5, 5, 5, 5, 5, 5, 5, 5, 5, 5, 5,
            5, 4, 4, 5, 5, 5, 5, 5, 5, 5, 5, 5, 5, 5, 5, 5,
            4, 4, 9, 9, 9, 9, 5, 9, 5, 11, 6, 9, 9, 5, 11, 9,
            5, 9, 5, 5, 5, 8, 8, 4, 5, 5, 6, 9, 12, 12, 12, 9,
            11, 11, 11, 11, 11, 11, 16, 11, 11, 11, 11, 11, 5, 5, 5, 5,
            12, 11, 12, 12, 12, 12, 12, 9, 12, 12, 12, 12, 12, 11, 10, 10,
            9, 9, 9, 9, 9, 9, 15, 8, 9, 9, 9, 9, 3, 3, 3, 3,
            9, 9, 9, 9, 9, 9, 9, 9, 9, 9, 9, 9, 9, 7, 9, 7,
        ],
    },
    // MS Sans Serif 14 (24 pixels).
    Raster {
        page: 1252,
        face: SANS_FACE,
        height: 24,
        ascent: 19,
        internal: 6,
        average: 9,
        max: None,
        default: 129,
        widths: [
            5, 5, 7, 10, 10, 15, 13, 4, 6, 6, 7, 11, 5, 6, 5, 5,
            10, 10, 10, 10, 10, 10, 10, 10, 10, 10, 5, 5, 11, 11, 11, 10,
            19, 13, 12, 13, 13, 13, 12, 14, 14, 4, 9, 12, 10, 16, 14, 15,
            12, 15, 13, 12, 12, 13, 13, 18, 14, 12, 12, 5, 5, 5, 9, 10,
            6, 10, 11, 10, 11, 11, 4, 11, 11, 4, 4, 9, 4, 16, 11, 11,
            11, 11, 6, 9, 4, 11, 9, 14, 10, 9, 9, 6, 4, 6, 11, 6,
            10, 6, 6, 6, 6, 6, 6, 6, 6, 6, 6, 6, 6, 6, 6, 6,
            6, 5, 5, 6, 6, 6, 6, 6, 6, 6, 6, 6, 6, 6, 6, 6,
            5, 5, 10, 10, 10, 10, 4, 10, 6, 14, 7, 10, 11, 6, 14, 10,
            6, 11, 5, 5, 6, 9, 10, 5, 6, 5, 7, 10, 15, 15, 15, 10,
            13, 13, 13, 13, 13, 13, 19, 13, 13, 13, 13, 13, 4, 4, 4, 6,
            13, 14, 15, 15, 15, 15, 15, 11, 15, 13, 13, 13, 13, 12, 13, 11,
            10, 10, 10, 10, 10, 10, 17, 10, 11, 11, 11, 11, 4, 4, 4, 4,
            11, 11, 11, 11, 11, 11, 11, 11, 11, 11, 11, 11, 11, 9, 11, 9,
        ],
    },
    // MS Sans Serif 18 (29 pixels).
    Raster {
        page: 1252,
        face: SANS_FACE,
        height: 29,
        ascent: 23,
        internal: 5,
        average: 12,
        max: None,
        default: 129,
        widths: [
            6, 6, 8, 13, 13, 22, 16, 4, 8, 8, 10, 14, 6, 8, 6, 7,
            13, 13, 13, 13, 13, 13, 13, 13, 13, 13, 6, 6, 14, 14, 14, 12,
            24, 15, 16, 17, 17, 16, 15, 18, 17, 6, 12, 16, 13, 20, 18, 19,
            16, 19, 17, 16, 16, 17, 15, 22, 17, 16, 14, 7, 7, 7, 11, 13,
            8, 13, 14, 12, 14, 14, 6, 14, 13, 6, 6, 12, 6, 20, 13, 14,
            14, 14, 8, 12, 6, 13, 11, 18, 11, 11, 11, 9, 6, 9, 14, 8,
            13, 8, 8, 8, 8, 8, 8, 8, 8, 8, 8, 8, 8, 8, 8, 8,
            8, 6, 6, 8, 8, 8, 8, 8, 8, 8, 8, 8, 8, 8, 8, 8,
            6, 6, 13, 13, 13, 13, 6, 13, 8, 20, 8, 13, 14, 8, 20, 13,
            8, 14, 7, 7, 8, 13, 12, 6, 8, 7, 8, 13, 18, 18, 18, 12,
            15, 15, 15, 15, 15, 15, 24, 17, 16, 16, 16, 16, 6, 6, 6, 6,
            17, 18, 19, 19, 19, 19, 19, 14, 19, 17, 17, 17, 17, 16, 16, 15,
            13, 13, 13, 13, 13, 13, 21, 12, 14, 14, 14, 14, 6, 6, 6, 6,
            14, 13, 14, 14, 14, 14, 14, 14, 14, 13, 13, 13, 13, 11, 14, 11,
        ],
    },
    // MS Sans Serif 24 (37 pixels).
    Raster {
        page: 1252,
        face: SANS_FACE,
        height: 37,
        ascent: 29,
        internal: 5,
        average: 16,
        max: None,
        default: 129,
        widths: [
            9, 9, 11, 18, 18, 28, 22, 7, 11, 11, 12, 19, 9, 10, 9, 9,
            18, 16, 18, 18, 18, 18, 18, 18, 18, 18, 9, 9, 19, 19, 19, 17,
            30, 22, 21, 23, 23, 21, 20, 25, 23, 8, 16, 21, 18, 26, 24, 25,
            21, 25, 22, 21, 20, 23, 22, 31, 21, 22, 20, 9, 9, 9, 15, 18,
            11, 18, 18, 16, 18, 17, 9, 18, 18, 7, 7, 16, 7, 27, 18, 18,
            18, 18, 11, 16, 9, 18, 15, 23, 15, 15, 16, 11, 7, 11, 19, 11,
            18, 11, 11, 11, 11, 11, 11, 11, 11, 11, 11, 11, 11, 11, 11, 11,
            11, 9, 9, 11, 11, 11, 11, 11, 11, 11, 11, 11, 11, 11, 11, 11,
            9, 9, 18, 18, 18, 18, 7, 18, 11, 24, 12, 18, 19, 10, 24, 16,
            11, 19, 9, 9, 11, 18, 17, 9, 11, 9, 12, 18, 23, 23, 23, 17,
            22, 22, 22, 22, 22, 22, 32, 23, 21, 21, 21, 21, 8, 8, 8, 8,
            23, 24, 25, 25, 25, 25, 25, 19, 25, 23, 23, 23, 23, 22, 21, 19,
            18, 18, 18, 18, 18, 18, 29, 16, 17, 17, 17, 17, 7, 7, 7, 7,
            18, 18, 18, 18, 18, 18, 18, 19, 18, 18, 18, 18, 18, 15, 18, 15,
        ],
    },
    // MS Serif 6 (10 pixels).
    Raster {
        page: 1252,
        face: SERIF_FACE,
        height: 10,
        ascent: 8,
        internal: 2,
        average: 4,
        max: Some(8),
        default: 128,
        widths: [
            2, 2, 4, 6, 4, 5, 5, 2, 3, 3, 3, 4, 2, 3, 2, 3,
            5, 5, 5, 5, 5, 4, 5, 5, 5, 5, 2, 2, 4, 4, 4, 5,
            8, 7, 6, 6, 6, 5, 5, 6, 5, 3, 4, 6, 4, 8, 6, 6,
            4, 6, 5, 5, 4, 6, 7, 7, 7, 7, 4, 3, 3, 3, 4, 5,
            3, 4, 5, 4, 5, 4, 3, 5, 4, 2, 2, 4, 2, 6, 4, 5,
            5, 5, 3, 4, 3, 4, 4, 6, 4, 4, 4, 3, 2, 3, 4, 2,
            2, 2, 2, 5, 4, 6, 5, 5, 4, 8, 5, 4, 7, 2, 2, 2,
            2, 2, 2, 4, 4, 3, 4, 8, 4, 7, 4, 4, 7, 2, 2, 7,
            2, 2, 4, 5, 4, 4, 2, 4, 3, 6, 3, 5, 5, 2, 6, 4,
            2, 4, 2, 2, 2, 5, 4, 2, 3, 2, 3, 5, 6, 6, 6, 4,
            7, 7, 7, 7, 7, 7, 8, 5, 5, 5, 5, 5, 2, 3, 3, 3,
            6, 6, 6, 6, 6, 6, 6, 4, 6, 6, 6, 6, 6, 7, 5, 5,
            4, 4, 4, 4, 4, 4, 6, 4, 4, 4, 4, 4, 2, 3, 3, 3,
            5, 4, 5, 5, 5, 5, 5, 4, 5, 4, 4, 4, 4, 4, 4, 4,
        ],
    },
    // MS Serif 7 (11 pixels).
    Raster {
        page: 1252,
        face: SERIF_FACE,
        height: 11,
        ascent: 9,
        internal: 2,
        average: 5,
        max: Some(9),
        default: 128,
        widths: [
            2, 2, 4, 6, 6, 7, 6, 2, 3, 3, 3, 4, 2, 3, 2, 3,
            5, 5, 5, 5, 5, 5, 5, 5, 5, 5, 2, 2, 5, 5, 5, 5,
            9, 8, 7, 6, 7, 6, 6, 7, 7, 4, 5, 7, 5, 9, 7, 7,
            6, 7, 6, 5, 5, 6, 7, 7, 7, 7, 5, 3, 3, 3, 4, 5,
            3, 5, 5, 5, 5, 5, 3, 5, 5, 2, 2, 5, 2, 8, 5, 5,
            5, 5, 3, 4, 3, 5, 5, 6, 5, 5, 4, 3, 2, 3, 5, 2,
            2, 2, 2, 5, 4, 6, 6, 6, 4, 8, 5, 5, 8, 2, 2, 2,
            2, 3, 3, 5, 5, 3, 5, 8, 5, 8, 4, 5, 8, 2, 2, 7,
            2, 2, 5, 5, 5, 4, 2, 5, 4, 7, 3, 5, 5, 2, 7, 5,
            2, 4, 3, 3, 3, 5, 4, 2, 3, 2, 3, 5, 6, 6, 6, 5,
            8, 8, 8, 8, 8, 8, 9, 6, 6, 6, 6, 6, 4, 4, 4, 4,
            6, 7, 7, 7, 7, 7, 6, 5, 7, 6, 6, 6, 6, 6, 7, 6,
            5, 5, 5, 5, 5, 5, 8, 5, 5, 5, 5, 5, 2, 3, 3, 3,
            5, 5, 5, 5, 5, 5, 5, 4, 6, 5, 5, 5, 5, 5, 5, 5,
        ],
    },
    // MS Serif 8 (13 pixels).
    Raster {
        page: 1252,
        face: SERIF_FACE,
        height: 13,
        ascent: 11,
        internal: 2,
        average: 5,
        max: Some(11),
        default: 128,
        widths: [
            2, 3, 4, 6, 5, 10, 8, 2, 3, 3, 5, 6, 2, 3, 2, 3,
            5, 5, 5, 5, 5, 5, 5, 5, 5, 5, 2, 2, 6, 6, 6, 5,
            9, 8, 7, 7, 8, 7, 6, 8, 8, 4, 5, 8, 6, 10, 8, 8,
            6, 8, 7, 6, 6, 8, 8, 10, 8, 8, 6, 3, 3, 3, 5, 5,
            3, 5, 5, 5, 5, 5, 3, 5, 5, 2, 2, 5, 2, 8, 5, 5,
            5, 5, 4, 4, 3, 5, 5, 8, 5, 5, 5, 4, 2, 4, 6, 4,
            4, 4, 4, 4, 4, 4, 4, 4, 4, 4, 4, 4, 4, 4, 4, 4,
            4, 2, 2, 4, 4, 4, 4, 4, 4, 4, 4, 4, 4, 4, 4, 4,
            2, 3, 5, 5, 5, 5, 2, 5, 3, 8, 3, 5, 6, 3, 8, 5,
            3, 6, 3, 3, 3, 6, 5, 2, 3, 3, 3, 5, 8, 8, 8, 5,
            8, 8, 8, 8, 8, 8, 9, 7, 7, 7, 7, 7, 4, 4, 4, 4,
            8, 8, 8, 8, 8, 8, 8, 6, 8, 8, 8, 8, 8, 8, 6, 5,
            5, 5, 5, 5, 5, 5, 8, 5, 5, 5, 5, 5, 2, 2, 2, 2,
            5, 5, 5, 5, 5, 5, 5, 6, 5, 5, 5, 5, 5, 5, 5, 5,
        ],
    },
    // MS Serif 10 (16 pixels).
    Raster {
        page: 1252,
        face: SERIF_FACE,
        height: 16,
        ascent: 13,
        internal: 3,
        average: 6,
        max: Some(14),
        default: 128,
        widths: [
            3, 3, 5, 7, 6, 12, 10, 3, 4, 4, 7, 7, 3, 4, 3, 4,
            6, 6, 6, 6, 6, 6, 6, 6, 6, 6, 3, 3, 7, 7, 7, 6,
            12, 9, 9, 9, 10, 8, 7, 10, 10, 5, 6, 9, 8, 11, 10, 10,
            8, 10, 9, 7, 9, 10, 9, 13, 10, 9, 8, 4, 4, 4, 7, 6,
            4, 6, 7, 6, 7, 7, 4, 7, 7, 3, 3, 7, 3, 9, 7, 7,
            7, 7, 5, 5, 3, 7, 7, 9, 7, 7, 7, 5, 3, 5, 8, 4,
            4, 4, 4, 4, 4, 4, 4, 4, 4, 4, 4, 4, 4, 4, 4, 4,
            4, 3, 3, 4, 4, 4, 4, 4, 4, 4, 4, 4, 4, 4, 4, 4,
            3, 3, 6, 6, 6, 6, 3, 6, 5, 11, 4, 7, 7, 4, 11, 6,
            4, 7, 3, 3, 4, 8, 6, 3, 4, 3, 4, 7, 9, 9, 9, 6,
            9, 9, 9, 9, 9, 9, 12, 9, 8, 8, 8, 8, 5, 5, 5, 5,
            10, 10, 10, 10, 10, 10, 10, 7, 10, 10, 10, 10, 10, 9, 8, 7,
            6, 6, 6, 6, 6, 6, 9, 6, 7, 7, 7, 7, 3, 3, 3, 3,
            7, 7, 7, 7, 7, 7, 7, 7, 7, 7, 7, 7, 7, 7, 7, 7,
        ],
    },
    // MS Serif 12 (19 pixels).
    Raster {
        page: 1252,
        face: SERIF_FACE,
        height: 19,
        ascent: 15,
        internal: 3,
        average: 8,
        max: Some(18),
        default: 128,
        widths: [
            4, 4, 6, 8, 8, 13, 12, 4, 5, 5, 7, 9, 4, 5, 4, 5,
            8, 8, 8, 8, 8, 8, 8, 8, 8, 8, 4, 4, 9, 9, 9, 7,
            15, 11, 11, 11, 12, 10, 9, 12, 12, 5, 6, 11, 10, 15, 12, 12,
            9, 12, 10, 9, 9, 12, 11, 15, 11, 11, 10, 5, 5, 5, 7, 8,
            5, 7, 8, 7, 8, 8, 5, 8, 8, 4, 4, 8, 4, 12, 8, 8,
            8, 8, 5, 6, 4, 8, 8, 12, 8, 8, 7, 7, 3, 7, 9, 5,
            5, 5, 5, 5, 5, 5, 5, 5, 5, 5, 5, 5, 5, 5, 5, 5,
            5, 4, 4, 5, 5, 5, 5, 5, 5, 5, 5, 5, 5, 5, 5, 5,
            4, 4, 8, 8, 8, 8, 4, 8, 5, 13, 4, 8, 9, 5, 13, 8,
            5, 9, 4, 4, 5, 10, 7, 4, 5, 4, 5, 8, 11, 11, 11, 7,
            11, 11, 11, 11, 11, 11, 14, 11, 10, 10, 10, 10, 5, 5, 5, 5,
            12, 12, 12, 12, 12, 12, 12, 9, 12, 12, 12, 12, 12, 11, 9, 8,
            7, 7, 7, 7, 7, 7, 11, 7, 8, 8, 8, 8, 4, 4, 4, 4,
            8, 8, 8, 8, 8, 8, 8, 9, 8, 8, 8, 8, 8, 8, 8, 8,
        ],
    },
    // MS Serif 14 (21 pixels).
    Raster {
        page: 1252,
        face: SERIF_FACE,
        height: 21,
        ascent: 16,
        internal: 3,
        average: 9,
        max: Some(17),
        default: 128,
        widths: [
            4, 4, 8, 9, 9, 15, 14, 4, 6, 6, 9, 10, 4, 6, 4, 5,
            9, 9, 9, 9, 9, 9, 9, 9, 9, 9, 5, 5, 10, 10, 10, 8,
            17, 12, 13, 13, 14, 12, 11, 14, 14, 6, 7, 13, 12, 16, 14, 14,
            11, 14, 12, 10, 12, 14, 12, 17, 12, 12, 12, 6, 5, 6, 9, 9,
            6, 9, 10, 9, 10, 9, 5, 10, 9, 5, 5, 9, 5, 13, 9, 10,
            10, 10, 6, 7, 5, 9, 10, 14, 9, 10, 8, 8, 4, 8, 9, 7,
            7, 7, 7, 7, 7, 7, 7, 7, 7, 7, 7, 7, 7, 7, 7, 7,
            7, 4, 4, 7, 7, 7, 7, 7, 7, 7, 7, 7, 7, 7, 7, 7,
            4, 4, 9, 9, 9, 9, 4, 9, 6, 14, 5, 9, 10, 6, 14, 9,
            5, 10, 5, 5, 6, 9, 8, 4, 6, 5, 5, 9, 13, 13, 13, 8,
            12, 12, 12, 12, 12, 12, 17, 13, 12, 12, 12, 12, 6, 6, 6, 6,
            14, 14, 14, 14, 14, 14, 14, 10, 14, 14, 14, 14, 14, 12, 11, 10,
            9, 9, 9, 9, 9, 9, 13, 9, 9, 9, 9, 9, 5, 5, 5, 5,
            10, 9, 10, 10, 10, 10, 10, 10, 10, 9, 9, 9, 9, 10, 10, 10,
        ],
    },
    // MS Serif 18 (27 pixels).
    Raster {
        page: 1252,
        face: SERIF_FACE,
        height: 27,
        ascent: 21,
        internal: 3,
        average: 12,
        max: Some(23),
        default: 128,
        widths: [
            6, 7, 10, 12, 12, 20, 19, 6, 8, 8, 8, 14, 6, 8, 6, 7,
            12, 12, 12, 12, 12, 12, 12, 12, 12, 12, 7, 7, 14, 14, 14, 11,
            23, 17, 16, 16, 17, 15, 13, 17, 17, 8, 9, 17, 15, 21, 17, 17,
            13, 17, 16, 13, 14, 17, 17, 22, 17, 18, 15, 8, 7, 8, 11, 12,
            8, 11, 12, 11, 12, 11, 7, 12, 12, 6, 6, 12, 6, 18, 12, 12,
            12, 12, 8, 10, 7, 12, 11, 17, 12, 11, 11, 10, 6, 10, 12, 8,
            8, 8, 8, 8, 8, 8, 8, 8, 8, 8, 8, 8, 8, 8, 8, 8,
            8, 6, 6, 8, 8, 8, 8, 8, 8, 8, 8, 8, 8, 8, 8, 8,
            6, 7, 12, 12, 12, 12, 6, 12, 8, 18, 8, 12, 14, 8, 18, 12,
            8, 14, 6, 6, 8, 12, 11, 6, 8, 6, 8, 12, 16, 16, 16, 11,
            17, 17, 17, 17, 17, 17, 22, 16, 15, 15, 15, 15, 8, 8, 8, 8,
            17, 17, 17, 17, 17, 17, 17, 14, 17, 17, 17, 17, 17, 18, 13, 12,
            11, 11, 11, 11, 11, 11, 17, 11, 11, 11, 11, 11, 6, 6, 6, 7,
            12, 12, 12, 12, 12, 12, 12, 14, 12, 12, 12, 12, 12, 11, 12, 11,
        ],
    },
    // MS Serif 24 (35 pixels).
    Raster {
        page: 1252,
        face: SERIF_FACE,
        height: 35,
        ascent: 27,
        internal: 3,
        average: 16,
        max: Some(33),
        default: 128,
        widths: [
            8, 9, 12, 16, 16, 28, 25, 9, 11, 11, 16, 18, 8, 10, 8, 8,
            16, 16, 16, 16, 16, 16, 16, 16, 16, 16, 8, 8, 18, 18, 18, 14,
            29, 22, 21, 21, 23, 20, 18, 23, 23, 11, 13, 22, 20, 28, 23, 23,
            18, 23, 21, 18, 19, 23, 22, 33, 23, 22, 21, 11, 8, 11, 16, 16,
            11, 14, 17, 14, 17, 14, 10, 16, 16, 8, 9, 16, 8, 24, 16, 17,
            17, 17, 11, 13, 8, 16, 17, 25, 16, 17, 14, 13, 9, 13, 16, 11,
            11, 11, 11, 11, 11, 11, 11, 11, 11, 11, 11, 11, 11, 11, 11, 11,
            11, 8, 8, 11, 11, 11, 11, 11, 11, 11, 11, 11, 11, 11, 11, 11,
            8, 9, 16, 16, 16, 17, 9, 16, 11, 24, 9, 16, 18, 10, 24, 16,
            11, 18, 8, 8, 11, 16, 15, 8, 11, 8, 9, 16, 22, 22, 22, 14,
            22, 22, 22, 22, 22, 22, 29, 21, 20, 20, 20, 20, 11, 11, 11, 11,
            23, 23, 23, 23, 23, 23, 23, 18, 23, 23, 23, 23, 23, 23, 18, 16,
            14, 14, 14, 14, 14, 14, 21, 14, 14, 14, 14, 14, 8, 8, 8, 8,
            17, 16, 17, 17, 17, 17, 17, 18, 16, 16, 16, 16, 16, 17, 17, 17,
        ],
    },
    // Small Fonts 2 (3 pixels).
    Raster {
        page: 1252,
        face: SMALL_FACE,
        height: 3,
        ascent: 2,
        internal: 0,
        average: 1,
        max: Some(2),
        default: 128,
        widths: [
            0, 0, 0, 1, 2, 2, 2, 0, 0, 0, 0, 1, 0, 0, 0, 0,
            1, 2, 2, 2, 2, 2, 2, 2, 2, 2, 0, 0, 1, 2, 2, 2,
            2, 2, 2, 2, 2, 2, 2, 2, 2, 0, 0, 2, 2, 2, 2, 2,
            2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 0, 0, 0, 2, 1,
            0, 2, 2, 2, 2, 2, 0, 2, 2, 0, 0, 2, 0, 1, 2, 2,
            2, 2, 0, 0, 0, 2, 2, 2, 0, 0, 0, 0, 0, 0, 2, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 1, 2, 2, 2, 0, 1, 0, 1, 0, 1, 2, 0, 1, 2,
            0, 1, 0, 0, 0, 1, 2, 0, 0, 0, 0, 1, 2, 2, 2, 2,
            2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 0, 0, 0, 0,
            1, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2,
            2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 0, 0, 0, 0,
            1, 2, 2, 2, 2, 2, 2, 2, 2, 1, 1, 1, 1, 0, 1, 0,
        ],
    },
    // Small Fonts 3 (5 pixels).
    Raster {
        page: 1252,
        face: SMALL_FACE,
        height: 5,
        ascent: 4,
        internal: 1,
        average: 3,
        max: Some(4),
        default: 128,
        widths: [
            1, 2, 2, 3, 3, 4, 3, 0, 2, 2, 2, 2, 2, 2, 2, 3,
            3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 2, 2, 2, 2, 2, 3,
            4, 3, 3, 3, 3, 3, 2, 3, 3, 2, 2, 3, 2, 4, 3, 3,
            3, 3, 3, 3, 3, 3, 3, 4, 3, 3, 3, 2, 3, 2, 2, 2,
            2, 2, 2, 2, 2, 2, 2, 2, 2, 0, 0, 2, 0, 3, 3, 2,
            2, 2, 2, 2, 2, 2, 2, 3, 2, 2, 2, 2, 2, 2, 2, 1,
            1, 1, 2, 2, 2, 2, 2, 2, 2, 4, 3, 2, 4, 1, 1, 1,
            1, 2, 2, 3, 3, 2, 2, 4, 2, 4, 2, 2, 4, 1, 1, 3,
            1, 2, 3, 3, 2, 3, 2, 3, 2, 3, 2, 3, 3, 2, 3, 3,
            2, 2, 2, 2, 2, 3, 3, 2, 2, 2, 2, 3, 4, 4, 4, 3,
            3, 3, 3, 3, 3, 3, 4, 3, 3, 3, 3, 3, 2, 2, 2, 2,
            4, 3, 4, 4, 4, 4, 4, 3, 4, 4, 4, 4, 4, 3, 3, 3,
            3, 3, 3, 3, 3, 3, 4, 3, 3, 3, 3, 3, 0, 0, 0, 0,
            3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 1, 3, 2,
        ],
    },
    // Small Fonts 4 (6 pixels).
    Raster {
        page: 1252,
        face: SMALL_FACE,
        height: 6,
        ascent: 5,
        internal: 1,
        average: 3,
        max: Some(13),
        default: 128,
        widths: [
            1, 2, 3, 3, 4, 4, 3, 1, 2, 2, 2, 2, 2, 2, 2, 3,
            3, 4, 3, 3, 3, 3, 3, 3, 3, 3, 2, 2, 3, 3, 3, 3,
            5, 4, 4, 4, 4, 4, 3, 4, 4, 2, 3, 4, 3, 5, 4, 4,
            4, 4, 4, 3, 4, 4, 4, 5, 4, 4, 3, 2, 2, 2, 3, 3,
            2, 3, 3, 3, 3, 3, 3, 3, 3, 2, 2, 3, 2, 4, 3, 3,
            3, 3, 3, 3, 2, 3, 3, 4, 3, 3, 3, 2, 1, 1, 3, 1,
            1, 1, 2, 3, 3, 4, 3, 3, 3, 5, 3, 3, 5, 1, 1, 1,
            1, 2, 2, 3, 3, 3, 3, 5, 3, 5, 3, 3, 5, 1, 1, 4,
            1, 2, 3, 3, 3, 3, 0, 3, 2, 4, 2, 3, 3, 2, 4, 3,
            2, 2, 2, 2, 1, 3, 3, 2, 2, 2, 2, 3, 4, 4, 4, 3,
            4, 4, 4, 4, 4, 4, 5, 4, 4, 4, 4, 4, 2, 2, 2, 2,
            4, 4, 4, 4, 4, 4, 4, 3, 4, 4, 4, 4, 4, 4, 3, 3,
            3, 3, 3, 3, 3, 3, 5, 3, 3, 3, 3, 3, 0, 1, 2, 1,
            3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3,
        ],
    },
    // Small Fonts 5 (8 pixels).
    Raster {
        page: 1252,
        face: SMALL_FACE,
        height: 8,
        ascent: 7,
        internal: 1,
        average: 4,
        max: Some(7),
        default: 128,
        widths: [
            1, 2, 3, 5, 4, 5, 5, 2, 3, 3, 3, 4, 2, 3, 2, 3,
            4, 4, 4, 4, 4, 4, 4, 4, 4, 4, 2, 2, 3, 3, 3, 3,
            7, 5, 5, 5, 5, 4, 4, 5, 5, 2, 4, 5, 4, 6, 5, 5,
            5, 5, 5, 5, 4, 5, 4, 6, 4, 4, 4, 3, 3, 3, 4, 4,
            3, 4, 4, 4, 4, 4, 3, 4, 4, 2, 2, 4, 2, 6, 4, 4,
            4, 4, 3, 3, 3, 4, 4, 5, 4, 4, 4, 3, 2, 3, 4, 2,
            2, 2, 2, 4, 3, 5, 4, 4, 4, 6, 5, 3, 6, 2, 2, 2,
            2, 2, 2, 3, 3, 3, 4, 6, 4, 6, 3, 3, 6, 2, 2, 4,
            1, 2, 4, 4, 4, 4, 2, 4, 3, 5, 2, 3, 4, 2, 5, 4,
            2, 3, 2, 2, 2, 4, 3, 2, 2, 2, 2, 3, 5, 5, 5, 3,
            4, 4, 4, 4, 4, 4, 6, 5, 4, 4, 4, 4, 2, 3, 3, 3,
            4, 5, 5, 5, 5, 5, 5, 4, 5, 5, 5, 5, 5, 4, 4, 4,
            4, 4, 4, 4, 4, 4, 6, 4, 4, 4, 4, 4, 2, 3, 3, 3,
            3, 4, 4, 4, 4, 4, 4, 4, 4, 4, 4, 4, 4, 4, 4, 4,
        ],
    },
    // Small Fonts 6 (10 pixels).
    Raster {
        page: 1252,
        face: SMALL_FACE,
        height: 10,
        ascent: 8,
        internal: 2,
        average: 4,
        max: Some(8),
        default: 128,
        widths: [
            2, 2, 4, 6, 4, 5, 5, 2, 3, 3, 3, 4, 2, 3, 2, 3,
            5, 5, 5, 5, 5, 5, 5, 5, 5, 5, 2, 2, 4, 4, 4, 5,
            8, 6, 6, 6, 6, 5, 5, 6, 5, 2, 4, 5, 4, 8, 6, 6,
            5, 6, 6, 5, 5, 6, 6, 8, 6, 6, 5, 3, 3, 3, 4, 5,
            3, 4, 5, 4, 5, 4, 3, 5, 4, 2, 2, 4, 2, 6, 4, 5,
            5, 5, 3, 4, 3, 4, 4, 6, 4, 4, 4, 3, 2, 3, 4, 2,
            2, 2, 2, 5, 4, 6, 4, 4, 4, 8, 5, 4, 8, 2, 2, 2,
            2, 2, 2, 4, 4, 3, 4, 8, 4, 8, 4, 4, 7, 2, 2, 6,
            2, 2, 4, 5, 4, 4, 2, 4, 3, 6, 3, 5, 5, 2, 6, 4,
            2, 4, 2, 2, 2, 5, 4, 2, 3, 2, 3, 5, 6, 6, 6, 4,
            6, 6, 6, 6, 6, 6, 8, 5, 5, 5, 5, 5, 2, 3, 3, 3,
            6, 6, 6, 6, 6, 6, 6, 4, 6, 6, 6, 6, 6, 6, 5, 5,
            4, 4, 4, 4, 4, 4, 6, 4, 4, 4, 4, 4, 2, 3, 3, 3,
            5, 4, 5, 5, 5, 5, 5, 4, 5, 4, 4, 4, 4, 4, 4, 4,
        ],
    },
    // Small Fonts 7 (11 pixels).
    Raster {
        page: 1252,
        face: SMALL_FACE,
        height: 11,
        ascent: 9,
        internal: 2,
        average: 5,
        max: Some(9),
        default: 128,
        widths: [
            2, 2, 4, 6, 6, 7, 6, 2, 3, 3, 3, 4, 2, 3, 2, 3,
            5, 5, 5, 5, 5, 5, 5, 5, 5, 5, 2, 2, 5, 5, 5, 5,
            9, 7, 7, 7, 7, 6, 6, 7, 7, 2, 5, 6, 5, 9, 7, 7,
            7, 7, 7, 6, 6, 6, 6, 8, 6, 6, 6, 3, 3, 3, 4, 5,
            3, 5, 5, 5, 5, 5, 3, 5, 5, 2, 2, 5, 2, 8, 5, 6,
            5, 5, 3, 5, 3, 5, 5, 6, 4, 4, 4, 3, 2, 3, 5, 2,
            2, 2, 2, 5, 4, 6, 6, 6, 4, 8, 6, 5, 9, 2, 2, 2,
            2, 3, 3, 5, 5, 3, 5, 8, 5, 9, 5, 5, 8, 2, 2, 6,
            2, 2, 5, 5, 5, 4, 2, 5, 4, 7, 3, 5, 5, 2, 7, 5,
            2, 4, 3, 3, 3, 5, 4, 2, 3, 2, 3, 5, 6, 6, 6, 5,
            7, 7, 7, 7, 7, 7, 9, 6, 5, 5, 5, 5, 3, 3, 3, 3,
            6, 6, 7, 7, 7, 7, 7, 5, 7, 6, 6, 6, 6, 6, 6, 6,
            5, 5, 5, 5, 5, 5, 8, 5, 5, 5, 5, 5, 2, 3, 3, 3,
            5, 5, 6, 6, 6, 6, 6, 4, 6, 5, 5, 5, 5, 4, 5, 4,
        ],
    },
    // Fixedsys, 15 pixels.
    Raster {
        page: 1252,
        face: FIXEDSYS_FACE,
        height: 15,
        ascent: 12,
        internal: 3,
        average: 8,
        max: Some(8),
        default: 128,
        widths: [8; 224],
    },
    // Terminal, 6 pixels.
    Raster {
        page: 1252,
        face: TERMINAL_FACE,
        height: 6,
        ascent: 5,
        internal: 0,
        average: 4,
        max: Some(4),
        default: 32,
        widths: [4; 224],
    },
    // Terminal, 8 pixels.
    Raster {
        page: 1252,
        face: TERMINAL_FACE,
        height: 8,
        ascent: 7,
        internal: 0,
        average: 6,
        max: Some(6),
        default: 32,
        widths: [6; 224],
    },
    // Terminal, 12 pixels.
    Raster {
        page: 1252,
        face: TERMINAL_FACE,
        height: 12,
        ascent: 10,
        internal: 0,
        average: 8,
        max: Some(8),
        default: 32,
        widths: [8; 224],
    },
    // Terminal, 16 pixels.
    Raster {
        page: 1252,
        face: TERMINAL_FACE,
        height: 16,
        ascent: 14,
        internal: 0,
        average: 12,
        max: Some(12),
        default: 32,
        widths: [12; 224],
    },
    // Terminal, 18 pixels.
    Raster {
        page: 1252,
        face: TERMINAL_FACE,
        height: 18,
        ascent: 16,
        internal: 0,
        average: 10,
        max: Some(10),
        default: 32,
        widths: [10; 224],
    },
    // Fixedsys in SHIFTJIS_CHARSET, 18 pixels.
    Raster {
        page: 1252,
        face: FIXEDSYS_FACE,
        height: FIXEDSYS_JAPANESE,
        ascent: 16,
        internal: 0,
        average: 8,
        max: Some(8),
        default: 128,
        widths: [8; 224],
    },
    // Courier, 13 pixels.
    Raster {
        page: 1252,
        face: COURIER_FACE,
        height: 13,
        ascent: 11,
        internal: 0,
        average: 8,
        max: Some(8),
        default: 128,
        widths: [8; 224],
    },
    // Courier, 16 pixels.
    Raster {
        page: 1252,
        face: COURIER_FACE,
        height: 16,
        ascent: 13,
        internal: 0,
        average: 9,
        max: Some(9),
        default: 128,
        widths: [9; 224],
    },
    // Courier, 20 pixels.
    Raster {
        page: 1252,
        face: COURIER_FACE,
        height: 20,
        ascent: 16,
        internal: 0,
        average: 12,
        max: Some(12),
        default: 128,
        widths: [12; 224],
    },
];

/// The raster sizes (in RASTERS) that the face `fi` has in the character
/// set `charset`: those of the code page `page`'s own font where there is
/// one (`raster`). Fixedsys has a size of its own in SHIFTJIS_CHARSET.
fn raster_sizes(fi: usize, charset: u8, page: CodePage) -> Vec<usize> {
    let japanese = charset == nls::SHIFTJIS_CHARSET;
    let of = |r: &Raster| {
        r.face == fi && (fi != FIXEDSYS_FACE || japanese == (r.height == FIXEDSYS_JAPANESE))
    };
    let mut sizes: Vec<usize> = (0..RASTERS.len()).filter(|&i| of(&RASTERS[i])).collect();
    let own = |&i: &usize| raster(i, page).page == page.number();
    if sizes.iter().any(own) {
        sizes.retain(own);
    }
    sizes
}

/// The raster size of the face `fi` a font gets, if the face has any, and
/// how many times higher it is drawn. As on Windows, a raster font is
/// never drawn at a height in between: the size is the highest one no
/// higher than `device_height` (in its characters for a negative one), or
/// else the lowest, and it is drawn a whole number of times higher when
/// the height asked for is near enough to a multiple of it. MS Serif, Small
/// Fonts, Courier and Fixedsys follow `nearest_size`, which their sizes
/// showed (fixtures/probe-raster-widths). The sizes are `raster_sizes`'.
fn raster_of(
    fi: usize,
    charset: u8,
    page: CodePage,
    device_height: i32,
) -> Option<(usize, i32)> {
    let sizes = raster_sizes(fi, charset, page);
    if fi != SANS_FACE && fi != SYSTEM_FACE {
        let heights = sizes
            .iter()
            .map(|&i| (raster(i, page).height, raster(i, page).internal));
        // No height is these cells' height: 16 pixels to the em, where a
        // face has more than one size.
        let height = match device_height {
            0 if fi == SERIF_FACE => 19,
            0 if fi == SMALL_FACE => 20,
            0 => 16,
            h => h,
        };
        return nearest_size(heights, height).map(|(k, scale)| (sizes[k], scale));
    }
    if device_height == 0 {
        // No height is 16 pixels to the em for MS Sans Serif
        // (fixtures/probe-japanese-faces).
        let height = if fi == SANS_FACE { 20 } else { FACES[fi].cell };
        let i = sizes.iter().find(|&&i| RASTERS[i].height == height);
        return i.or(sizes.first()).map(|&i| (i, 1));
    }
    let heights: Vec<(i32, i32)> = sizes
        .iter()
        .map(|&i| (raster(i, page).height, raster(i, page).internal))
        .collect();
    size_of(&heights, device_height).map(|(k, scale)| (sizes[k], scale))
}

/// The raster size `i` (in RASTERS) in the code page `page`: Windows' own
/// font for it where there is one (`raster_charsets`), else code page
/// 1252's. The Cyrillic Fixedsys is a pixel higher than that one.
fn raster(i: usize, page: CodePage) -> &'static Raster {
    let western = &RASTERS[i];
    let same = |r: &&Raster| {
        r.page == page.number()
            && r.face == western.face
            && (r.height == western.height || r.face == FIXEDSYS_FACE)
    };
    RASTER_CHARSETS.iter().find(same).unwrap_or(western)
}

/// Which of a raster face's sizes, each its height and internal leading
/// in pixels, a font `device_height` (not 0) high gets on Windows 98 SE,
/// and how many times higher it is drawn: the one whose height misses the
/// one asked for by least. A pixel too high counts as much as five too few,
/// and each time a size is drawn higher nearly as much as one, or as five
/// from the sixth time on. A size goes up to 8 times as high, but one under
/// 6 pixels isn't enlarged. The rule was fitted to the log in
/// fixtures/probe-raster-widths: up to 50 pixels it gives all but 9 of the
/// 200 heights. Beyond that a quarter of them get another size, and Small
/// Fonts for letters over 60 pixels high gets higher than Windows' 55.
fn nearest_size(
    sizes: impl Iterator<Item = (i32, i32)>,
    device_height: i32,
) -> Option<(usize, i32)> {
    let want = i64::from(device_height).abs();
    let scaled = sizes.enumerate().flat_map(|(i, (height, internal))| {
        let lead = if device_height < 0 { internal } else { 0 };
        let h = height - lead;
        let most = if height < 6 { 1 } else { 8 };
        (1..=most).map(move |scale| (i, height, i64::from(h.max(1)), scale))
    });
    scaled
        .min_by_key(|&(_, height, h, scale)| {
            let over = i64::from(scale) * h - want;
            let missed = if over > 0 { 40 + 10 * over } else { -10 * over };
            let enlarged = 9 * (scale - 1) + 40 * (scale - 5).max(0);
            (missed + i64::from(enlarged), scale, -height)
        })
        .map(|(i, _, _, scale)| (i, scale))
}

/// Which of a raster face's sizes, each its height and internal leading
/// in pixels, a font `device_height` (not 0) high gets by `raster_of`'s
/// rule, and how many times higher it is drawn.
fn size_of(sizes: &[(i32, i32)], device_height: i32) -> Option<(usize, i32)> {
    let measure = |i: usize| {
        let (height, internal) = sizes[i];
        let h = if device_height < 0 { height - internal } else { height };
        h.max(1)
    };
    let want = device_height.saturating_abs();
    let i = (0..sizes.len())
        .filter(|&i| measure(i) <= want)
        .max_by_key(|&i| measure(i))
        .or_else(|| (0..sizes.len()).min_by_key(|&i| measure(i)))?;
    let h = measure(i);
    let mut scale = want / h + (want % h != 0) as i32;
    // The next multiple only once the height asked for is within a
    // quarter of it, and at twice the size within less (Windows 9x's
    // rule, from Wine's test_bitmap_font).
    let short = scale * h - want;
    if scale > 2 && short > h / 4 || scale == 2 && short >= h / 4 {
        scale -= 1;
    }
    // Cells are at most 128 pixels high, as for the other faces.
    Some((i, scale.clamp(1, (128 / sizes[i].0.max(1)).max(1))))
}

/// How far the byte `b` of the code page `page` moves on in the raster
/// size `r` drawn `x_scale` times wider. In another code page than the
/// size's, as a double-byte one, a character takes the width it has in the
/// size's; one that lacks it takes the width of the ASCII character it is
/// drawn like, or else one of ASCII's letters of as many lit columns
/// (`derived_width`).
fn raster_width(r: &Raster, page: CodePage, b: u8, x_scale: i32) -> i32 {
    let w = |byte: u8| r.widths[(byte - 0x20) as usize] as i32 * x_scale;
    if b < 0x20 {
        return w(r.default);
    }
    if page.number() == r.page {
        return w(b);
    }
    let c = page.char(b);
    // The US System and MS Sans Serif give every character from 81h to
    // 9Fh the same width, that of a character they lack, Š, Ž and Ÿ among
    // them. Under another locale these letters get a width of their own,
    // as the letters code page 1252 lacks do.
    let localized = page.number() != CodePage::WESTERN.number();
    match CodePage::WESTERN.byte(c) {
        Some(0x80..0xA0) if localized && decompose(c).is_some() => derived_width(r, c) * x_scale,
        Some(western) if western >= 0x20 => w(western),
        _ => derived_width(r, c) * x_scale,
    }
}

/// The width in the raster size `r` of a character code page 1252 lacks:
/// that of the ASCII character whose glyph it is drawn with, or whose
/// 8x16 glyph is the same (Cyrillic and Greek letters that look like Latin
/// ones), or else the most common width of the ASCII letters with as many
/// lit columns, or the size's average. In MS Sans Serif's 8-point size, a
/// letter `sans8` draws (one with an accent, or with a stroke) is as wide
/// as its glyph, and in System's 16-pixel size a character `system16`
/// draws with a glyph of its own (`system16_lacks`) moves on as far as
/// that font's does.
fn derived_width(r: &Raster, c: u16) -> i32 {
    if is_sans8(r)
        && let Some(w) = sans8::width(c)
    {
        return w;
    }
    if is_system16(r)
        && !system16_lacks(r, c)
        && let Some(w) = system16::advance(c)
    {
        return w;
    }
    let ascii = |b: u8| r.widths[(b - 0x20) as usize] as i32;
    let src = source(c);
    if let Src::Rom(g) = src
        && (0x21..0x7F).contains(&g)
    {
        return ascii(g);
    }
    let rows = glyph_bytes(src, 16);
    let letters = (b'A'..=b'Z').chain(b'a'..=b'z');
    if let Some(same) = letters.clone().find(|&l| glyph_bytes(Src::Rom(l), 16) == rows) {
        return ascii(same);
    }
    let lit = |rows: &[u8]| rows.iter().fold(0u8, |a, &r| a | r).count_ones();
    let n = lit(&rows);
    let mut counts = [0u32; 64];
    for l in letters {
        if lit(&glyph_bytes(Src::Rom(l), 16)) == n {
            counts[ascii(l) as usize] += 1;
        }
    }
    match (0..64).max_by_key(|&w| (counts[w], std::cmp::Reverse(w))) {
        Some(w) if counts[w] > 0 => w as i32,
        _ => r.average,
    }
}

/// The Latin letter that the Greek or Cyrillic letter `c` looks like.
pub(super) fn look_alike(c: u16) -> Option<u16> {
    const TWINS: [(&str, &str); 5] = [
        ("АВЕЅІЈКМНОРСТХ", "ABESIJKMHOPCTX"),
        ("аеорсухѕіј", "aeopcyxsij"),
        ("ΑΒΕΖΗΙΚΜΝΟΡΤΥΧ", "ABEZHIKMNOPTYX"),
        ("οϊΪΫ", "oïÏŸ"),
        ("Ёё", "Ëë"),
    ];
    TWINS.iter().find_map(|(own, latin)| {
        let at = own.chars().position(|o| o as u32 == c as u32)?;
        latin.chars().nth(at).map(|l| l as u16)
    })
}

/// A LOGFONTA, 60 bytes.
pub fn logfont(
    height: i32,
    width: i32,
    weight: i32,
    charset: u8,
    pitch: u8,
    face: &str,
) -> Vec<u8> {
    let mut b = vec![0u8; 60];
    b[0..4].copy_from_slice(&height.to_le_bytes());
    b[4..8].copy_from_slice(&width.to_le_bytes());
    b[16..20].copy_from_slice(&weight.to_le_bytes());
    b[23] = charset;
    b[27] = pitch;
    let name = face_bytes(face);
    let n = name.len().min(31);
    b[28..28 + n].copy_from_slice(&name[..n]);
    b
}

/// The name of a face from the bytes a program gave. The Japanese faces'
/// names are Shift-JIS there and `FACES`' own here.
fn face_name(bytes: &[u8]) -> String {
    match japanese::named(bytes) {
        Some(i) => japanese::FACES[i].name.to_string(),
        None => String::from_utf8_lossy(bytes).into_owned(),
    }
}

/// The bytes a program gets for the name `name` of a face, or for one that
/// starts with a Japanese face's (a full name with its style).
fn face_bytes(name: &str) -> Cow<'_, [u8]> {
    for face in &japanese::FACES {
        if let Some(rest) = name.strip_prefix(face.name)
            && !face.name.is_ascii()
        {
            return Cow::Owned([face.shift_jis, rest.as_bytes()].concat());
        }
    }
    Cow::Borrowed(name.as_bytes())
}

/// The fields of a LOGFONTA that choosing a font looks at.
#[derive(Clone)]
struct Log {
    height: i32,
    width: i32,
    weight: i32,
    italic: bool,
    underline: bool,
    strike: bool,
    charset: u8,
    out_precision: u8,
    pitch_family: u8,
    face: String,
}

impl Log {
    fn of(b: &[u8]) -> Log {
        let int = |i: usize| i32::from_le_bytes(b[i..i + 4].try_into().unwrap());
        let name = &b[28..60];
        let end = name.iter().position(|&c| c == 0).unwrap_or(32);
        Log {
            height: int(0),
            width: int(4),
            weight: int(16),
            italic: b[20] != 0,
            underline: b[21] != 0,
            strike: b[22] != 0,
            charset: b[23],
            out_precision: b[24],
            pitch_family: b[27],
            face: face_name(&name[..end]),
        }
    }
}

/// The names Windows 98 with multilanguage support substitutes for a
/// face of one character set (the FontSubstitutes of its registry):
/// "Arial Cyr" is Arial in Cyrillic.
const SUBSTITUTES: &[(&str, u8)] = &[
    (" CE", nls::EASTEUROPE_CHARSET),
    (" Cyr", nls::RUSSIAN_CHARSET),
    (" Greek", nls::GREEK_CHARSET),
    (" Tur", nls::TURKISH_CHARSET),
    (" Baltic", nls::BALTIC_CHARSET),
];

/// The face named `name`, and the character set its name says if it is
/// a substitute's.
fn face_named(name: &str) -> Option<(usize, Option<u8>)> {
    let find = |n: &str| FACES.iter().position(|f| f.name.eq_ignore_ascii_case(n));
    if let Some(i) = find(name) {
        return Some((i, None));
    }
    SUBSTITUTES.iter().find_map(|&(suffix, charset)| {
        let cut = name.len().checked_sub(suffix.len())?;
        let (base, end) = name.split_at_checked(cut)?;
        if !end.eq_ignore_ascii_case(suffix) {
            return None;
        }
        Some((find(base)?, Some(charset)))
    })
}

/// What a name of `STAND_INS` is on Windows 98.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Name {
    /// A face that it has.
    Face,
    /// One that it has, but not for ANSI_CHARSET: there it is as a name
    /// that no font has, or that of a font of symbols as no name.
    NotAnsi,
    /// Another name of a face, from the registry's FontSubstitutes. The font
    /// has that face's own name.
    Other,
}

/// The faces that Windows 98 has and rust-dos doesn't, and the names that
/// its registry gives a face, each with the face that is drawn for it
/// (fixtures/probe-japanese-faces).
const STAND_INS: &[(&str, usize, Name)] = &[
    ("Helv", SANS_FACE, Name::Face),
    ("MS Shell Dlg", SANS_FACE, Name::Other),
    ("Tms Rmn", SERIF_FACE, Name::Face),
    ("Helvetica", ARIAL_FACE, Name::Other),
    ("Times", TIMES_FACE, Name::Other),
    ("Tahoma", ARIAL_FACE, Name::Face),
    ("Verdana", ARIAL_FACE, Name::Face),
    ("Arial Black", ARIAL_FACE, Name::Face),
    ("Arial Bold", ARIAL_FACE, Name::NotAnsi),
    ("Comic Sans MS", ARIAL_FACE, Name::Face),
    ("Impact", ARIAL_FACE, Name::Face),
    ("Lucida Console", COURIER_NEW_FACE, Name::Face),
    ("Symbol", SANS_FACE, Name::Face),
    ("Wingdings", SANS_FACE, Name::NotAnsi),
    ("Webdings", SANS_FACE, Name::NotAnsi),
    ("Marlett", SANS_FACE, Name::NotAnsi),
];

/// The face drawn for the name `name` of a face that isn't here, and what
/// the name is. The Japanese Windows 98 SE doesn't know MS Shell Dlg.
fn stand_in(name: &str, sys: &System) -> Option<(usize, Name)> {
    let known = |&&(n, _, _): &&(&str, usize, Name)| {
        n.eq_ignore_ascii_case(name) && !(sys.japanese() && n == "MS Shell Dlg")
    };
    STAND_INS.iter().find(known).map(|&(_, fi, what)| (fi, what))
}

/// The raster font that Windows 98 SE gives a font of an unknown name in
/// DEFAULT_CHARSET, for the sizes it has one of
/// (fixtures/probe-japanese-faces). Modern, which the Japanese one takes for
/// a few sizes, and its Terminal 22 pixels high aren't here.
fn raster_of_size(log: &Log, japanese: bool) -> Option<(usize, u8)> {
    let family = log.pitch_family & FF_FAMILY;
    let pitch = log.pitch_family & 3;
    // The Japanese Windows takes no other face for FF_MODERN alone.
    let fixed = pitch == FIXED_PITCH || !japanese && family == FF_MODERN;
    let em = log.height < 0;
    let h = log.height.unsigned_abs();
    let sjis = nls::SHIFTJIS_CHARSET;
    let ansi = |face| Some((face, ANSI_CHARSET));
    if fixed && (!japanese || matches!(family, 0 | FF_MODERN)) {
        return match h {
            0 | 13 | 16 | 20 => ansi(COURIER_FACE),
            2 | 3 | 5 | 6 | 8 | 10 | 11 if japanese => Some((SMALL_FACE, sjis)),
            18 if japanese => Some((FIXEDSYS_FACE, sjis)),
            12 if em => ansi(FIXEDSYS_FACE),
            6 | 12 | 18 => Some((TERMINAL_FACE, OEM_CHARSET)),
            15 if !em => ansi(FIXEDSYS_FACE),
            _ => None,
        };
    }
    match (family, fixed) {
        (FF_ROMAN, false) => match h {
            0 | 11 | 13 | 16 => ansi(SERIF_FACE),
            8 | 9 | 18 | 24 | 32 if em => ansi(SERIF_FACE),
            10 | 19 | 21 | 27 | 35 if !em => ansi(SERIF_FACE),
            _ => None,
        },
        (0, false) => match h {
            0 | 13 | 16 => ansi(SERIF_FACE),
            11 | 24 | 32 if em => ansi(SERIF_FACE),
            19 | 21 | 27 | 35 if !em => ansi(SERIF_FACE),
            2..=5 | 7..=9 if em => ansi(SMALL_FACE),
            1..=3 | 5 | 6 | 8 | 10 | 11 if !em => ansi(SMALL_FACE),
            20 | 24 | 29 | 37 if !em => ansi(SANS_FACE),
            18 if japanese => Some((SYSTEM_FACE, sjis)),
            18 if em => ansi(SERIF_FACE),
            _ => None,
        },
        (FF_SWISS, false) => match h {
            0 | 13 | 16 | 24 => ansi(SANS_FACE),
            11 | 18 | 32 if em => ansi(SANS_FACE),
            20 | 29 | 37 if !em => ansi(SANS_FACE),
            2..=5 | 7..=9 if em => ansi(SMALL_FACE),
            2 | 3 | 5 | 6 | 8 | 10 | 11 if !em => ansi(SMALL_FACE),
            _ => None,
        },
        _ => None,
    }
}

/// The raster font that Windows 98 SE takes for `log`, whose name no font
/// has, in DEFAULT_CHARSET: a regular one of just this size, and System,
/// which is bold, for a bold one of its size. A width has to be the font's
/// own, or that of Terminal's size for a fixed pitch, and an italic font is
/// none.
fn raster_for_unknown(log: &Log, japanese: bool) -> Option<(usize, u8)> {
    if log.out_precision == OUT_TT_PRECIS || log.italic {
        return None;
    }
    if log.weight >= 600 {
        let fixed = log.pitch_family & 3 == FIXED_PITCH;
        let any = matches!(log.pitch_family & FF_FAMILY, 0 | FF_SWISS);
        let size = matches!(log.height, -13 | 16) && log.width == 0;
        return (size && any && !fixed).then_some((SYSTEM_FACE, ANSI_CHARSET));
    }
    let own_width = |&(fi, charset): &(usize, u8)| {
        let own = raster_of(fi, charset, CodePage::WESTERN, log.height)
            .map(|(i, _)| RASTERS[i].average);
        log.width == 0 || own == Some(log.width)
    };
    let terminal = || {
        let terminal = Some((TERMINAL_FACE, OEM_CHARSET)).filter(own_width);
        let size = log.height == 16 && log.width != 0;
        terminal.filter(|_| size && log.pitch_family & 3 == FIXED_PITCH)
    };
    raster_of_size(log, japanese)
        .filter(own_width)
        .or_else(terminal)
}

/// The face and character set that the Japanese Windows 98 SE gives a font
/// of a name it doesn't have, in DEFAULT_CHARSET
/// (fixtures/probe-japanese-faces). For Comic Sans MS and Wingdings, which
/// it takes for FF_SCRIPT and FF_DECORATIVE, it is a Japanese face here.
fn japanese_unknown(log: &Log) -> (usize, u8) {
    // An italic one gets the same faces as a bold one.
    let bold = log.weight >= 600 || log.italic;
    let pitch = log.pitch_family & 3;
    let fixed = pitch == FIXED_PITCH;
    let family = log.pitch_family & FF_FAMILY;
    if fixed && !matches!(family, 0 | FF_ROMAN | FF_MODERN) {
        return (FIXEDSYS_FACE, nls::SHIFTJIS_CHARSET);
    }
    if let Some(raster) = raster_for_unknown(log, true) {
        return raster;
    }
    let face = match family {
        FF_SWISS => ARIAL_FACE,
        FF_ROMAN if bold && !fixed => TIMES_FACE,
        FF_MODERN if bold && pitch != VARIABLE_PITCH => COURIER_NEW_FACE,
        0 if bold && fixed => COURIER_NEW_FACE,
        FF_ROMAN | FF_MODERN => return japanese_by_family(log),
        _ if bold => ARIAL_FACE,
        _ => return japanese_by_family(log),
    };
    (face, ANSI_CHARSET)
}

/// The Japanese face of the pitch and family that `log` asks for.
fn japanese_by_family(log: &Log) -> (usize, u8) {
    let face = JAPANESE_FACE + japanese::by_family(log.pitch_family);
    (face, nls::SHIFTJIS_CHARSET)
}

/// The face that Windows 98 SE gives a font of a name it doesn't have, in
/// the character set `asked` (fixtures/probe-japanese-faces). In one of the
/// TrueType faces' character sets, ANSI_CHARSET included, a name gives Times
/// New Roman, Arial or Courier New at any height but 0. No name gives Tahoma,
/// Times New Roman or Lucida Console in them, and in ANSI_CHARSET a raster
/// font first, unless OUT_TT_ONLY_PRECIS asks for a TrueType font. In
/// DEFAULT_CHARSET, and one that no font has, a raster font of just the size
/// comes first too, then those three. Arial and Courier New stand in for
/// Tahoma and Lucida Console, and Arial for the Comic Sans MS and Wingdings
/// of FF_SCRIPT and FF_DECORATIVE.
fn unknown_face(log: &Log, sys: &System, asked: u8) -> usize {
    let symbols = |(fi, what): (usize, Name)| fi == SANS_FACE && what == Name::NotAnsi;
    let named = !log.face.is_empty()
        && !log.face.eq_ignore_ascii_case("Terminal")
        && !stand_in(&log.face, sys).is_some_and(symbols)
        || log.out_precision == OUT_TT_ONLY_PRECIS;
    // Those of Times New Roman, Arial and Courier New. The Thai one is
    // Tahoma's alone.
    let truetype = matches!(
        asked,
        ANSI_CHARSET
            | nls::GREEK_CHARSET
            | nls::TURKISH_CHARSET
            | nls::HEBREW_CHARSET
            | nls::ARABIC_CHARSET
            | nls::BALTIC_CHARSET
            | nls::RUSSIAN_CHARSET
            | nls::EASTEUROPE_CHARSET
    );
    if asked == nls::THAI_CHARSET {
        return ARIAL_FACE;
    }
    let raster = !truetype || log.height == 0 || asked == ANSI_CHARSET && !named;
    if raster
        && let Some((face, charset)) = raster_for_unknown(log, false)
        && (asked != ANSI_CHARSET || charset == ANSI_CHARSET)
    {
        return face;
    }
    match log.pitch_family & FF_FAMILY {
        _ if log.pitch_family & 3 == FIXED_PITCH => COURIER_NEW_FACE,
        FF_MODERN => COURIER_NEW_FACE,
        FF_ROMAN => TIMES_FACE,
        0 if !raster && named => TIMES_FACE,
        _ => ARIAL_FACE,
    }
}

/// The face and character set a logical font gets. The character set
/// weighs most, as in Windows' font mapper: the face asked for when it
/// has the character set, else one that has it, of the face's family and
/// pitch where there is one. DEFAULT_CHARSET is the system locale's, and
/// a character set no face has (SYMBOL_CHARSET, the East Asian ones)
/// leaves the face as asked for in a character set it has. A name that no
/// face has gives what `unknown_face` says.
///
/// On Japanese Windows 98 SE a font asked for in SHIFTJIS_CHARSET gets one
/// of `japanese`'s faces unless its own has the character set, and so do
/// most of no face there is in DEFAULT_CHARSET (`japanese_unknown`). The
/// other faces are in ANSI_CHARSET there in DEFAULT_CHARSET
/// (fixtures/probe-japanese-faces). Japanese text in them is unreadable on
/// Windows, and stays readable here (`dbcs_page`).
fn choose(log: &Log, sys: &System) -> (usize, u8) {
    // Terminal in ANSI_CHARSET is as a font of symbols there.
    let named = face_named(&log.face)
        .filter(|&(i, _)| sys.knows(i))
        .filter(|&(i, _)| i != TERMINAL_FACE || log.charset != ANSI_CHARSET)
        .or_else(|| {
            let (i, what) = stand_in(&log.face, sys)?;
            (what != Name::NotAnsi || log.charset != ANSI_CHARSET).then_some((i, None))
        });
    let mut asked = named.and_then(|(_, c)| c).unwrap_or(log.charset);
    // The Macintosh's, Hangul's and the Chinese ones, which no font there
    // has.
    if sys.japanese() && matches!(asked, 77 | 129 | 134 | 136) {
        asked = DEFAULT_CHARSET;
    }
    let face = match named {
        Some((i, _)) => i,
        None if asked == OEM_CHARSET => TERMINAL_FACE,
        None if asked == SYMBOL_CHARSET => SANS_FACE,
        None => unknown_face(log, sys, asked),
    };
    let has = |fi: usize, c: u8| sys.has(fi, c);
    let want = if asked == DEFAULT_CHARSET {
        sys.charset
    } else {
        asked
    };
    if sys.japanese() && want == nls::SHIFTJIS_CHARSET {
        if face == TERMINAL_FACE {
            return (face, OEM_CHARSET);
        }
        if asked == DEFAULT_CHARSET {
            if named.is_none() {
                return japanese_unknown(log);
            }
            return (face, sys.sets(face)[0]);
        }
        if named.is_some() && has(face, want) {
            return (face, want);
        }
        // For the families from FF_SWISS on, System and Fixedsys come first
        // at the sizes near theirs.
        if log.height == -8 && matches!(log.pitch_family, 0x20 | 0x22) {
            return (SMALL_FACE, want);
        }
        let near = matches!(log.height, -24..=-16 | 0 | 16..=24);
        if log.pitch_family & FF_FAMILY >= FF_SWISS
            && log.pitch_family & FF_FAMILY != FF_MODERN
            && near
        {
            let fixed = log.pitch_family & 3 == FIXED_PITCH;
            return (if fixed { FIXEDSYS_FACE } else { SYSTEM_FACE }, want);
        }
        return japanese_by_family(log);
    }
    if has(face, want) {
        return (face, want);
    }
    let candidates: Vec<usize> = (0..FACES.len()).filter(|&i| has(i, want)).collect();
    if asked == DEFAULT_CHARSET || candidates.is_empty() {
        return (face, sys.sets(face)[0]);
    }
    // On a Japanese system a Japanese face, and Terminal, get MS Serif in a
    // Western character set at the sizes it has, which are all sizes here.
    let pf = match FACES[face].charset {
        Sets::Japanese(_) | Sets::Oem if sys.japanese() => FF_ROMAN | VARIABLE_PITCH,
        _ => FACES[face].pitch_family,
    };
    let pick = candidates
        .iter()
        .copied()
        .find(|&i| FACES[i].pitch_family == pf)
        .or_else(|| {
            candidates
                .iter()
                .copied()
                .find(|&i| FACES[i].pitch_family & 3 == pf & 3)
        })
        .unwrap_or(candidates[0]);
    (pick, want)
}

/// What a font's glyphs are made from and their size.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
struct Key {
    /// The code page of the font's bytes.
    page: u16,
    base: u8,
    cell: i32,
    glyph_width: i32,
    bold: bool,
    fixed: bool,
    /// Whose widths the glyphs take.
    widths: Widths,
}

/// Where a font's widths come from.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
enum Widths {
    /// The ROM glyphs' lit columns.
    Rom,
    /// A raster size (in RASTERS).
    Raster(usize),
    /// A TrueType font (`truetype::style`) at so many pixels to the em
    /// upward and across, drawn from the outlines of this
    /// `outlines::Outline::id`.
    TrueType(usize, i32, i32, u64),
    /// A Japanese face (of `japanese::FACES`) at so many pixels to the em
    /// upward and across, its Latin letters drawn from the outlines of
    /// this `outlines::Outline::id`.
    Japanese(usize, i32, i32, u64),
}

/// A glyph: its rows' lit pixels as bit masks, `stride` words a row (bit
/// 0 of a row's first word the leftmost), how far it moves on and where
/// its pixels start. A glyph drawn from outlines can be wider than a
/// word; the others are a word a row.
#[derive(Default)]
pub(super) struct Glyph {
    rows: Vec<u64>,
    stride: usize,
    advance: i32,
    offset: i32,
}

impl Glyph {
    /// The lit pixels, as (column from `offset`, row from the top).
    fn lit(&self) -> impl Iterator<Item = (i32, i32)> + '_ {
        let stride = self.stride.max(1);
        self.rows.iter().enumerate().flat_map(move |(i, &bits)| {
            let (row, base) = ((i / stride) as i32, (i % stride) as i32 * 64);
            let mut m = bits;
            std::iter::from_fn(move || {
                (m != 0).then(|| {
                    let bit = m.trailing_zeros() as i32;
                    m &= m - 1;
                    (base + bit, row)
                })
            })
        })
    }
}

/// A font's glyphs, one for each byte of its code page.
pub(super) struct Glyphs {
    glyphs: Vec<Glyph>,
    /// Drawn from the outlines of the font of the slant asked for: an
    /// italic one leans already, and isn't leaned again as it is drawn.
    outlined: bool,
}

thread_local! {
    static CACHE: RefCell<Cache> = RefCell::new(Cache::default());
}

/// Where a character's glyph comes from.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Src {
    /// The ROM font's glyph of this code page 437 byte.
    Rom(u8),
    /// The glyph of `EXTRA_GLYPHS` at this index.
    Extra(usize),
    /// The CPIDOS glyph at this index.
    Cpidos(usize),
}

/// The glyph of the character `c`: the ROM font's, one of
/// `EXTRA_GLYPHS`, CPIDOS's, or else that of a character it looks like
/// or of its letter without the accent, or a question mark.
fn source(c: u16) -> Src {
    if (0x20..0x7F).contains(&c) {
        return Src::Rom(c as u8);
    }
    // Code page 437's glyphs below 20h are the control characters', but
    // the paragraph and section signs (14h and 15h) are ANSI's too.
    if let Some(g) = CodePage::US_OEM.byte(c)
        && (g >= 0x20 || c >= 0xA0)
    {
        return Src::Rom(g);
    }
    if let Some(i) = EXTRA_GLYPHS.iter().position(|&(e, _)| e == c) {
        return Src::Extra(i);
    }
    if let Some(i) = cpidos_index(c) {
        return Src::Cpidos(i);
    }
    let like = match c {
        0xA0 => return Src::Rom(0xFF),
        0x2022 => return Src::Rom(0x07),
        0x2018 | 0x2019 | 0xB4 => '\'' as u16,
        0x201C | 0x201D | 0x201E | 0xA8 => '"' as u16,
        0x201A => ',' as u16,
        0x2013 | 0x2014 | 0xAD | 0xAF => '-' as u16,
        0x2026 | 0xB7 => '.' as u16,
        0x2039 => '<' as u16,
        0x203A => '>' as u16,
        0x2020 | 0x2021 => '+' as u16,
        0x2030 => '%' as u16,
        0x2122 => 'T' as u16,
        0x02C6 => '^' as u16,
        0x02DC => '~' as u16,
        0xD7 => 'x' as u16,
        0x0152 => 'O' as u16,
        0x0153 => 'o' as u16,
        // Ukrainian ghe with upturn: the plain ghe.
        0x0490 => 0x0413,
        0x0491 => 0x0433,
        _ => match decompose(c) {
            Some((base, _)) => base,
            None => return Src::Rom(b'?'),
        },
    };
    source(like)
}

/// The index of the character `c`'s CPIDOS glyph, if it has one.
fn cpidos_index(c: u16) -> Option<usize> {
    CPIDOS_GLYPHS
        .as_chunks::<CPIDOS_ENTRY>()
        .0
        .binary_search_by_key(&c, |e| u16::from_le_bytes([e[0], e[1]]))
        .ok()
}

/// The rows of the glyph `src` in the size `base` (8, 14 or 16 rows),
/// each a byte with the leftmost pixel in bit 7. `EXTRA_GLYPHS` have 16
/// rows only, which a smaller size samples.
fn glyph_bytes(src: Src, base: u8) -> Vec<u8> {
    let h = base as usize;
    match src {
        Src::Rom(g) => {
            let data = match base {
                8 => GLYPHS_8,
                14 => GLYPHS_14,
                _ => GLYPHS_16,
            };
            data[g as usize * h..g as usize * h + h].to_vec()
        }
        Src::Extra(e) => (0..h).map(|y| EXTRA_GLYPHS[e].1[y * 16 / h]).collect(),
        Src::Cpidos(i) => {
            let at = i * CPIDOS_ENTRY
                + match base {
                    8 => 2,
                    14 => 10,
                    _ => 24,
                };
            CPIDOS_GLYPHS[at..at + h].to_vec()
        }
    }
}

/// The glyph of the byte `b` of the code page `page`. A DOS code page's
/// bytes below 80h are the ROM's glyphs, control characters' included.
fn byte_source(page: CodePage, b: u8) -> Src {
    if page.is_oem() && b < 0x80 || (0x20..0x7F).contains(&b) {
        return Src::Rom(b);
    }
    if b < 0x20 {
        return Src::Rom(b'?');
    }
    source(page.char(b))
}

/// The rows of the glyph `src`, scaled to the key's cell height and `gw`
/// columns.
fn rom_rows(key: &Key, src: Src, gw: i32) -> Vec<u64> {
    let base_h = key.base as usize;
    let data = glyph_bytes(src, key.base);
    let mut rows = Vec::with_capacity(key.cell as usize);
    for ty in 0..key.cell {
        let sy = (ty as usize * base_h) / key.cell as usize;
        let byte = data[sy];
        let mut bits = 0u64;
        for tx in 0..gw {
            let sx = (tx * 8) / gw;
            if byte & (0x80 >> sx) != 0 {
                bits |= 1 << tx;
            }
        }
        rows.push(bits);
    }
    rows
}

/// Whether the raster size `r` is MS Sans Serif's 8-point one, whose
/// glyphs `sans8` draws.
fn is_sans8(r: &Raster) -> bool {
    r.face == SANS_FACE && r.height == sans8::HEIGHT as i32
}

/// Whether the raster size `r` is System's 16-pixel one, whose glyphs
/// `system16` has.
fn is_system16(r: &Raster) -> bool {
    r.face == SYSTEM_FACE && r.height == system16::HEIGHT as i32
}

/// Whether `system16` draws the character `c` with the bar of the raster
/// size `r`'s default character, as Wine's System font does the
/// characters of code page 1252's 80h to 9Fh that VGASYS.FON lacks (€,
/// ƒ, ˆ, Œ, ˜, œ and Ÿ). In code page 1252 the bar is what Windows draws
/// for them; in another code page they are letters its font has.
fn system16_lacks(r: &Raster, c: u16) -> bool {
    let default = CodePage::WESTERN.char(r.default);
    c != default
        && system16::advance(c)
            .is_some_and(|w| system16::glyph(c, w) == system16::glyph(default, w))
}

/// `sans8`'s glyph for the character `c`, in at most `body` columns: its
/// own, or that of the Latin letter that a Greek or Cyrillic one looks
/// like.
fn sans8_rows(c: u16, body: i32) -> Option<[u64; sans8::HEIGHT]> {
    sans8::glyph(c, body).or_else(|| sans8::glyph(look_alike(c)?, body))
}

/// The glyph drawn for the byte `b` of the code page `page` in the raster
/// size `r`, `w` wide, if the size has drawn glyphs and the character has
/// one: `sans8`'s for MS Sans Serif's 8-point size, and for System's
/// 16-pixel size `system16`'s where it moves on as far as `w`. The bar for
/// a character VGASYS.FON lacks is another code page's too where that font
/// gives the character the bar's width. Its rows are stretched to the key's
/// cell and width by whole numbers, and made bold as `raster_glyphs` does.
/// A character stretched past the 60 columns `raster_glyphs` gives a glyph
/// has none: its ROM glyph squeezed into them keeps all its strokes, where
/// the drawn one would lose its right side.
fn drawn_rows(key: &Key, r: &Raster, page: CodePage, b: u8, w: i32) -> Option<Vec<u64>> {
    if b < 0x20 || w - 1 > 60 {
        return None;
    }
    let x_scale = key.glyph_width.max(1);
    let y_scale = (key.cell / r.height).max(1) as usize;
    let made_bold = key.bold && FACES[r.face].weight < 600;
    let rows: &[u64] = if is_sans8(r) {
        &sans8_rows(page.char(b), w / x_scale - 1)?
    } else if is_system16(r) {
        let c = page.char(b);
        let w = w / x_scale;
        let bar = CodePage::WESTERN.char(r.default);
        let as_bar = r.page == page.number() && system16::advance(bar) == Some(w);
        if system16_lacks(r, c) && !as_bar {
            return None;
        }
        // Another code page's font is within a few columns of these
        // glyphs.
        let other = || (r.page != CodePage::WESTERN.number()).then_some(());
        &system16::glyph(c, w).or_else(|| other().and_then(|_| system16::placed(c, w)))?
    } else if matches!(r.face, SERIF_FACE | SMALL_FACE) {
        let set = small::set_of(r.face == SERIF_FACE, r.height)?;
        &set.fitting(page.char(b), w / x_scale, r.height, r.ascent)?
    } else {
        return None;
    };
    let wide = |row: u64| {
        (0..64 / x_scale)
            .filter(|x| row >> x & 1 != 0)
            .fold(0u64, |a, x| a | ((1u64 << x_scale) - 1) << (x * x_scale))
    };
    Some(
        rows.iter()
            .flat_map(|&row| {
                let mut out = wide(row);
                if made_bold {
                    out |= out << 1;
                }
                std::iter::repeat_n(out, y_scale)
            })
            .collect(),
    )
}

/// The rows of each byte's glyph in the raster size `r`, unstretched, where
/// the size is drawn from outlines (`sans`) and they have the byte's
/// character; empty for the other sizes. A control character is the "?"
/// that `byte_source` draws for it. MS Sans Serif's 8-point size has only
/// the characters of the other code pages from there that `sans8` has no
/// glyph for, or a wider one than Windows' font.
fn outline_rows(r: &Raster, page: CodePage) -> Vec<Option<Vec<u64>>> {
    // The regular fonts among the bundled ones, always these: the sizes
    // look the same on every machine.
    let serif = r.face == SERIF_FACE;
    let style = match r.face {
        SANS_FACE => 0,
        SERIF_FACE => 4,
        _ => return Vec::new(),
    };
    let Some(o) = outlines::liberation(style) else {
        return Vec::new();
    };
    let chars: Vec<(u16, i32)> = (0..=255u8)
        .map(|b| {
            let c = if b < 0x20 { b'?' as u16 } else { page.char(b) };
            let w = raster_width(r, page, b, 1);
            let other = || CodePage::WESTERN.byte(c).is_none() || r.page != 1252;
            let drawn = !is_sans8(r) || other() && sans8_rows(c, w - 1).is_none();
            // No outline is a zero's.
            (if drawn { c } else { 0 }, w)
        })
        .collect();
    sans::glyphs(&o.ttf, serif, r.height, r.ascent, &chars)
}

/// `rows`, a word each, drawn `x_scale` times wider and `y_scale` times
/// higher, and then with `bold` each pixel ORed with the one to its left:
/// the rows of a glyph `width` columns wide, and the words in each.
fn stretched(
    rows: &[u64],
    width: i32,
    x_scale: i32,
    y_scale: usize,
    bold: bool,
) -> (Vec<u64>, usize) {
    let stride = (width.max(1) as usize + 1).div_ceil(64);
    let mut out = Vec::with_capacity(rows.len() * y_scale * stride);
    for &row in rows {
        let mut wide = vec![0u64; stride];
        for x in (0..64).filter(|x| row >> x & 1 != 0) {
            for at in x * x_scale..(x + 1) * x_scale + bold as i32 {
                if let Some(word) = wide.get_mut(at as usize / 64) {
                    *word |= 1 << (at % 64);
                }
            }
        }
        (0..y_scale).for_each(|_| out.extend_from_slice(&wide));
    }
    (out, stride)
}

/// The glyphs of a raster size (in RASTERS): each byte's ROM glyph, its lit
/// columns squeezed or stretched to the character's width less the column
/// between characters, or the glyph `outline_rows` or `drawn_rows` gives. A
/// bold face's widths have its extra column in them; a font made bold moves
/// on a column more.
fn raster_glyphs(key: Key, i: usize) -> Glyphs {
    let page = CodePage::by_number(key.page as u32).unwrap_or(CodePage::WESTERN);
    let r = raster(i, page);
    let native_bold = FACES[r.face].weight >= 600;
    let made_bold = key.bold && !native_bold;
    let fixed = FACES[r.face].pitch_family & 3 == FIXED_PITCH;
    let mut outlined = outline_rows(r, page);
    let glyphs = (0..256usize)
        .map(|b| {
            let w = raster_width(r, page, b as u8, key.glyph_width);
            if w == 0 {
                // Windows' font has no column for it.
                return Glyph {
                    rows: vec![0; key.cell as usize],
                    stride: 1,
                    advance: made_bold as i32,
                    offset: 0,
                };
            }
            if let Some(rows) = outlined.get_mut(b).and_then(Option::take) {
                let y_scale = (key.cell / r.height).max(1) as usize;
                let x_scale = key.glyph_width.max(1);
                let (rows, stride) = stretched(&rows, w, x_scale, y_scale, made_bold);
                return Glyph {
                    rows,
                    stride,
                    advance: w + made_bold as i32,
                    offset: 0,
                };
            }
            if let Some(rows) = drawn_rows(&key, r, page, b as u8, w) {
                return Glyph {
                    rows,
                    stride: 1,
                    advance: w + made_bold as i32,
                    offset: 0,
                };
            }
            if fixed {
                // The ROM's own cell, so that an "i" keeps its shape.
                let mut rows = rom_rows(&key, byte_source(page, b as u8), w.min(60));
                if made_bold {
                    rows.iter_mut().for_each(|row| *row |= *row << 1);
                }
                return Glyph {
                    rows,
                    stride: 1,
                    advance: w + made_bold as i32,
                    offset: 0,
                };
            }
            let body = w - 1 - native_bold as i32;
            Glyph {
                rows: fitted_rows(&key, byte_source(page, b as u8), body),
                stride: 1,
                advance: w + made_bold as i32,
                offset: 0,
            }
        })
        .collect();
    Glyphs {
        glyphs,
        outlined: false,
    }
}

/// The ROM glyph `src` at the key's cell height, its lit columns
/// squeezed or stretched to `body` columns, and made bold as the key
/// says: each pixel ORed with the one to its left.
fn fitted_rows(key: &Key, src: Src, body: i32) -> Vec<u64> {
    let mut rows = rom_rows(key, src, 8);
    let all = rows.iter().fold(0u64, |a, &r| a | r);
    if all == 0 {
        return rows;
    }
    let left = all.trailing_zeros() as i32;
    let lit = 64 - all.leading_zeros() as i32 - left;
    // A row holds 64 columns: past 60, as for the other faces, the glyph
    // keeps its advance but no wider.
    let body = body.clamp(1, 60);
    for bits in &mut rows {
        let mut out = 0u64;
        for tx in 0..body {
            // The source columns this one covers, at least one.
            let from = left + tx * lit / body;
            let to = (left + (tx + 1) * lit / body).max(from + 1);
            if *bits >> from & ((1 << (to - from)) - 1) != 0 {
                out |= 1 << tx;
            }
        }
        if key.bold {
            out |= out << 1;
        }
        *bits = out;
    }
    rows
}

/// The character of the byte `b` of the code page `page` in a TrueType
/// font, as Windows 98's tables of the code pages have it, `None` for
/// one drawn with the font's missing glyph. Those tables are older than
/// the code pages: they lack the control characters, Z and z with caron
/// in 1252, the horizontal bar in 1253 and seven of 1257's accents; and
/// some bytes 1250 and 1253 leave undefined have 1252's characters
/// there. A byte no table has is a character the font has no width for,
/// which `truetype::advance` draws with the missing glyph too.
fn truetype_char(page: CodePage, b: u8) -> Option<u16> {
    let (lacks, western) = match page.number() {
        1252 => (matches!(b, 0x8E | 0x9E), false),
        1250 => (false, matches!(b, 0x83 | 0x88 | 0x98)),
        1253 => (
            b == 0xAF,
            matches!(b, 0x88 | 0x8A | 0x8C | 0x98 | 0x9A | 0x9C | 0x9F | 0xAA),
        ),
        1257 => (
            matches!(b, 0x8D | 0x8E | 0x8F | 0x9D | 0x9E | 0xB4 | 0xFF),
            false,
        ),
        _ => (false, false),
    };
    let page = if western { CodePage::WESTERN } else { page };
    (b >= 0x20 && b != 0x7F && !lacks).then(|| page.char(b))
}

/// The glyphs of a TrueType font of the size `s`: each byte's character
/// drawn from the outlines `outline` (`outlines::of`), hinted, and moving
/// on by the width Windows 98 gives it. A size lower than 4 rows, one
/// with a glyph wider than the rasterizer draws (`ttf::Drawn::clipped`),
/// or one without outlines, has the ROM glyphs fitted to those widths
/// instead, in the key's cell, less a column between characters.
fn truetype_glyphs(key: Key, s: &truetype::Size, outline: Option<&Ttf>) -> Glyphs {
    let page = CodePage::by_number(key.page as u32).unwrap_or(CodePage::WESTERN);
    let advances: Vec<i32> = (0..=255u8)
        .map(|b| truetype::advance(s, truetype_char(page, b)))
        .collect();
    if s.height >= 4
        && let Some(t) = outline
        && let Some(drawn) = outline_glyphs(t, s, page)
    {
        let glyphs = drawn
            .into_iter()
            .zip(advances)
            .map(|(d, advance)| Glyph {
                rows: d.rows,
                stride: d.stride,
                advance,
                offset: d.offset,
            })
            .collect();
        return Glyphs {
            glyphs,
            outlined: true,
        };
    }
    let glyphs = (0..=255u8)
        .zip(advances)
        .map(|(b, w)| {
            let body = w - 1 - key.bold as i32;
            Glyph {
                rows: fitted_rows(&key, byte_source(page, b), body),
                stride: 1,
                advance: w,
                offset: 0,
            }
        })
        .collect();
    Glyphs {
        glyphs,
        outlined: false,
    }
}

/// The glyphs of the bytes of the Japanese face `face` at the size `s`:
/// ASCII drawn from the outlines `outline`, those of a Latin face like it,
/// set in the middle of the Japanese face's advances, and the half-width
/// katakana by `cjk_glyph` where text has them. As in MS Gothic, 5Ch is a
/// yen sign and 7Eh an overline. A size too small for the outlines has the
/// ROM glyphs fitted to the advances, as `truetype_glyphs`.
fn japanese_glyphs(key: Key, face: usize, s: &japanese::Size, outline: Option<&Ttf>) -> Glyphs {
    let page = CodePage::by_number(key.page as u32).unwrap_or(CodePage::WESTERN);
    let bold = key.bold as i32;
    let advance = |b: u8| {
        let c = if page.is_lead(b) { 0 } else { page.char(b) };
        japanese::advance(face, c, s.x_ppem) + bold
    };
    let char = |b: u8| match b {
        0x5C => Some(0xA5),
        0x7E => Some(0xAF),
        0x20..0x7F => Some(b as u32),
        _ => None,
    };
    let m = ttf::Metrics {
        key: ttf::SizeKey {
            ppem: s.ppem,
            x_ppem: japanese::latin_ppem(face, s.x_ppem),
            bold: key.bold,
        },
        height: s.height,
        ascent: s.ascent,
        internal: s.height - s.ppem,
        external: 0,
        average: 0,
        max: 0,
    };
    let drawn = outline
        .filter(|_| s.height >= 4)
        .map(|t| t.draw_condensed(&m, char, |b| advance(b) - bold));
    if let Some(drawn) = drawn.filter(|d| !d.iter().any(|d| d.clipped)) {
        let glyphs = (0..=255u8)
            .zip(drawn)
            .map(|(b, d)| Glyph {
                rows: d.rows,
                stride: d.stride,
                advance: advance(b),
                offset: d.offset,
            })
            .collect();
        return Glyphs {
            glyphs,
            outlined: false,
        };
    }
    let glyphs = (0..=255u8)
        .map(|b| Glyph {
            rows: fitted_rows(&key, byte_source(page, b), advance(b) - 1 - bold),
            stride: 1,
            advance: advance(b),
            offset: 0,
        })
        .collect();
    Glyphs {
        glyphs,
        outlined: false,
    }
}

/// The bytes of the code page `page` drawn from the outlines `t` at the
/// size `s`, if none of them is wider than the rasterizer draws: one that
/// is would lose its right side.
fn outline_glyphs(t: &Ttf, s: &truetype::Size, page: CodePage) -> Option<Vec<ttf::Drawn>> {
    let m = ttf::Metrics {
        // The bold and italic fonts are their own files: nothing is
        // made bold.
        key: ttf::SizeKey {
            ppem: s.ppem,
            x_ppem: s.x_ppem,
            bold: false,
        },
        height: s.height,
        ascent: s.ascent,
        internal: s.internal,
        external: s.external,
        average: s.average,
        max: s.max,
    };
    let drawn = t.draw(&m, |b| truetype_char(page, b).map(u32::from));
    (!drawn.iter().any(|d| d.clipped)).then_some(drawn)
}

/// The glyphs of the key `key`, a TrueType font's drawn from `outline`.
fn make_glyphs(key: Key, outline: Option<&Ttf>) -> Glyphs {
    match key.widths {
        Widths::Raster(i) => return raster_glyphs(key, i),
        Widths::TrueType(style, ppem, x_ppem, _) => {
            return truetype_glyphs(key, &truetype::at(style, ppem, x_ppem), outline);
        }
        Widths::Japanese(face, ppem, x_ppem, _) => {
            return japanese_glyphs(key, face, &japanese::at(ppem, x_ppem), outline);
        }
        Widths::Rom => {}
    }
    let page = CodePage::by_number(key.page as u32).unwrap_or(CodePage::WESTERN);
    let gw = key.glyph_width.clamp(1, 60);
    let mut glyphs = Vec::with_capacity(256);
    for b in 0..=255 {
        let mut rows = rom_rows(&key, byte_source(page, b), gw);
        if key.bold {
            for bits in &mut rows {
                *bits |= *bits << 1;
            }
        }
        let all = rows.iter().fold(0u64, |a, &r| a | r);
        let width = gw + key.bold as i32;
        let (advance, offset) = if key.fixed {
            (width, 0)
        } else if all == 0 {
            // A space: about half the glyph width.
            ((gw * 3 + 4) / 8 + 1, 0)
        } else {
            let left = all.trailing_zeros() as i32;
            let right = 63 - all.leading_zeros() as i32;
            (right - left + 1 + (gw / 8).max(1), -left)
        };
        glyphs.push(Glyph {
            rows,
            stride: 1,
            advance,
            offset,
        });
    }
    Glyphs {
        glyphs,
        outlined: false,
    }
}

/// The glyphs of the key `key`, kept for the next font of the same key.
/// The key of a TrueType font names its outlines (`Widths::TrueType`),
/// which are `outline`.
fn glyphs_of(key: Key, outline: Option<&Ttf>) -> Rc<Glyphs> {
    CACHE.with(|c| {
        let mut cache = c.borrow_mut();
        cache.clock += 1;
        let now = cache.clock;
        if let Some((g, used)) = cache.sizes.get_mut(&key) {
            *used = now;
            return g.clone();
        }
        let made = Rc::new(make_glyphs(key, outline));
        cache.bytes += made.bytes();
        cache.sizes.insert(key, (made.clone(), now));
        // Large TrueType sizes take megabytes each: past CACHE_BYTES,
        // the sizes used longest ago go, down to the budget.
        while cache.bytes > CACHE_BYTES && cache.sizes.len() > 1 {
            let Some(&old) = cache
                .sizes
                .iter()
                .filter(|(k, _)| **k != key)
                .min_by_key(|(_, (_, used))| *used)
                .map(|(k, _)| k)
            else {
                break;
            };
            if let Some((g, _)) = cache.sizes.remove(&old) {
                cache.bytes -= g.bytes();
            }
        }
        made
    })
}

/// The glyphs made, each with when it was last asked for.
#[derive(Default)]
struct Cache {
    sizes: HashMap<Key, (Rc<Glyphs>, u64)>,
    /// The bytes of all of `sizes`' glyphs.
    bytes: usize,
    clock: u64,
}

/// How many bytes of glyphs the cache keeps before it lets go of those
/// used longest ago.
const CACHE_BYTES: usize = 64 << 20;

impl Glyphs {
    /// The bytes its glyphs' bits take.
    fn bytes(&self) -> usize {
        self.glyphs.iter().map(|g| 8 * g.rows.len()).sum()
    }
}

/// A font as GDI realizes it on the screen.
#[derive(Clone)]
pub struct Realized {
    pub face: Cow<'static, str>,
    pub height: i32,
    pub ascent: i32,
    pub descent: i32,
    pub internal_leading: i32,
    pub external_leading: i32,
    pub weight: i32,
    pub italic: bool,
    /// The glyphs are leaned right as they are drawn: an italic font made
    /// from an upright one.
    lean: bool,
    /// A TrueType font on Windows 98: an added file's, or Arial, Times
    /// New Roman or Courier New. TEXTMETRIC's tmPitchAndFamily has
    /// TMPF_VECTOR and TMPF_TRUETYPE, and GetCharABCWidthsA gives its
    /// spacing.
    truetype_face: bool,
    /// The em of a TrueType face's font in its design units, 0 for a
    /// raster font: OUTLINETEXTMETRIC's otmEMSquare.
    em: i32,
    /// The face of `japanese::FACES` it is, and its pixels to the em
    /// across.
    japanese: Option<(usize, i32)>,
    pub underline: bool,
    pub strike: bool,
    pub charset: u8,
    pub pitch_family: u8,
    /// The code page of the font's bytes, its character set's.
    pub page: CodePage,
    /// The face's character sets as a FONTSIGNATURE's code page bits.
    csb: u32,
    average: i32,
    /// tmMaxCharWidth.
    max: i32,
    /// TEXTMETRIC's first, last, default and break characters.
    chars: [u8; 4],
    glyphs: Rc<Glyphs>,
    /// The TrueType file that GetFontData gives and whose `kern` table
    /// GetKerningPairsA reads, and the size across its pairs are scaled
    /// to; None for a raster font.
    kern: Option<(KernFont, i32)>,
}

/// The file of a TrueType font: the outlines of
/// Arial, Times New Roman or Courier New (`outlines::of`), or a file a
/// program added.
#[derive(Clone)]
enum KernFont {
    Outline(Rc<Outline>),
    File(Rc<Ttf>),
}

impl KernFont {
    fn ttf(&self) -> &Ttf {
        match self {
            KernFont::Outline(o) => &o.ttf,
            KernFont::File(t) => t,
        }
    }

    /// The table with the tag `tag` (GetFontData's) of the font's file,
    /// or the whole file for 0, and how long GetFontData says it is. None
    /// if it has no such table.
    ///
    /// Of a collection, 0 gives what the file has from the font's table
    /// directory on, said to be as long as the whole file, and `ttcf` the
    /// file from its start (MSGOTHIC.TTC on the Japanese Windows 98 SE,
    /// fixtures/probe-rasterizer-caps).
    fn table(&self, tag: u32) -> Option<(&[u8], usize)> {
        let (data, index): (&[u8], u32) = match self {
            KernFont::Outline(o) => (outlines::file(o), o.ttf.index),
            KernFont::File(t) => (&t.data, t.index),
        };
        let start = ttf::collection_font(data, index);
        let table = match (tag.to_le_bytes(), start) {
            ([0, 0, 0, 0], None) => data,
            ([0, 0, 0, 0], Some(start)) => return Some((data.get(start..)?, data.len())),
            ([b't', b't', b'c', b'f'], Some(_)) => data,
            (tag, _) => ttf::table(data, index, tag)?,
        };
        Some((table, table.len()))
    }
}

impl Realized {
    /// tmOverhang: the column that making a Japanese face bold adds, which
    /// a text's extent has once more (fixtures/probe-japanese-faces). 0
    /// for the other faces.
    fn overhang(&self) -> i32 {
        (self.japanese.is_some() && self.weight >= 600) as i32
    }

    /// The glyph of the byte `b` of the font's character set.
    fn glyph(&self, b: u8) -> &Glyph {
        &self.glyphs.glyphs[b as usize]
    }

    /// How far the byte `b` moves on, in device units.
    pub fn advance(&self, b: u8) -> i32 {
        self.glyph(b).advance
    }

    pub fn average_width(&self) -> i32 {
        self.average
    }

    pub fn max_width(&self) -> i32 {
        self.max
    }
}

/// The widest of the glyphs' advances, a raster font's tmMaxCharWidth.
fn widest(glyphs: &Glyphs) -> i32 {
    glyphs.glyphs[0x20..]
        .iter()
        .map(|g| g.advance)
        .max()
        .unwrap_or(0)
}

/// The outlines a TrueType face's font (`truetype::style`) is drawn
/// with, looked for as it is first asked for (`outlines::of`).
type OutlineOf<'a> = dyn FnMut(usize) -> Option<Rc<Outline>> + 'a;

/// Realize the logical font `log` for heights in device units, under the
/// system locale `sys`, drawing Arial, Times New Roman and Courier New
/// from the Liberation fonts.
#[cfg(test)]
fn realize(log: &Log, sys: &System, device_height: i32, device_width: i32) -> Realized {
    realize_with(log, sys, device_height, device_width, &mut outlines::liberation)
}

/// Realize the logical font `log` for heights in device units, under the
/// system locale `sys`, drawing Arial, Times New Roman and Courier New
/// from the outlines `outline` gives.
fn realize_with(
    log: &Log,
    sys: &System,
    device_height: i32,
    device_width: i32,
    outline: &mut OutlineOf,
) -> Realized {
    // Arial Bold is Arial's bold style, whatever the weight, where it is
    // Arial.
    let bold;
    let arial_bold = log.face.eq_ignore_ascii_case("Arial Bold")
        && log.charset != ANSI_CHARSET
        && !(log.charset == nls::SHIFTJIS_CHARSET && sys.japanese());
    let log = if arial_bold && log.weight < 600 {
        bold = Log { weight: 700, ..log.clone() };
        &bold
    } else {
        log
    };
    // The sizes that raster fonts come in are in pixels, and the mapper
    // compares them with the height in device units (lfHeight in the
    // Platform SDK's LOGFONT).
    let in_pixels = Log {
        height: device_height,
        // A font without a width has none in a stretched metafile either
        // (`realized_of`): that one keeps its face.
        width: if log.width == 0 { 0 } else { device_width },
        ..log.clone()
    };
    let (fi, charset) = choose(&in_pixels, sys);
    let face = &FACES[fi];
    let page = sys.code_page(charset);
    if let Some(family) = face.truetype {
        let f = (fi, charset, family);
        return realize_truetype(log, sys, f, device_height, device_width, outline);
    }
    if let Sets::Japanese(i) = face.charset {
        return realize_japanese(log, sys, i, (device_height, device_width));
    }
    let (cell, internal) = match device_height {
        0 => (face.cell, (face.cell + 3) / 6),
        h if h < 0 => {
            let em = -h;
            let lead = ((em + 3) / 6).max(1);
            (em + lead, lead)
        }
        h => (h, (h + 3) / 6),
    };
    let mut cell = cell.clamp(4, 128);
    let mut internal = internal.min(cell - 1);
    // A face Windows has as raster fonts gets the metrics and widths of
    // one of its sizes, stretched as Windows stretches them: by whole
    // numbers, higher as `raster_of` says, and wider by as many times its
    // average width as the width asked for holds, or with no width asked
    // for as many times as higher. MS Serif, Small Fonts, Courier and
    // Fixedsys are at most 5 times wider, and a width asked for only draws a
    // size that isn't enlarged twice as wide, or Courier's larger two up to
    // 5 times (fixtures/probe-raster-widths). An enlarged Courier or Fixedsys
    // is once, twice or 5 times as wide then, and Fixedsys as many times as
    // high as fit into the height
    // (fixtures/probe-japanese-faces/unknown.c).
    let raster_height = match device_height {
        h if fi == FIXEDSYS_FACE && device_width > 0 && h > 0 => {
            let one = match charset {
                nls::SHIFTJIS_CHARSET => FIXEDSYS_JAPANESE,
                nls::RUSSIAN_CHARSET => 16,
                _ => 15,
            };
            (h / one).max(1) * one
        }
        h => h,
    };
    let size = raster_of(fi, charset, page, raster_height);
    let mut ascent = None;
    let mut x_scale = 1;
    if let Some((i, y_scale)) = size {
        let r = raster(i, page);
        (cell, internal) = (r.height * y_scale, r.internal * y_scale);
        ascent = Some(r.ascent * y_scale);
        let logged = matches!(fi, SERIF_FACE | SMALL_FACE | COURIER_FACE | FIXEDSYS_FACE);
        let twice = match fi {
            COURIER_FACE | FIXEDSYS_FACE => {
                2 * device_width >= 3 * r.average + (y_scale == 1) as i32
            }
            _ => 3 * device_width >= 5 * r.average,
        };
        let by_width = matches!(fi, COURIER_FACE | FIXEDSYS_FACE) && device_width > 0;
        x_scale = if by_width && y_scale > 1 {
            match device_width {
                _ if !twice => 1,
                w if w >= 5 * r.average => 5,
                _ => 2,
            }
        } else if logged && y_scale == 1 && twice {
            match (fi, r.height) {
                (COURIER_FACE, 16) => (device_width / r.average).clamp(2, 5),
                (COURIER_FACE, 20) => ((device_width + 1) / r.average).clamp(2, 5),
                _ => 2,
            }
        } else if logged {
            y_scale.min(5)
        } else if device_width > 0 {
            (device_width / r.average).clamp(1, 8)
        } else {
            y_scale
        };
    }
    let base: u8 = if cell <= 9 {
        8
    } else if cell <= 14 {
        14
    } else {
        16
    };
    let glyph_width = if device_width > 0 {
        (device_width * 8 / 7).max(1)
    } else {
        ((8 * cell + base as i32 / 2) / base as i32).max(1)
    };
    let weight = if log.weight == 0 {
        face.weight
    } else {
        log.weight
    };
    let fixed = face.pitch_family & 3 == FIXED_PITCH;
    let key = Key {
        page: page.number() as u16,
        base,
        cell,
        // For the raster faces, how many times wider they are drawn.
        glyph_width: if size.is_some() { x_scale } else { glyph_width },
        bold: weight >= 600,
        fixed,
        widths: size.map_or(Widths::Rom, |(i, _)| Widths::Raster(i)),
    };
    let glyphs = glyphs_of(key, None);
    let (average, max) = match size {
        Some((i, _)) => {
            let r = raster(i, page);
            let wider = i32::from(key.bold && face.weight < 600);
            let max = r.max.map(|m| m * x_scale + wider);
            (
                r.average * x_scale + wider,
                max.unwrap_or_else(|| widest(&glyphs)),
            )
        }
        None => (glyphs.glyphs[b'x' as usize].advance, widest(&glyphs)),
    };
    let descent = match ascent {
        Some(a) => cell - a,
        None => ((cell * 4 + 8) / 16).max(1),
    };
    let own = size
        .map(|(i, _)| raster(i, page))
        .filter(|r| r.page != CodePage::WESTERN.number());
    let default = own.map_or(0x80, |r| r.default);
    let chars = if charset == OEM_CHARSET {
        [1, 0xFF, 0xFE, 0x20]
    } else {
        [0x20, 0xFF, default, 0x20]
    };
    Realized {
        face: Cow::Borrowed(face.name),
        height: cell,
        ascent: cell - descent,
        descent,
        internal_leading: internal,
        external_leading: 0,
        weight,
        italic: log.italic,
        lean: log.italic,
        truetype_face: false,
        em: 0,
        japanese: None,
        underline: log.underline,
        strike: log.strike,
        charset,
        pitch_family: face.pitch_family,
        page,
        csb: csb_of(sys, fi),
        average,
        max,
        chars,
        glyphs,
        kern: None,
    }
}

/// The face `fi`'s character sets as a FONTSIGNATURE's code page bits.
fn csb_of(sys: &System, fi: usize) -> u32 {
    sys.sets(fi)
        .iter()
        .filter_map(|&c| nls::charset(c))
        .fold(0, |a, c| a | c.csb)
}

/// Realize the logical font `log` as the TrueType face `fi` (of the
/// `truetype` family `family`) in the character set `charset`: with
/// Windows 98's metrics and widths for the size, of its bold font from
/// weight 600 up and of its italic one when italic, drawn from the
/// outlines `outline` gives for that font.
fn realize_truetype(
    log: &Log,
    sys: &System,
    (fi, charset, family): (usize, u8, usize),
    device_height: i32,
    device_width: i32,
    outline: &mut OutlineOf,
) -> Realized {
    let face = &FACES[fi];
    let page = sys.code_page(charset);
    let weight = if log.weight == 0 {
        face.weight
    } else {
        log.weight
    };
    let bold = weight >= 600;
    let size = truetype::size(
        truetype::style(family, bold, log.italic),
        device_height,
        device_width,
    );
    // The ROM glyphs are drawn over the cell, of which the 16-row ones
    // fill the most. A cell as high as the size lets the outlines draw
    // every size the rasterizer takes: no face is twice its em high.
    let cell = size.height.clamp(4, 2 * ttf::MOST_PPEM);
    let base = if cell <= 9 {
        8
    } else if cell <= 14 {
        14
    } else {
        16
    };
    let key = Key {
        page: page.number() as u16,
        base,
        cell,
        glyph_width: 0,
        bold,
        fixed: face.pitch_family & 3 == FIXED_PITCH,
        widths: Widths::Rom,
    };
    let outline = outline(size.style);
    let key = Key {
        widths: Widths::TrueType(
            size.style,
            size.ppem,
            size.x_ppem,
            outline.as_ref().map_or(0, |o| o.id),
        ),
        ..key
    };
    let glyphs = glyphs_of(key, outline.as_ref().map(|o| &o.ttf));
    let kern = outline.map(|o| (KernFont::Outline(o), size.x_ppem));
    Realized {
        face: Cow::Borrowed(face.name),
        height: size.height,
        ascent: size.ascent,
        descent: size.height - size.ascent,
        internal_leading: size.internal,
        external_leading: size.external,
        weight,
        italic: log.italic,
        // The italic fonts' outlines lean already; the ROM glyphs don't.
        lean: log.italic && !glyphs.outlined,
        truetype_face: true,
        em: truetype::units_per_em(size.style),
        japanese: None,
        underline: log.underline,
        strike: log.strike,
        charset,
        pitch_family: face.pitch_family,
        page,
        csb: csb_of(sys, fi),
        average: size.average,
        max: size.max,
        // Windows 98's TrueType fonts start at 1Fh, which is their
        // default character too.
        chars: [0x1F, 0xFF, 0x1F, 0x20],
        glyphs,
        kern,
    }
}

/// Realize the logical font `log` as the face `i` of `japanese::FACES`,
/// `(height, width)` device units as `realize_with` takes them. It has one
/// font, which is made bold (a column wider) and leaned as asked.
fn realize_japanese(
    log: &Log,
    sys: &System,
    i: usize,
    (height, width): (i32, i32),
) -> Realized {
    let face = &japanese::FACES[i];
    let s = japanese::size(i, height, width);
    let weight = if log.weight == 0 { 400 } else { log.weight };
    let bold = weight >= 600;
    let page = sys.code_page(nls::SHIFTJIS_CHARSET);
    // Liberation's on every machine: the thin strokes of a real Courier New
    // don't bear the narrowing, and the "0" lost its corners there.
    let latin = outlines::liberation(face.latin);
    let id = latin.as_ref().map_or(0, |o| o.id);
    let key = Key {
        page: page.number() as u16,
        base: match s.height {
            ..=9 => 8,
            10..=14 => 14,
            _ => 16,
        },
        cell: s.height.clamp(4, 2 * ttf::MOST_PPEM),
        glyph_width: 0,
        bold,
        fixed: !face.proportional(),
        widths: Widths::Japanese(i, s.ppem, s.x_ppem, id),
    };
    let glyphs = glyphs_of(key, latin.as_ref().map(|o| &o.ttf));
    Realized {
        face: Cow::Borrowed(face.name),
        height: s.height,
        ascent: s.ascent,
        descent: s.height - s.ascent,
        internal_leading: s.height - s.ppem,
        external_leading: 0,
        weight,
        italic: log.italic,
        lean: log.italic,
        truetype_face: true,
        em: japanese::EM,
        japanese: Some((i, s.x_ppem)),
        underline: log.underline,
        strike: log.strike,
        charset: nls::SHIFTJIS_CHARSET,
        pitch_family: face.pitch_family,
        page,
        csb: nls::charset(nls::SHIFTJIS_CHARSET).map_or(0, |c| c.csb),
        average: s.average + bold as i32,
        max: s.max + bold as i32,
        // As Windows 98's other TrueType fonts (`realize_truetype`).
        chars: [0x1F, 0xFF, 0x1F, 0x20],
        glyphs,
        kern: None,
    }
}

/// The fonts of the files AddFontResourceA added, those of a file added
/// more than once once: Windows loads such a file once and counts the
/// times it was added, which RemoveFontResourceA counts down.
fn added_fonts(files: &[AddedFile]) -> impl Iterator<Item = &Rc<Fnt>> {
    files
        .iter()
        .enumerate()
        .filter(|&(i, file)| {
            !files[..i]
                .iter()
                .any(|f| f.name.eq_ignore_ascii_case(&file.name))
        })
        .flat_map(|(_, file)| file.fonts.iter())
}

/// The sizes of the face a logical font names among the fonts
/// AddFontResourceA added, in the character set it asks for.
fn file_sizes(cpu: &mut Cpu, log: &Log) -> Vec<Rc<Fnt>> {
    if log.face.is_empty() {
        return Vec::new();
    }
    added_fonts(&gdi(cpu).font_files)
        .filter(|f| f.face.eq_ignore_ascii_case(&log.face))
        .filter(|f| log.charset == DEFAULT_CHARSET || log.charset == f.charset)
        .cloned()
        .collect()
}

/// Realize the logical font `log` as one of `sizes`, the sizes of a face
/// a file added, picked and stretched as Windows does its own raster
/// fonts (`raster_of`). A font asked for bold of a face that isn't is
/// made bold, a column wider.
fn realize_file(
    log: &Log,
    sys: &System,
    sizes: &[Rc<Fnt>],
    device_height: i32,
    device_width: i32,
) -> Option<Realized> {
    let heights: Vec<(i32, i32)> = sizes.iter().map(|f| (f.height, f.internal)).collect();
    let (picked, y_scale) = match device_height {
        0 => (0, 1),
        h => size_of(&heights, h)?,
    };
    // Of the fonts as high as the one picked, the one nearest the weight
    // asked for, then upright or italic as asked: Windows' mapper weighs
    // the height first, then the weight, then the slant.
    let weight = if log.weight == 0 { 400 } else { log.weight };
    let i = (0..sizes.len())
        .filter(|&j| heights.get(j) == heights.get(picked))
        .min_by_key(|&j| {
            (
                (sizes[j].weight - weight).abs(),
                sizes[j].italic != log.italic,
            )
        })?;
    let f = sizes.get(i)?;
    let x_scale = if device_width > 0 {
        (device_width / f.average.max(1)).clamp(1, 8)
    } else {
        y_scale
    };
    let made_bold = log.weight >= 600 && f.weight < 600;
    let glyphs = file_glyphs(f, x_scale, y_scale, made_bold);
    let height = f.height * y_scale;
    let ascent = f.ascent * y_scale;
    Some(Realized {
        face: Cow::Owned(f.face.clone()),
        height,
        ascent,
        descent: height - ascent,
        internal_leading: f.internal * y_scale,
        external_leading: f.external * y_scale,
        weight: if made_bold { 700 } else { f.weight },
        italic: log.italic,
        lean: log.italic,
        truetype_face: false,
        em: 0,
        japanese: None,
        underline: log.underline || f.underline,
        strike: log.strike || f.strike,
        charset: f.charset,
        pitch_family: file_pitch(f),
        page: sys.code_page(f.charset),
        csb: nls::charset(f.charset).map_or(0, |c| c.csb),
        average: f.average * x_scale + made_bold as i32,
        max: widest(&glyphs),
        chars: [f.first, f.last, f.default, f.break_char],
        glyphs,
        kern: None,
    })
}

/// lfPitchAndFamily of the file's font `f`: bit 0 of its dfPitchAndFamily
/// says that the pitch is variable, where a LOGFONT has FIXED_PITCH.
fn file_pitch(f: &Fnt) -> u8 {
    let pitch = if f.pitch_family & 1 != 0 {
        VARIABLE_PITCH
    } else {
        FIXED_PITCH
    };
    f.pitch_family & FF_FAMILY | pitch
}

/// The glyphs of the file's font `f` drawn `x_scale` times wider and
/// `y_scale` times higher, and made bold: each pixel ORed with the one to
/// its left, moving on a column more.
fn file_glyphs(f: &Fnt, x_scale: i32, y_scale: i32, bold: bool) -> Rc<Glyphs> {
    let make = || {
        let glyphs = (0..=255u8)
            .map(|b| {
                let g = f.glyph(b);
                let rows = g
                    .rows
                    .iter()
                    .flat_map(|&row| {
                        let mut out = 0u64;
                        for x in (0..64).filter(|x| row >> x & 1 != 0) {
                            for k in 0..x_scale {
                                if let Some(bit) = 1u64.checked_shl((x * x_scale + k) as u32) {
                                    out |= bit;
                                }
                            }
                        }
                        if bold {
                            out |= out << 1;
                        }
                        std::iter::repeat_n(out, y_scale as usize)
                    })
                    .collect();
                Glyph {
                    rows,
                    stride: 1,
                    advance: g.width * x_scale + bold as i32,
                    offset: 0,
                }
            })
            .collect();
        Rc::new(Glyphs {
            glyphs,
            outlined: false,
        })
    };
    f.drawn
        .borrow_mut()
        .entry((x_scale, y_scale, bold))
        .or_insert_with(make)
        .clone()
}

/// The TrueType font of a file AddFontResourceA added whose family the
/// logical font `log` names, and the character set it is realized in:
/// SYMBOL_CHARSET for a symbol font, whatever was asked for, else the
/// one asked for where the font's code page bits have it (or the system
/// locale's for DEFAULT_CHARSET), else the first the font has. Of the
/// family's fonts, the one nearest the weight asked for, then upright or
/// italic as asked, as Windows' mapper weighs them.
fn added_truetype(files: &[AddedFile], log: &Log, sys: &System) -> Option<(Rc<Ttf>, u8)> {
    if log.face.is_empty() {
        return None;
    }
    let weight = if log.weight == 0 { 400 } else { log.weight };
    let t = added_fonts_truetype(files)
        .filter(|t| t.face.eq_ignore_ascii_case(&log.face))
        .min_by_key(|t| ((t.weight - weight).abs(), t.italic != log.italic))?
        .clone();
    let charset = truetype_charset(&t, log.charset, sys);
    Some((t, charset))
}

/// The character sets of the TrueType font `t`: SYMBOL_CHARSET alone
/// for a symbol font, else those its code page bits have, in the order
/// of `nls::CHARSETS` (ANSI_CHARSET first), and ANSI_CHARSET for a font
/// whose bits have none GDI knows.
fn truetype_charsets(t: &Ttf) -> Vec<u8> {
    if t.symbol {
        return vec![SYMBOL_CHARSET];
    }
    let sets: Vec<u8> = nls::CHARSETS
        .iter()
        .filter(|c| t.code_pages & c.csb != 0)
        .map(|c| c.charset)
        .collect();
    if sets.is_empty() {
        vec![ANSI_CHARSET]
    } else {
        sets
    }
}

/// The character set the TrueType font `t` is realized in for a logical
/// font asking for `asked`: the one asked for (the system locale's for
/// DEFAULT_CHARSET) where the font has it, else its first.
fn truetype_charset(t: &Ttf, asked: u8, sys: &System) -> u8 {
    let sets = truetype_charsets(t);
    let want = if asked == DEFAULT_CHARSET {
        sys.charset
    } else {
        asked
    };
    if sets.contains(&want) { want } else { sets[0] }
}

/// The TrueType fonts of the files added, those of a file added more
/// than once once (`added_fonts`).
fn added_fonts_truetype(files: &[AddedFile]) -> impl Iterator<Item = &Rc<Ttf>> {
    files
        .iter()
        .enumerate()
        .filter(|&(i, file)| {
            !files[..i]
                .iter()
                .any(|f| f.name.eq_ignore_ascii_case(&file.name))
        })
        .flat_map(|(_, file)| file.truetype.iter())
}

/// Realize the logical font `log` as the TrueType font of an added file
/// it names (`added_truetype`), drawn from its outlines (`ttf`). A font
/// asked for bold of a font that isn't is made bold, a column wider; one
/// asked for italic of an upright font is leaned as it is drawn.
fn realize_added_truetype(
    files: &[AddedFile],
    log: &Log,
    sys: &System,
    device_height: i32,
    device_width: i32,
) -> Option<Realized> {
    let (t, charset) = added_truetype(files, log, sys)?;
    let made_bold = log.weight >= 600 && t.weight < 600;
    let m = t.metrics(device_height, device_width, made_bold);
    let page = sys.code_page(charset);
    let glyphs = truetype_file_glyphs(&t, &m, page, charset == SYMBOL_CHARSET);
    Some(Realized {
        face: Cow::Owned(t.face.clone()),
        height: m.height,
        ascent: m.ascent,
        descent: m.height - m.ascent,
        internal_leading: m.internal,
        external_leading: m.external,
        weight: if made_bold { 700 } else { t.weight },
        italic: log.italic || t.italic,
        lean: log.italic && !t.italic,
        truetype_face: true,
        em: t.units_per_em(),
        japanese: None,
        underline: log.underline,
        strike: log.strike,
        charset,
        pitch_family: t.pitch_family,
        page,
        csb: nls::charset(charset).map_or(0, |c| c.csb),
        average: m.average,
        max: m.max,
        // As Windows 98's own TrueType fonts (`realize_truetype`).
        chars: [0x1F, 0xFF, 0x1F, 0x20],
        glyphs,
        kern: Some((KernFont::File(t.clone()), m.key.x_ppem)),
    })
}

/// The glyphs of the TrueType font `t` at the size `m` for the bytes of
/// the code page `page`, or of a symbol font's bytes with `symbol`: the
/// control characters and the bytes a code page leaves out are drawn
/// with the font's missing glyph (`truetype_char`).
fn truetype_file_glyphs(t: &Ttf, m: &ttf::Metrics, page: CodePage, symbol: bool) -> Rc<Glyphs> {
    let make = || {
        let drawn = t.draw(m, |b| {
            if symbol {
                Some(b as u32)
            } else {
                truetype_char(page, b).map(u32::from)
            }
        });
        let glyphs = drawn
            .into_iter()
            .map(|d| Glyph {
                rows: d.rows,
                stride: d.stride,
                advance: d.advance,
                offset: d.offset,
            })
            .collect();
        Rc::new(Glyphs {
            glyphs,
            outlined: false,
        })
    };
    let page = if symbol { 0 } else { page.number() as u16 };
    t.drawn
        .borrow_mut()
        .entry((m.key, page))
        .or_insert_with(make)
        .clone()
}

/// The font selected into the DC `dc`, realized.
pub fn realized_of(cpu: &mut Cpu, dc: &Dc) -> Realized {
    let log = gdi(cpu)
        .font(dc.attrs.font)
        .map(|f| f.log.clone())
        .unwrap_or_else(|| logfont(0, 0, 0, 0, 0, "System"));
    let log = Log::of(&log);
    let height = {
        let (_, y0) = dc.to_device(0, 0);
        let (_, y1) = dc.to_device(0, log.height.abs());
        (y1 - y0).abs() * log.height.signum()
    };
    let width = dc.width_to_device(log.width.abs());
    let realized = realize_sized(cpu, &log, height, width);
    // An enhanced metafile played into a rectangle of other proportions
    // stretches its text with it, also in a font of its own width
    // (fixtures/probe-enh-metafile).
    if dc.attrs.playback.is_some() && log.width == 0 {
        let (_, y0) = dc.to_device(0, 0);
        let (_, y1) = dc.to_device(0, 1000);
        let (across, down) = (dc.width_to_device(1000), (y1 - y0).abs());
        if down != 0 && (across - down).abs() > down / 100 {
            let width = (realized.average as i64 * across as i64 + down as i64 / 2) / down as i64;
            return realize_sized(cpu, &log, height, width.clamp(1, 1024) as i32);
        }
    }
    realized
}

/// The font the LOGFONTA `log` gives on a DC whose logical units are
/// its pixels (MM_TEXT), as a memory DC of the screen has them. OLE's
/// standard font object picks its font this way.
pub fn realize_log(cpu: &mut Cpu, log: &[u8]) -> Realized {
    let log = Log::of(log);
    realize_sized(cpu, &log, log.height, log.width.abs())
}

/// The font of `log` at the device height and width given.
fn realize_sized(cpu: &mut Cpu, log: &Log, height: i32, width: i32) -> Realized {
    let sys = System::of(cpu);
    let sizes = file_sizes(cpu, log);
    if let Some(f) = realize_file(log, &sys, &sizes, height, width) {
        return f;
    }
    if let Some(f) = realize_added_truetype(&gdi(cpu).font_files, log, &sys, height, width) {
        return f;
    }
    let f = realize_with(log, &sys, height, width, &mut |style| {
        outlines::of(cpu, style)
    });
    let known = face_named(&log.face).is_some_and(|(i, _)| sys.knows(i));
    if !known && !log.face.is_empty() && cpu.bus.win32.outlines.missing(&log.face) {
        let line = format!(
            "[W32] GDI: no font has the name {:?}, asked for {height} high in character set {}: \
             {} is taken",
            log.face, log.charset, f.face
        );
        cpu.bus.log_string(&line);
    }
    f
}

/// The dialog manager compares the full name, including a suffix
/// such as the " Cyr" in "Arial Cyr". A face that another is drawn for,
/// such as Tahoma, counts as there, and the other name of one, such as
/// Helvetica, doesn't.
pub(crate) fn keeps_face(cpu: &mut Cpu, log: &[u8]) -> bool {
    let asked = Log::of(log);
    let selected = realize_log(cpu, log);
    let sys = System::of(cpu);
    // As the dialogs of fixtures/probe-japanese-faces/unknown.c have it. The
    // raster font Tms Rmn needs the character set, and the English Windows
    // takes no font of symbols but Symbol for a dialog that asks for text.
    let stands_in = match stand_in(&asked.face, &sys) {
        Some((SERIF_FACE, Name::Face)) => {
            sys.japanese() || selected.face == FACES[SERIF_FACE].name
        }
        Some((_, Name::Face)) => true,
        Some((SANS_FACE, Name::NotAnsi)) => {
            sys.japanese() || asked.charset == nls::SYMBOL_CHARSET
        }
        Some((_, Name::NotAnsi | Name::Other)) | None => false,
    };
    stands_in || selected.face.eq_ignore_ascii_case(&asked.face)
}

/// A new HFONT of the LOGFONTA `log` (60 bytes), for a built-in DLL.
pub fn new_font(cpu: &mut Cpu, mut log: Vec<u8>) -> u32 {
    log.resize(60, 0);
    log[59] = 0;
    add(cpu, Kind::Font { font: Font { log } })
}

/// The font of the DC `hdc`, or None with the error set.
pub fn font_of(cpu: &mut Cpu, hdc: u32) -> Option<(Dc, Realized)> {
    let Some(dc) = gdi(cpu).dc(hdc).cloned() else {
        set_error(cpu, ERROR_INVALID_HANDLE);
        return None;
    };
    let f = realized_of(cpu, &dc);
    Some((dc, f))
}

/// A length along x from device units to the DC's logical ones.
fn to_logical_width(dc: &Dc, w: i32) -> i32 {
    let (a, _) = dc.to_logical(0, 0);
    let (b, _) = dc.to_logical(w, 0);
    (b - a).abs()
}

fn to_logical_height(dc: &Dc, h: i32) -> i32 {
    let (_, a) = dc.to_logical(0, 0);
    let (_, b) = dc.to_logical(0, h);
    (b - a).abs()
}

/// What draws a byte of a text.
#[derive(Clone)]
enum Cell {
    /// The font's glyph of the byte.
    Own,
    /// The glyph of a character of an East Asian code page that the font
    /// has none of its own for (`cjk_glyph`): of a double-byte character
    /// at its first byte, or of a single byte.
    Cjk(Rc<Glyph>),
    /// The second byte of a double-byte character, which its first byte
    /// draws and which moves on by nothing.
    Trail,
}

/// The East Asian DBCS code page used to decode non-ASCII bytes drawn in
/// `f`, or `None` when every byte uses `f`'s own single-byte glyphs.
///
/// A font whose own code page is DBCS (for example `SHIFTJIS_CHARSET` or
/// `DEFAULT_CHARSET` on a DBCS locale) always uses its own code page. Under
/// an East Asian DBCS system locale (code pages 932, 936, 949, 950),
/// `ANSI_CHARSET` fonts (such as `Arial` created with `lfCharSet = 0` by
/// InstallShield 3, #4370) also fall back to `sys_ansi` for non-ASCII bytes
/// so ASCII stays in the selected font while DBCS bytes decode and draw from
/// the East Asian fallback font (modeled on Windows 95/98 Font Association,
/// `FontAssoc\Associated Charset` `"ANSI(00)"="YES"`, Microsoft KB Q165478 /
/// Q177561). Exact East Asian Windows 98 SE edge cases (half-width katakana,
/// `TextOutW` Latin-1, other charsets, and sibling GDI calls) are unprobed
/// (#4374).
fn dbcs_page(f: &Realized, sys_ansi: CodePage) -> Option<CodePage> {
    if f.page.dbcs().is_some() {
        Some(f.page)
    } else if f.charset == ANSI_CHARSET && sys_ansi.dbcs().is_some() {
        Some(sys_ansi)
    } else {
        None
    }
}

/// What draws each byte of `text` in the font `f`. In a font of an East
/// Asian code page, or an `ANSI_CHARSET` font associated with an East Asian
/// system locale, a double-byte character is one character, drawn at its
/// first byte, as are the single bytes above 7Fh that have a glyph there;
/// the font's own glyph of its lead byte draws a double-byte character that
/// has none, as its default character. In a Japanese face that one, and a
/// pair of bytes that is no character, are an em wide, and a lead byte
/// without a trail byte is as wide as a byte without a character
/// (fixtures/probe-japanese-faces).
fn cells(cpu: &mut Cpu, f: &Realized, text: &[u8]) -> Vec<Cell> {
    let Some(page) = dbcs_page(f, nls::ansi(cpu)) else {
        return vec![Cell::Own; text.len()];
    };
    if text.iter().all(|&b| b < 0x80) {
        return vec![Cell::Own; text.len()];
    }
    let added: Vec<Rc<Ttf>> = added_fonts_truetype(&gdi(cpu).font_files)
        .cloned()
        .collect();
    let asked = outlines::Asked {
        face: &f.face,
        weight: f.weight,
        italic: f.italic,
    };
    let outline = outlines::east_asian(cpu, page.number(), &asked, &added);
    cells_with(f, page, text, outline.as_deref())
}

/// `cells`, with the DBCS code page `page` and the TrueType font `outline`
/// for its characters, or Unifont where there is none.
fn cells_with(f: &Realized, page: CodePage, text: &[u8], outline: Option<&Outline>) -> Vec<Cell> {
    if page.dbcs().is_none() {
        return vec![Cell::Own; text.len()];
    }
    let mut out = Vec::with_capacity(text.len());
    let mut i = 0;
    while i < text.len() {
        let Some((c, n)) = page.char_at(&text[i..]).filter(|_| text[i] >= 0x80) else {
            out.push(Cell::Own);
            i += 1;
            continue;
        };
        let c = match (f.japanese, page.dbcs()) {
            (Some(_), Some(d)) if n == 1 && d.is_lead(text[i]) => {
                out.push(Cell::Own);
                i += 1;
                continue;
            }
            (Some(_), Some(d)) if n == 2 && d.pair(text[i], text[i + 1]).is_none() => UNDEFINED,
            _ => c,
        };
        out.push(cjk_glyph(f, c, n == 2, outline).map_or(Cell::Own, Cell::Cjk));
        if n == 2 {
            out.push(Cell::Trail);
        }
        i += n;
    }
    out
}

/// Stands for a pair of bytes that is no character in a Japanese face,
/// which draws it as its default character, an em wide.
const UNDEFINED: u16 = 0xFFFF;

/// The katakana middle dot, code page 932's default character.
const MIDDLE_DOT: u16 = 0x30FB;

/// The glyphs `cjk_glyph` made, by their font (0 for Unifont), size,
/// character and whether they fill a double-byte character's cell.
type CjkGlyphs = HashMap<(u64, CjkSize, u16, bool), Option<Rc<Glyph>>>;

thread_local! {
    static CJK: RefCell<CjkGlyphs> = RefCell::new(HashMap::new());
}

/// The size of a font that a glyph of `cjk_glyph` fits: its em, cell
/// height and ascent, and whether it is made bold.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
struct CjkSize {
    em: i32,
    height: i32,
    ascent: i32,
    bold: bool,
    /// The Japanese face whose advances the glyph takes, and the pixels to
    /// the em across of the glyph and of the advances.
    japanese: Option<(usize, i32, i32)>,
}

/// The glyph of the character `c` of an East Asian code page in the font
/// `f`, which has none of its own for it: drawn from `outline`, the
/// TrueType font the emulated Windows has for the code page
/// (`outlines::east_asian`), else from Unifont (`cjk`), scaled to the
/// font's em and set on its baseline. A glyph of a double-byte
/// character (`full`) that is narrower than the em is centred in a cell
/// the em wide, as the East Asian fonts set their full-width forms. A
/// Japanese face has the box of a missing glyph for a character that
/// neither has.
fn cjk_glyph(f: &Realized, c: u16, full: bool, outline: Option<&Outline>) -> Option<Rc<Glyph>> {
    // A TrueType font's em is its height less its internal leading; a
    // raster font's characters fill the cell, as the East Asian
    // Windows' system fonts do, or two letters of a fixed pitch.
    let own_em = if f.em != 0 {
        f.height - f.internal_leading
    } else if f.pitch_family & 3 == FIXED_PITCH && f.height > 2 * f.average {
        2 * f.average
    } else {
        f.height
    }
    .max(1);
    let em = own_em.min(64);
    let size = CjkSize {
        em,
        height: f.height,
        ascent: f.ascent,
        bold: f.weight >= 600,
        japanese: f.japanese.map(|(i, x)| (i, (x * em / own_em).max(1), x)),
    };
    let id = outline.map_or(0, |o| o.id);
    if let Some(g) = CJK.with(|m| m.borrow().get(&(id, size, c, full)).cloned()) {
        return g;
    }
    let drawn = if c == UNDEFINED { MIDDLE_DOT } else { c };
    let g = match outline {
        Some(o) => outline_cjk(&o.ttf, size, drawn),
        None => unifont_cjk(size, drawn),
    }
    .or_else(|| {
        f.japanese?;
        let own = f.glyph(MISSING);
        Some(Glyph {
            rows: own.rows.clone(),
            stride: own.stride,
            advance: own.advance,
            offset: own.offset,
        })
    })
    .map(|mut g| {
        if let Some((face, x_ppem)) = f.japanese {
            let advance = japanese::advance(face, c, x_ppem) + size.bold as i32;
            fit_across(&mut g, advance);
        } else if full && g.advance < em {
            g.offset += (em - g.advance) / 2;
            g.advance = em;
        }
        Rc::new(g)
    });
    CJK.with(|m| m.borrow_mut().insert((id, size, c, full), g.clone()));
    g
}

/// A lead byte of code page 932, whose glyph in a Japanese face is that of
/// a character it doesn't have.
const MISSING: u8 = 0x81;

/// Give the glyph `g` the advance `advance`, its ink keeping the shares of
/// the free room it has on its left and right: a comma stays at the left
/// of a narrower cell, a kana in its middle.
fn fit_across(g: &mut Glyph, advance: i32) {
    if g.advance == advance {
        return;
    }
    let columns = || g.lit().map(|(col, _)| col);
    if let (Some(first), Some(last)) = (columns().min(), columns().max()) {
        let left = (g.offset + first).max(0);
        let right = (g.advance - g.offset - last - 1).max(0);
        let free = (advance - (last - first + 1)).max(0);
        g.offset = free * left / (left + right).max(1) - first;
    }
    g.advance = advance;
}

/// Unifont's glyph of `c` at the size `size`.
fn unifont_cjk(size: CjkSize, c: u16) -> Option<Glyph> {
    let b = cjk::bitmap(c)?;
    let (width, scaled) = match size.japanese {
        Some((_, x_ppem, _)) => {
            let width = ((x_ppem * b.width + 8) / 16).clamp(1, 64);
            (width, cjk::scaled_to(&b, width, size.em))
        }
        None => cjk::scaled(&b, size.em),
    };
    let top = size.ascent - (cjk::ASCENT * size.em + cjk::HEIGHT / 2) / cjk::HEIGHT;
    let mut rows = vec![0u64; size.height.max(0) as usize];
    for (y, &bits) in scaled.iter().enumerate() {
        let row = top + y as i32;
        if let Some(r) = usize::try_from(row).ok().and_then(|r| rows.get_mut(r)) {
            *r = if size.bold { bits | bits << 1 } else { bits };
        }
    }
    Some(Glyph {
        rows,
        stride: 1,
        advance: width + size.bold as i32,
        offset: 0,
    })
}

/// The glyph of `c` of the TrueType font `t` at the size `size`, None if
/// the font lacks it. A bold face isn't made bolder.
fn outline_cjk(t: &Ttf, size: CjkSize, c: u16) -> Option<Glyph> {
    if !t.has_char(c as u32) {
        return None;
    }
    let mut m = t.metrics(-size.em, 0, size.bold && t.weight < 600);
    if let Some((_, x_ppem, _)) = size.japanese {
        m.key.x_ppem = x_ppem.clamp(1, ttf::MOST_PPEM);
    }
    let d = t.draw_chars(&m, vec![Some(c as u32)]).pop()?;
    let shift = size.ascent - m.ascent;
    let stride = d.stride.max(1);
    let mut rows = vec![0u64; size.height.max(0) as usize * stride];
    for (y, bits) in d.rows.chunks(stride).enumerate() {
        let row = shift + y as i32;
        if let Some(r) = usize::try_from(row)
            .ok()
            .and_then(|r| rows.get_mut(r * stride..(r + 1) * stride))
        {
            r.copy_from_slice(bits);
        }
    }
    Some(Glyph {
        rows,
        stride,
        advance: d.advance,
        offset: d.offset,
    })
}

/// The device advances of `text` on the DC, whose bytes `cells` draw:
/// the glyphs' and the DC's extra space between characters and at
/// breaks.
fn advances(dc: &Dc, f: &Realized, text: &[u8], cells: &[Cell]) -> Vec<i32> {
    let extra = dc.width_to_device(dc.attrs.char_extra);
    let (mut breaks_left, mut break_extra) = (dc.attrs.break_count, dc.attrs.break_extra);
    text.iter()
        .zip(cells)
        .map(|(&b, cell)| {
            let mut a = match cell {
                Cell::Own => f.advance(b) + extra,
                Cell::Cjk(g) => g.advance + extra,
                Cell::Trail => 0,
            };
            if b == b' ' && breaks_left > 0 {
                let share = break_extra / breaks_left;
                a += share;
                break_extra -= share;
                breaks_left -= 1;
            }
            a
        })
        .collect()
}

/// The widths of `font_of`'s font that USER keeps of an edit's font: how
/// far each byte moves on, and of a double-byte code page each lead byte
/// with the first trail byte that makes a character with it.
///
/// `text_extent` of these would count a Japanese face's overhang for each
/// character, where a text has it once.
pub fn byte_advance(cpu: &mut Cpu, hdc: u32, bytes: &[u8]) -> i32 {
    match (device_advances(cpu, hdc, bytes), gdi(cpu).dc(hdc)) {
        (Some((a, _)), Some(dc)) => to_logical_width(dc, a.iter().sum()),
        _ => 0,
    }
}

/// The Japanese face the DC's font is, its pixels to the em across and the
/// column that making it bold adds: what `japanese_width` takes. None for
/// another font, and for a face of fixed pitch.
pub fn japanese_of(cpu: &mut Cpu, hdc: u32) -> Option<[i32; 3]> {
    let (_, f) = font_of(cpu, hdc)?;
    let (i, x_ppem) = f.japanese?;
    let bold = (f.weight >= 600) as i32;
    japanese::FACES[i]
        .proportional()
        .then_some([i as i32, x_ppem, bold])
}

/// How far the double-byte character `pair` moves on in the font that
/// `japanese_of` gave `font` for.
pub fn japanese_width(font: &[i32], pair: [u8; 2]) -> Option<i32> {
    let &[i, x_ppem, bold] = font else {
        return None;
    };
    let i = usize::try_from(i).ok().filter(|&i| i < japanese::FACES.len())?;
    let d = CodePage::by_number(932)?.dbcs()?;
    let c = d.pair(pair[0], pair[1]).unwrap_or(UNDEFINED);
    Some(japanese::advance(i, c, x_ppem) + bold)
}

/// The size of `text` on the DC `hdc`, in its logical units.
pub fn text_extent(cpu: &mut Cpu, hdc: u32, text: &[u8]) -> Option<(i32, i32)> {
    let (dc, f) = font_of(cpu, hdc)?;
    let cells = cells(cpu, &f, text);
    let mut w: i32 = advances(&dc, &f, text, &cells).iter().sum();
    if !text.is_empty() {
        w += f.overhang();
    }
    Some((to_logical_width(&dc, w), to_logical_height(&dc, f.height)))
}

/// The device advances of `text` on the DC `hdc`, and its font's height
/// there.
pub(super) fn device_advances(cpu: &mut Cpu, hdc: u32, text: &[u8]) -> Option<(Vec<i32>, i32)> {
    let (dc, f) = font_of(cpu, hdc)?;
    let cells = cells(cpu, &f, text);
    Some((advances(&dc, &f, text, &cells), f.height))
}

/// The code page of the font selected on the DC `hdc`, which its text is
/// drawn in (the system's ANSI code page for a DC there isn't).
pub fn page_of(cpu: &mut Cpu, hdc: u32) -> CodePage {
    match gdi(cpu).dc(hdc).cloned() {
        Some(dc) => {
            let f = realized_of(cpu, &dc);
            dbcs_page(&f, nls::ansi(cpu)).unwrap_or(f.page)
        }
        None => nls::ansi(cpu),
    }
}

/// The metrics of the DC's font that USER lays text out with, in the
/// DC's logical units.
#[derive(Clone, Copy, Debug, Default)]
pub struct Metrics {
    pub height: i32,
    pub ascent: i32,
    pub average_width: i32,
}

/// The metrics of the font of the DC `hdc`.
pub fn metrics(cpu: &mut Cpu, hdc: u32) -> Option<Metrics> {
    let (dc, f) = font_of(cpu, hdc)?;
    Some(Metrics {
        height: to_logical_height(&dc, f.height),
        ascent: to_logical_height(&dc, f.ascent),
        average_width: to_logical_width(&dc, f.average_width()),
    })
}

/// sizeof(TEXTMETRICA): its fields end at tmCharSet, 53 bytes in, and 3
/// bytes of padding round it up to 56.
const TEXTMETRICA_SIZE: usize = 56;

/// The bytes of TEXTMETRICA's fields for the font, the 53 up to
/// tmCharSet, without the padding after them.
fn text_metric(dc: &Dc, f: &Realized) -> Vec<u8> {
    let lw = |w: i32| to_logical_width(dc, w);
    let lh = |h: i32| to_logical_height(dc, h);
    let mut b = Vec::with_capacity(TEXTMETRICA_SIZE);
    for v in [
        lh(f.height),
        lh(f.ascent),
        lh(f.descent),
        lh(f.internal_leading),
        lh(f.external_leading),
        lw(f.average_width()),
        lw(f.max_width()),
        f.weight,
        f.overhang(),
        96,
        96,
    ] {
        b.extend_from_slice(&v.to_le_bytes());
    }
    // TMPF_FIXED_PITCH says the pitch is variable.
    let mut pitch = (f.pitch_family & FF_FAMILY) | (f.pitch_family & 3 == VARIABLE_PITCH) as u8;
    if f.truetype_face {
        pitch |= TMPF_VECTOR | TMPF_TRUETYPE;
    }
    let [first, last, default, break_char] = f.chars;
    b.extend_from_slice(&[
        first,
        last,
        default,
        break_char,
        // FFh in a TrueType font: logged in the TEXTMETRIC that
        // GetOutlineTextMetrics fills and in the lists' lfItalic
        // (fixtures/probe-rasterizer-caps).
        match (f.italic, f.truetype_face) {
            (false, _) => 0,
            (true, false) => 1,
            (true, true) => 0xFF,
        },
        f.underline as u8,
        f.strike as u8,
        pitch,
        f.charset,
    ]);
    b
}

/// The Unicode text of a W function in the code page of the font of the
/// DC `hdc` (the system's ANSI code page for a DC there isn't), '?' for a
/// character it lacks, as Windows draws it with a raster font.
pub(super) fn ansi_of_wide(cpu: &mut Cpu, hdc: u32, at: u32, count: u32) -> Option<Vec<u8>> {
    let (units, page) = wide_in_font_page(cpu, hdc, at, count)?;
    Some(page.encode(&units))
}

/// The Unicode text of a W function and the code page of the font of the
/// DC `hdc`, which `ansi_of_wide` converts it to.
fn wide_in_font_page(
    cpu: &mut Cpu,
    hdc: u32,
    at: u32,
    count: u32,
) -> Option<(Vec<u16>, CodePage)> {
    if !cpu.bus.guest_probe(at, 2 * count as usize, false) {
        return None;
    }
    let mut raw = vec![0u8; 2 * count as usize];
    cpu.bus.guest_read_bytes(at, &mut raw);
    if cpu.bus.guest_faulted() {
        return None;
    }
    let units: Vec<u16> = raw
        .chunks(2)
        .map(|c| u16::from_le_bytes([c[0], c[1]]))
        .collect();
    let page = page_of(cpu, hdc);
    Some((units, page))
}

fn bytes_of(cpu: &mut Cpu, at: u32, count: u32) -> Option<Vec<u8>> {
    if !cpu.bus.guest_probe(at, count as usize, false) {
        return None;
    }
    let mut text = vec![0u8; count as usize];
    cpu.bus.guest_read_bytes(at, &mut text);
    (!cpu.bus.guest_faulted()).then_some(text)
}

/// CreateFontA(height, width, escapement, orientation, weight, italic,
/// underline, strikeout, charset, out, clip, quality, pitch, face).
pub fn create_font(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let mut b = vec![0u8; 60];
    for i in 0..5 {
        b[4 * i..4 * i + 4].copy_from_slice(&args[i].to_le_bytes());
    }
    for i in 0..8 {
        b[20 + i] = args[5 + i] as u8;
    }
    if args[13] != 0 {
        // The name up to its zero, at most LF_FACESIZE - 1 characters.
        // Windows reads no byte after the zero, which can be the last
        // byte of the program's committed memory (#2793).
        let name = cpu.bus.guest_read_asciiz(args[13], 31);
        // A page of the name that isn't there runs the call again once
        // the system has brought it in: no font before then.
        if cpu.bus.guest_faulted() {
            return None;
        }
        b[28..28 + name.len()].copy_from_slice(&name);
    }
    Some(add(
        cpu,
        Kind::Font {
            font: Font { log: b },
        },
    ))
}

/// A font made from `log`, a LOGFONTA's 60 bytes.
pub fn font_from_log(cpu: &mut Cpu, log: Vec<u8>) -> u32 {
    add(
        cpu,
        Kind::Font {
            font: Font { log },
        },
    )
}

/// CreateFontIndirectA(logfont).
pub fn create_font_indirect(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    if args[0] == 0 {
        set_error(cpu, ERROR_INVALID_PARAMETER);
        return Some(0);
    }
    let mut b = vec![0u8; 60];
    cpu.bus.guest_read_bytes(args[0], &mut b);
    if cpu.bus.guest_faulted() {
        return None;
    }
    // The face name ends within its 32 bytes.
    b[59] = 0;
    Some(add(
        cpu,
        Kind::Font {
            font: Font { log: b },
        },
    ))
}

/// GetTextMetricsA(hdc, metrics).
pub fn get_text_metrics(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let Some((dc, f)) = font_of(cpu, args[0]) else {
        return Some(FALSE);
    };
    // Windows writes TEXTMETRICA's fields and leaves the structure's
    // padding as it was. A program whose structures are packed keeps a
    // field there: Submarine Titans keeps its font's DC right after
    // tmCharSet, and lost it when the padding was written too.
    let tm = text_metric(&dc, &f);
    cpu.bus.guest_write_bytes(args[1], &tm);
    Some(TRUE)
}

/// The TEXTMETRICW of the font of the DC `hdc`, the 57 bytes of its
/// fields up to tmCharSet: TEXTMETRICA's with the four characters in
/// Unicode. For a built-in DLL (OLE's IFont::QueryTextMetrics).
pub fn text_metric_wide(cpu: &mut Cpu, hdc: u32) -> Option<Vec<u8>> {
    let (dc, f) = font_of(cpu, hdc)?;
    let a = text_metric(&dc, &f);
    let mut b = a[..44].to_vec();
    for &c in &a[44..48] {
        b.extend_from_slice(&f.page.char(c).to_le_bytes());
    }
    b.extend_from_slice(&a[48..]);
    Some(b)
}

fn write_size(cpu: &mut Cpu, at: u32, (w, h): (i32, i32)) {
    write_words(cpu, at, &[w as u32, h as u32]);
}

/// GetTextExtentPoint32A(hdc, text, count, size).
pub fn get_text_extent_point32(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    if (args[2] as i32) < 0 {
        set_error(cpu, ERROR_INVALID_PARAMETER);
        return Some(FALSE);
    }
    let text = bytes_of(cpu, args[1], args[2])?;
    let Some(size) = text_extent(cpu, args[0], &text) else {
        return Some(FALSE);
    };
    write_size(cpu, args[3], size);
    Some(TRUE)
}

/// GetTextExtentPoint32W(hdc, text, count, size).
pub fn get_text_extent_point32_w(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    if (args[2] as i32) < 0 {
        set_error(cpu, ERROR_INVALID_PARAMETER);
        return Some(FALSE);
    }
    let text = ansi_of_wide(cpu, args[0], args[1], args[2])?;
    let Some(size) = text_extent(cpu, args[0], &text) else {
        return Some(FALSE);
    };
    write_size(cpu, args[3], size);
    Some(TRUE)
}

/// GetTextExtentExPointA(hdc, text, count, max, fit, dx, size).
pub fn get_text_extent_ex_point(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let [hdc, at, count, max, fit, dx, size] = args.try_into().unwrap();
    if (count as i32) < 0 {
        set_error(cpu, ERROR_INVALID_PARAMETER);
        return Some(FALSE);
    }
    let text = bytes_of(cpu, at, count)?;
    let Some((dc, f)) = font_of(cpu, hdc) else {
        return Some(FALSE);
    };
    // Each extent counts the overhang, as `text_extent`'s does.
    let mut total = if text.is_empty() { 0 } else { f.overhang() };
    let mut extents = Vec::with_capacity(text.len());
    let mut fits = 0;
    let cells = cells(cpu, &f, &text);
    for a in advances(&dc, &f, &text, &cells) {
        total += a;
        let l = to_logical_width(&dc, total);
        if l <= max as i32 {
            fits += 1;
        }
        extents.push(l as u32);
    }
    if fit != 0 {
        cpu.bus.guest_write_32(fit, fits);
    }
    if dx != 0 {
        write_words(cpu, dx, &extents);
    }
    write_size(
        cpu,
        size,
        (
            to_logical_width(&dc, total),
            to_logical_height(&dc, f.height),
        ),
    );
    Some(TRUE)
}

/// Draw `text` at the logical point (`x`, `y`) of the DC `hdc` as
/// ExtTextOutA does: `options` and `rect` (logical) are its own, `dx` the
/// logical advances, if given.
pub fn draw_text(
    cpu: &mut Cpu,
    hdc: u32,
    (x, y): (i32, i32),
    options: u32,
    rect: Option<Rect>,
    text: &[u8],
    dx: Option<&[i32]>,
) -> bool {
    draw_cells(cpu, hdc, (x, y), options, rect, text, None, dx)
}

/// `draw_text`, with what draws each byte of the text where that isn't the
/// font's own glyph of it (`indexed_cells`).
#[allow(clippy::too_many_arguments)]
fn draw_cells(
    cpu: &mut Cpu,
    hdc: u32,
    (x, y): (i32, i32),
    options: u32,
    rect: Option<Rect>,
    text: &[u8],
    given: Option<Vec<Cell>>,
    dx: Option<&[i32]>,
) -> bool {
    let Some((dc, f)) = font_of(cpu, hdc) else {
        return false;
    };
    let align = dc.attrs.text_align;
    let cells = given.unwrap_or_else(|| cells(cpu, &f, text));
    let mut advance = advances(&dc, &f, text, &cells);
    // How far right of the first character the last lit column may be:
    // with advances of 0 or less, past the advances' total.
    let mut reach = 0;
    if let Some(dx) = dx {
        let natural = advance.clone();
        // Windows 98 SE (fixtures/probe-enh-metafile, "II at 100", "III
        // at 100" and "IIII at 100") places each character at the total
        // of the advances so far: on a DC mapped 1 to 1 never left of
        // the first, so a negative advance takes the next characters
        // back no further than there; on any other mapping, scaled on
        // either axis or mirrored, at the total's size, scaled and
        // rounded, so the rounding of each advance doesn't add up along a
        // line, and a total below 0 lies as far to the right.
        let (x0, y0) = dc.to_device(0, 0);
        let (x1, y1) = dc.to_device(1 << 16, 1 << 16);
        let scaled = (x1 as i64 - x0 as i64, y1 as i64 - y0 as i64) != (1 << 16, 1 << 16);
        let (mut logical, mut device) = (0i64, 0i32);
        for (a, &d) in advance.iter_mut().zip(dx) {
            logical += d as i64;
            let to = if scaled {
                dc.width_to_device(logical.unsigned_abs().min(i32::MAX as u64) as i32)
            } else {
                logical.clamp(0, i32::MAX as i64) as i32
            };
            *a = to.saturating_sub(device);
            device = to;
        }
        let mut at = 0i32;
        for (a, n) in advance.iter().zip(&natural) {
            reach = reach.max(at.saturating_add(*n));
            at = at.saturating_add(*a);
        }
    }
    let width: i32 = advance.iter().sum();
    let (px, py) = if align & TA_UPDATECP != 0 {
        dc.to_device(dc.attrs.pos.0, dc.attrs.pos.1)
    } else {
        dc.to_device(x, y)
    };
    let left = match align & TA_CENTER {
        TA_CENTER => px - width / 2,
        TA_RIGHT => px - width,
        _ => px,
    };
    let top = match align & TA_BASELINE {
        TA_BASELINE => py - f.ascent,
        TA_BOTTOM => py - f.height,
        _ => py,
    };
    if align & TA_UPDATECP != 0 {
        let lw = to_logical_width(&dc, width);
        let delta = match align & TA_CENTER {
            TA_CENTER => 0,
            TA_RIGHT => -lw,
            _ => lw,
        };
        let pos = (dc.attrs.pos.0 + delta, dc.attrs.pos.1);
        dc::with(cpu, hdc, |d| d.attrs.pos = pos);
    }
    let rect = rect.map(|r| dc.rect_to_device(&r));
    let text_box = Rect::new(left, top, left + width, top + f.height);
    let mut bounds = text_box.union(&Rect::new(left, top, left + reach, top + f.height));
    if let Some(r) = rect
        && options & ETO_OPAQUE != 0
    {
        bounds = bounds.union(&r);
    }
    if let Some(r) = rect
        && options & ETO_CLIPPED != 0
    {
        bounds = bounds.intersect(&r);
    }
    if bounds.is_empty() {
        return true;
    }
    let Some(mut c) = Canvas::open_to_put(cpu, hdc, bounds) else {
        return true;
    };
    let (ox, oy) = c.origin;
    let clip = match rect {
        Some(r) if options & ETO_CLIPPED != 0 => Some(r.offset(ox, oy)),
        _ => None,
    };
    let within = |r: Rect| match clip {
        Some(cr) => r.intersect(&cr),
        None => r,
    };
    let bk = value_drawn(cpu, &dc, &c.surface, dc.attrs.bk_color);
    let fg = value_drawn(cpu, &dc, &c.surface, dc.attrs.text_color);
    if let Some(r) = rect
        && options & ETO_OPAQUE != 0
    {
        c.fill(within(r.offset(ox, oy)), &Fill::Solid(bk), dc::R2_COPYPEN);
    }
    if dc.attrs.bk_mode == OPAQUE {
        c.fill(
            within(text_box.offset(ox, oy)),
            &Fill::Solid(bk),
            dc::R2_COPYPEN,
        );
    }
    let allowed = |x: i32, y: i32| clip.is_none_or(|r| r.contains(x, y));
    let mut gx = left + ox;
    let gy = top + oy;
    for ((&b, &a), cell) in text.iter().zip(&advance).zip(&cells) {
        let g = match cell {
            Cell::Own => f.glyph(b),
            Cell::Cjk(g) => g,
            Cell::Trail => {
                gx += a;
                continue;
            }
        };
        for (col, row) in g.lit() {
            let sy = gy + row;
            // Italic leans the glyph right above its baseline.
            let lean = if f.lean { (f.ascent - row) / 3 } else { 0 };
            let sx = gx + g.offset + col + lean;
            if allowed(sx, sy) {
                c.plot(sx, sy, fg, dc::R2_COPYPEN);
            }
        }
        gx += a;
    }
    let mut line = |row: i32| {
        let sy = gy + row;
        for sx in left + ox..left + ox + width {
            if allowed(sx, sy) {
                c.plot(sx, sy, fg, dc::R2_COPYPEN);
            }
        }
    };
    if f.underline {
        line((f.ascent + 1).min(f.height - 1));
    }
    if f.strike {
        line(f.ascent - (f.ascent - f.internal_leading) / 3);
    }
    c.close(cpu);
    true
}

/// TextOutA(hdc, x, y, text, count).
pub fn text_out(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let text = bytes_of(cpu, args[3], args[4])?;
    let pos = (args[1] as i32, args[2] as i32);
    Some(draw_text(cpu, args[0], pos, 0, None, &text, None) as u32)
}

/// TextOutW(hdc, x, y, text, count).
pub fn text_out_w(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let text = ansi_of_wide(cpu, args[0], args[3], args[4])?;
    let pos = (args[1] as i32, args[2] as i32);
    Some(draw_text(cpu, args[0], pos, 0, None, &text, None) as u32)
}

/// ExtTextOutA and ExtTextOutW: `text` in bytes, and for ExtTextOutW the
/// number of bytes each character became (`sizes`), as `dx` has one
/// advance a character there and one a byte in ExtTextOutA. A
/// character of two bytes gives its advance to the lead byte and 0 to
/// the trail byte, so the pair takes the character's advance.
fn ext_text_out_of(
    cpu: &mut Cpu,
    args: &[u32],
    text: Vec<u8>,
    sizes: Option<Vec<usize>>,
    cells: Option<Vec<Cell>>,
) -> Option<u32> {
    let [hdc, x, y, options, rect, _, count, dx] = args.try_into().unwrap();
    let rect = (rect != 0).then(|| Rect::read(cpu, rect));
    let dx = (dx != 0).then(|| {
        let words = read_words(cpu, dx, count as usize);
        match &sizes {
            None => words.into_iter().map(|d| d as i32).collect::<Vec<_>>(),
            Some(sizes) => words
                .into_iter()
                .zip(sizes)
                .flat_map(|(d, &n)| {
                    std::iter::once(d as i32).chain(std::iter::repeat_n(0, n - 1))
                })
                .collect(),
        }
    });
    if cpu.bus.guest_faulted() {
        return None;
    }
    let pos = (x as i32, y as i32);
    Some(draw_cells(cpu, hdc, pos, options, rect, &text, cells, dx.as_deref()) as u32)
}

/// ExtTextOut with ETO_GLYPH_INDEX, in its A and W form: the text is the
/// glyph indices that GetCharacterPlacementA gives
/// (fixtures/probe-gdi-glyph-index). One past the font's last glyph makes
/// it fail and draw nothing.
fn ext_glyphs_out(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let bytes = bytes_of(cpu, args[5], args[6].checked_mul(2)?)?;
    let indices: Vec<u16> = bytes
        .as_chunks::<2>()
        .0
        .iter()
        .map(|w| u16::from_le_bytes(*w))
        .collect();
    let Some((_, f)) = font_of(cpu, args[0]) else {
        return Some(FALSE);
    };
    let Some((text, cells)) = indexed_cells(&f, &indices) else {
        return Some(FALSE);
    };
    ext_text_out_of(cpu, args, text, None, Some(cells))
}

/// ExtTextOutA(hdc, x, y, options, rect, text, count, dx).
pub fn ext_text_out(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    if args[3] & ETO_GLYPH_INDEX != 0 && args[5] != 0 {
        return ext_glyphs_out(cpu, args);
    }
    let text = if args[5] == 0 {
        Vec::new()
    } else {
        bytes_of(cpu, args[5], args[6])?
    };
    ext_text_out_of(cpu, args, text, None, None)
}

/// ExtTextOutW(hdc, x, y, options, rect, text, count, dx).
pub fn ext_text_out_w(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    if args[5] == 0 {
        return ext_text_out_of(cpu, args, Vec::new(), None, None);
    }
    if args[3] & ETO_GLYPH_INDEX != 0 {
        return ext_glyphs_out(cpu, args);
    }
    let (text, sizes) = sized_ansi_of_wide(cpu, args[0], args[5], args[6])?;
    ext_text_out_of(cpu, args, text, Some(sizes), None)
}

/// `ansi_of_wide`, with how many bytes each character has.
pub(super) fn sized_ansi_of_wide(
    cpu: &mut Cpu,
    hdc: u32,
    at: u32,
    count: u32,
) -> Option<(Vec<u8>, Vec<usize>)> {
    let (units, page) = wide_in_font_page(cpu, hdc, at, count)?;
    let mut text = Vec::with_capacity(units.len());
    let mut sizes = Vec::with_capacity(units.len());
    for &c in &units {
        let before = text.len();
        page.encoded(c)
            .unwrap_or(nls::Encoded::One(b'?'))
            .push_to(&mut text);
        sizes.push(text.len() - before);
    }
    Some((text, sizes))
}

/// GetCharWidthA(hdc, first, last, widths) and GetCharWidth32A: the
/// widths of the font's bytes.
pub fn get_char_width(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    char_widths(cpu, args, false)
}

/// GetCharWidthW and GetCharWidth32W: each character the width of its
/// byte in the font's code page, '?' for one it lacks, as TextOutW draws
/// it.
pub fn get_char_width_w(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    char_widths(cpu, args, true)
}

fn char_widths(cpu: &mut Cpu, args: &[u32], wide: bool) -> Option<u32> {
    let (first, last) = (args[1], args[2]);
    if last < first || last - first > 0x1_0000 {
        set_error(cpu, ERROR_INVALID_PARAMETER);
        return Some(FALSE);
    }
    let Some((dc, f)) = font_of(cpu, args[0]) else {
        return Some(FALSE);
    };
    let widths: Vec<u32> = (first..=last)
        .map(|c| {
            // A W function's characters are Unicode's: U+00E0 is byte
            // E0h in code page 1252 and '?' in 1251, as TextOutW draws it.
            let advance = if wide {
                f.advance(f.page.byte(c as u16).unwrap_or(b'?'))
            } else if c < 0x100 {
                f.advance(c as u8)
            } else if f.japanese.is_some() {
                // The two bytes of a character, the first in the high one
                // (fixtures/probe-japanese-faces).
                char_bitmap(cpu, &f, c & 0xFFFF).advance
            } else {
                f.advance(f.page.byte(c as u16).unwrap_or(b'?'))
            };
            to_logical_width(&dc, advance) as u32
        })
        .collect();
    write_words(cpu, args[3], &widths);
    Some(TRUE)
}

/// The A, B and C widths of the characters `first` to `last` in the DC
/// `hdc`, in logical units: A and C can be less than 0. None for a raster
/// font, or without a character. For 16-bit programs too.
pub fn abc_widths(cpu: &mut Cpu, hdc: u32, first: u32, last: u32) -> Option<Vec<[i32; 3]>> {
    let (dc, f) = font_of(cpu, hdc)?;
    if !f.truetype_face || last < first {
        return None;
    }
    let logical = |w: i32| w.signum() * to_logical_width(&dc, w.abs());
    let widths = |ch: u32| {
        let (a, b, c) = if f.page.dbcs().is_some() {
            char_bitmap(cpu, &f, ch).abc()
        } else {
            f.abc(u8::try_from(ch & 0xFFFF).unwrap_or(0x7F))
        };
        [logical(a), logical(b), logical(c)]
    };
    Some((first..=last).map(widths).collect())
}

/// GetCharABCWidthsA(hdc, first, last, abc): for a TrueType font (an
/// added file's, Arial, Times New Roman or Courier New), each byte's ABC
/// in logical units, from its glyph as TextOut draws it (`Realized::abc`).
/// Magic: The Gathering lays out Shandalar's text with them, in fonts of
/// its own TrueType files.
///
/// Windows 98 SE (fixtures/probe-get-char-abc-widths-w): a raster font
/// has none, and the call fails, as does a range that ends before it
/// starts, both with no error set. A range may go past FFh: a code is
/// taken modulo 10000h, and one from 100h to FFFFh has no character,
/// so it gets the ABC of 7Fh, which has none in code page 1252 either.
/// In a font of a double-byte code page a code past FFh is its two bytes,
/// the lead byte in the high one (fixtures/probe-japanese-faces).
///
/// Two cases fail here with ERROR_INVALID_PARAMETER where Windows 98
/// does otherwise: no buffer, which ends the program there, and a range
/// of more than 10000h codes, which keeps the buffer within reason.
pub fn get_char_abc_widths(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let &[hdc, first, last, at] = args else {
        unreachable!()
    };
    if at == 0 || last.wrapping_sub(first) >= 0x1_0000 {
        let truetype = font_of(cpu, hdc).is_some_and(|(_, f)| f.truetype_face);
        if truetype && last >= first {
            set_error(cpu, ERROR_INVALID_PARAMETER);
        }
        return Some(FALSE);
    }
    let Some(widths) = abc_widths(cpu, hdc, first, last) else {
        return Some(FALSE);
    };
    let words: Vec<u32> = widths.into_iter().flatten().map(|w| w as u32).collect();
    if !cpu.bus.guest_probe(at, 4 * words.len(), true) {
        return None;
    }
    write_words(cpu, at, &words);
    Some(TRUE)
}

/// The kerning pairs of the font `f` on the DC `dc`, in the order of its
/// file's `kern` table (`Ttf::kerning`): the bytes of each and its
/// amount in logical units. A raster font has none.
///
/// Arial and Times New Roman draw the no-break space and the soft hyphen
/// with their space and hyphen glyphs, so Windows 98 SE gives those
/// glyphs' pairs for A0h and ADh alone, and none for 20h
/// (fixtures/probe-get-kerning-pairs). The Liberation fonts that draw
/// them where the machine has none of its own have glyphs of their own
/// for those two characters, without pairs: here they are taken as the
/// space and the hyphen, so the pairs come out for the bytes Windows
/// gives them for, and text with spaces is kerned as on Windows.
fn kerning_pairs(dc: &Dc, f: &Realized) -> Vec<ttf::KernPair> {
    let Some((font, x_ppem)) = &f.kern else {
        return Vec::new();
    };
    let symbol = f.charset == SYMBOL_CHARSET;
    let page = if symbol { 0 } else { f.page.number() as u16 };
    let pairs = font
        .ttf()
        .kerning(*x_ppem, page, |b| character_of(f, font, b));
    pairs
        .iter()
        .map(|&(l, r, a)| (l, r, a.signum() * to_logical_width(dc, a.abs())))
        .collect()
}

/// The character that the byte `b` of the TrueType font `f` has in its file
/// `font`, None for the missing glyph. Liberation's no-break space and soft
/// hyphen are its space and hyphen (`kerning_pairs`).
fn character_of(f: &Realized, font: &KernFont, b: u8) -> Option<u32> {
    if f.charset == SYMBOL_CHARSET {
        return Some(b as u32);
    }
    let liberation = matches!(font, KernFont::Outline(o) if o.id == 0);
    let c = match truetype_char(f.page, b)? {
        0xA0 if liberation => 0x20,
        0xAD if liberation => 0x2D,
        c => c,
    };
    Some(u32::from(c))
}

/// GetKerningPairsA(hdc, count, pairs): the kerning pairs of the font
/// selected on the DC, from its TrueType file's `kern` table, as
/// KERNINGPAIRs of the bytes of the font's character set and the amount
/// in logical units. With no buffer and a count of 0 it gives how many
/// there are; with a buffer it copies at most `count` and gives how many
/// it copied. As on Windows 98 SE (fixtures/probe-get-kerning-pairs), a
/// font without pairs (a raster font, Courier New), or a count other
/// than 0 with no buffer, gives 0 with ERROR_INVALID_PARAMETER.
/// Programs lay out text with them: Director's text Xtra kerns the text
/// of its text cast members, and Chemicus's titles are laid out for the
/// pairs Windows gives (#4174).
pub fn get_kerning_pairs(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let &[hdc, count, at] = args else {
        unreachable!()
    };
    let Some(mut pairs) = font_of(cpu, hdc).map(|(dc, f)| kerning_pairs(&dc, &f)) else {
        return Some(0);
    };
    if pairs.is_empty() || (at == 0 && count != 0) {
        set_error(cpu, ERROR_INVALID_PARAMETER);
        return Some(0);
    }
    if at == 0 {
        return Some(pairs.len() as u32);
    }
    first_pairs(&mut pairs, count as usize);
    if !cpu.bus.guest_probe(at, 8 * pairs.len(), true) {
        return None;
    }
    let words: Vec<u32> = pairs
        .iter()
        .flat_map(|&(l, r, a)| [l as u32 | (r as u32) << 16, a as u32])
        .collect();
    write_words(cpu, at, &words);
    Some(pairs.len() as u32)
}

/// Leaves the first `count` pairs in the table's order, sorted by the first
/// byte, then the second, as Windows 98 SE gives them: a buffer that holds
/// them all gets them all sorted, and a buffer of 3 gets Arial's first
/// three, those of the no-break space, where its sorted pairs start with
/// "11".
fn first_pairs(pairs: &mut Vec<ttf::KernPair>, count: usize) {
    pairs.truncate(count);
    pairs.sort_by_key(|&(l, r, _)| (l, r));
}

/// GetKerningPairs for 16-bit programs: how many pairs the font of the DC
/// `hdc` has, and the first `count` of them.
pub fn kerning_pairs16(cpu: &mut Cpu, hdc: u32, count: usize) -> (usize, Vec<ttf::KernPair>) {
    let mut pairs = font_of(cpu, hdc).map_or(Vec::new(), |(dc, f)| kerning_pairs(&dc, &f));
    let all = pairs.len();
    first_pairs(&mut pairs, count);
    (all, pairs)
}

/// GetTextFaceA(hdc, count, name): with a buffer the characters it
/// copied, without one the bytes the name takes.
pub fn get_text_face(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let Some((_, f)) = font_of(cpu, args[0]) else {
        return Some(0);
    };
    let name = face_bytes(&f.face);
    if args[2] == 0 {
        return Some(name.len() as u32 + 1);
    }
    let count = args[1] as usize;
    if count == 0 {
        return Some(0);
    }
    let n = name.len().min(count - 1);
    let mut out = name[..n].to_vec();
    out.push(0);
    cpu.bus.guest_write_bytes(args[2], &out);
    Some(n as u32)
}

/// GetTextCharset(hdc).
pub fn get_text_charset(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    match font_of(cpu, args[0]) {
        Some((_, f)) => Some(f.charset as u32),
        None => Some(DEFAULT_CHARSET as u32),
    }
}

/// GetTextCharsetInfo(hdc, signature, flags).
pub fn get_text_charset_info(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let (charset, csb) = match font_of(cpu, args[0]) {
        Some((_, f)) => (f.charset, f.csb),
        None => return Some(DEFAULT_CHARSET as u32),
    };
    if args[1] != 0 {
        write_words(cpu, args[1], &[0, 0, 0, 0, csb, 0]);
    }
    Some(charset as u32)
}

/// GetFontLanguageInfo's flag for a font of a double-byte character set.
const GCP_DBCS: u32 = 0x0006;
/// GetFontLanguageInfo's flag for a font with kerning pairs.
const GCP_USEKERNING: u32 = 0x0008;
/// GetFontLanguageInfo's flag for a TrueType font.
const FLI_GLYPHS: u32 = 0x0004_0000;
/// GetFontLanguageInfo's answer for a handle that isn't a DC's.
const GCP_ERROR: u32 = 0x8000;

/// GetFontLanguageInfo(hdc): what the DC's font needs of
/// GetCharacterPlacementA. The built-in fonts have no ligatures,
/// diacritics or glyph reordering. As on Windows 98 SE
/// (fixtures/probe-get-kerning-pairs), a TrueType font has FLI_GLYPHS,
/// and GCP_USEKERNING too where it has kerning pairs (GetKerningPairsA);
/// a raster font has neither. GCP_DBCS is for a font whose own code page is
/// a double-byte code page, and GCP_ERROR for a handle that isn't a DC's.
/// An OEM font of a Japanese, Chinese or Korean system has that system's
/// double-byte OEM code page; whether an `ANSI_CHARSET` font under Font
/// Association also sets GCP_DBCS on East Asian Windows 98 SE is unprobed
/// (#4374).
pub fn get_font_language_info(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let Some((dc, f)) = font_of(cpu, args[0]) else {
        return Some(GCP_ERROR);
    };
    let mut flags = if f.page.dbcs().is_some() { GCP_DBCS } else { 0 };
    if f.truetype_face {
        flags |= FLI_GLYPHS;
    }
    if !kerning_pairs(&dc, &f).is_empty() {
        flags |= GCP_USEKERNING;
    }
    Some(flags)
}

const TCI_SRCCHARSET: u32 = 1;
const TCI_SRCCODEPAGE: u32 = 2;
const TCI_SRCFONTSIG: u32 = 3;
const TCI_SRCLOCALE: u32 = 0x1000;

/// TranslateCharsetInfo(source, info, flags): the character set of a
/// character set's number, a code page, the lowest code page bit of a
/// FONTSIGNATURE's, or (TCI_SRCLOCALE) the locale id `source`.
pub fn translate_charset_info(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let (src, out, flags) = (args[0], args[1], args[2]);
    let found = match flags {
        TCI_SRCCHARSET => nls::CHARSETS.iter().find(|c| c.charset as u32 == src),
        TCI_SRCCODEPAGE => nls::CHARSETS.iter().find(|c| c.code_page == src),
        TCI_SRCFONTSIG => {
            let bits = cpu.bus.guest_read_32(src);
            nls::CHARSETS.iter().find(|c| bits & c.csb != 0)
        }
        TCI_SRCLOCALE => nls::by_lcid(nls::convert_default(cpu, src & 0xFFFF))
            .and_then(|l| nls::charset(l.charset)),
        _ => None,
    };
    let Some(c) = found else {
        return Some(FALSE);
    };
    write_words(
        cpu,
        out,
        &[c.charset as u32, c.code_page, 0, 0, 0, 0, c.csb, 0],
    );
    Some(TRUE)
}

impl Realized {
    /// The glyph indices of the font's bytes: a TrueType font's glyph
    /// numbers, or None for a font whose indices are the bytes themselves,
    /// a raster font on Windows 98 SE (fixtures/probe-gdi-glyph-index). A
    /// font of a double-byte code page is taken as such a one here.
    fn glyph_indices(&self) -> Option<Vec<u16>> {
        let (font, _) = self.kern.as_ref()?;
        if self.page.dbcs().is_some() || self.japanese.is_some() {
            return None;
        }
        Some(font.ttf().indices(|b| character_of(self, font, b)))
    }

    /// The glyph number `index` of a TrueType font's file, which none of
    /// its bytes has: None past its last.
    fn glyph_of_index(&self, index: u16) -> Option<Glyph> {
        let (font, x_ppem) = self.kern.as_ref()?;
        let t = font.ttf();
        let m = ttf::Metrics {
            key: ttf::SizeKey {
                ppem: self.height - self.internal_leading,
                x_ppem: *x_ppem,
                bold: matches!(font, KernFont::File(_)) && self.weight >= 600 && t.weight < 600,
            },
            height: self.height,
            ascent: self.ascent,
            internal: self.internal_leading,
            external: self.external_leading,
            average: self.average,
            max: self.max,
        };
        let d = t.draw_index(&m, index)?;
        Some(Glyph {
            rows: d.rows,
            stride: d.stride,
            advance: d.advance,
            offset: d.offset,
        })
    }
}

/// What draws a text of glyph indices (ETO_GLYPH_INDEX): its bytes, and
/// the glyphs of those indices that no byte of the font has. None with an
/// index past the font's last glyph.
fn indexed_cells(f: &Realized, indices: &[u16]) -> Option<(Vec<u8>, Vec<Cell>)> {
    let known = f.glyph_indices();
    indices
        .iter()
        .map(|&index| {
            let Some(known) = &known else {
                return Some((index as u8, Cell::Own));
            };
            match known.iter().position(|&k| k == index) {
                Some(b) => Some((b as u8, Cell::Own)),
                None => Some((0, Cell::Cjk(Rc::new(f.glyph_of_index(index)?)))),
            }
        })
        .collect()
}

/// GetCharacterPlacementA's flag to place only the characters that fit
/// into `max`. With GCP_USEKERNING the widths in `lpDx` are kerned.
const GCP_MAXEXTENT: u32 = 0x0010_0000;

/// GetCharacterPlacementA(hdc, text, count, max, results, flags): the
/// glyph indices of the text (`glyph_indices`), which GetGlyphOutlineA and
/// ExtTextOut take, in the text's order, and where each is. It returns the
/// extent of those it placed, which are no more than the results have room
/// for: without any it is 0, and the results then count the whole text.
/// As on Windows 98 SE (fixtures/probe-gdi-glyph-index), which puts every
/// character into GCPCLASS_LATIN and returns 0 without results.
pub fn get_character_placement(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let [hdc, at, count, max, results, flags] = args.try_into().unwrap();
    let text = bytes_of(cpu, at, count)?;
    let Some((dc, f)) = font_of(cpu, hdc) else {
        return Some(0);
    };
    let cells = cells(cpu, &f, &text);
    let mut dx: Vec<i32> = advances(&dc, &f, &text, &cells)
        .iter()
        .map(|&a| to_logical_width(&dc, a))
        .collect();
    if flags & GCP_USEKERNING != 0 {
        let pairs = kerning_pairs(&dc, &f);
        for (a, two) in dx.iter_mut().zip(text.windows(2)) {
            let pair = pairs.iter().find(|p| (p.0, p.1) == (two[0], two[1]));
            *a += pair.map_or(0, |p| p.2);
        }
    }
    if results == 0 {
        return Some(0);
    }
    let r = read_words(cpu, results, 9);
    if cpu.bus.guest_faulted() {
        return None;
    }
    if r[7] == 0 {
        cpu.bus.guest_write_32(results + 28, text.len() as u32);
        cpu.bus.guest_write_32(results + 32, text.len() as u32);
        return Some(0);
    }
    let mut n = text.len().min(r[7] as usize);
    if flags & GCP_MAXEXTENT != 0 {
        let mut right = 0;
        n = dx[..n]
            .iter()
            .take_while(|&&a| {
                right += a;
                right <= max as i32
            })
            .count();
    }
    let total: i32 = dx[..n].iter().sum();
    if r[1] != 0 {
        cpu.bus.guest_write_bytes(r[1], &text[..n]);
    }
    if r[2] != 0 {
        let order: Vec<u32> = (0..n as u32).collect();
        write_words(cpu, r[2], &order);
    }
    if r[3] != 0 {
        let dx: Vec<u32> = dx[..n].iter().map(|&a| a as u32).collect();
        write_words(cpu, r[3], &dx);
    }
    if r[4] != 0 {
        let mut pos = 0;
        let caret: Vec<u32> = dx[..n]
            .iter()
            .map(|a| {
                pos += a;
                (pos - a) as u32
            })
            .collect();
        write_words(cpu, r[4], &caret);
    }
    if r[5] != 0 {
        cpu.bus.guest_write_bytes(r[5], &vec![GCPCLASS_LATIN; n]);
    }
    if r[6] != 0 {
        let indices = f.glyph_indices();
        let glyph = |b: u8| indices.as_ref().map_or(b as u16, |i| i[b as usize]);
        let glyphs: Vec<u8> = text[..n]
            .iter()
            .flat_map(|&b| glyph(b).to_le_bytes())
            .collect();
        cpu.bus.guest_write_bytes(r[6], &glyphs);
    }
    // Without one that fits, the number of glyphs stays that of the text.
    let placed = if n == 0 { text.len().min(r[7] as usize) } else { n };
    cpu.bus.guest_write_32(results + 28, placed as u32);
    cpu.bus.guest_write_32(results + 32, n as u32);
    if n == 0 {
        return Some(0);
    }
    let h = to_logical_height(&dc, f.height) as u32 & 0xFFFF;
    Some(total as u32 & 0xFFFF | h << 16)
}

/// The class that GetCharacterPlacementA gives the characters.
const GCPCLASS_LATIN: u8 = 1;

/// A glyph as GetGlyphOutline's GGO_BITMAP gives it: the pixels of its
/// black box, the box's top left from the pen on the baseline (x right,
/// y up), and how far the pen moves on.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct GlyphBitmap {
    pub width: u32,
    pub height: u32,
    pub origin: (i32, i32),
    pub advance: i32,
    /// The rows from the top, each `width.div_ceil(8)` bytes, the
    /// leftmost pixel in a byte's top bit. Empty for a glyph without
    /// pixels, such as the space's.
    pub bits: Vec<u8>,
}

impl Realized {
    /// The glyph of the character `c`, as TextOut draws it (italic
    /// leaned, bold widened): `c` is a byte of the font's, or with
    /// `wide` a Unicode character in its code page. One the font has no
    /// byte for gets its default character's glyph. For
    /// wglUseFontBitmaps, which Windows 98's OPENGL32 makes of GDI's
    /// glyphs.
    pub fn glyph_bitmap(&self, c: u32, wide: bool) -> GlyphBitmap {
        let b = match (wide, u16::try_from(c)) {
            (true, Ok(c)) => self.page.byte(c),
            (false, Ok(c)) => u8::try_from(c).ok(),
            (_, Err(_)) => None,
        };
        glyph_bitmap(self, b.unwrap_or(self.chars[2]))
    }

    /// The ABC of the byte `b`, in device units: where its ink starts
    /// from the pen (A), how wide the ink is (B) and the rest of its
    /// advance (C), A + B + C being the advance. A glyph without ink, as
    /// the space's, has a black box one pixel wide at the pen, as
    /// GetGlyphOutline gives it on Windows.
    pub fn abc(&self, b: u8) -> (i32, i32, i32) {
        glyph_bitmap(self, b).abc()
    }
}

impl GlyphBitmap {
    /// The ABC of the glyph (`Realized::abc`).
    fn abc(&self) -> (i32, i32, i32) {
        if self.width == 0 {
            return (0, 1, self.advance - 1);
        }
        let (a, ink) = (self.origin.0, self.width as i32);
        (a, ink, self.advance - a - ink)
    }
}

/// The glyph of the byte `b` of the font `f`, as `draw_text` plots it.
fn glyph_bitmap(f: &Realized, b: u8) -> GlyphBitmap {
    plotted(f, f.glyph(b))
}

/// The glyph of the character code `ch` of an A function in the font `f`,
/// as `draw_text` plots it. In a double-byte code page a code of two bytes
/// has the lead byte in its high one, and what is no character there gets
/// the glyph of the default character.
fn char_bitmap(cpu: &mut Cpu, f: &Realized, ch: u32) -> GlyphBitmap {
    let ch = ch as u16;
    let mut bytes = match u8::try_from(ch) {
        Ok(b) => vec![b],
        Err(_) => ch.to_be_bytes().to_vec(),
    };
    let mut known = bytes.len() == 1 || f.page.is_lead(bytes[0]);
    if f.japanese.is_some() && bytes.len() == 2 && (!known || bytes[1] < 0x40) {
        // As any two bytes that are no character.
        (bytes, known) = (vec![0xFC, 0xFC], true);
    }
    match cells(cpu, f, &bytes).first() {
        Some(Cell::Cjk(g)) if known => plotted(f, g),
        _ if bytes.len() == 1 => glyph_bitmap(f, bytes[0]),
        _ => glyph_bitmap(f, f.chars[2]),
    }
}

/// The glyph `g` as `draw_text` plots it in the font `f`.
fn plotted(f: &Realized, g: &Glyph) -> GlyphBitmap {
    let lean = |row: i32| if f.lean { (f.ascent - row) / 3 } else { 0 };
    // The lit pixels' columns from the pen, by row from the top.
    let pixels: Vec<(i32, i32)> = g
        .lit()
        .map(|(col, row)| (g.offset + col + lean(row), row))
        .collect();
    let advance = g.advance;
    let Some(left) = pixels.iter().map(|p| p.0).min() else {
        return GlyphBitmap {
            advance,
            ..GlyphBitmap::default()
        };
    };
    let right = pixels.iter().map(|p| p.0).max().unwrap_or(left);
    let top = pixels.iter().map(|p| p.1).min().unwrap_or(0);
    let bottom = pixels.iter().map(|p| p.1).max().unwrap_or(top);
    let (width, height) = ((right - left + 1) as u32, (bottom - top + 1) as u32);
    let row = width.div_ceil(8) as usize;
    let mut bits = vec![0u8; row * height as usize];
    for (x, y) in pixels {
        let (x, y) = ((x - left) as usize, (y - top) as usize);
        bits[y * row + x / 8] |= 0x80 >> (x % 8);
    }
    GlyphBitmap {
        width,
        height,
        // Row `ascent` is the baseline's: the box's top is that many
        // rows above it less its first row.
        origin: (left, f.ascent - top),
        advance,
        bits,
    }
}

/// GetFontData(hdc, table, offset, buffer, size), for 16-bit programs
/// too: the bytes from `offset` on of the font file's table `table` (its
/// tag, the first letter in the low byte), or of the whole file for 0.
/// It returns how many it copied, at most what the table has left, and
/// without a buffer or with a `size` of 0 how many there are. As on
/// Windows 98 SE, GDI_ERROR and ERROR_INVALID_PARAMETER answer for a
/// raster font, a table the font lacks and an offset at or past the end
/// (fixtures/probe-rasterizer-caps).
///
/// Arial, Times New Roman and Courier New drawn from Liberation have the
/// file that C:\WINDOWS\FONTS shows, without hinting (`unhinted`).
pub fn get_font_data(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let &[hdc, table, offset, buffer, size] = args else {
        unreachable!()
    };
    let font = font_of(cpu, hdc).and_then(|(_, f)| f.kern.map(|(k, _)| k));
    let table = font.as_ref().and_then(|k| k.table(table));
    let (data, len) = table.unwrap_or_default();
    let offset = offset as usize;
    if offset >= len {
        set_error(cpu, ERROR_INVALID_PARAMETER);
        return Some(GDI_ERROR);
    }
    let left = len - offset;
    if buffer == 0 || size == 0 {
        return Some(left as u32);
    }
    let n = left.min(size as usize);
    if !cpu.bus.guest_probe(buffer, n, true) {
        return None;
    }
    let there = data.get(offset..).unwrap_or_default();
    let there = &there[..there.len().min(n)];
    cpu.bus.guest_write_bytes(buffer, there);
    // What a collection's length counts past its end reads as 0.
    let zeros = n - there.len();
    if zeros > 0 {
        let at = buffer.wrapping_add(there.len() as u32);
        cpu.bus.guest_fill(at, zeros, 0);
    }
    Some(n as u32)
}

/// GetGlyphOutlineA's formats: the black box and the cell's advance, the
/// glyph as a 1-bit bitmap, and as bitmaps of 5, 17 and 65 grey levels.
const GGO_METRICS: u32 = 0;
const GGO_BITMAP: u32 = 1;
const GGO_GRAY2_BITMAP: u32 = 4;
const GGO_GRAY4_BITMAP: u32 = 5;
const GGO_GRAY8_BITMAP: u32 = 6;
/// With any of them: the character is a glyph index, in its low word.
pub const GGO_GLYPH_INDEX: u32 = 0x80;

/// The identity MAT2: eM11 and eM22 1.0, eM12 and eM21 0, as FIXED
/// values (a fraction word, then the integer word).
const IDENTITY_MAT2: [u8; 16] = [0, 0, 1, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 1, 0];

/// GetGlyphOutlineA(hdc, char, format, metrics, size, buffer, mat2): for
/// a TrueType font (an added file's, or Arial, Times New Roman or
/// Courier New) the GLYPHMETRICS of the byte `char` and, for the bitmap
/// formats, its black box as TextOut draws the glyph (`glyph_bitmap`),
/// each row's bytes padded to a DWORD: a bit a pixel for GGO_BITMAP,
/// leftmost in the top bit, and a byte a pixel for the grey formats,
/// at their most for a lit pixel and 0 for another. It returns the
/// bitmap's size, with a buffer too small for it as well, which it leaves
/// alone. That size is 0 for GGO_METRICS and for a glyph without ink, as
/// the space's, whose black box is empty. All as on Windows 98 SE
/// (fixtures/probe-rasterizer-caps). The metrics are in device units, the
/// bitmap's pixels, the advance too, whatever the DC's mapping mode.
///
/// A raster font has no outlines and fails with ERROR_INVALID_PARAMETER,
/// as on Windows 98 SE, and so does a glyph index (GGO_GLYPH_INDEX) past
/// the font's last. So does here a format with the outlines themselves
/// (GGO_NATIVE, GGO_BEZIER) or a transformation other than the identity,
/// which the drawn glyphs don't have. Outpost 2 builds its own font from
/// Arial's GGO_BITMAP glyphs, and Soldiers of Anarchy from
/// GGO_GRAY8_BITMAP ones, by the indices that GetCharacterPlacementA gives.
pub fn get_glyph_outline(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let &[hdc, ch, format, metrics, size, buffer, mat2] = args else {
        unreachable!()
    };
    let glyph = glyph_outline(cpu, hdc, ch, format);
    let Some((box_and_cell, bits)) = glyph.filter(|_| metrics != 0 && mat2 != 0) else {
        set_error(cpu, ERROR_INVALID_PARAMETER);
        return Some(GDI_ERROR);
    };
    let mut m = [0u8; 16];
    cpu.bus.guest_read_bytes(mat2, &mut m);
    if cpu.bus.guest_faulted() {
        return None;
    }
    if m != IDENTITY_MAT2 {
        return Some(GDI_ERROR);
    }
    if !cpu.bus.guest_probe(metrics, 20, true) {
        return None;
    }
    let [width, height, x, y, advance] = box_and_cell;
    let gm = [width, height, x, y, advance as u16 as i32].map(|v| v as u32);
    write_words(cpu, metrics, &gm);
    if format & !GGO_GLYPH_INDEX == GGO_METRICS {
        return Some(0);
    }
    if buffer == 0 || (size as usize) < bits.len() {
        return Some(bits.len() as u32);
    }
    if !cpu.bus.guest_probe(buffer, bits.len(), true) {
        return None;
    }
    cpu.bus.guest_write_bytes(buffer, &bits);
    Some(bits.len() as u32)
}

/// The black box, origin and advance of GLYPHMETRICS, and the bitmap, of
/// the character `ch` in GetGlyphOutline's `format`. None for a raster
/// font, or a format that isn't a bitmap's or the metrics alone.
pub fn glyph_outline(cpu: &mut Cpu, hdc: u32, ch: u32, format: u32) -> Option<([i32; 5], Vec<u8>)> {
    let levels = match format & !GGO_GLYPH_INDEX {
        GGO_METRICS | GGO_BITMAP => 0,
        GGO_GRAY2_BITMAP => 4,
        GGO_GRAY4_BITMAP => 16,
        GGO_GRAY8_BITMAP => 64,
        _ => return None,
    };
    let (_, f) = font_of(cpu, hdc)?;
    if !f.truetype_face {
        return None;
    }
    let byte_of = |known: Vec<u16>| known.iter().position(|&k| k == ch as u16);
    let indices = (format & GGO_GLYPH_INDEX != 0).then(|| f.glyph_indices());
    let g = if let Some(Some(known)) = indices {
        match byte_of(known) {
            Some(b) => glyph_bitmap(&f, b as u8),
            None => plotted(&f, &f.glyph_of_index(ch as u16)?),
        }
    } else if f.page.dbcs().is_some() {
        char_bitmap(cpu, &f, ch)
    } else {
        f.glyph_bitmap(ch, false)
    };
    let (x, y) = if g.width == 0 { (0, 0) } else { g.origin };
    let height = if g.width == 0 { 0 } else { g.height as i32 };
    let box_and_cell = [g.width as i32, height, x, y, g.advance];
    Some((box_and_cell, glyph_rows(&g, levels)))
}

/// The glyph `g`'s black box as GetGlyphOutline's bitmap formats have it
/// (`get_glyph_outline`): with `levels` 0 a bit a pixel, else a byte a
/// pixel, `levels` for a lit one. Each row is padded to a DWORD. Empty
/// for a glyph without ink.
fn glyph_rows(g: &GlyphBitmap, levels: u8) -> Vec<u8> {
    let (w, h) = (g.width as usize, g.height as usize);
    let row = w.div_ceil(8);
    let lit = |x: usize, y: usize| g.bits[y * row + x / 8] & 0x80 >> (x % 8) != 0;
    if levels == 0 {
        let pitch = w.div_ceil(32) * 4;
        let mut out = vec![0u8; pitch * h];
        for y in 0..h {
            out[y * pitch..y * pitch + row].copy_from_slice(&g.bits[y * row..(y + 1) * row]);
        }
        return out;
    }
    let pitch = w.div_ceil(4) * 4;
    let mut out = vec![0u8; pitch * h];
    for y in 0..h {
        for x in 0..w {
            if lit(x, y) {
                out[y * pitch + x] = levels;
            }
        }
    }
    out
}

/// The size of OUTLINETEXTMETRICA without the strings after it.
const OUTLINETEXTMETRICA_SIZE: usize = 212;

/// GetOutlineTextMetricsA(hdc, size, otm): for a TrueType font (an added
/// file's, or Arial, Times New Roman or Courier New) the
/// OUTLINETEXTMETRICA and its four names after it (`outline_text_metric`).
/// Without a buffer it returns the size they take. With one it copies as
/// much as `size` holds and returns TRUE: a program that asks for the
/// structure alone (Outpost 2) gets it with the names' offsets past its
/// end. A raster font has none, and the call returns 0 with
/// ERROR_INVALID_PARAMETER. All as on Windows 98 SE
/// (fixtures/probe-rasterizer-caps).
pub fn get_outline_text_metrics(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let &[hdc, size, at] = args else {
        unreachable!()
    };
    let Some((dc, f)) = font_of(cpu, hdc) else {
        return Some(0);
    };
    if !f.truetype_face {
        set_error(cpu, ERROR_INVALID_PARAMETER);
        return Some(0);
    }
    let otm = outline_text_metric(&dc, &f);
    if at == 0 {
        return Some(otm.len() as u32);
    }
    let n = (size as usize).min(otm.len());
    if !cpu.bus.guest_probe(at, n, true) {
        return None;
    }
    cpu.bus.guest_write_bytes(at, &otm[..n]);
    Some(TRUE)
}

/// The OUTLINETEXTMETRICA of the TrueType font `f` in the DC `dc`,
/// followed by the family's, the face's, the style's and the full name.
/// Its TEXTMETRIC is GetTextMetricsA's. The rest comes from the font
/// file's OS/2, hhea, head and post tables, scaled to the font's size,
/// 0 where the file lacks the table. The cap and x heights are the half
/// and the quarter of the em, as Windows 98 SE gives them for every font
/// probed (fixtures/probe-rasterizer-caps).
fn outline_text_metric(dc: &Dc, f: &Realized) -> Vec<u8> {
    let lw = |w: i32| w.signum() * to_logical_width(dc, w.abs());
    let lh = |h: i32| h.signum() * to_logical_height(dc, h.abs());
    let ppem = f.height - f.internal_leading;
    let table = |tag: &[u8; 4]| {
        let font = f.kern.as_ref().map(|(k, _)| k);
        let table = font.and_then(|k| k.table(u32::from_le_bytes(*tag)));
        table.unwrap_or_default().0
    };
    let japanese = f.japanese.map(|(i, _)| japanese::tables(i));
    let [os2, hhea, head, post] = match &japanese {
        Some(tables) => tables.each_ref().map(|t| &t[..]),
        None => [b"OS/2", b"hhea", b"head", b"post"].map(table),
    };
    let int = |t: &[u8], at: usize| {
        t.get(at..at + 2)
            .map_or(0, |b| i16::from_be_bytes([b[0], b[1]]) as i32)
    };
    // The em of the file the tables are from.
    let file_em = match int(head, 18) {
        em if em > 0 => em,
        _ => f.em.max(1),
    };
    // Design units in pixels, rounded, a half away from zero.
    let scaled = |v: i32, ppem: i32| {
        let em = file_em as i64;
        let twice = 2 * v as i64 * ppem as i64;
        ((twice + v.signum() as i64 * em) / (2 * em)) as i32
    };
    let x_ppem = match f.japanese {
        Some((_, x)) => x,
        None => f.kern.as_ref().map_or(ppem, |&(_, x)| x),
    };
    let across = |t: &[u8], at| lw(scaled(int(t, at), x_ppem));
    let up = |t: &[u8], at| lh(scaled(int(t, at), ppem));
    // Liberation's post tables give the underline's lower edge where the
    // fonts they stand for give the upper one: with its thickness taken off,
    // each of the five that fixtures/probe-rasterizer-caps logged has the
    // other's figure.
    let raised = match &f.kern {
        Some((KernFont::Outline(o), _)) if o.is_liberation() => int(post, 10),
        _ => 0,
    };
    // Bold and italic of a Japanese face are its one font still.
    let (bold, italic) = match f.japanese {
        Some(_) => (false, false),
        None => (f.weight >= 600, f.italic),
    };
    let style = match (bold, italic) {
        (false, false) => "Regular",
        (true, false) => "Bold",
        (false, true) => "Italic",
        (true, true) => "Bold Italic",
    };
    let full = if style == "Regular" {
        f.face.to_string()
    } else {
        format!("{} {}", f.face, style)
    };
    let mut b = Vec::with_capacity(OUTLINETEXTMETRICA_SIZE + 64);
    b.extend_from_slice(&[0; 4]);
    b.extend(text_metric(dc, f));
    b.resize(4 + TEXTMETRICA_SIZE, 0);
    // otmFiller, then the PANOSE.
    b.push(0);
    b.extend_from_slice(os2.get(32..42).unwrap_or(&[0; 10]));
    b.resize(72, 0);
    let selection = italic as u32
        | (f.underline as u32) << 1
        | (f.strike as u32) << 4
        | (bold as u32) << 5
        | ((!bold && !italic) as u32) << 6;
    let words: [i32; 35] = [
        selection as i32,
        int(os2, 8), // otmfsType
        int(hhea, 18),
        int(hhea, 20),
        italic_angle(post),
        file_em,
        up(os2, 68),
        up(os2, 70),
        up(os2, 72),
        lh(ppem / 2),
        lh(ppem / 4),
        // otmrcFontBox: left, top, right, bottom.
        across(head, 36),
        up(head, 42),
        across(head, 40),
        up(head, 38),
        up(hhea, 4),
        up(hhea, 6),
        up(hhea, 8),
        int(head, 46), // otmusMinimumPPEM
        across(os2, 10),
        up(os2, 12),
        across(os2, 14),
        up(os2, 16),
        across(os2, 18),
        up(os2, 20),
        across(os2, 22),
        up(os2, 24),
        up(os2, 26),
        up(os2, 28),
        up(post, 10),
        lh(scaled(int(post, 8) - raised, ppem)),
        0,
        0,
        0,
        0,
    ];
    for w in words {
        b.extend_from_slice(&w.to_le_bytes());
    }
    debug_assert_eq!(b.len(), OUTLINETEXTMETRICA_SIZE);
    // The names, each ended by a 0, and their offsets.
    let mut offsets = Vec::new();
    let style = match f.japanese {
        Some(_) => japanese::STYLE,
        None => style.as_bytes(),
    };
    let (face, full) = (face_bytes(&f.face), face_bytes(&full));
    for name in [&*face, &*full, style, &*full] {
        offsets.push(b.len() as u32);
        b.extend_from_slice(name);
        b.push(0);
    }
    for (i, o) in offsets.iter().enumerate() {
        let at = OUTLINETEXTMETRICA_SIZE - 16 + 4 * i;
        b[at..at + 4].copy_from_slice(&o.to_le_bytes());
    }
    let size = b.len() as u32;
    b[..4].copy_from_slice(&size.to_le_bytes());
    b
}

/// otmItalicAngle: tenths of a degree of the 16.16 degrees of the `post`
/// table. Times New Roman Italic's -16.33 give -164 on Windows 98 SE, the
/// only logged one that needs rounding, so it is rounded down.
fn italic_angle(post: &[u8]) -> i32 {
    let angle = post
        .get(4..8)
        .map_or(0, |b| i32::from_be_bytes([b[0], b[1], b[2], b[3]]) as i64);
    ((angle * 10) >> 16) as i32
}

/// The 16-bit OUTLINETEXTMETRIC of the font of the DC `hdc`, with its
/// names: GDI32's in words, the TEXTMETRIC in the 16-bit one's order and
/// the underscore's position before its size
/// (fixtures/probe-rasterizer-caps). None for a raster font.
pub fn outline_text_metric16(cpu: &mut Cpu, hdc: u32) -> Option<Vec<u8>> {
    let (dc, f) = font_of(cpu, hdc)?;
    if !f.truetype_face {
        return None;
    }
    let wide = outline_text_metric(&dc, &f);
    let word = |at: usize| [wide[at], wide[at + 1]];
    let mut b = vec![0; 2];
    for i in 0..8 {
        b.extend(word(4 + 4 * i));
    }
    // Italic, underlined, struck out, the characters, the pitch and
    // family, and the character set.
    b.extend_from_slice(&wide[52..55]);
    b.extend_from_slice(&wide[48..52]);
    b.extend_from_slice(&wide[55..57]);
    for i in 8..11 {
        b.extend(word(4 + 4 * i));
    }
    b.extend_from_slice(&wide[60..71]);
    for i in (0..29).chain([30, 29]) {
        b.extend(word(72 + 4 * i));
    }
    let names = &wide[OUTLINETEXTMETRICA_SIZE..];
    let moved = OUTLINETEXTMETRICA_SIZE as u32 - 114;
    for i in 0..4 {
        let at = OUTLINETEXTMETRICA_SIZE - 16 + 4 * i;
        let offset = u16::from_le_bytes(word(at)) - moved as u16;
        b.extend(offset.to_le_bytes());
    }
    debug_assert_eq!(b.len(), 114);
    b.extend_from_slice(names);
    let size = b.len() as u16;
    b[..2].copy_from_slice(&size.to_le_bytes());
    Some(b)
}

/// GetRasterizerCaps(status, size), for 16-bit programs too: a TrueType
/// rasterizer that is there and on (TT_AVAILABLE | TT_ENABLED), and the
/// system's language. Arial, Times New Roman and Courier New are drawn
/// from outlines on every machine, from Liberation's where the real
/// fonts are missing (`outlines`), so that holds whatever fonts the host
/// has. As on Windows 98 SE, a `size` below the structure's gets that
/// much of it, one of 0 gives FALSE, and a null `status` faults
/// (fixtures/probe-rasterizer-caps). The Tower (1994) doesn't start on a
/// Windows without TrueType.
pub fn get_rasterizer_caps(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let &[status, size] = args else {
        unreachable!()
    };
    // The 16-bit function's size is an int.
    if size == 0 {
        return Some(FALSE);
    }
    let [low, high, ..] = nls::current(cpu).lang_id().to_le_bytes();
    let caps = [6, 0, TT_AVAILABLE | TT_ENABLED, 0, low, high];
    let n = (size as usize).min(caps.len());
    if !cpu.bus.guest_probe(status, n, true) {
        return None;
    }
    cpu.bus.guest_write_bytes(status, &caps[..n]);
    Some(TRUE)
}

/// The error Windows 98 SE's font functions set for a file that isn't
/// there.
const ERROR_FILE_NOT_FOUND: u32 = 2;

/// AddFontResourceA(file): how many fonts it added, 0 if the file can't
/// be read, and 1 for a file added already, however many fonts it has
/// (fixtures/probe-font-module). The raster fonts of a .FON or .FNT file
/// are drawn, listed with the system's faces and chosen by their face's
/// name, and so are the TrueType fonts of a .TTF or .TTC file (`ttf`), by
/// their family's name, and those of the TrueType file a .FOT names (`fot`,
/// `scalable_file`). A file of other fonts counts as one font none of
/// whose faces is drawn: a font that asks for its face gets one GDI has.
/// So does a .FOT whose TrueType file isn't found, which Windows 98 SE
/// adds all the same.
///
/// The file is kept by its full path, which tells it is a file added
/// already, by the program or as an installed font (`load_installed`),
/// however it was named (`added_fonts`). A bare file name is looked for
/// in the current folder first, then in C:\WINDOWS\FONTS, C:\WINDOWS and
/// C:\WINDOWS\SYSTEM (`find_font_file`). The virtual file of one of
/// Windows' own fonts that C:\WINDOWS\FONTS shows (`shown_font`) counts
/// its one font and adds nothing: GDI has that face already, as Windows 98
/// has its installed fonts loaded.
pub fn add_font_resource(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    use crate::win32::winmm::mci::media::read_file;
    let Some(name) = crate::win32::user32::string_at(cpu, args[0]) else {
        return Some(0);
    };
    if name.is_empty() {
        set_error(cpu, ERROR_FILE_NOT_FOUND);
        return Some(0);
    }
    let Some((name, bytes)) = find_font_file(cpu, &name, read_file) else {
        // As Windows 98 SE sets it for a file that isn't there.
        set_error(cpu, ERROR_FILE_NOT_FOUND);
        return Some(0);
    };
    let (data_path, bytes) = font_data(cpu, &name, bytes, read_file);
    init(cpu);
    if shown_font(cpu, &data_path) {
        return Some(1);
    }
    let file = added_file(name, &bytes);
    Some(keep_file(cpu, file))
}

/// Add `file` to those added: how many fonts that is for
/// AddFontResource, 1 for a file added already or one of other fonts.
fn keep_file(cpu: &mut Cpu, file: AddedFile) -> u32 {
    let files = &mut gdi(cpu).font_files;
    let again = files.iter().any(|f| f.name.eq_ignore_ascii_case(&file.name));
    let count = (file.fonts.len() + file.truetype.len()).max(1) as u32;
    files.push(file);
    if again { 1 } else { count }
}

/// Minimal NE resource files for Windows 98 SE's standard 96-DPI raster
/// and vector .FON files in C:\WINDOWS\FONTS (probed in
/// `fixtures/probe-add-font-resource/results-win98se-86box.txt`), so
/// programs that check for or call AddFontResourceA on them succeed as on
/// Windows 98 SE without duplicating GDI's built-in faces (`shown_font`).
pub(crate) fn system_raster_font_files() -> Vec<(String, crate::memfs::Bytes)> {
    const SYSTEM_FONS: &[(&str, &str, &str)] = &[
        ("VGASYS.FON", "VGASYS", "System"),
        ("VGAFIX.FON", "VGAFIX", "Fixedsys"),
        ("VGAOEM.FON", "VGAOEM", "Terminal"),
        ("SSERIFE.FON", "SSERIFE", "MS Sans Serif"),
        ("SERIFE.FON", "SERIFE", "MS Serif"),
        ("COURE.FON", "COURE", "Courier"),
        ("SMALLE.FON", "SMALLE", "Small Fonts"),
        ("SYMBOLE.FON", "SYMBOLE", "Symbol"),
        ("MODERN.FON", "MODERN", "Modern"),
    ];
    SYSTEM_FONS
        .iter()
        .map(|&(file, module, face)| {
            let mut b = rust_dos_ne::Builder::new(module, rust_dos_ne::LIBMODULE);
            b.description(&format!("FONTRES 100,96,96 : {face}"));
            (file.to_string(), b.build().into())
        })
        .collect()
}

/// Whether the font data at the DOS path `path` is a virtual file of one
/// of Windows' own fonts that C:\WINDOWS\FONTS shows and the drive hasn't
/// (`outlines::font_files` or `system_raster_font_files`). It is the font
/// GDI draws its built-in face with, which it has already: added again,
/// its file would give a second face of the same name, drawn from the file
/// without Windows 98's widths, or one named Rust DOS for Liberation's.
fn shown_font(cpu: &Cpu, path: &str) -> bool {
    let prefix = format!("{}\\FONTS\\", crate::win32::kernel32::path::WINDOWS);
    if path.len() <= prefix.len()
        || !path[..prefix.len()].eq_ignore_ascii_case(&prefix)
        || path[prefix.len()..].contains(['\\', '/'])
    {
        return false;
    }
    cpu.bus.disk.is_system_entry(path) && cpu.bus.disk.is_file(path)
}

/// The path and the bytes of the fonts of the file at `path`, whose
/// bytes are `bytes`: the TrueType file's for a .FOT, which `read`
/// reads (`find_font_file`), else the file's own. A .FOT whose TrueType
/// file isn't there has no fonts.
fn font_data(
    cpu: &mut Cpu,
    path: &str,
    bytes: Vec<u8>,
    read: fn(&mut Cpu, &str) -> Option<Vec<u8>>,
) -> (String, Vec<u8>) {
    match super::fot::target(&bytes) {
        Some(target) => {
            find_font_file(cpu, &target, read).unwrap_or_else(|| (path.to_string(), Vec::new()))
        }
        None => (path.to_string(), bytes),
    }
}

/// The fonts of the file `name`, whose fonts are in `bytes`
/// (`font_data`), as AddFontResourceA adds them.
fn added_file(name: String, bytes: &[u8]) -> AddedFile {
    let fonts: Vec<Rc<Fnt>> = super::fnt::fonts_of_file(bytes)
        .into_iter()
        .map(Rc::new)
        .collect();
    let truetype: Vec<Rc<Ttf>> = if fonts.is_empty() {
        Ttf::fonts_of_file(bytes)
            .into_iter()
            .map(Rc::new)
            .collect()
    } else {
        Vec::new()
    };
    AddedFile {
        name,
        fonts,
        truetype,
        module: 0,
    }
}

/// The key of HKEY_LOCAL_MACHINE that lists the installed fonts, as
/// "Face (TrueType)"="FILE.TTF".
const FONTS_KEY: &str = "Software\\Microsoft\\Windows\\CurrentVersion\\Fonts";

/// Load the installed fonts, as Windows 95 and 98 do as they start: the
/// files the registry's Fonts key lists, then those of WIN.INI's
/// `[Fonts]`, where Windows 3.1 setups put theirs. A setup that installs
/// a font copies its file, records it there and adds it with
/// AddFontResourceA, which lasts until Windows ends; this is how the
/// next start of Windows has it. For the built-in Windows that start is
/// GDI's first use in each session (`super::init`).
///
/// A name without a folder is in the fonts folder, the Windows folder or
/// the system folder, looked for in that order (`installed_file`). A file
/// that isn't there is left out, as Windows leaves it. A file listed
/// twice is loaded once, and so is a TrueType file listed both as it is
/// and through a .FOT that names it, as a Windows 3.1 setup's WIN.INI
/// line and the registry may have it. The fonts go with the files
/// AddFontResourceA adds, so a state saved in the session keeps them.
pub(super) fn load_installed(cpu: &mut Cpu) {
    use crate::win32::registry::{HKEY_LOCAL_MACHINE, string_values};
    let mut names: Vec<String> = string_values(cpu, &[(HKEY_LOCAL_MACHINE, FONTS_KEY)])
        .into_iter()
        .flatten()
        .map(|(_, file)| file)
        .collect();
    let ini = crate::win32::kernel32::profile_values(cpu, b"WIN.INI", b"Fonts");
    names.extend(ini.iter().map(|v| crate::dosstr::from_bytes(v)));
    // The paths of the font data loaded (`font_data`), in capitals.
    let mut loaded: HashSet<String> = HashSet::new();
    for name in names {
        let name = name.trim();
        if name.is_empty() {
            continue;
        }
        let Some((path, bytes)) = installed_file(cpu, name) else {
            let text = format!("[W32] GDI: the installed font {name} isn't there");
            cpu.bus.log_string(&text);
            continue;
        };
        let (data_path, bytes) = font_data(cpu, &path, bytes, disk_file);
        // A setup may list Arial's file and the rest, which GDI has as
        // its built-in faces, as Encarta 97 lists its ARIAL.TTF.
        if shown_font(cpu, &data_path) || !loaded.insert(data_path.to_ascii_uppercase()) {
            continue;
        }
        let file = added_file(path, &bytes);
        gdi(cpu).font_files.push(file);
    }
}

/// The path and the bytes of the installed font file `name`: a name
/// with a folder as it is, a bare one from the first of the fonts,
/// Windows and system folders that has a real file, falling back to a
/// virtual font file shown in C:\WINDOWS\FONTS.
fn installed_file(cpu: &mut Cpu, name: &str) -> Option<(String, Vec<u8>)> {
    use crate::win32::kernel32::path::{SYSTEM, WINDOWS, full_path};
    if name.contains(['\\', '/', ':']) {
        let path = full_path(cpu, name);
        return disk_file(cpu, &path).map(|bytes| (path, bytes));
    }
    let fonts = format!("{WINDOWS}\\FONTS");
    if let Some(found) = [fonts.as_str(), WINDOWS, SYSTEM].iter().find_map(|dir| {
        let path = format!("{dir}\\{name}");
        if cpu.bus.disk.is_system_entry(&path) {
            return None;
        }
        disk_file(cpu, &path).map(|bytes| (path, bytes))
    }) {
        return Some(found);
    }
    let shown = format!("{fonts}\\{name}");
    if shown_font(cpu, &shown) {
        return disk_file(cpu, &shown).map(|bytes| (shown, bytes));
    }
    None
}

/// The bytes of the file at the DOS path `path`, read from the disk
/// itself: the system reads the installed fonts before a program runs,
/// with no file handle of a process's.
fn disk_file(cpu: &mut Cpu, path: &str) -> Option<Vec<u8>> {
    Some(cpu.bus.disk.file_data(path)?.read().ok()?.into_owned())
}

/// The full path and the bytes of the font file `name`, read with `read`:
/// a path with a folder or drive as it is, else for a bare file name, the
/// first real file in Windows 98 SE's probed search order
/// (`C:\WINDOWS\FONTS`, current folder, `C:\WINDOWS\SYSTEM`, `C:\WINDOWS`;
/// `fixtures/probe-add-font-resource/results-win98se-86box.txt`), falling
/// back to a virtual font file shown in `C:\WINDOWS\FONTS`.
fn find_font_file(
    cpu: &mut Cpu,
    name: &str,
    read: fn(&mut Cpu, &str) -> Option<Vec<u8>>,
) -> Option<(String, Vec<u8>)> {
    use crate::win32::kernel32::path::{SYSTEM, WINDOWS, full_path};
    if name.contains(['\\', '/', ':']) {
        return read(cpu, name).map(|bytes| (full_path(cpu, name), bytes));
    }
    let fonts = format!("{WINDOWS}\\FONTS");
    let direct = full_path(cpu, name);
    let candidates = [
        format!("{fonts}\\{name}"),
        direct,
        format!("{SYSTEM}\\{name}"),
        format!("{WINDOWS}\\{name}"),
    ];
    if let Some(found) = candidates.into_iter().find_map(|path| {
        if cpu.bus.disk.is_system_entry(&path) {
            return None;
        }
        read(cpu, &path).map(|bytes| (path, bytes))
    }) {
        return Some(found);
    }
    let shown = format!("{fonts}\\{name}");
    if shown_font(cpu, &shown) {
        return read(cpu, &shown).map(|bytes| (shown, bytes));
    }
    None
}

/// CreateScalableFontResourceA(hidden, fot, ttf, path): write the .FOT
/// file `fot` for the TrueType file `ttf`, which AddFontResourceA then
/// takes. The .FOT names `ttf` as it is given: with `path`, the folder
/// `ttf` is read from now, the name is usually a bare one, which
/// AddFontResourceA looks for in the Windows folders (`scalable_file`).
/// As on Windows 98 SE, a `ttf` that isn't there fails with
/// ERROR_FILE_NOT_FOUND, and one that isn't TrueType, or a `fot` that is
/// there already, fails without setting an error. QuickTime 5 installs
/// its font this way, with a full path and no `path`, each time it
/// starts. An empty `path` is no path, as for NULL: the documentation
/// asks for either with a full path in `ttf`.
pub fn create_scalable_font_resource(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    use crate::win32::kernel32;
    use crate::win32::user32::string_at;
    const GENERIC_WRITE: u32 = 0x4000_0000;
    const CREATE_NEW: u32 = 1;
    let &[hidden, fot, ttf, path] = args else {
        unreachable!()
    };
    let (Some(fot), Some(ttf)) = (string_at(cpu, fot), string_at(cpu, ttf)) else {
        set_error(cpu, ERROR_INVALID_PARAMETER);
        return Some(FALSE);
    };
    let path = if path == 0 {
        String::new()
    } else {
        let Some(path) = string_at(cpu, path) else {
            set_error(cpu, ERROR_INVALID_PARAMETER);
            return Some(FALSE);
        };
        path
    };
    let full = if path.is_empty() {
        ttf.clone()
    } else {
        format!("{}\\{}", path.trim_end_matches('\\'), ttf)
    };
    let Some(bytes) = crate::win32::winmm::mci::media::read_file(cpu, &full) else {
        set_error(cpu, ERROR_FILE_NOT_FOUND);
        return Some(FALSE);
    };
    let Some(data) = super::fot::for_truetype(&ttf, &bytes, hidden != 0) else {
        return Some(FALSE);
    };
    let Ok(handle) = kernel32::open_handle(cpu, &fot, GENERIC_WRITE, 0, CREATE_NEW) else {
        return Some(FALSE);
    };
    let written = kernel32::write_file(cpu, handle, &data);
    crate::win32::object::close(cpu, handle);
    match written {
        Ok(_) => Some(TRUE),
        Err(code) => {
            set_error(cpu, code);
            Some(FALSE)
        }
    }
}

/// RemoveFontResourceA(file): the file is found by its full path, as
/// AddFontResourceA keeps it; a bare file name follows the same search
/// order (`find_font_file`). The virtual file of one of Windows' own fonts
/// that C:\WINDOWS\FONTS shows (`shown_font`) succeeds and leaves GDI's
/// face, as AddFontResourceA added nothing for it.
pub fn remove_font_resource(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    use crate::win32::kernel32::path::{SYSTEM, WINDOWS, full_path};
    let Some(name) = crate::win32::user32::string_at(cpu, args[0]) else {
        return Some(FALSE);
    };
    if name.is_empty() {
        return Some(FALSE);
    }
    let remove_at = remove_font_file;
    let direct = full_path(cpu, &name);
    if name.contains(['\\', '/', ':']) {
        if remove_at(cpu, &direct) || shown_font(cpu, &direct) {
            return Some(TRUE);
        }
        return Some(FALSE);
    }
    let fonts = format!("{WINDOWS}\\FONTS");
    let candidates = [
        format!("{fonts}\\{name}"),
        direct,
        format!("{SYSTEM}\\{name}"),
        format!("{WINDOWS}\\{name}"),
    ];
    for path in &candidates {
        if remove_at(cpu, path) {
            return Some(TRUE);
        }
        if cpu.bus.disk.is_file(path) && !cpu.bus.disk.is_system_entry(path) {
            return Some(FALSE);
        }
    }
    let shown = format!("{fonts}\\{name}");
    Some(if shown_font(cpu, &shown) { TRUE } else { FALSE })
}

/// Take the file at `path` from those added once, with what it holds of
/// its 16-bit module: whether it was there.
fn remove_font_file(cpu: &mut Cpu, path: &str) -> bool {
    let files = &mut gdi(cpu).font_files;
    let Some(i) = files.iter().position(|f| f.name.eq_ignore_ascii_case(path)) else {
        return false;
    };
    let file = files.remove(i);
    // The handle can be another module's by now, if a program freed this
    // one more often than it loaded it.
    let held = crate::win16::module_index(cpu, file.module)
        .is_some_and(|m| crate::win16::module_path(cpu, m).eq_ignore_ascii_case(path));
    if held {
        crate::win16::module::release(cpu, file.module);
    }
    true
}

/// AddFontResource of a 16-bit program with a module's handle in place of
/// a file's name, for the module's file at `path`: how many fonts it
/// added, 1 if the file was added already, and 0 for a module without
/// fonts, as on Windows 98 SE (fixtures/probe-font-module). A .FOT's module
/// gives 1, and so does one of Windows' own fonts.
pub fn add_module_fonts(cpu: &mut Cpu, path: &str) -> u32 {
    use crate::win32::winmm::mci::media::read_file;
    let Some(bytes) = read_file(cpu, path) else {
        return 0;
    };
    let (data_path, bytes) = font_data(cpu, path, bytes, read_file);
    init(cpu);
    if shown_font(cpu, &data_path) {
        // Counted, to hold the module until it is taken away again, though
        // GDI has the fonts already.
        if data_path.eq_ignore_ascii_case(path) {
            keep_file(cpu, added_file(path.to_string(), &[]));
        }
        return 1;
    }
    let file = added_file(path.to_string(), &bytes);
    if file.fonts.is_empty() && file.truetype.is_empty() {
        return 0;
    }
    keep_file(cpu, file)
}

/// RemoveFontResource of a 16-bit program for the file at `path`, a
/// module's whose handle it gave. A .FOT's module doesn't take its font
/// away on Windows 98 SE (fixtures/probe-font-module). The module of one of
/// Windows' own files gives 0 once it was taken away as often as it was
/// added, so that a program can call this until it fails. Windows 98 SE
/// succeeds once more, and has lost its own font then. Here that stays.
pub fn remove_module_fonts(cpu: &mut Cpu, path: &str) -> bool {
    let mut files = gdi(cpu).font_files.iter();
    if files.any(|f| f.name.eq_ignore_ascii_case(path) && !f.truetype.is_empty()) {
        return false;
    }
    remove_font_file(cpu, path)
}

/// How many times a file was added, and not taken away since.
pub fn files_added(cpu: &mut Cpu) -> usize {
    gdi(cpu).font_files.len()
}

/// The file added last holds its 16-bit module, if that is loaded, until
/// RemoveFontResource takes the file away. A .FOT doesn't hold its module.
pub fn hold_module(cpu: &mut Cpu) {
    let last = gdi(cpu).font_files.last().filter(|f| f.truetype.is_empty());
    let Some(name) = last.map(|f| f.name.clone()) else {
        return;
    };
    let modules = &cpu.bus.win32.win16.modules;
    let loaded = modules.iter().find(|m| m.path.eq_ignore_ascii_case(&name));
    let Some(module) = loaded.map(|m| m.handle) else {
        return;
    };
    crate::win16::module::add_user(cpu, module);
    if let Some(file) = gdi(cpu).font_files.last_mut() {
        file.module = module;
    }
}

/// An enumeration's item for the font `i` of those files added, counting
/// through every file's (`added_font`).
const ADDED_ITEM: u32 = 1 << 16;

/// The `i`th font of those files added.
fn added_font(cpu: &mut Cpu, i: usize) -> Option<Rc<Fnt>> {
    added_fonts(&gdi(cpu).font_files).nth(i).cloned()
}

/// The enumeration's items of the fonts files added: with no `family`
/// each face once, its first size, and with one every size of that face,
/// as Windows lists raster fonts. `charset` keeps those of one character
/// set (DEFAULT_CHARSET any).
fn added_items(cpu: &mut Cpu, family: Option<&str>, charset: u8) -> Vec<u32> {
    let fonts: Vec<Rc<Fnt>> = added_fonts(&gdi(cpu).font_files).cloned().collect();
    let mut seen: Vec<&str> = Vec::new();
    let mut items = Vec::new();
    for (i, f) in fonts.iter().enumerate() {
        if charset != DEFAULT_CHARSET && f.charset != charset {
            continue;
        }
        let pick = match family {
            Some(name) => f.face.eq_ignore_ascii_case(name),
            None => !seen.iter().any(|s| s.eq_ignore_ascii_case(&f.face)),
        };
        if pick {
            seen.push(&f.face);
            items.push(ADDED_ITEM | i as u32);
        }
    }
    items
}

/// An enumeration's item for the TrueType font `i` of those files added
/// (`added_fonts_truetype`) in a character set: ADDED_TRUETYPE | i << 8
/// | charset.
const ADDED_TRUETYPE: u32 = 1 << 24;

/// The enumeration's items of the TrueType fonts files added, as Windows
/// lists TrueType families: with no `family` each family once, with one
/// each font (style) of that family. `each_set` lists each in every
/// character set it has that `charset` lets through (DEFAULT_CHARSET
/// any), as EnumFontFamiliesEx does; without it each is listed once, in
/// the character set a logical font of DEFAULT_CHARSET gets, as
/// EnumFontFamilies does.
fn added_truetype_items(
    files: &[AddedFile],
    sys: &System,
    family: Option<&str>,
    charset: u8,
    each_set: bool,
) -> Vec<u32> {
    let mut seen: Vec<&str> = Vec::new();
    let mut items = Vec::new();
    for (i, t) in added_fonts_truetype(files).enumerate().take(0xFFFF) {
        let pick = match family {
            Some(name) => t.face.eq_ignore_ascii_case(name),
            None => !seen.iter().any(|s| s.eq_ignore_ascii_case(&t.face)),
        };
        if !pick {
            continue;
        }
        let sets = if each_set {
            truetype_charsets(t)
                .into_iter()
                .filter(|&c| charset == DEFAULT_CHARSET || c == charset)
                .collect()
        } else {
            vec![truetype_charset(t, DEFAULT_CHARSET, sys)]
        };
        if !sets.is_empty() {
            seen.push(&t.face);
        }
        items.extend(
            sets.into_iter()
                .map(|c| ADDED_TRUETYPE | (i as u32) << 8 | c as u32),
        );
    }
    items
}

/// Scratch space a font enumeration's callback gets: ENUMLOGFONTEXA
/// and NEWTEXTMETRICEXA.
const ENUM_SCRATCH: u32 = 188 + 96;

/// The pixels to the em that an enumeration lists TrueType fonts at.
const ENUM_PPEM: i32 = 32;

/// Start enumerating the faces `faces` with their character sets, each
/// item a face index and a character set (face | charset << 8).
fn start_enum(cpu: &mut Cpu, items: Vec<u32>, proc: u32, param: u32) -> Option<u32> {
    if items.is_empty() {
        return Some(1);
    }
    let mut vars = vec![super::CB_FONTS, proc, param, 0];
    vars.extend(items);
    crate::win32::task::start(cpu, super::TASK_CALLBACK, vars, ENUM_SCRATCH)
}

/// Whether a file added has the face `name` in the character set
/// `charset`, or in any with None, where a font of the face is realized
/// from the file (`realized_of`): a built-in face of that name isn't
/// listed there, as Windows has the face from the file only. That is how
/// a WIN.INI of Windows 3.1 lists `SSERIFE.FON` and `ARIAL.FOT`, and how
/// Encarta 97 lists its own ARIAL.TTF in the registry. A TrueType font
/// has the face in every character set, as `added_truetype` picks it
/// whatever the logical font asks for; a raster font in its own, as
/// `file_sizes` picks it.
fn added_face_has(files: &[AddedFile], name: &str, charset: Option<u8>) -> bool {
    let named = |face: &str| face.eq_ignore_ascii_case(name);
    files.iter().any(|file| {
        file.truetype.iter().any(|t| named(&t.face))
            || file
                .fonts
                .iter()
                .any(|f| named(&f.face) && charset.is_none_or(|c| c == f.charset))
    })
}

/// A font GDI has, as a list of them to choose from needs it
/// (`listed_fonts`).
#[derive(Clone, Debug)]
pub struct ListedFont {
    /// The name a LOGFONT has for it, a char for each of its bytes
    /// (`dosstr`).
    pub name: String,
    pub truetype: bool,
    /// As a LOGFONT has them.
    pub pitch_family: u8,
    /// Its styles that are fonts of their own.
    pub styles: Vec<ListedStyle>,
    pub charsets: Vec<u8>,
    /// A raster font's sizes in points, lowest first; none for a TrueType
    /// font, which has every size.
    pub points: Vec<i32>,
}

/// A style of a `ListedFont`.
#[derive(Clone, Debug)]
pub struct ListedStyle {
    /// A char for each byte, as `ListedFont::name`.
    pub name: String,
    pub weight: i32,
    /// Whether it is a bold font. A TrueType font says so itself, not by
    /// its weight: Arial Black's one style, of the weight 900, is a
    /// Regular that a Bold is made of (fixtures/probe-font-dialog).
    pub bold: bool,
    pub italic: bool,
}

/// The name of the face `face` as a LOGFONT has it: the bytes a program
/// gets (`face_bytes`), as many as fit, a char for each (`dosstr`).
fn listed_name(face: &str) -> String {
    let name = face_bytes(face);
    crate::dosstr::from_bytes(&name[..name.len().min(31)])
}

/// The name of a style that has none of its own.
fn style_name(bold: bool, italic: bool) -> &'static str {
    match (bold, italic) {
        (false, false) => "Regular",
        (true, false) => "Bold",
        (false, true) => "Italic",
        (true, true) => "Bold Italic",
    }
}

/// The fonts GDI has, those of the files added included, each face once,
/// in no particular order. A face that a file added has is that file's
/// (`added_face_has`).
pub fn listed_fonts(cpu: &mut Cpu) -> Vec<ListedFont> {
    let sys = System::of(cpu);
    listed(&sys, &gdi(cpu).font_files)
}

/// `listed_fonts` of the system `sys` with the files `files` added.
fn listed(sys: &System, files: &[AddedFile]) -> Vec<ListedFont> {
    // A raster font's size: its characters' height at 96 pixels an inch.
    let points = |height: i32, internal: i32| ((height - internal) * 72 + 48) / 96;
    let mut list: Vec<ListedFont> = Vec::new();
    for i in faces_named(sys, None) {
        let face = &FACES[i];
        if added_face_has(files, face.name, None) {
            continue;
        }
        let charsets = sys.sets(i);
        let truetype = face.truetype.is_some() || matches!(face.charset, Sets::Japanese(_));
        let mut sizes: Vec<i32> = Vec::new();
        if !truetype {
            for &charset in &charsets {
                let page = sys.code_page(charset);
                for r in raster_sizes(i, charset, page) {
                    let r = raster(r, page);
                    sizes.push(points(r.height, r.internal));
                }
            }
        }
        let style = |&s: &usize| {
            let (bold, italic) = (s & 1 != 0 || face.weight >= 600, s & 2 != 0);
            ListedStyle {
                name: style_name(bold, italic).into(),
                weight: if s & 1 != 0 { 700 } else { face.weight },
                bold,
                italic,
            }
        };
        list.push(ListedFont {
            name: listed_name(face.name),
            truetype,
            pitch_family: face.pitch_family,
            styles: enum_styles(i, true).iter().map(style).collect(),
            charsets,
            points: sizes,
        });
    }
    for t in added_fonts_truetype(files) {
        let name = listed_name(&t.face);
        let style = ListedStyle {
            name: crate::dosstr::from_bytes(t.style.as_bytes()),
            weight: t.weight,
            bold: t.bold,
            italic: t.italic,
        };
        match list.iter_mut().find(|l| l.name.eq_ignore_ascii_case(&name)) {
            Some(l) => l.styles.push(style),
            None => list.push(ListedFont {
                name,
                truetype: true,
                pitch_family: t.pitch_family,
                styles: vec![style],
                charsets: truetype_charsets(t),
                points: Vec::new(),
            }),
        }
    }
    for f in added_fonts(files) {
        let name = listed_name(&f.face);
        let found = list.iter().position(|l| l.name.eq_ignore_ascii_case(&name));
        let at = found.unwrap_or_else(|| {
            list.push(ListedFont {
                name,
                truetype: false,
                pitch_family: file_pitch(f),
                styles: Vec::new(),
                charsets: Vec::new(),
                points: Vec::new(),
            });
            list.len() - 1
        });
        let l = &mut list[at];
        // A TrueType font of the same name is the one used.
        if l.truetype {
            continue;
        }
        l.points.push(points(f.height, f.internal));
        if !l.charsets.contains(&f.charset) {
            l.charsets.push(f.charset);
        }
        let (bold, italic) = (f.weight >= 600, f.italic);
        if !l
            .styles
            .iter()
            .any(|s| (s.bold, s.italic) == (bold, italic))
        {
            l.styles.push(ListedStyle {
                name: style_name(bold, italic).into(),
                weight: f.weight,
                bold,
                italic,
            });
        }
    }
    for l in &mut list {
        l.points.sort_unstable();
        l.points.dedup();
    }
    list
}

/// The faces in the order Windows 98 SE lists them in
/// (fixtures/probe-rasterizer-caps): MS Serif comes before MS Sans Serif,
/// the Japanese faces before Arial, and Courier New before Times New
/// Roman.
const LISTED: [usize; 15] = [0, 1, 2, 4, 3, 5, 6, 10, 11, 12, 13, 14, 7, 9, 8];
const _: () = assert!(LISTED.len() == FACES.len());

/// The faces of the system `sys` whose name is `family`, or all of them
/// with none.
fn faces_named(sys: &System, family: Option<&str>) -> Vec<usize> {
    LISTED
        .into_iter()
        .filter(|&i| !sys.sets(i).is_empty())
        .filter(|&i| family.is_none_or(|f| f.eq_ignore_ascii_case(FACES[i].name)))
        .collect()
}

/// An enumeration's item: the face `fi` in the style `style` (1 bold, 2
/// italic, 3 both) and the character set `charset`.
fn enum_item(fi: usize, style: usize, charset: u8) -> u32 {
    fi as u32 | (style as u32) << 4 | (charset as u32) << 8
}

/// The styles an enumeration lists the face `fi` in, in Windows 98's
/// order: each font of a TrueType face when the program names the face,
/// else its regular one. The raster faces have one.
fn enum_styles(fi: usize, named: bool) -> &'static [usize] {
    if named && FACES[fi].truetype.is_some() {
        &[0, 1, 3, 2]
    } else {
        &[0]
    }
}

/// EnumFontFamiliesA(hdc, family, proc, param), and EnumFontsA.
pub fn enum_font_families(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    if gdi(cpu).dc(args[0]).is_none() {
        set_error(cpu, ERROR_INVALID_HANDLE);
        return Some(0);
    }
    let family = if args[1] == 0 {
        None
    } else {
        crate::win32::user32::bytes_at(cpu, args[1]).map(|b| face_name(&b))
    };
    // Each face once, in its first character set: the system's where it
    // has it. A face a file added has is listed from the file.
    let sys = System::of(cpu);
    let files = &gdi(cpu).font_files;
    let mut items: Vec<u32> = faces_named(&sys, family.as_deref())
        .into_iter()
        .filter(|&i| !added_face_has(files, FACES[i].name, None))
        .flat_map(|i| {
            enum_styles(i, family.is_some())
                .iter()
                .map(move |&s| enum_item(i, s, sys.sets(i)[0]))
        })
        .collect();
    items.extend(added_items(cpu, family.as_deref(), DEFAULT_CHARSET));
    items.extend(added_truetype_items(
        &gdi(cpu).font_files,
        &sys,
        family.as_deref(),
        DEFAULT_CHARSET,
        false,
    ));
    start_enum(cpu, items, args[2], args[3])
}

/// EnumFontFamiliesExA(hdc, logfont, proc, param, flags): the faces of
/// the LOGFONT's name and character set, either of which may be any.
pub fn enum_font_families_ex(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    if gdi(cpu).dc(args[0]).is_none() {
        set_error(cpu, ERROR_INVALID_HANDLE);
        return Some(0);
    }
    let mut b = vec![0u8; 60];
    cpu.bus.guest_read_bytes(args[1], &mut b);
    if cpu.bus.guest_faulted() {
        return None;
    }
    let log = Log::of(&b);
    let family = (!log.face.is_empty()).then_some(log.face.as_str());
    // A face in each of its character sets, or in the one asked for,
    // but those a file added has the face in, which are listed from
    // the file.
    let sys = System::of(cpu);
    let files = &gdi(cpu).font_files;
    let mut items: Vec<u32> = faces_named(&sys, family)
        .into_iter()
        .flat_map(|i| {
            enum_styles(i, family.is_some())
                .iter()
                .flat_map(move |&s| sys.sets(i).into_iter().map(move |c| (i, s, c)))
        })
        .filter(|&(i, _, c)| {
            (log.charset == DEFAULT_CHARSET || c == log.charset)
                && !added_face_has(files, FACES[i].name, Some(c))
        })
        .map(|(i, s, c)| enum_item(i, s, c))
        .collect();
    items.extend(added_items(cpu, family, log.charset));
    items.extend(added_truetype_items(
        &gdi(cpu).font_files,
        &sys,
        family,
        log.charset,
        true,
    ));
    start_enum(cpu, items, args[2], args[3])
}

/// The next face of a font enumeration (gdi32::callback_step's): its
/// ENUMLOGFONTEXA and NEWTEXTMETRICEXA to the callback.
pub fn enum_callback(cpu: &mut Cpu, t: &mut Task, at: usize) -> Next {
    let Some(&item) = t.vars.get(CB_LIST + at) else {
        return Next::Done(1);
    };
    t.set(CB_AT, at as u32 + 1);
    let sys = System::of(cpu);
    let mut truetype = None;
    // The style of a built-in TrueType face's font.
    let mut style_of = None;
    let (mut log_bytes, f) = if item & ADDED_TRUETYPE != 0 {
        let files = &gdi(cpu).font_files;
        let Some(t) = added_fonts_truetype(files)
            .nth((item >> 8 & 0xFFFF) as usize)
            .cloned()
        else {
            return Next::Done(1);
        };
        // lfHeight is the cell's height.
        let mut b = logfont(0, 0, t.weight, item as u8, t.pitch_family, &t.face);
        b[20] = if t.italic { 0xFF } else { 0 };
        let Some(f) = realize_added_truetype(files, &Log::of(&b), &sys, -ENUM_PPEM, 0) else {
            return Next::Done(1);
        };
        b[0..4].copy_from_slice(&f.height.to_le_bytes());
        truetype = Some(t);
        (b, f)
    } else if item & ADDED_ITEM != 0 {
        let Some(font) = added_font(cpu, (item & 0xFFFF) as usize) else {
            return Next::Done(1);
        };
        let mut b = logfont(font.height, 0, font.weight, font.charset, 0, &font.face);
        b[20] = font.italic as u8;
        b[21] = font.underline as u8;
        b[22] = font.strike as u8;
        let log = Log::of(&b);
        let Some(f) = realize_file(&log, &sys, &[font], log.height, 0) else {
            return Next::Done(1);
        };
        b[27] = f.pitch_family;
        (b, f)
    } else {
        let face = &FACES[(item & 0xF) as usize % FACES.len()];
        let charset = (item >> 8) as u8;
        let (bold, italic) = (item & 0x10 != 0, item & 0x20 != 0);
        // A TrueType font is listed 32 pixels to the em.
        let height = if let Some(family) = face.truetype {
            style_of = Some(truetype::style(family, bold, italic));
            -ENUM_PPEM
        } else if let Sets::Japanese(_) = face.charset {
            -ENUM_PPEM
        } else {
            face.cell
        };
        let weight = if bold { 700 } else { face.weight };
        let mut b = logfont(height, 0, weight, charset, face.pitch_family, face.name);
        // Windows gives FFh for an italic font.
        b[20] = if italic { 0xFF } else { 0 };
        let mut f = realize_with(&Log::of(&b), &sys, height, 0, &mut |style| {
            outlines::of(cpu, style)
        });
        if let Some(style) = style_of {
            (f.height, f.ascent) = truetype::listed_height(style, ENUM_PPEM);
            f.descent = f.height - f.ascent;
            f.internal_leading = f.height - ENUM_PPEM;
        }
        b[0..4].copy_from_slice(&f.height.to_le_bytes());
        (b, f)
    };
    let charset = f.charset;
    // OUT_STRING_PRECIS, CLIP_STROKE_PRECIS and DRAFT_QUALITY for a
    // raster font; OUT_STROKE_PRECIS, CLIP_STROKE_PRECIS and
    // DRAFT_QUALITY for a TrueType one.
    let is_truetype = truetype.is_some() || style_of.is_some() || f.japanese.is_some();
    let precision = if is_truetype { [3, 2, 1] } else { [1, 2, 1] };
    log_bytes[24..27].copy_from_slice(&precision);
    log_bytes[4..8].copy_from_slice(&f.average_width().to_le_bytes());
    let mut elf = log_bytes;
    // A TrueType font's full name and style are its name table's.
    let style = match (f.italic, f.weight >= 600) {
        (false, false) => "Regular",
        (false, true) => "Bold",
        (true, false) => "Italic",
        (true, true) => "Bold Italic",
    };
    let mut full = match &truetype {
        Some(t) => t.full_name.as_bytes().to_vec(),
        None if style_of.is_some() && style != "Regular" => {
            format!("{} {style}", f.face).into_bytes()
        }
        None => face_bytes(&f.face).into_owned(),
    };
    full.resize(64, 0);
    full[63] = 0;
    elf.extend_from_slice(&full);
    let mut style = match &truetype {
        Some(t) => t.style.as_bytes().to_vec(),
        None => style.as_bytes().to_vec(),
    };
    style.resize(32, 0);
    style[31] = 0;
    elf.extend_from_slice(&style);
    let mut script = match nls::charset(charset) {
        _ if charset == OEM_CHARSET => b"OEM/DOS".to_vec(),
        Some(c) => c.script.as_bytes().to_vec(),
        None => b"Western".to_vec(),
    };
    script.resize(32, 0);
    elf.extend_from_slice(&script);
    let identity = Dc::new(dc::DISPLAY);
    let mut ntm = text_metric(&identity, &f);
    // NEWTEXTMETRICA starts with a TEXTMETRICA, padding included, so
    // ntmFlags is at 56.
    ntm.resize(TEXTMETRICA_SIZE, 0);
    // A list has 1Eh as the first character of these fonts, and
    // GetTextMetrics 1Fh. For a symbol font the list has 1Fh
    // (fixtures/probe-rasterizer-caps).
    if is_truetype && charset != SYMBOL_CHARSET {
        ntm[44] = 0x1E;
    }
    // ntmFlags (NTM_ITALIC, NTM_BOLD, else NTM_REGULAR), ntmSizeEM,
    // ntmCellHeight, ntmAvgWidth, then the FONTSIGNATURE. A TrueType
    // font's sizes are in its design units, and a raster font has 0 in all
    // four.
    let flags: u32 = match (f.italic, f.weight >= 600) {
        _ if !is_truetype => 0,
        (false, false) => 0x40,
        (italic, bold) => italic as u32 | (bold as u32) << 5,
    };
    let (em, cell, average) = match (&truetype, style_of) {
        (Some(t), _) => t.design_sizes(),
        (None, Some(style)) => truetype::design_sizes(style),
        (None, None) if f.japanese.is_some() => {
            japanese::design_sizes(f.japanese.map_or(0, |(face, _)| face))
        }
        (None, None) => (0, 0, 0),
    };
    for v in [flags, em as u32, cell as u32, average as u32] {
        ntm.extend_from_slice(&v.to_le_bytes());
    }
    // The FONTSIGNATURE: no Unicode ranges, the face's code pages.
    let csb = match &truetype {
        Some(t) if t.code_pages != 0 => t.code_pages,
        _ => f.csb,
    };
    ntm.resize(72 + 16, 0);
    ntm.extend_from_slice(&csb.to_le_bytes());
    ntm.resize(96, 0);
    let font_type = if is_truetype {
        TRUETYPE_FONTTYPE
    } else {
        RASTER_FONTTYPE
    };
    let s = t.scratch;
    cpu.bus.guest_write_bytes(s, &elf);
    cpu.bus.guest_write_bytes(s + 188, &ntm);
    Next::call(t.var(CB_PROC), &[s, s + 188, font_type, t.var(CB_PARAM)], 1)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn realize(log: &Log, h: i32, w: i32) -> Realized {
        super::realize(log, &System::WESTERN, h, w)
    }

    /// The Japanese Windows' system locale.
    fn japanese() -> System {
        System {
            charset: nls::SHIFTJIS_CHARSET,
            oem: CodePage::by_number(932).unwrap(),
        }
    }

    /// The faces Japanese Windows 98 SE takes for a font 16 pixels to the
    /// em (fixtures/probe-japanese-faces).
    #[test]
    fn japanese_windows_maps_fonts_to_its_own_faces() {
        let at = |h: i32, weight: i32, name: &str, charset: u8, precision: u8, pitch: u8| {
            let mut log = logfont(h, 0, weight, charset, pitch, name);
            log[24] = precision;
            let f = super::realize(&Log::of(&log), &japanese(), h, 0);
            (f.face.to_string(), f.charset)
        };
        let pick = |name: &str, charset, precision, pitch| {
            at(-16, 400, name, charset, precision, pitch)
        };
        let [gothic, p_gothic, ui_gothic, _, p_mincho] =
            std::array::from_fn(|i| japanese::FACES[i].name);
        let sjis = nls::SHIFTJIS_CHARSET;
        for name in ["No Such Font", "MS Gothic", "", "MS Sans Serif", "Arial"] {
            for (pitch, face) in [(0, p_gothic), (0x31, gothic), (0x10, p_mincho)] {
                assert_eq!(pick(name, sjis, 0, pitch), (face.into(), sjis), "{name}");
            }
        }
        for (pitch, face) in [(0, p_gothic), (0x31, gothic), (0x10, p_mincho)] {
            let picked = pick("No Such Font", DEFAULT_CHARSET, OUT_TT_PRECIS, pitch);
            assert_eq!(picked, (face.into(), sjis));
        }
        for pitch in [0x20, 0x22] {
            let picked = pick("No Such Font", DEFAULT_CHARSET, OUT_TT_PRECIS, pitch);
            assert_eq!(picked, ("Arial".into(), ANSI_CHARSET));
        }
        // Terminal at 16 by 12 is for that width alone.
        let log = Log::of(&logfont(16, 0, 400, DEFAULT_CHARSET, 0x11, "No Such Font"));
        let f = super::realize(&log, &japanese(), 16, 0);
        assert_eq!(f.charset, sjis);
        // An italic one of an unknown name is a Western font, and Arial
        // Bold is no bolder as a Japanese face.
        for (pitch, face) in [(0, "Arial"), (0x01, "Courier New"), (0x10, "Times New Roman")] {
            let mut log = logfont(-13, 0, 400, DEFAULT_CHARSET, pitch, "No Such Font");
            log[20] = 1;
            let f = super::realize(&Log::of(&log), &japanese(), -13, 0);
            assert_eq!((&f.face[..], f.charset), (face, ANSI_CHARSET));
        }
        let average = |name: &str| {
            let log = logfont(-13, 0, 400, sjis, 0, name);
            super::realize(&Log::of(&log), &japanese(), -13, 0).average
        };
        assert_eq!(average("Arial Bold"), average("Arial"));
        // An unknown name: the pitch and family, the height, the weight,
        // the precision and the font.
        let ansi = |name: &str| (name.to_string(), ANSI_CHARSET);
        let own = |name: &str| (name.to_string(), sjis);
        for (pitch, h, weight, precision, font) in [
            (0x00, -12, 400, 0, own(p_gothic)),
            (0x00, -16, 400, 0, ansi("MS Serif")),
            (0x00, -18, 400, 0, own("System")),
            (0x00, -7, 400, 0, ansi("Small Fonts")),
            (0x00, 20, 400, 0, ansi("MS Sans Serif")),
            (0x20, -16, 400, 0, ansi("MS Sans Serif")),
            (0x20, -13, 700, 0, ansi("System")),
            (0x01, -8, 400, 0, own("Small Fonts")),
            (0x01, 15, 400, 0, ansi("Fixedsys")),
            (0x00, 22, 400, 0, own(p_gothic)),
            (0x01, -14, 400, 0, own(gothic)),
            (0x01, -13, 400, 0, ansi("Courier")),
            (0x10, 12, 400, 0, own(p_mincho)),
            (0x20, -12, 400, 0, ansi("Arial")),
            (0x30, -16, 400, 0, own(p_gothic)),
            (0x41, -16, 400, 0, own("Fixedsys")),
            (0x00, -11, 700, 0, ansi("Arial")),
            (0x01, -16, 700, OUT_TT_PRECIS, ansi("Courier New")),
            (0x10, -16, 700, OUT_TT_PRECIS, ansi("Times New Roman")),
            (0x32, -16, 700, OUT_TT_PRECIS, own(p_gothic)),
        ] {
            let picked = at(h, weight, "No Such Font", DEFAULT_CHARSET, precision, pitch);
            assert_eq!(picked, font, "{pitch:02X} {h} {weight}");
        }
        for (pitch, h, face) in [
            (0x20, -16, "System"),
            (0x22, -24, "System"),
            (0x21, -16, "Fixedsys"),
            (0x20, -8, "Small Fonts"),
            (0x20, -12, p_gothic),
            (0x22, -32, p_gothic),
        ] {
            let picked = at(h, 400, "MS Sans Serif", sjis, 0, pitch);
            assert_eq!(picked, own(face), "{pitch:02X} {h}");
        }
        // Character sets that no font has.
        for charset in [77, 129, nls::GB2312_CHARSET, nls::CHINESEBIG5_CHARSET] {
            let picked = pick("No Such Font", charset, 0, 0);
            assert_eq!(picked, ansi("MS Serif"));
            let picked = pick("No Such Font", charset, OUT_TT_PRECIS, 0);
            assert_eq!(picked, own(p_gothic));
        }
        // 160 logical units that are 16 pixels, a size of MS Serif.
        let log = Log::of(&logfont(-160, 0, 400, DEFAULT_CHARSET, 0, "No Such Font"));
        assert_eq!(super::realize(&log, &japanese(), -16, 0).face, "MS Serif");
        for face in ["System", "Fixedsys"] {
            assert_eq!(pick(face, ANSI_CHARSET, 0, 0), ansi(face));
        }
        // Windows has a font of each of these names.
        for (name, face) in [
            ("Symbol", "MS Sans Serif"),
            ("Wingdings", "MS Sans Serif"),
            ("Marlett", "MS Sans Serif"),
            ("Tahoma", "Arial"),
            ("Tms Rmn", "MS Serif"),
        ] {
            let picked = pick(name, DEFAULT_CHARSET, 0, 0);
            assert_eq!(picked, ansi(face), "{name}");
        }
        // The character set that a font reports finds the same font again.
        for name in ["Arial", "Times New Roman", "MS Sans Serif", "Courier"] {
            for charset in [DEFAULT_CHARSET, ANSI_CHARSET] {
                let picked = pick(name, charset, 0, 0);
                assert_eq!(picked, (name.into(), ANSI_CHARSET));
            }
        }
        let small = pick("Small Fonts", sjis, 0, 0);
        assert_eq!(small, ("Small Fonts".into(), sjis));
        let western = pick(gothic, ANSI_CHARSET, 0, 0);
        assert_eq!(western, ("MS Serif".into(), ANSI_CHARSET));
        for face in [gothic, ui_gothic] {
            for charset in [DEFAULT_CHARSET, sjis] {
                assert_eq!(pick(face, charset, 0, 0x10), (face.into(), sjis));
            }
        }
        assert_eq!(pick("System", sjis, 0, 0), ("System".into(), sjis));
        let sans = pick("MS Sans Serif", ANSI_CHARSET, 0, 0);
        assert_eq!(sans, ("MS Sans Serif".into(), ANSI_CHARSET));
    }

    /// The face Windows 98 SE takes for a font of no face it has, with
    /// Arial and Courier New for its Tahoma and Lucida Console
    /// (fixtures/probe-japanese-faces). The Tower II (1998) asks for a
    /// Japanese face 15 pixels high with OUT_TT_PRECIS, and ends with an
    /// assertion if its text comes out wider than the face's cells.
    #[test]
    fn an_unknown_name_gets_the_face_windows_98_takes() {
        let pick = |charset: u8, precision: u8, pitch: u8, weight: i32, height: i32, width: i32| {
            let mut log = logfont(height, width, weight, charset, pitch, "No Such Font");
            log[24] = precision;
            let f = realize(&Log::of(&log), height, width);
            (f.face.to_string(), f.height, f.average)
        };
        let is = |got: (String, i32, i32), face: &str, height: i32, average: i32| {
            assert_eq!(got, (face.to_string(), height, average));
        };
        // DEFAULT_CHARSET: a raster font of the very size, regular and of
        // its own width, else a TrueType one.
        is(pick(1, 0, 0, 400, -16, 0), "MS Serif", 19, 8);
        is(pick(1, 0, 0x01, 400, -16, 0), "Courier", 16, 9);
        is(pick(1, 0, 0x01, 400, 20, 0), "Courier", 20, 12);
        is(pick(1, 0, 0x01, 400, 0, 0), "Courier", 16, 9);
        is(pick(1, 0, 0x01, 400, -16, 9), "Courier", 16, 9);
        is(pick(1, 0, 0x01, 400, -12, 0), "Fixedsys", 15, 8);
        is(pick(1, 0, 0x01, 400, 16, 12), "Terminal", 16, 12);
        is(pick(1, 0, 0x10, 400, -8, 0), "MS Serif", 10, 4);
        is(pick(1, 0, 0x20, 400, -16, 0), "MS Sans Serif", 20, 8);
        is(pick(1, 0, 0x20, 400, 0, 0), "MS Sans Serif", 20, 8);
        is(pick(1, 0, 0, 400, -8, 0), "Small Fonts", 10, 4);
        is(pick(1, 0, 0, 400, 24, 0), "MS Sans Serif", 24, 9);
        is(pick(1, 0, 0, 400, 0, 0), "MS Serif", 19, 8);
        is(pick(1, 0, 0x10, 400, -16, 8), "MS Serif", 19, 8);
        is(pick(1, 0, 0, 700, -13, 0), "System", 16, 7);
        let face = |charset, precision, pitch, weight, height, width| {
            pick(charset, precision, pitch, weight, height, width).0
        };
        assert_eq!(face(1, 0, 0, 400, -12, 0), "Arial");
        assert_eq!(face(1, 0, 0x01, 400, -14, 0), "Courier New");
        assert_eq!(face(1, 0, 0x32, 400, -14, 0), "Courier New");
        assert_eq!(face(1, 0, 0x10, 400, 30, 0), "Times New Roman");
        assert_eq!(face(1, 0, 0x10, 400, -16, 6), "Times New Roman");
        assert_eq!(face(1, 0, 0x01, 700, -13, 0), "Courier New");
        // OUT_TT_PRECIS: a TrueType one always.
        assert_eq!(face(1, OUT_TT_PRECIS, 0, 400, -16, 0), "Arial");
        assert_eq!(face(128, OUT_TT_PRECIS, 0x01, 400, -16, 0), "Courier New");
        // ANSI_CHARSET: one too, but with no height.
        for (pitch, name) in [
            (0, "Times New Roman"),
            (0x01, "Courier New"),
            (0x10, "Times New Roman"),
            (0x20, "Arial"),
        ] {
            assert_eq!(face(ANSI_CHARSET, 0, pitch, 400, -16, 0), name);
        }
        assert_eq!(face(ANSI_CHARSET, 0, 0, 400, 0, 0), "MS Serif");
        // The Thai one is Tahoma's alone.
        assert_eq!(face(nls::THAI_CHARSET, 0, 0x01, 400, -16, 0), "Arial");
        // Courier New asked for 1 to 12 columns wide has them.
        for width in 1..=12 {
            let (name, _, average) = pick(128, OUT_TT_PRECIS, 0x01, 400, -15, width);
            assert_eq!((&name[..], average), ("Courier New", width));
        }
    }

    /// Names that the registry of Windows 98 gives other faces, and faces of
    /// its own that another is drawn for here, aren't unknown names.
    #[test]
    fn windows_98s_other_names_have_stand_ins() {
        let face = |name: &str, height: i32| {
            let log = logfont(height, 0, 400, DEFAULT_CHARSET, 0, name);
            realize(&Log::of(&log), height, 0).face.to_string()
        };
        assert_eq!(face("Helv", -14), "MS Sans Serif");
        assert_eq!(face("MS Shell Dlg", -11), "MS Sans Serif");
        assert_eq!(face("Tms Rmn", -14), "MS Serif");
        assert_eq!(face("Times", -11), "Times New Roman");
        assert_eq!(face("helvetica", -11), "Arial");
        assert_eq!(face("Tahoma", -11), "Arial");
        assert_eq!(face("Lucida Console", -16), "Courier New");
        // In a character set of the TrueType faces a name that no font has
        // is Times New Roman, and no name Tahoma. In ANSI_CHARSET no name
        // gives a raster font first, as a font of symbols does.
        let at = |name: &str, charset: u8, pitch: u8, height: i32| {
            let log = logfont(height, 0, 400, charset, pitch, name);
            realize(&Log::of(&log), height, 0).face.to_string()
        };
        assert_eq!(at("No Such Font", nls::GREEK_CHARSET, 0, -16), "Times New Roman");
        assert_eq!(at("", nls::GREEK_CHARSET, 0, -16), "Arial");
        assert_eq!(at("", ANSI_CHARSET, 0, -16), "MS Serif");
        assert_eq!(at("", ANSI_CHARSET, 0, 14), "Arial");
        assert_eq!(at("Wingdings", ANSI_CHARSET, 0, -16), "MS Serif");
        assert_eq!(at("Arial Bold", ANSI_CHARSET, 0, -16), "Times New Roman");
        // Terminal has the size, but not the character set.
        assert_eq!(at("", ANSI_CHARSET, 0x31, 12), "Courier New");
        assert_eq!(at("Terminal", ANSI_CHARSET, 0x31, 12), "Courier New");
        assert_eq!(at("Terminal", ANSI_CHARSET, 0x31, 16), "Courier");
        // No raster font is taken for an italic one.
        let mut log = logfont(-16, 0, 400, DEFAULT_CHARSET, 0, "No Such Font");
        log[20] = 1;
        assert_eq!(realize(&Log::of(&log), -16, 0).face, "Arial");
    }

    /// Terminal's sizes on an English Windows 98 SE, which an unknown name
    /// of a fixed pitch gets at some heights
    /// (fixtures/probe-japanese-faces/results-unknown-win98se-86box.txt).
    #[test]
    fn terminal_has_windows_98s_sizes() {
        for (height, want) in [
            (-48, (48, 36)),
            (40, (40, 30)),
            (-36, (36, 20)),
            (32, (32, 24)),
            (24, (24, 16)),
            (-22, (18, 10)),
            (-16, (16, 12)),
            (0, (16, 12)),
            (-14, (12, 8)),
            (11, (8, 6)),
            (-6, (6, 4)),
        ] {
            let log = logfont(height, 0, 400, nls::OEM_CHARSET, 1, "Terminal");
            let f = realize(&Log::of(&log), height, 0);
            assert_eq!((f.height, f.average), want, "{height}");
        }
        for (height, width) in [(12, 8), (18, 10), (6, 4), (18, 0)] {
            let log = logfont(height, width, 400, DEFAULT_CHARSET, 1, "No Such Font");
            let f = realize(&Log::of(&log), height, width);
            assert_eq!((f.face.as_ref(), f.height), ("Terminal", height));
        }
    }

    /// Fixedsys has another size in the Japanese character set, with two
    /// letters to a double-byte character.
    #[test]
    fn the_japanese_fixedsys_is_18_pixels_high() {
        for (charset, size) in [(nls::SHIFTJIS_CHARSET, (18, 16)), (ANSI_CHARSET, (15, 12))] {
            let log = Log::of(&logfont(-12, 0, 400, charset, 0, "Fixedsys"));
            let f = super::realize(&log, &japanese(), -12, 0);
            assert_eq!((f.height, f.ascent), size);
            let cells = cells_with(&f, japanese().oem, b"\x8D\x91", None);
            let Cell::Cjk(kanji) = &cells[0] else {
                panic!("no glyph");
            };
            assert_eq!(kanji.advance, if charset == ANSI_CHARSET { 15 } else { 16 });
        }
    }

    /// A stretched metafile realizes its fonts anew with a width of its own
    /// (`realized_of`), and the face stays.
    #[test]
    fn a_width_a_font_has_not_asked_for_leaves_its_face() {
        let log = Log::of(&logfont(-16, 0, 400, DEFAULT_CHARSET, 0, "No Such Font"));
        for width in [0, 3, 20] {
            assert_eq!(realize(&log, -16, width).face, "MS Serif");
        }
    }

    /// Another Windows has none of the Japanese faces: it doesn't list
    /// them, and a font of their name gets what any unknown name gets.
    #[test]
    fn a_western_windows_has_no_japanese_faces() {
        assert_eq!(faces_named(&System::WESTERN, None).len(), JAPANESE_FACE);
        assert_eq!(faces_named(&japanese(), None).len(), FACES.len());
        for face in &japanese::FACES {
            assert!(faces_named(&System::WESTERN, Some(face.name)).is_empty());
            for charset in [DEFAULT_CHARSET, nls::SHIFTJIS_CHARSET] {
                let of = |name| Log::of(&logfont(-16, 0, 400, charset, 0, name));
                let named = realize(&of(face.name), -16, 0);
                let unknown = realize(&of("No Such Font"), -16, 0);
                assert_eq!(named.face, unknown.face);
            }
        }
    }

    /// MS P Gothic's and MS P Mincho's outline metrics are Japanese
    /// Windows 98 SE's at 256 pixels to the em, and at 24 bold and italic,
    /// where its one font keeps its flags and names
    /// (fixtures/probe-japanese-faces).
    #[test]
    fn japanese_outline_metrics_are_windows_98s() {
        let dc = Dc::new(dc::DISPLAY);
        let otm = |i: usize, h: i32, weight: i32| {
            let mut log = logfont(h, 0, weight, DEFAULT_CHARSET, 0, japanese::FACES[i].name);
            log[20] = (weight > 400) as u8;
            let f = super::realize(&Log::of(&log), &japanese(), h, 0);
            let b = outline_text_metric(&dc, &f);
            let int = |at: usize| i32::from_le_bytes(b[at..at + 4].try_into().unwrap());
            let ints: Vec<i32> = (18..49).map(|i| int(4 * i)).collect();
            let names = [196, 200, 204].map(|at| {
                let from = int(at) as usize;
                let len = b[from..].iter().position(|&c| c == 0).unwrap();
                b[from..from + len].to_vec()
            });
            (ints, names)
        };
        let mincho = [
            64, 0, 1, 0, 0, 256, 220, -36, 0, 128, 64, -21, 220, 255, -35, 220, -36, 0, 25, 128,
            128, 0, 92, 128, 128, 0, 220, 13, 66, 12, -24,
        ];
        let (ints, names) = otm(4, -256, 400);
        assert_eq!(ints, mincho);
        let name = japanese::FACES[4].shift_jis;
        assert_eq!(names, [name, name, b"\x95\x57\x8F\x80"]);
        let gothic = [
            64, 0, 1, 0, 0, 256, 21, -3, 0, 12, 6, -3, 21, 24, -3, 21, -3, 0, 25, 12, 12, 0, 9, 12,
            12, 0, 21, 1, 6, 2, -2,
        ];
        let (ints, names) = otm(1, -24, 700);
        assert_eq!(ints, gothic);
        assert_eq!(names[1], japanese::FACES[1].shift_jis);
    }

    /// A code of two bytes has its double-byte character's glyph and ABC
    /// in a font of a double-byte code page (#3693), whose widths add up to
    /// the advance.
    #[cfg(feature = "cjk-font")]
    #[test]
    fn double_byte_codes_have_metrics_of_their_own() {
        let mut cpu = Cpu::new(std::path::PathBuf::from("."));
        let name = japanese::FACES[1].name;
        let log = logfont(-16, 0, 400, nls::SHIFTJIS_CHARSET, 0, name);
        let f = super::realize(&Log::of(&log), &japanese(), -16, 0);
        let mut widths = |ch: u32| {
            let g = char_bitmap(&mut cpu, &f, ch);
            let (a, b, c) = g.abc();
            assert_eq!(a + b + c, g.advance, "{ch:X}");
            (g.advance, b)
        };
        // U+3042, U+56FD, the half-width A and H.
        for (ch, advance) in [(0x82A0, 15), (0x8D91, 16), (0xB1, 10), (0x48, 10)] {
            let (got, ink) = widths(ch);
            assert_eq!(got, advance, "{ch:X}");
            assert!(ink > 4, "{ch:X}");
        }
        // A space of two bytes has no ink. A082h, 8100h and FCFCh are no
        // characters, and 81h is a lead byte alone.
        assert_eq!(widths(0x8140), (11, 1));
        assert_eq!(widths(0xA082).0, 16);
        assert_eq!(widths(0x8100).0, 16);
        assert_eq!(widths(0xFCFC).0, 16);
        assert_eq!(widths(0x81).0, 7);
    }

    /// A program gets a Japanese face's name back in Shift-JIS.
    #[test]
    fn japanese_names_are_shift_jis_to_programs() {
        for face in &japanese::FACES {
            let log = logfont(-16, 0, 400, DEFAULT_CHARSET, 0, face.name);
            assert_eq!(log[28..28 + face.shift_jis.len()], *face.shift_jis);
            assert_eq!(Log::of(&log).face, face.name);
        }
        let full = format!("{} Bold", japanese::FACES[3].name);
        assert_eq!(
            *face_bytes(&full),
            *b"\x82\x6C\x82\x72 \x96\xBE\x92\xA9 Bold"
        );
        assert_eq!(*face_bytes("Arial"), *b"Arial");
    }

    /// Text in the Japanese faces takes the room it has on Japanese
    /// Windows 98 SE (fixtures/probe-japanese-faces), regular and bold,
    /// and each glyph's ink stays in its advance.
    #[cfg(feature = "cjk-font")]
    #[test]
    fn japanese_text_is_as_wide_as_on_windows() {
        let width = |i: usize, weight: i32, text: &[u8]| {
            let log = logfont(-12, 0, weight, DEFAULT_CHARSET, 0, japanese::FACES[i].name);
            let f = super::realize(&Log::of(&log), &japanese(), -12, 0);
            let cells = cells_with(&f, f.page, text, None);
            let one = |(cell, &b): (&Cell, &u8)| match cell {
                Cell::Own => f.advance(b),
                Cell::Cjk(g) => {
                    assert!(g.lit().next().is_some(), "{i} {b:02X}");
                    let columns = || g.lit().map(|(col, _)| col + g.offset);
                    assert!(columns().min() >= Some(0), "{i} {b:02X}");
                    assert!(columns().max() <= Some(g.advance), "{i} {b:02X}");
                    g.advance
                }
                Cell::Trail => 0,
            };
            cells.iter().zip(text).map(one).sum::<i32>()
        };
        // U+56FD and U+3042, four Latin letters, three half-width kana.
        let texts: [&[u8]; 4] = [b"\x8D\x91\x82\xA0", b"HHHH", b"\xB1\xB2\xB3", b"iiii"];
        let all = |i, weight| texts.map(|t| width(i, weight, t));
        assert_eq!(all(0, 400), [24, 24, 18, 24]);
        assert_eq!(all(1, 400), [23, 32, 22, 12]);
        assert_eq!(all(2, 400), [22, 32, 22, 12]);
        assert_eq!(all(3, 400), [24, 24, 18, 24]);
        assert_eq!(all(4, 400), [23, 36, 21, 12]);
        // Bold text is a pixel a character wider, and Windows adds the
        // overhang of the last one once more to a text's extent.
        let extent = |i| all(i, 700).map(|w| w + 1);
        assert_eq!(extent(0), [27, 29, 22, 29]);
        assert_eq!(extent(1), [26, 37, 26, 17]);
        assert_eq!(extent(2), [25, 37, 26, 17]);
        assert_eq!(extent(4), [26, 41, 25, 17]);
    }

    /// Latin letters keep their stems, though they are narrower than the
    /// font they are drawn from: every row of "I", "T", "l" and "1" has
    /// ink, down to 9 pixels to the em.
    #[test]
    fn latin_letters_of_the_japanese_faces_keep_their_stems() {
        for (i, face) in japanese::FACES.iter().enumerate() {
            for h in 9..=20 {
                let log = logfont(-h, 0, 400, DEFAULT_CHARSET, 0, face.name);
                let f = super::realize(&Log::of(&log), &japanese(), -h, 0);
                for b in *b"ITl1" {
                    let g = plotted(&f, f.glyph(b));
                    let row = g.width.div_ceil(8) as usize;
                    let inked = g.bits.chunks(row).all(|r| r.iter().any(|&b| b != 0));
                    assert!(inked, "{i} {h} {}", b as char);
                    assert!(g.height as i32 >= h / 2, "{i} {h} {}", b as char);
                }
            }
        }
    }

    /// A "0" of the narrowed Japanese faces has the same corners left and
    /// right. One whose left side fell between two columns looked like a
    /// "D", as in The Tower's money. Letters and digits leave the last
    /// column of their advance free, so they don't touch the next one, and
    /// "_" and the overline (7Eh) fill theirs, so a row of them is a line.
    #[test]
    fn a_zero_of_the_japanese_faces_is_round_on_both_sides() {
        // MS P Mincho's Latin letters aren't narrowed.
        for (i, face) in japanese::FACES.iter().enumerate().take(4) {
            for h in 10..=20 {
                let log = logfont(-h, 0, 400, DEFAULT_CHARSET, 0, face.name);
                let f = super::realize(&Log::of(&log), &japanese(), -h, 0);
                let lit: Vec<(i32, i32)> = f.glyph(b'0').lit().collect();
                let columns = lit.iter().map(|p| p.0);
                let (left, right) = (columns.clone().min().unwrap(), columns.max().unwrap());
                let top = lit.iter().map(|p| p.1).min().unwrap();
                let first = lit.iter().filter(|p| p.1 == top).map(|p| p.0);
                let cut = (first.clone().min().unwrap() - left, right - first.max().unwrap());
                assert!(cut.0 > 0 && cut.0 == cut.1, "{i} {h} {cut:?} {lit:?}");
                for b in (b'0'..=b'9').chain(b'A'..=b'Z').chain(b'a'..=b'z') {
                    let g = f.glyph(b);
                    let within = |(x, _): (i32, i32)| (0..g.advance - 1).contains(&(g.offset + x));
                    assert!(g.lit().all(within), "{i} {h} {}", b as char);
                }
                for b in [b'_', b'~'] {
                    let g = f.glyph(b);
                    let whole = (0..g.advance).all(|x| g.lit().any(|p| g.offset + p.0 == x));
                    assert!(whole, "{i} {h} {}", b as char);
                }
            }
        }
    }

    /// The Latin letters of the Japanese faces are the bundled fonts' on a
    /// computer with Windows' own Courier New, Arial and Times New Roman
    /// too: narrowed, that Courier New gave the "0" of The Tower's money a
    /// corner. Here the computer's fonts are another design, from which
    /// Arial itself is drawn.
    #[test]
    fn the_computers_own_fonts_leave_the_japanese_faces_as_they_are() {
        let asked = std::cell::Cell::new(0);
        let mut own = |style: usize| {
            asked.set(asked.get() + 1);
            // Times New Roman's in place of each.
            outlines::liberation(4 + style % 4)
        };
        let text = b"17300DBgq_~";
        for (i, face) in japanese::FACES.iter().enumerate() {
            for h in [12, 13, 14, 16] {
                let log = Log::of(&logfont(-h, 0, 400, DEFAULT_CHARSET, 0, face.name));
                let here = realize_with(&log, &japanese(), -h, 0, &mut own);
                let bundled = super::realize(&log, &japanese(), -h, 0);
                for &b in text {
                    let shape = |f: &Realized| f.glyph(b).lit().collect::<Vec<_>>();
                    assert_eq!(shape(&here), shape(&bundled), "{i} {h} {}", b as char);
                }
            }
        }
        assert_eq!(asked.get(), 0);
        let arial = Log::of(&logfont(-13, 0, 400, 0, 0, "Arial"));
        realize_with(&arial, &System::WESTERN, -13, 0, &mut own);
        assert!(asked.get() > 0);
    }

    /// The widths that an edit keeps give each double-byte character of a
    /// proportional face its own, and those of MS Gothic aren't asked for.
    #[test]
    fn double_byte_characters_have_widths_of_their_own_in_edits() {
        // MS UI Gothic at 12: U+3042, the full-width 0, U+56FD, and two
        // bytes that are no character; then U+3042 bold.
        let width = |bold, pair| japanese_width(&[2, 12, bold], pair);
        assert_eq!(width(0, [0x82, 0xA0]), Some(10));
        assert_eq!(width(0, [0x82, 0x4F]), Some(8));
        assert_eq!(width(0, [0x8D, 0x91]), Some(12));
        assert_eq!(width(0, [0xFC, 0xFC]), Some(12));
        assert_eq!(width(1, [0x82, 0xA0]), Some(11));
        assert_eq!(japanese_width(&[], [0x82, 0xA0]), None);
    }

    /// In a font of Shift-JIS, a double-byte character is one glyph at
    /// its first byte, which moves on by the em, and its second byte
    /// draws nothing and moves on by nothing. ASCII keeps the font's own
    /// glyphs, and a half-width katakana (B1h, ｱ) gets one half the em
    /// wide.
    #[cfg(feature = "cjk-font")]
    #[test]
    fn double_bytes_draw_one_glyph_the_em_wide() {
        let f = super::realize(
            &Log::of(&logfont(0, 0, 0, DEFAULT_CHARSET, 0, "System")),
            &japanese(),
            16,
            0,
        );
        assert_eq!(f.page.number(), 932);
        // 日 (93h FAh), 'A', ｱ.
        let text = [0x93, 0xFA, b'A', 0xB1];
        let cells = cells_with(&f, f.page, &text, None);
        let Cell::Cjk(day) = &cells[0] else {
            panic!("日 has no glyph of its own");
        };
        assert_eq!(day.advance, f.height + (f.weight >= 600) as i32);
        assert!(day.rows.iter().any(|&r| r != 0));
        assert!(matches!(cells[1], Cell::Trail));
        assert!(matches!(cells[2], Cell::Own));
        let Cell::Cjk(a) = &cells[3] else {
            panic!("ｱ has no glyph");
        };
        assert_eq!(a.advance, f.height / 2 + (f.weight >= 600) as i32);
    }

    /// A Western font has only its own glyphs under a Western locale,
    /// whatever its bytes.
    #[test]
    fn a_western_font_has_only_its_own_glyphs() {
        let f = realize(&Log::of(&logfont(0, 0, 0, 0, 0, "System")), 16, 0);
        assert_eq!(dbcs_page(&f, CodePage::WESTERN), None);
        let cells = cells_with(&f, f.page, &[0x93, 0xFA], None);
        assert!(cells.iter().all(|c| matches!(c, Cell::Own)));
    }

    /// An `ANSI_CHARSET` TrueType font (`Arial`) on an East Asian locale
    /// (CP 932) keeps `ANSI_CHARSET` as its charset, associates with CP 932
    /// for DBCS bytes via `dbcs_page`, and leaves non-ANSI single-byte
    /// charsets (`RUSSIAN_CHARSET`) unassociated (#4370).
    #[cfg(feature = "cjk-font")]
    #[test]
    fn ansi_charset_font_associates_with_dbcs_system_page() {
        let ja = japanese();
        let cp932 = CodePage::by_number(932).unwrap();
        let arial_ansi = super::realize(
            &Log::of(&logfont(-16, 0, 700, ANSI_CHARSET, 0, "Arial")),
            &ja,
            -16,
            0,
        );
        assert_eq!(arial_ansi.charset, ANSI_CHARSET);
        assert_eq!(dbcs_page(&arial_ansi, cp932), Some(cp932));
        assert_eq!(dbcs_page(&arial_ansi, CodePage::WESTERN), None);
        // "の" (82h CCh) followed by ASCII 'A'.
        let cells = cells_with(&arial_ansi, cp932, &[0x82, 0xCC, b'A'], None);
        assert!(matches!(cells[0], Cell::Cjk(_)));
        assert!(matches!(cells[1], Cell::Trail));
        assert!(matches!(cells[2], Cell::Own));

        let arial_ru = super::realize(
            &Log::of(&logfont(-16, 0, 400, nls::RUSSIAN_CHARSET, 0, "Arial")),
            &ja,
            -16,
            0,
        );
        assert_eq!(arial_ru.charset, nls::RUSSIAN_CHARSET);
        assert_eq!(dbcs_page(&arial_ru, cp932), None);
    }

    /// A TrueType font's ABC spacing (GetCharABCWidthsA's) adds up to
    /// the advance, and its B is the width of the ink TextOut draws: an
    /// "i" is narrower than an "M", and the space has a black box one
    /// pixel wide.
    #[test]
    fn abc_widths_add_up_to_the_advance() {
        let f = realize(&Log::of(&logfont(-16, 0, 400, 0, 0, "Times New Roman")), -16, 0);
        for c in 0x20..=0xFFu8 {
            let (a, b, cc) = f.abc(c);
            assert_eq!(a + b + cc, f.advance(c), "{c:02X}");
            assert!(b >= 1, "{c:02X}");
        }
        let (_, i, _) = f.abc(b'i');
        let (_, m, _) = f.abc(b'M');
        assert!(i < m, "i {i}, M {m}");
        assert_eq!(f.abc(b' '), (0, 1, f.advance(b' ') - 1));
    }

    /// GetCharABCWidthsA gives the spacing of Windows 98's TrueType faces,
    /// Arial, Times New Roman and Courier New among them, and fails for
    /// its raster fonts.
    #[test]
    fn abc_widths_are_for_truetype_faces() {
        let face = |name: &str| realize(&Log::of(&logfont(-16, 0, 400, 0, 0, name)), -16, 0);
        for name in ["Arial", "Times New Roman", "Courier New"] {
            assert!(face(name).truetype_face, "{name}");
        }
        for name in ["System", "MS Sans Serif", "Courier"] {
            assert!(!face(name).truetype_face, "{name}");
        }
    }

    /// GetGlyphOutlineA's bitmaps pad each row to a DWORD: a bit a pixel
    /// for GGO_BITMAP and a byte a pixel for the grey formats, at the
    /// format's top level where a pixel is lit.
    #[test]
    fn glyph_bitmaps_pad_their_rows_to_dwords() {
        let f = realize(&Log::of(&logfont(-16, 0, 400, 0, 0, "Arial")), -16, 0);
        let g = glyph_bitmap(&f, b'W');
        let (w, h) = (g.width as usize, g.height as usize);
        let mono = glyph_rows(&g, 0);
        assert_eq!(mono.len(), w.div_ceil(32) * 4 * h);
        let grey = glyph_rows(&g, 64);
        let pitch = w.div_ceil(4) * 4;
        assert_eq!(grey.len(), pitch * h);
        let lit = g.bits.iter().map(|b| b.count_ones()).sum::<u32>() as usize;
        assert_eq!(mono.iter().map(|b| b.count_ones()).sum::<u32>() as usize, lit);
        assert_eq!(grey.iter().filter(|&&v| v == 64).count(), lit);
        assert!(grey.iter().all(|&v| v == 0 || v == 64));
        assert!(glyph_rows(&glyph_bitmap(&f, b' '), 0).is_empty());
    }

    /// OUTLINETEXTMETRICA starts with its size and GetTextMetricsA's
    /// TEXTMETRIC, has the font's em at 92 and is followed by the
    /// names its last four fields point to. Outpost 2 sizes its own font
    /// from the TEXTMETRIC in it.
    #[test]
    fn outline_text_metrics_hold_the_text_metrics_and_the_names() {
        let dc = Dc::new(dc::DISPLAY);
        let mut log = logfont(-16, 0, 700, 0, 0, "Arial");
        // lfItalic.
        log[20] = 1;
        let f = realize(&Log::of(&log), -16, 0);
        let otm = outline_text_metric(&dc, &f);
        let word = |at: usize| u32::from_le_bytes(otm[at..at + 4].try_into().unwrap());
        assert_eq!(word(0) as usize, otm.len());
        assert_eq!(&otm[4..4 + 53], &text_metric(&dc, &f)[..53]);
        assert_eq!(word(4), f.height as u32);
        assert_eq!(word(92), 2048);
        // fsSelection: italic and bold.
        assert_eq!(word(72), 0x21);
        let name = |field: usize| {
            let at = word(field) as usize;
            let end = at + otm[at..].iter().position(|&b| b == 0).unwrap();
            String::from_utf8(otm[at..end].to_vec()).unwrap()
        };
        assert_eq!(name(196), "Arial");
        assert_eq!(name(200), "Arial Bold Italic");
        assert_eq!(name(204), "Bold Italic");
        assert_eq!(name(208), "Arial Bold Italic");
        // Half and a quarter of the em, and the font box around the
        // baseline.
        let int = |at: usize| word(at) as i32;
        let ppem = f.height - f.internal_leading;
        assert_eq!((int(108), int(112)), (ppem / 2, ppem / 4));
        assert!(int(120) > int(108) && int(128) < 0);
    }

    /// Arial 24 pixels to the em: what Windows 98 SE gives for its own
    /// Arial (fixtures/probe-rasterizer-caps), in 32 and in 16 bits, but
    /// the font box, the names and the smallest size to use (index 18),
    /// which are the font file's own. Liberation Sans has Arial's figures
    /// for the rest, once the underline is moved up by its thickness.
    #[test]
    fn arials_outline_text_metrics_are_windows_98s() {
        let mut cpu = Cpu::new(std::path::PathBuf::from("."));
        let hdc = crate::win32::gdi32::dc::create_compatible_dc(&mut cpu, &[0]).unwrap();
        let log = logfont(-24, 0, 400, 0, 0, "Arial");
        select_font(&mut cpu, hdc, &log);
        let (dc, f) = font_of(&mut cpu, hdc).unwrap();
        let wide = outline_text_metric(&dc, &f);
        let ints: Vec<i32> = wide[72..196]
            .chunks(4)
            .map(|c| i32::from_le_bytes(c.try_into().unwrap()))
            .collect();
        assert_eq!(ints[..11], [64, 0, 1, 0, 0, 2048, 17, -5, 4, 12, 6]);
        assert_eq!(ints[15..18], [22, -5, 1]);
        assert_eq!(ints[19..], [17, 16, 0, 3, 17, 16, 0, 11, 1, 6, 2, -3]);
        assert_eq!(wide[61..71], [2, 11, 6, 4, 2, 2, 2, 2, 2, 4]);
        let b = outline_text_metric16(&mut cpu, hdc).unwrap();
        let word = |at: usize| i16::from_le_bytes([b[at], b[at + 1]]);
        assert_eq!(word(0) as usize, b.len());
        assert_eq!([2, 4, 6, 8, 10, 12].map(word), [27, 21, 6, 3, 1, 11]);
        assert_eq!(word(16), 400);
        assert_eq!(b[18..27], [0, 0, 0, 0x1F, 0xFF, 0x1F, 0x20, 0x27, 0]);
        assert_eq!([0x1B, 0x1D, 0x1F].map(word), [0, 96, 96]);
        assert_eq!(b[0x22..0x2C], [2, 11, 6, 4, 2, 2, 2, 2, 2, 4]);
        assert_eq!(
            [0x2C, 0x36, 0x38, 0x3E, 0x40].map(word),
            [64, 2048, 17, 12, 6]
        );
        assert_eq!(
            [0x62, 0x64, 0x66, 0x68, 0x6A].map(word),
            [1, 6, -3, 2, 0x72]
        );
        assert_eq!(b[0x72..0x78], *b"Arial\0");
    }

    /// GetFontData gives the file's bytes and its tables', what is left
    /// of them from an offset on, and fails as Windows 98 SE does
    /// (fixtures/probe-rasterizer-caps).
    #[test]
    fn get_font_data_gives_the_files_tables() {
        let mut cpu = Cpu::new(std::path::PathBuf::from("."));
        cpu.bus.win32.processes.push(Default::default());
        let hdc = crate::win32::gdi32::dc::create_compatible_dc(&mut cpu, &[0]).unwrap();
        select_font(&mut cpu, hdc, &logfont(-24, 0, 400, 0, 0, "Arial"));
        let head = u32::from_le_bytes(*b"head");
        let size = |cpu: &mut Cpu, table, offset| get_font_data(cpu, &[hdc, table, offset, 0, 0]);
        let file = size(&mut cpu, 0, 0).unwrap();
        assert!(file > 100_000 && file != GDI_ERROR);
        assert_eq!(size(&mut cpu, 0, file - 4), Some(4));
        assert_eq!(size(&mut cpu, 0, file), Some(GDI_ERROR));
        assert_eq!(size(&mut cpu, head, 0), Some(54));
        assert_eq!(
            size(&mut cpu, u32::from_le_bytes(*b"zzzz"), 0),
            Some(GDI_ERROR)
        );
        let at = 0x5000;
        cpu.bus.guest_write_32(at + 4, 0xCCCC_CCCC);
        assert_eq!(get_font_data(&mut cpu, &[hdc, head, 12, at, 4]), Some(4));
        assert_eq!(cpu.bus.guest_read_32(at), 0xF53C_0F5F);
        assert_eq!(cpu.bus.guest_read_32(at + 4), 0xCCCC_CCCC);
        assert_eq!(get_font_data(&mut cpu, &[hdc, head, 50, at, 16]), Some(4));
        select_font(&mut cpu, hdc, &logfont(-13, 0, 400, 0, 0, "MS Sans Serif"));
        assert_eq!(size(&mut cpu, 0, 0), Some(GDI_ERROR));
    }

    /// Times New Roman Italic leans -16.33 degrees, which Windows 98 SE
    /// gives as -164 tenths (fixtures/probe-rasterizer-caps).
    #[test]
    fn an_italic_angle_is_rounded_down() {
        let mut post = vec![0, 3, 0, 0];
        post.extend_from_slice(&(-1_070_399i32).to_be_bytes());
        assert_eq!(italic_angle(&post), -164);
        assert_eq!(italic_angle(&[]), 0);
    }

    /// Of a font in a collection, GetFontData's table 0 starts at the
    /// font's table directory and is said to be as long as the file, and
    /// `ttcf` is the file (MSGOTHIC.TTC on the Japanese Windows 98 SE,
    /// fixtures/probe-rasterizer-caps).
    #[test]
    fn a_collections_font_starts_at_its_directory() {
        let font = super::super::ttf::tests::ttf("Gathered", false);
        // The header of a collection of one font, which starts at 16.
        let mut file = b"ttcf\0\x01\0\0\0\0\0\x01\0\0\0\x10".to_vec();
        file.extend_from_slice(&font);
        let tables = u16::from_be_bytes([font[4], font[5]]) as usize;
        for i in 0..tables {
            let at = 16 + 12 + 16 * i + 8;
            let offset = u32::from_be_bytes(file[at..at + 4].try_into().unwrap());
            file[at..at + 4].copy_from_slice(&(offset + 16).to_be_bytes());
        }
        let ttf = Ttf::fonts_of_file(&file).into_iter().next().unwrap();
        let font = KernFont::File(Rc::new(ttf));
        assert_eq!(font.table(0), Some((&file[16..], file.len())));
        let tag = |t: &[u8; 4]| u32::from_le_bytes(*t);
        assert_eq!(font.table(tag(b"ttcf")), Some((&file[..], file.len())));
        assert_eq!(font.table(tag(b"head")).map(|(_, len)| len), Some(54));
    }

    /// What an enumeration's callback gets for Arial's fonts: type 4, 32
    /// pixels to the em, regular, bold, bold italic and italic, with 1Eh
    /// as the first character (fixtures/probe-rasterizer-caps).
    #[test]
    fn arials_fonts_are_listed_as_truetype() {
        let mut cpu = Cpu::new(std::path::PathBuf::from("."));
        let fi = faces_named(&System::of(&cpu), Some("arial"))[0];
        let mut vars = vec![super::super::CB_FONTS, 0x1000, 0, 0];
        vars.extend(enum_styles(fi, true).iter().map(|&s| enum_item(fi, s, 0)));
        let mut task = Task {
            kind: super::super::TASK_CALLBACK,
            step: 0,
            scratch: 0x5000,
            vars,
            resume: (0, 0),
        };
        let mut listed = Vec::new();
        let mut metrics = Vec::new();
        for at in 0..4 {
            let Next::Call { args, .. } = enum_callback(&mut cpu, &mut task, at) else {
                panic!("no call for font {at}");
            };
            assert_eq!(args[2], TRUETYPE_FONTTYPE);
            let mut b = [0; 188 + 96];
            cpu.bus.guest_read_bytes(0x5000, &mut b);
            assert_eq!(b[188 + 44], 0x1E);
            let name = b[60..124].split(|&c| c == 0).next().unwrap();
            let int = |at: usize| i32::from_le_bytes(b[at..at + 4].try_into().unwrap());
            // tmHeight to tmAveCharWidth, tmWeight and tmItalic.
            metrics.push(([0, 1, 2, 3, 4, 5, 7].map(|i| int(188 + 4 * i)), b[188 + 48]));
            listed.push((
                int(0),
                int(16),
                b[20],
                String::from_utf8_lossy(name).to_string(),
            ));
        }
        assert_eq!(
            listed,
            [
                (36, 400, 0, "Arial".into()),
                (36, 700, 0, "Arial Bold".into()),
                (36, 700, 0xFF, "Arial Bold Italic".into()),
                (36, 400, 0xFF, "Arial Italic".into()),
            ]
        );
        let sizes = |average, weight| [36, 29, 7, 4, 1, average, weight];
        assert_eq!(
            metrics,
            [
                (sizes(14, 400), 0),
                (sizes(15, 700), 0),
                (sizes(15, 700), 0xFF),
                (sizes(14, 400), 0xFF),
            ]
        );
    }

    /// The Japanese Windows 98 SE lists Arial in ANSI_CHARSET first and
    /// never in SHIFTJIS_CHARSET (fixtures/probe-rasterizer-caps).
    #[cfg(feature = "cjk-font")]
    #[test]
    fn a_japanese_system_lists_arial_as_western() {
        let sets = japanese().sets(faces_named(&japanese(), Some("Arial"))[0]);
        assert_eq!(sets[0], ANSI_CHARSET);
        assert!(!sets.contains(&nls::SHIFTJIS_CHARSET));
    }

    /// GetRasterizerCaps says that TrueType is there and on, and the
    /// system's language, in as much as the size takes
    /// (fixtures/probe-rasterizer-caps). The Tower doesn't start without.
    #[test]
    fn the_rasterizer_draws_truetype() {
        let mut cpu = Cpu::new(std::path::PathBuf::from("."));
        let at = 0x5000;
        let mut caps = |size: u32| {
            cpu.bus.guest_write_bytes(at, &[0xCC; 8]);
            let r = get_rasterizer_caps(&mut cpu, &[at, size]);
            let mut b = [0; 8];
            cpu.bus.guest_read_bytes(at, &mut b);
            (r, b)
        };
        let c = 0xCC;
        assert_eq!(caps(0), (Some(FALSE), [c; 8]));
        assert_eq!(caps(4), (Some(TRUE), [6, 0, 3, 0, c, c, c, c]));
        assert_eq!(caps(6), (Some(TRUE), [6, 0, 3, 0, 9, 4, c, c]));
        assert_eq!(caps(24), (Some(TRUE), [6, 0, 3, 0, 9, 4, c, c]));
    }

    /// Select a font of the LOGFONTA `log` in the DC `hdc`.
    fn select_font(cpu: &mut Cpu, hdc: u32, log: &[u8]) {
        let at = 0x5100;
        cpu.bus.guest_write_bytes(at, log);
        let font = create_font_indirect(cpu, &[at]).unwrap();
        crate::win32::gdi32::dc::select_object(cpu, &[hdc, font]).unwrap();
    }

    /// Arial is drawn from Liberation Sans's outlines (#1337): a "t" has
    /// its crossbar, which the ROM glyph squeezed into Arial's width lost
    /// in Memphis Math's "Mulliply lo make", and the bold font has stems
    /// two pixels wide, all within the widths Windows 98 gives.
    #[test]
    fn arial_is_drawn_from_its_outlines() {
        let lit = |r: u64| r.count_ones();
        let f = realize(&Log::of(&logfont(-13, 0, 400, 0, 0, "Arial")), -13, 0);
        let t = &f.glyphs.glyphs[b't' as usize];
        let stem = t.rows.iter().filter(|&&r| r != 0).map(|&r| lit(r)).min();
        let bar = t.rows.iter().map(|&r| lit(r)).max();
        assert_eq!(stem, Some(1));
        assert!(bar >= Some(3), "{:?}", t.rows);
        for c in 0x20..=0xFFu8 {
            let g = &f.glyphs.glyphs[c as usize];
            let right = g.rows.iter().map(|&r| 64 - r.leading_zeros() as i32).max();
            assert!(g.offset + right.unwrap_or(0) <= g.advance + 1, "{c:02X}");
        }
        let f = realize(&Log::of(&logfont(-16, 0, 700, 0, 0, "Arial")), -16, 0);
        let m = &f.glyphs.glyphs[b'M' as usize];
        let base = m.rows[f.ascent as usize - 1];
        let left = base >> base.trailing_zeros();
        assert!(left & 0b11 == 0b11, "{:?}", m.rows);
    }

    /// Italic Arial is drawn from Liberation Sans Italic, whose outlines
    /// lean already: drawing doesn't lean them again. At 100 pixels its
    /// "W" is wider than a word of a row, and is drawn from the outlines
    /// all the same, in rows of two words; at 200 too, higher than 128
    /// rows.
    #[test]
    fn arial_outlines_lean_once_and_fit_a_row() {
        let mut log = logfont(-13, 0, 400, 0, 0, "Arial");
        log[20] = 1;
        let f = realize(&Log::of(&log), -13, 0);
        assert!(f.italic && f.glyphs.outlined && !f.lean);
        for size in [100, 200] {
            let mut log = logfont(-size, 0, 400, 0, 0, "Arial");
            log[20] = 1;
            let f = realize(&Log::of(&log), -size, 0);
            assert!(f.glyphs.outlined && !f.lean);
            // W is 0.94 em wide and its strokes reach across it, in every
            // row from the cap height to the baseline.
            let w = glyph_bitmap(&f, b'W');
            assert!(w.width as i32 > size * 9 / 10, "{} at {size}", w.width);
            assert!(w.height as i32 > size * 6 / 10, "{} at {size}", w.height);
        }
    }

    /// Each size of Arial past a few hundred pixels takes megabytes of
    /// glyphs, which a program zooming its text made pile up for good.
    /// The cache keeps the sizes used last, small ones included.
    #[test]
    fn the_glyph_cache_lets_go_of_the_sizes_used_longest_ago() {
        let arial = |size: i32| realize(&Log::of(&logfont(-size, 0, 400, 0, 0, "Arial")), -size, 0);
        let small = arial(13).glyphs;
        let mut made = 0;
        let first = arial(700).glyphs;
        for size in [700, 800, 900, 1000, 1100] {
            let f = arial(size);
            assert!(f.glyphs.outlined);
            made += f.glyphs.bytes();
            // The small font is used between the large ones.
            assert!(Rc::ptr_eq(&arial(13).glyphs, &small));
        }
        assert!(made > CACHE_BYTES, "only {made} bytes made");
        let (total, kept) = CACHE.with(|c| {
            let c = c.borrow();
            let total: usize = c.sizes.values().map(|(g, _)| g.bytes()).sum();
            (total, c.bytes)
        });
        assert_eq!(total, kept);
        assert!(total <= CACHE_BYTES, "{total} bytes kept");
        // The small size and the last one stay, the first large one went.
        let kept = |g: &Rc<Glyphs>| {
            CACHE.with(|c| c.borrow().sizes.values().any(|(h, _)| Rc::ptr_eq(g, h)))
        };
        assert!(kept(&small) && kept(&arial(1100).glyphs));
        assert!(!kept(&first));
    }

    /// Arial at 192 pixels to the em, as Earthworm Jim 3D draws its
    /// text, is 215 rows high and drawn from its outlines: its "W" is
    /// 178 pixels wide on Windows 98 SE
    /// (fixtures/probe-wide-truetype-glyphs). Cells were at most 128
    /// rows, so it had the ROM glyphs, 60 wide.
    #[test]
    fn arial_at_192_pixels_is_drawn_from_its_outlines() {
        let log = Log::of(&logfont(-192, 0, 400, 0, 0, "Arial"));
        let f = realize(&log, -192, 0);
        assert!(f.height > 128 && f.glyphs.outlined, "{}", f.height);
        let w = glyph_bitmap(&f, b'W');
        assert!((170..=186).contains(&w.width), "{}", w.width);
    }

    const RUSSIAN: System = System {
        charset: nls::RUSSIAN_CHARSET,
        oem: CodePage::US_OEM,
    };

    #[test]
    fn ansi_text_gets_code_page_437_glyphs() {
        let w = CodePage::WESTERN;
        assert_eq!(byte_source(w, b'A'), Src::Rom(b'A'));
        // e acute is 82h in code page 437.
        assert_eq!(byte_source(w, 0xE9), Src::Rom(0x82));
        // The section sign is 15h; the copyright sign isn't in 437.
        assert_eq!(byte_source(w, 0xA7), Src::Rom(0x15));
        assert_eq!(byte_source(w, 0xA9), Src::Extra(0));
        // A tilde is CPIDOS's, the trade mark sign a T.
        assert!(matches!(byte_source(w, 0xC3), Src::Cpidos(_)));
        assert_eq!(byte_source(w, 0x99), Src::Rom(b'T'));
    }

    #[test]
    fn cyrillic_text_gets_cyrillic_glyphs() {
        let page = CodePage::by_number(1251).unwrap();
        // Cyrillic capital de (C4h) and small ya (FFh) have glyphs of
        // their own, different from any of code page 437's.
        for b in [0xC4, 0xFF] {
            let Src::Cpidos(i) = byte_source(page, b) else {
                panic!("{b:02X} has no CPIDOS glyph");
            };
            let rows = glyph_bytes(Src::Cpidos(i), 16);
            assert!((0..=255).all(|g| glyph_bytes(Src::Rom(g), 16) != rows));
        }
        // Ghe with upturn, which CPIDOS lacks, is drawn as ghe.
        assert_eq!(byte_source(page, 0xA5), byte_source(page, 0xC3));
    }

    #[test]
    fn every_code_page_character_has_a_glyph() {
        for &n in &[1250, 1251, 1252, 1253, 1254, 1257, 737, 775, 852, 855, 866, 869] {
            let page = CodePage::by_number(n).unwrap();
            for b in 0xA0..=0xFF {
                // Bytes the code page leaves undefined have no glyph.
                let c = page.char(b);
                if c == b as u16 && c < 0xA0 || (0xE000..0xF900).contains(&c) {
                    continue;
                }
                assert_ne!(byte_source(page, b), Src::Rom(b'?'), "{n} {b:02X}");
            }
        }
    }

    #[test]
    fn the_character_set_weighs_more_than_the_face() {
        let log = |face: &str, charset: u8| {
            let mut b = logfont(0, 0, 0, charset, 0, face);
            b[23] = charset;
            Log::of(&b)
        };
        let face = |(fi, _): (usize, u8)| FACES[fi].name;
        // MS Sans Serif is the system's character set only.
        let ms = log("MS Sans Serif", DEFAULT_CHARSET);
        assert_eq!(choose(&ms, &RUSSIAN), (SANS_FACE, nls::RUSSIAN_CHARSET));
        assert_eq!(choose(&ms, &System::WESTERN), (SANS_FACE, ANSI_CHARSET));
        // Cyrillic asked for on a US system: Arial has it.
        let cyr = log("MS Sans Serif", nls::RUSSIAN_CHARSET);
        assert_eq!(face(choose(&cyr, &System::WESTERN)), "Arial");
        let courier = log("Courier", nls::RUSSIAN_CHARSET);
        assert_eq!(face(choose(&courier, &System::WESTERN)), "Courier New");
        // The substitutes' names.
        let arial_cyr = log("Arial Cyr", ANSI_CHARSET);
        assert_eq!(
            choose(&arial_cyr, &System::WESTERN),
            (7, nls::RUSSIAN_CHARSET)
        );
        // A character set no face has leaves the face.
        let symbol = log("MS Sans Serif", SYMBOL_CHARSET);
        assert_eq!(choose(&symbol, &System::WESTERN), (SANS_FACE, ANSI_CHARSET));
    }

    #[test]
    fn raster_widths_of_cyrillic_follow_latin_look_alikes() {
        let page = CodePage::by_number(1251).unwrap();
        let r = &RASTERS[0];
        // Cyrillic capital a (C0h) is drawn like A.
        let a = raster_width(r, CodePage::WESTERN, b'A', 1);
        assert_eq!(raster_width(r, page, 0xC0, 1), a);
        for b in 0xC0..=0xFF {
            assert!((3..=16).contains(&raster_width(r, page, b, 1)), "{b:02X}");
        }
    }

    /// The lit rows of the byte `b`'s glyph, from its first lit column to
    /// its last.
    fn picture(f: &Realized, b: u8) -> Vec<String> {
        let g = f.glyph(b);
        let lit: Vec<u64> = g.rows.iter().copied().filter(|&r| r != 0).collect();
        let left = lit.iter().map(|r| r.trailing_zeros()).min().unwrap_or(0);
        let width = 64 - lit.iter().fold(0, |a, r| a | r).leading_zeros() - left;
        let on = |r: u64, x: u32| if r >> (x + left) & 1 != 0 { '#' } else { '.' };
        lit.iter()
            .map(|&r| (0..width).map(|x| on(r, x)).collect())
            .collect()
    }

    /// The Cyrillic letters of MS Sans Serif's sizes keep their strokes: te
    /// was a stump three columns wide at 10 and 12 points, and the letters
    /// of the 8-point size had stems of two pixels beside Latin ones of one.
    #[test]
    fn cyrillic_in_ms_sans_serif_can_be_read() {
        for height in [-11, -13] {
            let log = Log::of(&logfont(height, 0, 400, 204, 0, "MS Sans Serif"));
            let f = super::realize(&log, &RUSSIAN, height, 0);
            let rows = |b: u8| picture(&f, b);
            // Te is a bar over one stem that isn't at its end.
            let te = rows(0xF2);
            assert!(te[0].len() >= 4 && !te[0].contains('.'), "{height} {te:?}");
            let one = |r: &String| r == &te[1] && r.matches('#').count() == 1;
            assert!(te[1..].iter().all(one), "{height} {te:?}");
            assert!(te[1].starts_with('.') && te[1].ends_with('.'), "{te:?}");
            // Pe has two stems of one pixel, and the small a is Latin's.
            assert!(rows(0xEF)[1..].iter().all(|r| r.matches('#').count() == 2));
            assert_eq!(rows(0xE0), rows(b'a'), "{height}");
        }
        // At 8 points ef has one stem in the middle, and io two dots.
        let log = Log::of(&logfont(-11, 0, 400, 204, 0, "MS Sans Serif"));
        let f = super::realize(&log, &RUSSIAN, -11, 0);
        let (ef, io) = (picture(&f, 0xF4), picture(&f, 0xB8));
        assert_eq!((ef[0].as_str(), ef.len()), ("...#...", 10));
        assert!(io[0].matches('#').count() == 2, "{io:?}");
    }

    /// MS Serif's sizes of 10, 11 and 13 pixels and Small Fonts' have the
    /// letters of the other code pages drawn for them, in their widths. They
    /// were VGA glyphs squeezed into 3 to 5 columns.
    #[test]
    fn small_letters_of_the_other_code_pages_are_drawn() {
        let on = |charset| System {
            charset,
            oem: CodePage::US_OEM,
        };
        let faces = [
            ("MS Serif", &[10, 11, 13][..]),
            ("Small Fonts", &[8, 10, 11]),
        ];
        // The letters that have too few columns for their strokes there.
        let lacks = |c: char, w: i32| match w {
            2 => "їÆøĪīŁō".contains(c),
            3 => "ØøĶ".contains(c),
            4 => "юψĐØæ".contains(c),
            _ => false,
        };
        for charset in [
            nls::RUSSIAN_CHARSET,
            nls::GREEK_CHARSET,
            nls::EASTEUROPE_CHARSET,
            nls::BALTIC_CHARSET,
        ] {
            for (face, height) in faces.iter().flat_map(|f| f.1.iter().map(|&h| (f.0, h))) {
                let log = Log::of(&logfont(height, 0, 400, charset, 0, face));
                let f = super::realize(&log, &on(charset), height, 0);
                assert_eq!((f.face.as_ref(), f.height), (face, height));
                let set = small::set_of(face == "MS Serif", height).unwrap();
                for b in 0x80..=0xFF {
                    let c = f.page.char(b);
                    let (letter, w) = (char::from_u32(c.into()).unwrap(), f.advance(b));
                    if !letter.is_alphabetic() || c == 0x02C7 || lacks(letter, w) {
                        continue;
                    }
                    let drawn = set.fitting(c, w, height, f.ascent);
                    assert!(drawn.is_some(), "{face} {height} {letter} {w}");
                    assert_eq!(drawn, Some(f.glyph(b).rows.clone()), "{letter}");
                    let all = f.glyph(b).rows.iter().fold(0, |a, r| a | r);
                    assert!(all != 0 && all >> w == 0, "{face} {height} {letter}");
                }
            }
            if charset != nls::RUSSIAN_CHARSET {
                continue;
            }
            for (height, bar) in [(10, "###"), (11, "###"), (13, "#####")] {
                let log = Log::of(&logfont(height, 0, 400, charset, 0, "MS Serif"));
                let f = super::realize(&log, &on(charset), height, 0);
                // Te has its bar, pe two stems, and the small a is Latin's.
                assert_eq!(picture(&f, 0xF2)[0], bar, "{height}");
                let pe = picture(&f, 0xEF);
                let stems = |r: &String| r.starts_with('#') && r.ends_with('#');
                assert!(pe[1..].iter().all(|r| stems(r) && r.contains('.')), "{pe:?}");
                assert_eq!(picture(&f, 0xE0), picture(&f, b'a'), "{height}");
            }
        }
    }

    /// The raster fonts of the other code pages have the metrics and the
    /// widths that Windows 98 SE's have (fixtures/probe-raster-charsets).
    #[test]
    fn the_other_code_pages_raster_fonts_are_windows_98s() {
        let log = include_str!("../../../fixtures/probe-raster-charsets/results-win98se-86box.txt");
        let lines: Vec<&str> = log.lines().collect();
        let number = |s: &str| s.parse::<i32>().unwrap();
        let mut sizes = 0;
        for (i, line) in lines.iter().enumerate() {
            let Some((face, rest)) = line.split_once(" set ") else {
                continue;
            };
            let words: Vec<&str> = rest.split_whitespace().collect();
            // The line before a face's sizes only counts them.
            if !words.contains(&"height") {
                continue;
            }
            let of = |name: &str| number(words[words.iter().position(|w| *w == name).unwrap() + 1]);
            let charset = number(words[0]) as u8;
            let sys = System {
                charset,
                oem: CodePage::US_OEM,
            };
            let asked = Log::of(&logfont(of("height"), 0, 0, charset, 0, face));
            let f = super::realize(&asked, &sys, of("height"), 0);
            assert_eq!((f.face.as_ref(), f.charset), (face, charset), "{line}");
            let has = [f.height, f.ascent, f.internal_leading, f.average, f.max];
            let logged = ["height", "ascent", "internal", "average", "max"].map(of);
            assert_eq!(has, logged, "{line}");
            if charset != ANSI_CHARSET {
                assert_eq!(f.chars[2], of("default") as u8, "{line}");
            }
            let widths = lines[i + 1..i + 9].iter().flat_map(|l| l.split_whitespace());
            for (b, w) in widths.enumerate().skip(0x20) {
                assert_eq!(f.glyph(b as u8).advance, number(w), "{line}: {b:02X}");
            }
            sizes += 1;
        }
        assert!(sizes > 100, "{sizes}");
    }

    #[test]
    fn system_font_is_16_high() {
        let log = Log::of(&logfont(0, 0, 0, 0, 0, "System"));
        let f = realize(&log, 0, 0);
        assert_eq!(f.height, 16);
        assert_eq!(f.ascent + f.descent, 16);
        assert!(f.weight >= 600);
        assert!(f.advance(b'W') > f.advance(b'i'));
    }

    #[test]
    fn system_glyphs_have_vgasys_widths() {
        // Wine's System font moves on as VGASYS.FON does for every
        // character of code page 1252 that both have.
        let r = &RASTERS[0];
        assert_eq!((r.face, r.height), (SYSTEM_FACE, system16::HEIGHT as i32));
        for b in 0x21..=0xFFu8 {
            if (0x80..0xA0).contains(&b) {
                continue;
            }
            let c = CodePage::WESTERN.char(b);
            let w = r.widths[b as usize - 0x20] as i32;
            assert_eq!(system16::advance(c), Some(w), "{b:02X}");
        }
    }

    #[test]
    fn system_bar_stands_for_a_missing_character() {
        // Wine's System font draws Œ, Ÿ, € and the like with the bar of
        // VGASYS.FON's default character. Code page 1252's font lacks
        // them, and code page 1254's gives its Ÿ and Œ the bar's width.
        let r = &RASTERS[0];
        let key = |page: u32| Key {
            page: page as u16,
            base: 16,
            cell: 16,
            glyph_width: 1,
            bold: true,
            fixed: false,
            widths: Widths::Raster(0),
        };
        let western = CodePage::WESTERN;
        let w = raster_width(r, western, 0x9F, 1);
        assert_eq!(w, 4);
        let bar = drawn_rows(&key(1252), r, western, 0x80, 4).unwrap();
        assert_eq!(drawn_rows(&key(1252), r, western, 0x9F, w), Some(bar.clone()));
        let turkish = CodePage::by_number(1254).unwrap();
        let r = raster(0, turkish);
        let w = raster_width(r, turkish, 0x9F, 1);
        assert_eq!((w, raster_width(r, turkish, 0x8C, 1)), (4, 4));
        assert_eq!(drawn_rows(&key(1254), r, turkish, 0x9F, w), Some(bar));
        // In a width of another character's it isn't the bar.
        assert_eq!(drawn_rows(&key(1254), r, turkish, 0x9F, 10), None);
    }

    #[test]
    fn system_zero_is_a_plain_oval() {
        // VGASYS.FON's zero has no stroke through it: two-pixel sides
        // and nothing lit between them below its top and above its
        // bottom. The ROM's slashed zero squeezed into its width wasn't.
        let log = Log::of(&logfont(0, 0, 0, 0, 0, "System"));
        let f = realize(&log, 0, 0);
        let g = f.glyph(b'0');
        assert_eq!(g.advance, 8);
        let lit: Vec<u64> = g.rows.iter().copied().filter(|&r| r != 0).collect();
        assert_eq!(lit.len(), 10);
        assert!(lit[1..9].iter().all(|&r| r == 0b11_0011 << 1), "{lit:?}");
    }

    #[test]
    fn negative_heights_are_the_characters_height() {
        let log = Log::of(&logfont(-11, 0, 400, 0, 0, "MS Sans Serif"));
        let f = realize(&log, -11, 0);
        assert_eq!(f.height, 13);
        assert_eq!(f.internal_leading, 2);
    }

    #[test]
    fn ms_sans_serif_8_glyphs_fit_its_widths() {
        let r = &RASTERS[1];
        assert_eq!((r.face, r.height), (SANS_FACE, sans8::HEIGHT as i32));
        for &(ch, top, rows) in sans8::GLYPHS {
            assert!(top + rows.len() <= sans8::HEIGHT, "{ch}");
            let len = rows[0].chars().count();
            assert!(rows.iter().all(|row| row.chars().count() == len), "{ch}");
            // A character of code page 1252 fills its Windows 98 width
            // less a column; one 1252 lacks takes its glyph's width.
            if let Some(b) = CodePage::WESTERN.byte(ch as u16) {
                assert_eq!(len, r.widths[b as usize - 0x20] as usize - 1, "{ch}");
            } else {
                assert_eq!(sans8::width(ch as u16), Some(len as i32 + 1), "{ch}");
            }
        }
        let drawn: Vec<char> = sans8::GLYPHS.iter().map(|g| g.0).collect();
        assert!(('!'..='~').all(|c| drawn.contains(&c)));
    }

    #[test]
    fn ms_sans_serif_8_glyphs_keep_off_their_neighbours() {
        // In every system locale's code page, each glyph of the 8-point
        // size, drawn or squeezed, regular or bold, leaves the last
        // column of its advance blank.
        for charset in [
            nls::ANSI_CHARSET,
            nls::EASTEUROPE_CHARSET,
            nls::RUSSIAN_CHARSET,
            nls::GREEK_CHARSET,
            nls::TURKISH_CHARSET,
            nls::BALTIC_CHARSET,
        ] {
            let sys = System {
                charset,
                oem: CodePage::US_OEM,
            };
            for weight in [400, 700] {
                let log = Log::of(&logfont(-11, 0, weight, 1, 0, "MS Sans Serif"));
                let f = super::realize(&log, &sys, -11, 0);
                assert_eq!(f.face, "MS Sans Serif");
                for b in 0x20..=0xFF {
                    let g = f.glyph(b);
                    let all = g.rows.iter().fold(0, |a, &r| a | r);
                    let c = f.page.char(b);
                    assert!(
                        64 - all.leading_zeros() < g.advance as u32,
                        "{charset} {weight} U+{c:04X}"
                    );
                }
            }
        }
    }

    /// MS Sans Serif's sizes over 8 points, in every code page: each glyph
    /// is in its cell and its width, and a bold one is the regular one and
    /// the same a pixel to the right. They were ROM glyphs stretched to the
    /// size, with serifs and a slashed zero (#1045).
    #[test]
    fn ms_sans_serif_sizes_are_drawn_from_outlines() {
        for (height, stem) in [(16, 1), (20, 1), (24, 2), (29, 2), (37, 3)] {
            let sizes = RASTERS.iter().filter(|r| r.face == SANS_FACE);
            let r = sizes.clone().find(|r| r.height == height).unwrap();
            let i = RASTERS.iter().position(|s| std::ptr::eq(s, r)).unwrap();
            for page in [1250, 1251, 1252, 1253, 1254, 1257] {
                let key = |bold| Key {
                    page,
                    base: 16,
                    cell: height,
                    glyph_width: 1,
                    bold,
                    fixed: false,
                    widths: Widths::Raster(0),
                };
                let (regular, bold) = (raster_glyphs(key(false), i), raster_glyphs(key(true), i));
                let page = CodePage::by_number(page as u32).unwrap();
                let r = raster(i, page);
                for b in 0x20..=0xFFu8 {
                    let (g, h) = (&regular.glyphs[b as usize], &bold.glyphs[b as usize]);
                    let c = page.char(b);
                    let w = raster_width(r, page, b, 1);
                    assert_eq!((g.advance, h.advance), (w, w + 1), "{height} U+{c:04X}");
                    assert_eq!((g.rows.len(), g.stride), (height as usize, 1));
                    let all = g.rows.iter().fold(0, |a, &r| a | r);
                    assert!(64 - all.leading_zeros() as i32 <= w, "{height} U+{c:04X}");
                    let smeared: Vec<u64> = g.rows.iter().map(|r| r | r << 1).collect();
                    assert_eq!(h.rows, smeared, "{height} U+{c:04X}");
                }
                let rows = |b: u8| {
                    let rows = regular.glyphs[b as usize].rows.iter();
                    rows.copied().filter(|&r| r != 0).collect::<Vec<u64>>()
                };
                // No letter's stem is wider, whatever the page's width for
                // it: those that Windows' letter goes on further than
                // Liberation's had theirs doubled into a block. The accents
                // that Unicode has as letters have no stem.
                for (b, rows) in outline_rows(r, page).iter().enumerate().skip(0x20) {
                    let letter = char::from_u32(page.char(b as u8) as u32);
                    let stemmed = |c: &char| c.is_alphabetic() && !('ʰ'..='˿').contains(c);
                    let (Some(rows), Some(c)) = (rows, letter.filter(stemmed)) else {
                        continue;
                    };
                    let high = rows.iter().filter(|&&r| r != 0).count();
                    let is_stem = |x: &u32| {
                        let column = rows.split(|r| r >> x & 1 == 0);
                        3 * column.map(<[u64]>::len).max().unwrap_or(0) >= 2 * high
                    };
                    let columns: Vec<u32> = (0..64).collect();
                    let stems = columns.split(|x| !is_stem(x)).map(<[u32]>::len);
                    // Some of the 16-pixel size have no room for two apart.
                    let most = if height == 16 { 2 } else { stem as usize };
                    assert!(stems.max().unwrap() <= most, "{height} {c}");
                }
                // One stem from top to bottom, without serifs.
                for b in [b'I', b'l'] {
                    let rows = rows(b);
                    assert_eq!(rows[0].count_ones(), stem, "{height} {}", b as char);
                    assert!(rows.iter().all(|&r| r == rows[0]), "{height} {}", b as char);
                }
                // Two stems as wide in "H", and nothing between the sides
                // of the "0".
                let top = rows(b'H')[0];
                assert_eq!(top.count_ones(), 2 * stem, "{height} H");
                let zero = rows(b'0');
                let sides = zero[zero.len() / 2];
                assert_eq!((sides & !(sides << 1)).count_ones(), 2, "{height} 0");
            }
        }
    }

    /// Stretched, each pixel is a block, and bold adds one column to it. A
    /// row over 64 columns goes on in the next word.
    #[test]
    fn a_raster_size_is_stretched_by_blocks() {
        assert_eq!(stretched(&[0b101], 6, 2, 2, false), (vec![0b11_0011; 2], 1));
        assert_eq!(stretched(&[0b101], 6, 2, 1, true), (vec![0b111_0111], 1));
        let (rows, stride) = stretched(&[1 << 20 | 1], 88, 4, 1, false);
        assert_eq!((rows, stride), (vec![0xF, 0xF << 16], 2));
    }

    /// The sizes of MS Serif, Small Fonts, Courier and Fixedsys are Windows
    /// 98 SE's: which one each height gets, its metrics and its widths, as
    /// the probe logged them. They were the VGA's glyphs scaled to any
    /// height (#1336).
    #[test]
    fn raster_fonts_have_windows_98s_sizes() {
        let log = include_str!("../../../fixtures/probe-raster-widths/results-win98se.txt");
        let mut others = Vec::new();
        for face in ["MS Serif", "Small Fonts", "Courier", "Fixedsys"] {
            let part = log.split("face ").find(|p| p.starts_with(face)).unwrap();
            let mut logged = HashMap::new();
            let mut lines = part.lines();
            while let Some(line) = lines.next() {
                let words: Vec<&str> = line.split(' ').collect();
                if words[0] != "ask" {
                    continue;
                }
                let after = |name: &str| -> i32 {
                    let at = words.iter().position(|w| *w == name).unwrap();
                    words[at + 1].parse().unwrap()
                };
                let metrics = ["height", "ascent", "internal", "average", "max"].map(after);
                let widths = lines.by_ref().take(8).flat_map(|l| l.split(' '));
                let widths: Vec<i32> = widths.map(|w| w.parse().unwrap()).collect();
                logged.insert(words[1].parse::<i32>().unwrap(), (metrics, widths));
            }
            // A height without a line has the metrics of the one before.
            let mut now = None;
            for height in -50..=50 {
                now = logged.get(&height).or(now);
                let (metrics, widths) = now.unwrap();
                let f = realize(&Log::of(&logfont(height, 0, 400, 1, 0, face)), height, 0);
                assert_eq!(f.face, face);
                let got = [f.height, f.ascent, f.internal_leading, f.average, f.max];
                if got != *metrics {
                    others.push((face, height));
                    continue;
                }
                for b in 0x20..=0xFFu8 {
                    assert_eq!(f.advance(b), widths[b as usize], "{face} {height} {b:02X}");
                }
            }
        }
        assert!(others.len() <= 10, "{others:?}");
        assert!(others.iter().all(|&(_, h)| h == 4 || !(-14..=28).contains(&h)));
    }

    /// These fonts are drawn up to 8 times as high but 5 times as wide, and
    /// a width asked for at most doubles a size but Courier's largest, as
    /// the probe logged: the height and average width of each.
    #[test]
    fn raster_fonts_are_stretched_as_windows_98_does() {
        for (face, height, width, logged) in [
            ("MS Serif", 200, 0, (210, 80)),
            ("MS Serif", 189, 0, (189, 60)),
            ("Small Fonts", 88, 0, (88, 25)),
            ("MS Serif", -8, 5, (10, 4)),
            ("MS Serif", -8, 60, (10, 8)),
            ("MS Serif", -13, 9, (16, 6)),
            ("MS Serif", -13, 10, (16, 12)),
            ("MS Serif", 20, 60, (20, 8)),
            ("Small Fonts", 20, 3, (20, 8)),
            ("Courier", 150, 0, (140, 60)),
            ("Courier", 20, 18, (20, 12)),
            ("Courier", 20, 19, (20, 24)),
            ("Courier", 20, 35, (20, 36)),
            ("Courier", 20, 60, (20, 60)),
            ("Courier", 16, 13, (16, 9)),
            ("Courier", 16, 26, (16, 18)),
            ("Courier", 16, 45, (16, 45)),
            ("Courier", 32, 9, (32, 9)),
            ("Courier", 32, 27, (32, 18)),
            ("Courier", 40, 60, (40, 60)),
            ("Fixedsys", 26, 12, (15, 8)),
            ("Fixedsys", 26, 24, (15, 16)),
            ("Fixedsys", 32, 9, (30, 8)),
            ("Fixedsys", 40, 12, (30, 16)),
            ("Fixedsys", 40, 60, (30, 40)),
            ("Fixedsys", 32, 27, (30, 16)),
            ("Courier", -13, 13, (13, 16)),
            ("Fixedsys", 20, 12, (15, 8)),
            ("Fixedsys", 20, 60, (15, 16)),
        ] {
            let log = Log::of(&logfont(height, width, 400, 1, 0, face));
            let f = realize(&log, height, width);
            assert_eq!((f.height, f.average), logged, "{face} {height} {width}");
        }
    }

    /// MS Serif's larger sizes are drawn from Liberation Serif: each glyph
    /// is in its cell and its width, and none lost the thin upright of its
    /// plus sign, which left a minus sign at 16 pixels.
    #[test]
    fn ms_serif_sizes_are_drawn_from_outlines() {
        for height in [16, 19, 21, 27, 35] {
            let r = RASTERS
                .iter()
                .find(|r| (r.face, r.height) == (SERIF_FACE, height))
                .unwrap();
            let glyphs = outline_rows(r, CodePage::WESTERN);
            for b in b'!'..=b'~' {
                let rows = glyphs[b as usize].as_ref();
                let rows = rows.unwrap_or_else(|| panic!("{height} {}", b as char));
                assert_eq!(rows.len(), height as usize);
                let all = rows.iter().fold(0, |a, r| a | r);
                let width = i32::from(r.widths[b as usize - 0x20]);
                assert!(
                    all != 0 && 64 - all.leading_zeros() as i32 <= width,
                    "{height} {}",
                    b as char
                );
            }
            let plus = glyphs[b'+' as usize].as_ref().unwrap();
            assert!(plus.iter().filter(|&&r| r != 0).count() >= 5, "{height}");
        }
    }

    /// The small sizes have a letter drawn for each printable ASCII
    /// character, in its width less a column.
    #[test]
    fn small_sizes_draw_every_ascii_character() {
        for (face, height) in [
            ("Small Fonts", 8),
            ("Small Fonts", 10),
            ("Small Fonts", 11),
            ("MS Serif", 10),
            ("MS Serif", 11),
            ("MS Serif", 13),
        ] {
            let serif = face == "MS Serif";
            let set = small::set_of(serif, height).unwrap();
            let fi = if serif { SERIF_FACE } else { SMALL_FACE };
            let r = RASTERS.iter().find(|r| (r.face, r.height) == (fi, height)).unwrap();
            for b in b'!'..=b'~' {
                let body = i32::from(r.widths[b as usize - 0x20]) - 1;
                let rows = set.glyph(b.into(), body, height, r.ascent);
                let all = rows.expect(face).iter().fold(0, |a, r| a | r);
                assert!(all != 0 && 64 - all.leading_zeros() as i32 <= body, "{face} {b:02X}");
            }
        }
    }

    #[test]
    fn ms_sans_serif_8_accents_fit_narrow_letters() {
        let e = System {
            charset: nls::EASTEUROPE_CHARSET,
            oem: CodePage::US_OEM,
        };
        let log = Log::of(&logfont(-11, 0, 400, 1, 0, "MS Sans Serif"));
        let f = super::realize(&log, &e, -11, 0);
        let width = |c: u16| f.advance(f.page.byte(c).unwrap());
        // A letter with an accent is as wide as its letter, as in code
        // page 1252: N acute as N, s caron as s.
        assert_eq!(width(0x0143), width(u16::from(b'N')));
        assert_eq!(width(0x0161), width(u16::from(b's')));
        // The caron of d, l, t and L is written beside the ascender,
        // which widens d, l and t.
        assert_eq!(width(0x013D), width(u16::from(b'L')));
        assert!(width(0x010F) > width(u16::from(b'd')));
        // Polish l with stroke has a glyph drawn for it.
        let l = f.glyph(f.page.byte(0x0142).unwrap());
        assert!(l.rows.iter().any(|&r| r.count_ones() == 2));
        // Western i grave is i's width, 2: its mark is squeezed into the
        // one column above the dotless stem.
        let w = realize(&log, -11, 0);
        let i_grave = &w.glyph(0xEC).rows;
        assert_eq!(w.advance(0xEC), 2);
        assert_eq!(&i_grave[2..5], &[1, 1, 0]);
    }

    #[test]
    fn ms_sans_serif_8_stretched_past_its_rows_keeps_whole_glyphs() {
        // Eight times wider, W's 10 drawn columns would need 80; it takes
        // its ROM glyph squeezed into 60, as the other faces do.
        let log = Log::of(&logfont(-11, 40, 400, 0, 0, "MS Sans Serif"));
        let f = realize(&log, -11, 40);
        assert_eq!(f.advance(b'W'), 88);
        let all = f.glyph(b'W').rows.iter().fold(0, |a, &r| a | r);
        assert!(all >> 60 == 0, "no lit column past 60");
        // n fits, and is drawn: its 5 columns are 40.
        let n = f.glyph(b'n').rows.iter().fold(0, |a, &r| a | r);
        assert_eq!(n, (1 << 40) - 1);
    }

    #[test]
    fn ms_sans_serif_8_keeps_thin_strokes() {
        let log = Log::of(&logfont(-11, 0, 400, 0, 0, "MS Sans Serif"));
        let f = realize(&log, -11, 0);
        let rows = |b: u8| f.glyph(b).rows.clone();
        // Every printable character has a glyph of its own: t and r keep
        // their crossbar and arm, 0 and 8 differ. I and l are the same
        // line, I a column wider.
        let look = |b: u8| (rows(b), f.advance(b));
        for a in 0x21..0x7F {
            for b in a + 1..0x7F {
                assert_ne!(look(a), look(b), "{} {}", a as char, b as char);
            }
        }
        // Strokes are a pixel wide: l is one column, o two of them.
        assert!(rows(b'l').iter().all(|&r| r == 0 || r == 1));
        assert!(
            rows(b'o')
                .iter()
                .all(|&r| r.count_ones() != 2 || r == 0b10001)
        );
        // The glyphs stay inside the advance less a column.
        for b in 0x21..0x7F {
            let all = rows(b).iter().fold(0, |a, &r| a | r);
            assert!(
                64 - all.leading_zeros() < f.advance(b) as u32,
                "{}",
                b as char
            );
        }
    }

    #[test]
    fn ms_sans_serif_8_bold_and_wide() {
        let regular = realize(
            &Log::of(&logfont(-11, 0, 400, 0, 0, "MS Sans Serif")),
            -11,
            0,
        );
        let bold = realize(
            &Log::of(&logfont(-11, 0, 700, 0, 0, "MS Sans Serif")),
            -11,
            0,
        );
        // Bold is the glyph smeared a pixel to the right, a column wider.
        let (r, b) = (regular.glyph(b'H'), bold.glyph(b'H'));
        let smeared: Vec<u64> = r.rows.iter().map(|&x| x | x << 1).collect();
        assert_eq!(b.rows, smeared);
        assert_eq!(b.advance, r.advance + 1);
        // Twice as wide, each pixel is drawn as two.
        let wide = realize(
            &Log::of(&logfont(-11, 10, 400, 0, 0, "MS Sans Serif")),
            -11,
            10,
        );
        let (l, w) = (regular.glyph(b'l'), wide.glyph(b'l'));
        let doubled: Vec<u64> = l.rows.iter().map(|&x| x * 0b11).collect();
        assert_eq!(w.rows, doubled);
        assert_eq!(w.advance, 2 * l.advance);
    }

    #[test]
    fn big_ms_sans_serif_glyphs_stay_in_their_rows() {
        // 128 pixels scales the 37 pixel size's widths past the 64
        // columns of a word, so a row has two, and the "W" its right side.
        let log = Log::of(&logfont(128, 0, 700, 0, 0, "MS Sans Serif"));
        let f = realize(&log, 128, 0);
        let (g, wide) = (f.glyph(b'W'), f.advance(b'W') as u32);
        assert!(wide > 64);
        assert_eq!(g.stride, 2);
        let all = |word| g.rows.iter().skip(word).step_by(2).fold(0, |a, &r| a | r);
        assert_ne!(all(0), 0);
        let last = 128 - all(1).leading_zeros();
        assert!((wide - 12..=wide).contains(&last), "{last} of {wide}");
    }

    #[test]
    fn fixed_pitch_fonts_have_one_width() {
        let log = Log::of(&logfont(0, 0, 0, 0, 0, "Courier"));
        let f = realize(&log, 0, 0);
        assert_eq!(f.advance(b'i'), f.advance(b'W'));
    }

    fn extent(f: &Realized, text: &str) -> i32 {
        text.bytes().map(|b| f.advance(b)).sum()
    }

    /// Arial as CyberStorm 2 asks for it (10, 12 and 16 points) takes the
    /// room it takes in Windows 98 SE: its GetTextMetricsA and
    /// GetTextExtentPoint32A there.
    #[test]
    fn arial_takes_windows_98s_room() {
        let f = realize(&Log::of(&logfont(-13, 0, 400, 0, 0, "Arial")), -13, 0);
        assert_eq!(
            (f.height, f.ascent, f.internal_leading, f.average_width()),
            (16, 13, 3, 6)
        );
        assert_eq!(f.max_width(), 35);
        assert_eq!(extent(&f, "Sound Effects"), 81);
        assert_eq!(extent(&f, "Extreme Confirmation"), 125);
        assert_eq!(extent(&f, "Extreme Information"), 116);
        let f = realize(&Log::of(&logfont(-16, 0, 700, 0, 0, "Arial")), -16, 0);
        assert_eq!((f.height, f.average_width()), (19, 8));
        assert_eq!(extent(&f, "Hercbase Ambient Animations"), 230);
        let f = realize(&Log::of(&logfont(-21, 0, 700, 0, 0, "Arial")), -21, 0);
        assert_eq!(extent(&f, "CUC (Celestine UltraCryo Inc.)"), 298);
    }

    /// Times New Roman and Courier New the same.
    #[test]
    fn times_and_courier_new_take_windows_98s_room() {
        let log = Log::of(&logfont(-13, 0, 400, 0, 0, "Times New Roman"));
        let f = realize(&log, -13, 0);
        assert_eq!(extent(&f, "The quick brown fox jumps over the lazy dog"), 239);
        let f = realize(&Log::of(&logfont(16, 0, 400, 0, 0, "Courier New")), 16, 0);
        assert_eq!((f.height, f.average_width()), (16, 8));
        assert_eq!(extent(&f, "Sound Effects"), 13 * 8);
    }

    fn arial(height: i32, charset: u8) -> Realized {
        realize(&Log::of(&logfont(height, 0, 400, charset, 0, "Arial")), height, 0)
    }

    /// Code page 1252 of Windows 98 has no Z with caron: its TrueType
    /// fonts draw 8Eh with the missing glyph. Code page 1250 has it, and
    /// 1257 lacks its dot above (FFh). Some bytes 1250 and 1253 leave
    /// undefined are 1252's characters, others the missing glyph.
    #[test]
    fn truetype_fonts_lack_what_windows_98s_code_pages_lack() {
        let f = arial(-80, ANSI_CHARSET);
        assert_eq!(f.advance(0x8E), 60);
        assert_eq!(f.advance(0x81), 60);
        assert_eq!(arial(-80, nls::EASTEUROPE_CHARSET).advance(0x8E), 49);
        assert_eq!(arial(-80, nls::BALTIC_CHARSET).advance(0xFF), 60);
        // 1253 leaves 8Ch undefined, and its table has 1252's OE there.
        assert_eq!(arial(-80, nls::GREEK_CHARSET).advance(0x8C), 80);
        assert_eq!(arial(-80, nls::GREEK_CHARSET).advance(0xD2), 60);
        assert_eq!(arial(-80, nls::EASTEUROPE_CHARSET).advance(0x83), 44);
    }

    /// The other code pages' letters have Windows 98's hinted widths too:
    /// Cyrillic Zhe is 11 pixels in Arial -13, a pixel less than its
    /// advance scaled.
    #[test]
    fn cyrillic_letters_have_windows_98s_widths() {
        let f = arial(-13, nls::RUSSIAN_CHARSET);
        assert_eq!(f.advance(0xC6), 11);
        assert_eq!(f.advance(0xD4), 11);
    }

    /// A font of an added face, 12 pixels high, of the weight `weight`.
    fn added(face: &str, weight: u16) -> Rc<Fnt> {
        let mut bytes = super::super::fnt::tests::fnt(face, 12);
        bytes[0x53..0x55].copy_from_slice(&weight.to_le_bytes());
        Rc::new(Fnt::parse(bytes).unwrap())
    }

    /// Of an added face's fonts of the height asked for, a bold font
    /// gets the bold one and a regular font the regular one, whatever
    /// their order; with one of them alone, bold is made of the regular.
    #[test]
    fn an_added_face_gives_the_font_of_the_weight_asked_for() {
        let sizes = [added("Two", 400), added("Two", 700)];
        for order in [[0, 1], [1, 0]] {
            let sizes = order.map(|i| sizes[i].clone());
            for (asked, got) in [(700, 700), (400, 400), (0, 400)] {
                let log = Log::of(&logfont(12, 0, asked, 0, 0, "Two"));
                let f = realize_file(&log, &System::WESTERN, &sizes, 12, 0).unwrap();
                assert_eq!(f.weight, got, "{asked} of {order:?}");
                assert_eq!(f.advance(b'!'), 2, "{asked} of {order:?}");
            }
        }
        let log = Log::of(&logfont(12, 0, 700, 0, 0, "Two"));
        let f = realize_file(&log, &System::WESTERN, &[added("Two", 400)], 12, 0).unwrap();
        assert_eq!((f.weight, f.advance(b'!')), (700, 3));
    }

    /// A TrueType file added: its family's fonts are drawn from its
    /// outlines at the size asked for, with its metrics, where GDI's own
    /// faces would draw a ROM glyph.
    #[test]
    fn an_added_truetype_face_is_drawn_from_its_outlines() {
        let files = [AddedFile {
            name: "FACE.TTF".into(),
            fonts: Vec::new(),
            truetype: Ttf::fonts_of_file(&super::super::ttf::tests::ttf("Outlined", false))
                .into_iter()
                .map(Rc::new)
                .collect(),
            ..Default::default()
        }];
        let log = Log::of(&logfont(-20, 0, 0, 0, 0, "Outlined"));
        let f = realize_added_truetype(&files, &log, &System::WESTERN, -20, 0).unwrap();
        assert_eq!(f.face, "Outlined");
        assert_eq!((f.height, f.ascent, f.charset), (20, 16, ANSI_CHARSET));
        assert_eq!(f.average_width(), 10);
        // "A" is the font's square: 10 pixels a side on the baseline.
        let a = f.glyph(b'A');
        assert_eq!((a.advance, a.offset), (12, 2));
        assert_eq!(a.rows.iter().filter(|&&r| r == (1 << 10) - 1).count(), 10);
        assert_eq!(a.rows[15], (1 << 10) - 1);
        assert_eq!(a.rows[16], 0);
        // Another face isn't the file's.
        let other = Log::of(&logfont(-20, 0, 0, 0, 0, "Arial"));
        assert!(realize_added_truetype(&files, &other, &System::WESTERN, -20, 0).is_none());
        // Bold of the regular font is made bold, a column wider.
        let bold = Log::of(&logfont(-20, 0, 700, 0, 0, "Outlined"));
        let b = realize_added_truetype(&files, &bold, &System::WESTERN, -20, 0).unwrap();
        assert_eq!((b.weight, b.advance(b'A')), (700, 13));
        assert_eq!(b.glyph(b'A').rows[15], (1 << 11) - 1);
    }

    /// An added TrueType font says it is one in its metrics, and is
    /// listed as Windows lists TrueType families: each family once
    /// without a family's name, each of its fonts with one, in each of
    /// its character sets for EnumFontFamiliesEx.
    #[test]
    fn an_added_truetype_font_is_listed_and_says_it_is_one() {
        let ttf = super::super::ttf::tests::ttf;
        let fonts = |family: &str, symbol: bool| -> Vec<Rc<Ttf>> {
            Ttf::fonts_of_file(&ttf(family, symbol))
                .into_iter()
                .map(Rc::new)
                .collect()
        };
        let file = |name: &str, truetype| AddedFile {
            name: name.into(),
            fonts: Vec::new(),
            truetype,
            ..Default::default()
        };
        let files = [
            file("A.TTF", fonts("Listed", false)),
            file("B.TTF", fonts("Listed", false)),
            file("S.TTF", fonts("Marks", true)),
        ];
        let log = Log::of(&logfont(-20, 0, 0, 0, 0, "Listed"));
        let f = realize_added_truetype(&files, &log, &System::WESTERN, -20, 0).unwrap();
        let tm = text_metric(&Dc::new(dc::DISPLAY), &f);
        assert_eq!(
            tm[51] & (TMPF_VECTOR | TMPF_TRUETYPE),
            TMPF_VECTOR | TMPF_TRUETYPE
        );
        let sys = &System::WESTERN;
        let item = |i: u32, c: u8| ADDED_TRUETYPE | i << 8 | c as u32;
        assert_eq!(
            added_truetype_items(&files, sys, None, DEFAULT_CHARSET, false),
            [item(0, ANSI_CHARSET), item(2, SYMBOL_CHARSET)]
        );
        assert_eq!(
            added_truetype_items(&files, sys, Some("listed"), DEFAULT_CHARSET, false),
            [item(0, ANSI_CHARSET), item(1, ANSI_CHARSET)]
        );
        assert_eq!(
            added_truetype_items(&files, sys, None, SYMBOL_CHARSET, true),
            [item(2, SYMBOL_CHARSET)]
        );
        assert!(added_truetype_items(&files, sys, Some("Arial"), DEFAULT_CHARSET, true).is_empty());
    }

    /// A symbol font's bytes are its characters F000h up, in
    /// SYMBOL_CHARSET whatever character set the logical font asks for.
    #[test]
    fn an_added_symbol_font_draws_its_bytes() {
        let files = [AddedFile {
            name: "SYM.TTF".into(),
            fonts: Vec::new(),
            truetype: Ttf::fonts_of_file(&super::super::ttf::tests::ttf("Symbols", true))
                .into_iter()
                .map(Rc::new)
                .collect(),
            ..Default::default()
        }];
        let log = Log::of(&logfont(-20, 0, 0, ANSI_CHARSET, 0, "Symbols"));
        let f = realize_added_truetype(&files, &log, &System::WESTERN, -20, 0).unwrap();
        assert_eq!(f.charset, SYMBOL_CHARSET);
        assert_eq!(f.advance(b'A'), 12);
        assert!(f.glyph(b'A').rows.iter().any(|&r| r != 0));
    }

    /// A file added twice lists its fonts once.
    #[test]
    fn a_file_added_twice_has_its_fonts_once() {
        let file = |name: &str| AddedFile {
            name: name.into(),
            fonts: vec![added("Twice", 400)],
            truetype: Vec::new(),
            ..Default::default()
        };
        let files = [file("A.FON"), file("a.fon"), file("B.FON")];
        assert_eq!(added_fonts(&files).count(), 2);
    }

    /// The Font dialog offers a raster face the sizes it has: the Japanese
    /// Windows' Fixedsys, of 14 points, isn't another Windows'.
    #[test]
    fn a_raster_face_lists_its_own_sizes() {
        let points = |sys: &System, name: &str| {
            let list = listed(sys, &[]);
            list.iter().find(|f| f.name == name).unwrap().points.clone()
        };
        assert_eq!(points(&System::WESTERN, "Fixedsys"), [9]);
        assert_eq!(points(&japanese(), "Fixedsys"), [9, 14]);
        // As Windows 98 SE lists them (fixtures/probe-font-dialog).
        let sans = points(&System::WESTERN, "MS Sans Serif");
        assert_eq!(sans, [8, 10, 12, 14, 18, 24]);
        assert_eq!(points(&System::WESTERN, "System"), [10]);
    }

    /// A Japanese face is listed by its Shift-JIS name, the one a LOGFONT
    /// has, so each is told from the others and found again.
    #[test]
    fn japanese_faces_are_listed_by_the_bytes_of_their_names() {
        let list = listed(&japanese(), &[]);
        for face in &japanese::FACES {
            let name = crate::dosstr::from_bytes(face.shift_jis);
            let listed = list.iter().filter(|f| f.name == name).count();
            assert_eq!(listed, 1, "{}", face.name);
        }
    }

    /// A raster font of a file has the pitch a LOGFONT gives it, and not
    /// its header's bit, which is set where the pitch varies; and a long
    /// name is cut to what a LOGFONT holds.
    #[test]
    fn an_added_raster_face_is_listed_as_a_logfont_has_it() {
        let long = "A face whose name is longer than a LOGFONT's";
        let files = [AddedFile {
            name: "A.FON".into(),
            fonts: vec![added("Varied", 400), added("Varied", 700), added(long, 400)],
            truetype: Vec::new(),
            ..Default::default()
        }];
        let list = listed(&System::WESTERN, &files);
        let varied = list.iter().find(|f| f.name == "Varied").unwrap();
        assert_eq!(varied.pitch_family, FF_SWISS | VARIABLE_PITCH);
        let styles: Vec<_> = varied.styles.iter().map(|s| s.name.as_str()).collect();
        assert_eq!(styles, ["Regular", "Bold"]);
        assert!(list.iter().any(|f| f.name == long[..31]));
    }

    /// A TrueType font is bold where its file says so: a Regular of the
    /// weight 900, as Arial Black is, isn't.
    #[test]
    fn an_added_truetype_font_says_itself_that_it_is_bold() {
        let bytes = super::super::ttf::tests::ttf("Heavy", false);
        let mut heavy = Ttf::fonts_of_file(&bytes).remove(0);
        heavy.weight = 900;
        let files = [AddedFile {
            name: "HEAVY.TTF".into(),
            fonts: Vec::new(),
            truetype: vec![Rc::new(heavy)],
            ..Default::default()
        }];
        let list = listed(&System::WESTERN, &files);
        let style = &list.iter().find(|f| f.name == "Heavy").unwrap().styles[0];
        assert_eq!((style.weight, style.bold), (900, false));
    }
}
