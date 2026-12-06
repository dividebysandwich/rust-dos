//! The glyphs of the characters of the East Asian code pages (932, 936,
//! 949 and 950) for the fonts that have none: kana, the ideographs,
//! Hangul, the full-width forms and the other characters those code
//! pages' bytes reach.
//!
//! A font the emulated Windows has for the code page draws them where
//! there is one (`font::cjk_glyph`). Otherwise they come from GNU
//! Unifont 18.0.02 (`cjk.bin`, made by tools/gen_cjk_font.py, under the
//! SIL Open Font License 1.1), 16 pixels high, 8 or 16 wide, scaled to
//! the font's size. The file is compressed and unpacked the first time
//! GDI draws or measures such a character, so a program that never does
//! costs no memory. A build without the feature `cjk-font` has no file,
//! and draws those characters as the fonts' own glyphs for them, mostly
//! question marks.

use std::sync::OnceLock;

/// Unifont's rows of 16 pixels above the baseline.
pub const ASCENT: i32 = 14;
/// Unifont's height in pixels.
pub const HEIGHT: i32 = 16;

/// A character's glyph: 8 or 16 pixels wide, and its 16 rows, top first,
/// the leftmost pixel in bit 15.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Bitmap {
    pub width: i32,
    pub rows: [u16; 16],
}

/// The unpacked file: its characters, their widths and their rows.
#[cfg_attr(not(feature = "cjk-font"), allow(dead_code))]
struct Font {
    chars: Vec<u16>,
    widths: Vec<u8>,
    rows: Vec<u16>,
}

#[cfg(feature = "cjk-font")]
fn unpack() -> Option<Font> {
    use std::io::Read;
    static PACKED: &[u8] = include_bytes!("cjk.bin");
    let mut raw = Vec::new();
    flate2::read::ZlibDecoder::new(PACKED)
        .read_to_end(&mut raw)
        .ok()?;
    let n = u32::from_le_bytes(raw.get(..4)?.try_into().ok()?) as usize;
    let words = |b: &[u8]| -> Vec<u16> {
        b.as_chunks::<2>()
            .0
            .iter()
            .map(|&w| u16::from_le_bytes(w))
            .collect()
    };
    let chars = words(raw.get(4..4 + 2 * n)?);
    let widths = raw.get(4 + 2 * n..4 + 3 * n)?.to_vec();
    let rows = words(raw.get(4 + 3 * n..4 + 3 * n + 32 * n)?);
    Some(Font {
        chars,
        widths,
        rows,
    })
}

#[cfg(not(feature = "cjk-font"))]
fn unpack() -> Option<Font> {
    None
}

fn font() -> Option<&'static Font> {
    static FONT: OnceLock<Option<Font>> = OnceLock::new();
    FONT.get_or_init(unpack).as_ref()
}

/// Unifont's glyph of the character `c`, if the file has one.
pub fn bitmap(c: u16) -> Option<Bitmap> {
    // Below the East Asian code pages' non-ASCII characters: no need to
    // unpack the file for them.
    if c < 0x80 {
        return None;
    }
    let f = font()?;
    let i = f.chars.binary_search(&c).ok()?;
    Some(Bitmap {
        width: f.widths[i] as i32,
        rows: f.rows[i * 16..i * 16 + 16].try_into().ok()?,
    })
}

/// The glyph `b` scaled to `em` pixels high (and `em` wide for one 16
/// pixels wide, half that for one of 8), its rows as bit masks with the
/// leftmost pixel in bit 0, nearest pixel.
pub fn scaled(b: &Bitmap, em: i32) -> (i32, Vec<u64>) {
    let em = em.clamp(1, 64);
    let width = if b.width >= 16 { em } else { (em / 2).max(1) };
    let rows = (0..em)
        .map(|y| {
            let sy = (y * HEIGHT / em) as usize;
            let src = b.rows[sy];
            (0..width).fold(0u64, |acc, x| {
                let sx = x * b.width / width;
                if src & (0x8000 >> sx) != 0 {
                    acc | 1 << x
                } else {
                    acc
                }
            })
        })
        .collect();
    (width, rows)
}

#[cfg(all(test, feature = "cjk-font"))]
mod tests {
    use super::*;

    #[test]
    fn the_file_has_kana_ideographs_and_hangul() {
        for c in [0x3042, 0x30A2, 0x65E5, 0xAC00, 0xFF21] {
            let b = bitmap(c).unwrap_or_else(|| panic!("{c:04X}"));
            assert_eq!(b.width, 16, "{c:04X}");
            assert!(b.rows.iter().any(|&r| r != 0), "{c:04X}");
        }
        // Half-width katakana are 8 wide.
        assert_eq!(bitmap(0xFF71).unwrap().width, 8);
        assert_eq!(bitmap(b'A' as u16), None);
    }

    #[test]
    fn scaling_to_16_keeps_the_pixels() {
        let b = bitmap(0x65E5).unwrap();
        let (w, rows) = scaled(&b, 16);
        assert_eq!(w, 16);
        for (r, &src) in rows.iter().zip(&b.rows) {
            assert_eq!(*r as u16, src.reverse_bits());
        }
    }
}
