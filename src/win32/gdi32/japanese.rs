//! The TrueType faces of Japanese Windows 98: MS Gothic, MS P Gothic, MS UI
//! Gothic, MS Mincho and MS P Mincho. Their metrics and advances are what
//! Japanese Windows 98 SE reports for them
//! (fixtures/probe-japanese-faces), so that Japanese text takes as much
//! room as there. The glyphs are drawn by `font`: Latin letters from the
//! outlines of a Western face, kana and kanji from the machine's own
//! Japanese font or Unifont (`cjk`), each set into the face's advance.
//!
//! The advances are for 256 pixels to the em. Other sizes' are them scaled
//! and rounded, but for some characters of the proportional faces at 9 to
//! 20 pixels, which Windows gives a pixel more or less (3 at most).

use super::truetype;

/// The pixels to the em of the widths and metrics here.
pub const EM: i32 = 256;
/// The faces' ascent and descent, in `EM`ths.
const ASCENT: i32 = 220;
const DESCENT: i32 = 36;

/// One of the faces.
pub struct Face {
    /// The name in Unicode.
    pub name: &'static str,
    /// The name's bytes in code page 932, as programs give it.
    pub shift_jis: &'static [u8],
    /// Its lfPitchAndFamily.
    pub pitch_family: u8,
    /// The font of `truetype::style` its Latin letters are drawn from.
    pub latin: usize,
    /// The average and largest widths, in `EM`ths.
    average: i32,
    max: i32,
    /// How large the Latin letters are drawn across, as a fraction of the
    /// face's own pixels to the em.
    latin_scale: (i32, i32),
    /// None for a face of fixed pitch.
    widths: Option<Widths>,
}

/// The advances of a proportional face, in `EM`ths. Characters that have
/// none here are `EM` wide, or `missing` as single bytes.
struct Widths {
    ascii: &'static [u8; 95],
    kana: &'static [u8; 63],
    hiragana: &'static [u8; 83],
    katakana: &'static [u8; 86],
    letters: &'static [u8; 52],
    digits: i32,
    /// U+309D, U+309E, U+30FC, U+30FD and U+30FE, the iteration and long
    /// vowel marks.
    marks: [i32; 5],
    missing: i32,
}

/// The faces, in the order `font::FACES` has them.
pub const FACES: [Face; 5] = [
    Face {
        name: "\u{FF2D}\u{FF33} \u{30B4}\u{30B7}\u{30C3}\u{30AF}",
        shift_jis: b"\x82\x6C\x82\x72 \x83\x53\x83\x56\x83\x62\x83\x4E",
        pitch_family: 0x31,
        latin: truetype::COURIER_NEW * 4,
        average: 128,
        max: 256,
        latin_scale: (5, 6),
        widths: None,
    },
    Face {
        name: "\u{FF2D}\u{FF33} \u{FF30}\u{30B4}\u{30B7}\u{30C3}\u{30AF}",
        shift_jis: b"\x82\x6C\x82\x72 \x82\x6F\x83\x53\x83\x56\x83\x62\x83\x4E",
        pitch_family: 0x32,
        latin: truetype::ARIAL * 4,
        average: 107,
        max: 286,
        latin_scale: (7, 8),
        widths: Some(Widths {
            ascii: &P_GOTHIC_ASCII,
            kana: &P_GOTHIC_KANA,
            hiragana: &P_GOTHIC_HIRAGANA,
            katakana: &P_GOTHIC_KATAKANA,
            letters: &P_GOTHIC_LETTERS,
            digits: 175,
            marks: [188, 179, 246, 191, 191],
            missing: 113,
        }),
    },
    Face {
        name: "MS UI Gothic",
        shift_jis: b"MS UI Gothic",
        pitch_family: 0x32,
        latin: truetype::ARIAL * 4,
        average: 107,
        max: 286,
        latin_scale: (7, 8),
        widths: Some(Widths {
            ascii: &P_GOTHIC_ASCII,
            kana: &P_GOTHIC_KANA,
            hiragana: &UI_GOTHIC_HIRAGANA,
            katakana: &UI_GOTHIC_KATAKANA,
            letters: &P_GOTHIC_LETTERS,
            digits: 175,
            marks: [188, 179, 209, 191, 191],
            missing: 113,
        }),
    },
    Face {
        name: "\u{FF2D}\u{FF33} \u{660E}\u{671D}",
        shift_jis: b"\x82\x6C\x82\x72 \x96\xBE\x92\xA9",
        pitch_family: 0x11,
        latin: truetype::COURIER_NEW * 4,
        average: 128,
        max: 256,
        latin_scale: (5, 6),
        widths: None,
    },
    Face {
        name: "\u{FF2D}\u{FF33} \u{FF30}\u{660E}\u{671D}",
        shift_jis: b"\x82\x6C\x82\x72 \x82\x6F\x96\xBE\x92\xA9",
        pitch_family: 0x12,
        latin: truetype::TIMES_NEW_ROMAN * 4,
        average: 105,
        max: 276,
        latin_scale: (1, 1),
        widths: Some(Widths {
            ascii: &P_MINCHO_ASCII,
            kana: &P_MINCHO_KANA,
            hiragana: &P_MINCHO_HIRAGANA,
            katakana: &P_MINCHO_KATAKANA,
            letters: &P_MINCHO_LETTERS,
            digits: 159,
            marks: [167, 180, 256, 166, 205],
            missing: 112,
        }),
    },
];

impl Face {
    pub fn proportional(&self) -> bool {
        self.widths.is_some()
    }

    /// The width of the character `c` in `EM`ths. 0 stands for a single
    /// byte without a character.
    fn width(&self, c: u16) -> i32 {
        let single = matches!(c, 0..=0xA0 | 0xFF61..=0xFF9F | 0xF8F0..=0xF8F3)
            // The accent and degree signs that code page 932 has as
            // double bytes only.
            && !matches!(c, 0xA8 | 0xB0 | 0xB1 | 0xB4 | 0xB6);
        let Some(w) = &self.widths else {
            return if single { EM / 2 } else { EM };
        };
        // `None` past the table, `EM` where it has 0.
        let of = |table: &[u8], first: u16| {
            table
                .get(c.wrapping_sub(first) as usize)
                .map(|&w| if w == 0 { EM } else { w as i32 })
        };
        match c {
            0x20..=0x7E => of(w.ascii, 0x20).unwrap_or(w.missing),
            0xFF61..=0xFF9F => of(w.kana, 0xFF61).unwrap_or(w.missing),
            _ if single => w.missing,
            0x309D | 0x309E => w.marks[(c - 0x309D) as usize],
            0x30FC..=0x30FE => w.marks[(c - 0x30FC) as usize + 2],
            0xFF10..=0xFF19 => w.digits,
            0xFF21..=0xFF3A => of(w.letters, 0xFF21).unwrap_or(EM),
            0xFF41..=0xFF5A => of(&w.letters[26..], 0xFF41).unwrap_or(EM),
            0x3000..=0x3002 | 0xFF0C | 0xFF0E => 170,
            0xA8 | 0xB4 | 0xB6 | 0x2010 | 0x2018 | 0x2019 | 0x201C | 0x201D | 0x2020 | 0x2021 => {
                128
            }
            0x3008..=0x3011 | 0x3014 | 0x3015 | 0x309B | 0x309C | 0x30FB => 128,
            0xFF08 | 0xFF09 | 0xFF1A | 0xFF1B | 0xFF3B | 0xFF3D | 0xFF3E | 0xFF40 | 0xFF5B
            | 0xFF5D => 128,
            _ => of(w.hiragana, 0x3041)
                .or_else(|| of(w.katakana, 0x30A1))
                .unwrap_or(EM),
        }
    }
}

/// `v` `EM`ths at `ppem` pixels to the em, a half rounded up.
fn scale(v: i32, ppem: i32) -> i32 {
    (v * ppem + EM / 2) / EM
}

/// A face at a size, as TEXTMETRIC has it.
pub struct Size {
    pub ppem: i32,
    pub x_ppem: i32,
    pub height: i32,
    pub ascent: i32,
    pub average: i32,
    pub max: i32,
}

/// The face `i` at the height and width of a LOGFONT in device units: a
/// height above 0 is the cell's, one below the em's and 0 is 16 pixels; a
/// width above 0 is the average character's.
pub fn size(i: usize, device_height: i32, device_width: i32) -> Size {
    let face = &FACES[i];
    let cell = |ppem: i32| scale(ASCENT, ppem) + scale(DESCENT, ppem);
    let ppem = match device_height {
        0 => 16,
        h if h < 0 => h.saturating_neg(),
        // A cell is as high as its em or a pixel higher.
        h if h > 1 && cell(h) > h => h - 1,
        h => h,
    }
    .clamp(1, 1024);
    let own = scale(face.average, ppem).max(1);
    let (x_ppem, average, max) = if device_width > 0 {
        let w = device_width.min(1024);
        let max =
            (face.max as i64 * (ppem * w) as i64 * 2 + (EM * own) as i64) / (2 * EM * own) as i64;
        ((ppem * w / own).max(1), w, max as i32)
    } else {
        (ppem, own, scale(face.max, ppem))
    };
    Size {
        average,
        max,
        ..at(ppem, x_ppem)
    }
}

/// As much of `size` as drawing a face takes.
pub fn at(ppem: i32, x_ppem: i32) -> Size {
    let ascent = scale(ASCENT, ppem);
    Size {
        ppem,
        x_ppem,
        height: ascent + scale(DESCENT, ppem),
        ascent,
        average: 0,
        max: 0,
    }
}

/// How far the character `c` moves on in the face `i` at `x_ppem` pixels
/// to the em across. 0 stands for a single byte without a character.
pub fn advance(i: usize, c: u16, x_ppem: i32) -> i32 {
    scale(FACES[i].width(c), x_ppem)
}

/// The pixels to the em across at which the Latin letters of the face `i`
/// are drawn.
pub fn latin_ppem(i: usize, x_ppem: i32) -> i32 {
    let (n, d) = FACES[i].latin_scale;
    (x_ppem * n / d).max(1)
}

/// The em, cell height and average width of the face `i` in its design
/// units, as an enumeration's NEWTEXTMETRIC has them.
pub fn design_sizes(i: usize) -> (i32, i32, i32) {
    (EM, ASCENT + DESCENT, FACES[i].average)
}

/// The style name the fonts have, "standard" in code page 932, whether
/// made bold and italic or not.
pub const STYLE: &[u8] = b"\x95\x57\x8F\x80";

/// The tables of the face `i`'s font as far as GetOutlineTextMetrics reads
/// them, made of what it reports on Japanese Windows 98 SE: `OS/2`, `hhea`,
/// `head` and `post`.
pub fn tables(i: usize) -> [Vec<u8>; 4] {
    let face = &FACES[i];
    let mincho = face.pitch_family & 0xF0 == 0x10;
    let table = |size: usize, values: &[(usize, i32)]| {
        let mut t = vec![0; size];
        for &(at, v) in values {
            t[at..at + 2].copy_from_slice(&(v as i16).to_be_bytes());
        }
        t
    };
    let (left, right) = match (face.proportional(), mincho) {
        (false, _) => (0, 256),
        (true, false) => (-31, 255),
        (true, true) => (-21, 255),
    };
    let (thick, under) = if mincho { (12, -24) } else { (19, -17) };
    let mut os2 = table(
        78,
        &[
            (10, 128),
            (12, 128),
            (16, 92),
            (18, 128),
            (20, 128),
            (24, 220),
            (26, 13),
            (28, 66),
            (68, ASCENT),
            (70, -DESCENT),
        ],
    );
    // The PANOSE.
    let (serif, weight) = if mincho { (2, 4) } else { (11, 7) };
    let proportion = if face.proportional() { 0 } else { 9 };
    let letterform = if mincho { 3 } else { 2 };
    os2[32..42].copy_from_slice(&[2, serif, 6, proportion, weight, 2, 5, 8, letterform, 4]);
    [
        os2,
        table(36, &[(4, ASCENT), (6, -DESCENT), (18, 1)]),
        table(
            54,
            &[
                (18, EM),
                (36, left),
                (38, -35),
                (40, right),
                (42, ASCENT),
                (46, 25),
            ],
        ),
        table(32, &[(8, under), (10, thick)]),
    ]
}

/// The face whose name a program gives in code page 932 as `name`. One
/// after a "@", which asks for its characters turned for vertical text, is
/// the face itself here, and "Standard Gothic" is MS Gothic.
pub fn named(name: &[u8]) -> Option<usize> {
    if name == b"\x95\x57\x8F\x80\x83\x53\x83\x56\x83\x62\x83\x4E" {
        return Some(0);
    }
    let name = name.strip_prefix(b"@").unwrap_or(name);
    FACES
        .iter()
        .position(|f| f.shift_jis.eq_ignore_ascii_case(name))
}

/// The face Windows takes for a font in SHIFTJIS_CHARSET of no face it has,
/// by the font's lfPitchAndFamily.
pub fn by_family(pitch_family: u8) -> usize {
    let fixed = pitch_family & 3 == 1;
    match (pitch_family & 0xF0 == 0x10, fixed) {
        (true, true) => 3,
        (true, false) => 4,
        (false, true) => 0,
        (false, false) => 1,
    }
}

/// MS P Gothic's widths of 20h to 7Eh.
const P_GOTHIC_ASCII: [u8; 95] = [
    78, 56, 128, 128, 128, 128, 152, 52, 78, 78, 128, 128, 52, 128, 52, 128, 128, 128, 128, 128,
    128, 128, 128, 128, 128, 128, 52, 52, 128, 128, 128, 116, 171, 162, 163, 170, 166, 145, 141,
    174, 164, 63, 139, 153, 138, 190, 164, 181, 158, 181, 160, 154, 151, 164, 162, 190, 154, 151,
    145, 86, 129, 86, 106, 78, 106, 122, 127, 128, 127, 128, 78, 118, 128, 54, 56, 118, 54, 188,
    128, 130, 127, 127, 89, 118, 90, 128, 122, 166, 118, 122, 117, 60, 60, 60, 106,
];

/// Its widths of the half-width katakana, A1h to DFh.
const P_GOTHIC_KANA: [u8; 63] = [
    113, 113, 113, 113, 113, 140, 134, 114, 123, 120, 132, 134, 129, 112, 128, 164, 158, 145, 160,
    153, 163, 144, 167, 138, 159, 134, 170, 151, 163, 165, 142, 135, 154, 154, 154, 118, 165, 153,
    148, 166, 126, 163, 132, 140, 157, 164, 155, 116, 169, 130, 156, 170, 164, 133, 143, 131, 168,
    145, 143, 151, 144, 64, 59,
];

/// MS P Mincho's widths of 20h to 7Eh.
const P_MINCHO_ASCII: [u8; 95] = [
    78, 78, 118, 128, 128, 128, 157, 78, 78, 78, 128, 128, 78, 128, 78, 128, 128, 128, 128, 128,
    128, 128, 128, 128, 128, 128, 78, 78, 128, 128, 128, 128, 186, 170, 159, 179, 177, 153, 153,
    182, 185, 74, 99, 171, 150, 205, 170, 196, 144, 196, 154, 129, 160, 177, 170, 223, 168, 160,
    144, 85, 128, 85, 78, 78, 78, 116, 128, 119, 128, 121, 65, 121, 128, 62, 62, 126, 62, 180, 128,
    128, 128, 128, 94, 106, 90, 128, 122, 154, 120, 122, 116, 62, 56, 62, 128,
];

/// Its widths of the half-width katakana, A1h to DFh.
const P_MINCHO_KANA: [u8; 63] = [
    112, 112, 112, 112, 112, 147, 135, 123, 124, 134, 146, 136, 141, 112, 136, 170, 157, 150, 141,
    166, 167, 151, 153, 137, 160, 138, 167, 167, 152, 166, 138, 147, 163, 150, 163, 116, 170, 160,
    152, 166, 137, 170, 134, 153, 170, 157, 166, 115, 160, 136, 166, 163, 166, 142, 147, 120, 170,
    151, 147, 153, 157, 61, 58,
];

/// MS P Gothic's widths of the hiragana, U+3041 to U+3093, 0 for 256.
const P_GOTHIC_HIRAGANA: [u8; 83] = [
    191, 241, 206, 242, 154, 181, 192, 231, 206, 242, 0, 0, 216, 231, 151, 209, 242, 251, 204, 229,
    196, 226, 196, 196, 246, 251, 0, 0, 236, 246, 236, 236, 221, 231, 206, 244, 245, 231, 231, 196,
    226, 231, 241, 0, 0, 0, 0, 0, 0, 246, 246, 246, 0, 0, 0, 0, 0, 0, 0, 0, 0, 228, 0, 251, 251,
    206, 216, 0, 216, 251, 186, 221, 206, 191, 221, 0, 216, 221, 0, 0, 0, 219, 246,
];

/// MS P Gothic's widths of the katakana, U+30A1 to U+30F6, 0 for 256.
const P_GOTHIC_KATAKANA: [u8; 86] = [
    194, 230, 167, 211, 193, 241, 190, 229, 207, 239, 211, 236, 246, 247, 206, 241, 238, 246, 204,
    228, 0, 0, 230, 230, 231, 247, 234, 251, 206, 226, 196, 236, 233, 246, 188, 221, 236, 227, 246,
    166, 181, 241, 233, 211, 238, 181, 0, 0, 0, 196, 221, 221, 206, 226, 226, 242, 242, 242, 236,
    244, 244, 231, 171, 250, 184, 230, 206, 251, 208, 246, 161, 186, 207, 191, 0, 218, 221, 196,
    241, 0, 0, 206, 221, 246, 186, 199,
];

/// MS UI Gothic's widths of the hiragana, U+3041 to U+3093, 0 for 256.
const UI_GOTHIC_HIRAGANA: [u8; 83] = [
    163, 209, 169, 209, 121, 153, 161, 201, 169, 209, 209, 213, 193, 205, 129, 161, 209, 213, 177,
    197, 177, 197, 185, 185, 217, 217, 217, 217, 191, 204, 201, 201, 195, 201, 161, 201, 209, 201,
    209, 161, 189, 219, 201, 217, 227, 209, 219, 219, 219, 209, 213, 213, 209, 209, 209, 209, 209,
    209, 219, 219, 219, 193, 227, 209, 209, 195, 177, 217, 169, 219, 153, 193, 177, 161, 195, 227,
    195, 177, 217, 219, 219, 193, 209,
];

/// MS UI Gothic's widths of the katakana, U+30A1 to U+30F6, 0 for 256.
const UI_GOTHIC_KATAKANA: [u8; 86] = [
    150, 193, 145, 185, 150, 190, 153, 193, 169, 196, 183, 205, 209, 213, 177, 197, 201, 209, 177,
    197, 209, 213, 209, 213, 196, 209, 209, 213, 193, 205, 177, 185, 201, 201, 148, 188, 205, 196,
    209, 181, 185, 205, 191, 185, 209, 169, 217, 217, 213, 167, 181, 189, 173, 193, 193, 209, 209,
    209, 209, 213, 209, 193, 153, 209, 177, 193, 169, 209, 169, 209, 129, 161, 177, 150, 209, 193,
    185, 149, 193, 209, 209, 181, 191, 201, 148, 169,
];

/// MS P Mincho's widths of the hiragana, U+3041 to U+3093, 0 for 256.
const P_MINCHO_HIRAGANA: [u8; 83] = [
    193, 226, 192, 244, 130, 158, 180, 230, 205, 0, 242, 243, 203, 229, 165, 206, 234, 251, 193,
    222, 193, 226, 199, 199, 0, 0, 0, 0, 236, 246, 232, 243, 231, 231, 219, 0, 0, 231, 241, 180,
    216, 231, 243, 0, 0, 243, 248, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 242, 251, 251, 211, 0, 0, 244,
    194, 224, 0, 214, 239, 176, 201, 196, 164, 203, 252, 221, 205, 244, 242, 252, 219, 242,
];

/// MS P Mincho's widths of the katakana, U+30A1 to U+30F6, 0 for 256.
const P_MINCHO_KATAKANA: [u8; 86] = [
    192, 228, 171, 199, 181, 205, 206, 241, 207, 241, 225, 237, 227, 231, 191, 226, 226, 239, 203,
    221, 244, 246, 231, 231, 210, 231, 238, 243, 193, 219, 201, 233, 247, 242, 188, 217, 236, 231,
    0, 151, 181, 249, 233, 206, 236, 179, 250, 250, 250, 168, 218, 216, 216, 242, 242, 0, 0, 0,
    226, 236, 236, 238, 156, 221, 173, 241, 202, 237, 203, 241, 153, 180, 196, 156, 251, 213, 201,
    179, 206, 247, 246, 201, 221, 226, 178, 196,
];

/// MS P Gothic's widths of the full-width letters, A to Z and a to z.
const P_GOTHIC_LETTERS: [u8; 52] = [
    183, 199, 190, 194, 182, 162, 198, 197, 70, 155, 193, 161, 239, 197, 206, 182, 206, 194, 190,
    158, 197, 183, 251, 167, 166, 166, 147, 154, 144, 154, 144, 76, 148, 159, 64, 64, 152, 64, 240,
    159, 155, 155, 154, 97, 146, 86, 159, 131, 199, 133, 127, 130,
];

/// MS P Mincho's widths of the full-width letters, A to Z and a to z.
const P_MINCHO_LETTERS: [u8; 52] = [
    206, 183, 195, 208, 184, 176, 205, 220, 92, 92, 206, 173, 0, 214, 213, 174, 213, 186, 176, 184,
    219, 197, 250, 187, 199, 168, 136, 147, 136, 147, 139, 99, 143, 157, 75, 75, 146, 75, 224, 157,
    147, 147, 147, 106, 120, 108, 157, 139, 200, 147, 144, 128,
];

#[cfg(test)]
mod tests {
    use super::*;

    /// The sizes and advances Japanese Windows 98 SE reports
    /// (fixtures/probe-japanese-faces).
    #[test]
    fn sizes_and_advances_are_those_of_japanese_windows_98() {
        let of = |i, h, w| {
            let s = size(i, h, w);
            (s.height, s.ascent, s.average, s.max)
        };
        assert_eq!(of(0, -16, 0), (16, 14, 8, 16));
        assert_eq!(of(0, -9, 0), (9, 8, 5, 9));
        assert_eq!(of(0, -32, 0), (33, 28, 16, 32));
        assert_eq!(of(0, 32, 0).0, 31);
        assert_eq!(of(0, 1, 0), (1, 1, 1, 1));
        assert_eq!(of(1, -16, 0), (16, 14, 7, 18));
        assert_eq!(of(2, -12, 0), (12, 10, 5, 13));
        assert_eq!(of(4, 0, 0), (16, 14, 7, 17));
        // Two characters each: U+56FD and U+3042, and the half-width
        // katakana A and I.
        let text = |i, x, t: [u16; 2]| t.iter().map(|&c| advance(i, c, x)).sum::<i32>();
        let (wide, narrow) = ([0x56FD, 0x3042], [0xFF71, 0xFF72]);
        let widths: Vec<_> = (0..5)
            .map(|i| (text(i, 16, wide), text(i, 16, narrow)))
            .collect();
        assert_eq!(widths, [(32, 16), (31, 19), (29, 19), (32, 16), (30, 19)]);
        // H, and a byte without a character.
        assert_eq!(advance(1, b'H' as u16, 12), 8);
        assert_eq!(advance(0, 0, 9), 5);
        assert_eq!(advance(4, 0, 256), 112);
    }

    #[test]
    fn names_are_found_in_shift_jis_only() {
        for (i, face) in FACES.iter().enumerate() {
            assert_eq!(named(face.shift_jis), Some(i));
        }
        assert_eq!(named(b"ms ui gothic"), Some(2));
        assert_eq!(named(b"MS Gothic"), None);
    }
}
