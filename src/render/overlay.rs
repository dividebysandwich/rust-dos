//! What the window draws over a 3D card's picture: the settings window,
//! messages, a cursor. The display hands a card the screen as the
//! window shows it and the card's own picture under it (`base`); the
//! card draws the pixels where the two differ, and those that Windows'
//! cursor set (`Frame::cursor_pixels`), over the picture it composes, on
//! the GPU. This finds the band of rows that have such pixels and makes
//! those rows' pixels, so that a card uploads that band and no more.
//!
//! While only the GPU has a 3dfx card's picture, `base` keeps whatever it
//! had before, black after a change of mode, so a pixel of the cursor may
//! have `base`'s colour. For a ToadForce the front ends fill `base` with
//! a colour that no cursor is expected to have.

use crate::video::Frame;
use std::ops::Range;

/// The rows of `screen` where a pixel's colour differs from `base`'s,
/// both of `size`, or Windows' cursor set a pixel, as a band from the
/// first such row to the last: in `pixels`, row after row, each pixel
/// `screen`'s colour, opaque where its colour differs from `base`'s or
/// the cursor set it, and clear (alpha 0) elsewhere. A row whose pixels
/// differ in alpha alone would draw nothing and doesn't count. Only the
/// rows in `candidates` are compared: the caller passes those where
/// something may be drawn over the picture, and every other row of
/// `screen` must be `base`'s. The band's first row and its number of
/// rows, or None where the frames aren't of `size` or there is no such
/// pixel, `pixels` then left as it was.
pub fn band(
    screen: &Frame,
    base: &Frame,
    size: (u32, u32),
    candidates: Range<usize>,
    pixels: &mut Vec<u8>,
) -> Option<(u32, u32)> {
    let fits = |frame: &Frame| (frame.width, frame.height) == size;
    if !fits(screen) || !fits(base) {
        return None;
    }
    let row = size.0 as usize * 4;
    let differs = |y: &usize| {
        let at = y * row..(y + 1) * row;
        colours_differ(&screen.rgba[at.clone()], &base.rgba[at])
    };
    let rows = candidates.start.min(size.1 as usize)..candidates.end.min(size.1 as usize);
    let width = size.0 as usize;
    let set = screen.cursor_pixels.iter().map(|&at| at as usize);
    let set = set.filter(|at| rows.contains(&(at / width)));
    // The cursor's pixels are in the order of its rows.
    let mut set_rows = set.clone().map(|at| at / width);
    let top = set_rows.next();
    let bottom = set_rows.next_back().or(top);
    let differing = rows.clone().find(differs);
    let first = differing.into_iter().chain(top).min()?;
    let differing = rows.clone().rev().find(differs);
    let last = differing.into_iter().chain(bottom).max()?;
    let bytes = first * row..(last + 1) * row;
    pixels.clear();
    pixels.extend_from_slice(&screen.rgba[bytes.clone()]);
    let pairs = pixels.as_chunks_mut::<4>().0.iter_mut();
    for (pixel, under) in pairs.zip(base.rgba[bytes].as_chunks::<4>().0) {
        // As words, the colour kept and the alpha set, in one store.
        let (ours, theirs) = (u32::from_le_bytes(*pixel), u32::from_le_bytes(*under));
        let alpha = if (ours ^ theirs) & COLOUR == 0 { 0 } else { 0xFF00_0000 };
        *pixel = ((ours & COLOUR) | alpha).to_le_bytes();
    }
    for at in set {
        pixels[(at - first * width) * 4 + 3] = 0xFF;
    }
    Some((first as u32, (last + 1 - first) as u32))
}

/// Whether a pixel of `a` has another colour than the same pixel of
/// `b`, alpha aside. Equal rows, the usual case, take one comparison.
fn colours_differ(a: &[u8], b: &[u8]) -> bool {
    if a == b {
        return false;
    }
    let mut pairs = a.as_chunks::<4>().0.iter().zip(b.as_chunks::<4>().0);
    pairs.any(|(ours, under)| !same_colour(ours, under))
}

/// Whether two RGBA pixels have the same colour, alpha aside: one
/// masked comparison of the four bytes as a word, which the compiler
/// can make for many pixels at once.
fn same_colour(a: &[u8; 4], b: &[u8; 4]) -> bool {
    (u32::from_le_bytes(*a) ^ u32::from_le_bytes(*b)) & COLOUR == 0
}

/// The colour's bytes of an RGBA pixel read as a little-endian word.
const COLOUR: u32 = 0x00FF_FFFF;

#[cfg(test)]
mod tests {
    use super::band;
    use crate::video::Frame;

    fn frame(w: u32, h: u32, value: u8) -> Frame {
        let mut f = Frame::new(w, h);
        for px in f.rgba.as_chunks_mut::<4>().0 {
            *px = [value, value, value, 0xFF];
        }
        f
    }

    #[test]
    fn the_band_runs_from_the_first_row_that_differs_to_the_last() {
        let base = frame(4, 6, 10);
        let mut screen = base.clone();
        // Row 1's pixel 2 and row 3's pixel 0 differ; row 2 doesn't.
        screen.rgba[(4 + 2) * 4..(4 + 2) * 4 + 3].copy_from_slice(&[1, 2, 3]);
        screen.rgba[(3 * 4) * 4..(3 * 4) * 4 + 3].copy_from_slice(&[4, 5, 6]);
        let mut pixels = vec![9; 7];
        assert_eq!(band(&screen, &base, (4, 6), 0..6, &mut pixels), Some((1, 3)));
        assert_eq!(pixels.len(), 3 * 4 * 4);
        let alpha: Vec<u8> = pixels.as_chunks::<4>().0.iter().map(|p| p[3]).collect();
        let mut want = vec![0u8; 12];
        want[2] = 0xFF;
        want[8] = 0xFF;
        assert_eq!(alpha, want);
        assert_eq!(pixels[2 * 4..2 * 4 + 3], [1, 2, 3]);
        assert_eq!(pixels[8 * 4..8 * 4 + 3], [4, 5, 6]);
    }

    #[test]
    fn an_alpha_alone_draws_nothing_over_the_picture() {
        let base = frame(2, 3, 10);
        let mut screen = base.clone();
        // Row 0's first pixel differs in alpha alone.
        screen.rgba[3] = 0;
        let mut pixels = vec![1, 2, 3];
        assert_eq!(band(&screen, &base, (2, 3), 0..3, &mut pixels), None);
        assert_eq!(pixels, [1, 2, 3]);
        // With row 2's second pixel in another colour, the band is
        // row 2 alone, and row 0 doesn't widen it.
        screen.rgba[(2 * 2 + 1) * 4..(2 * 2 + 1) * 4 + 3].copy_from_slice(&[4, 5, 6]);
        assert_eq!(band(&screen, &base, (2, 3), 0..3, &mut pixels), Some((2, 1)));
        let alpha: Vec<u8> = pixels.as_chunks::<4>().0.iter().map(|p| p[3]).collect();
        assert_eq!(alpha, [0, 0xFF]);
    }

    #[test]
    fn nothing_is_drawn_where_the_frames_agree_or_are_of_another_size() {
        let base = frame(2, 2, 10);
        let mut pixels = vec![1, 2, 3];
        assert_eq!(band(&base.clone(), &base, (2, 2), 0..2, &mut pixels), None);
        assert_eq!(band(&frame(2, 3, 0), &base, (2, 2), 0..2, &mut pixels), None);
        assert_eq!(pixels, [1, 2, 3]);
    }

    #[test]
    fn a_cursors_pixels_are_drawn_where_they_have_the_bases_colour() {
        // A black cursor over a frame that is black, as `base` is while
        // only the GPU has the card's picture.
        let base = frame(3, 6, 0);
        let mut screen = base.clone();
        screen.cursor_pixels = vec![3 + 1, 3 * 3 + 2];
        let mut pixels = Vec::new();
        let opaque = |pixels: &[u8]| -> Vec<usize> {
            let alpha = pixels.as_chunks::<4>().0.iter().map(|p| p[3]);
            alpha.enumerate().filter(|a| a.1 == 0xFF).map(|a| a.0).collect()
        };
        assert_eq!(band(&screen, &base, (3, 6), 0..6, &mut pixels), Some((1, 3)));
        assert_eq!(opaque(&pixels), [1, 2 * 3 + 2]);
        assert_eq!(band(&screen, &base, (3, 6), 2..6, &mut pixels), Some((3, 1)));
        assert_eq!(opaque(&pixels), [2]);
        assert_eq!(band(&screen, &base, (3, 6), 4..6, &mut pixels), None);
        // A message in the last row widens the band past the cursor.
        screen.rgba[5 * 3 * 4] = 9;
        assert_eq!(band(&screen, &base, (3, 6), 0..6, &mut pixels), Some((1, 5)));
        assert_eq!(opaque(&pixels), [1, 2 * 3 + 2, 4 * 3]);
    }

    #[test]
    fn only_the_candidate_rows_are_compared() {
        let base = frame(2, 6, 10);
        let mut screen = base.clone();
        // Rows 1 and 4 differ.
        screen.rgba[2 * 4..2 * 4 + 3].copy_from_slice(&[1, 2, 3]);
        screen.rgba[(4 * 2) * 4..(4 * 2) * 4 + 3].copy_from_slice(&[4, 5, 6]);
        let mut pixels = Vec::new();
        assert_eq!(band(&screen, &base, (2, 6), 3..6, &mut pixels), Some((4, 1)));
        assert_eq!(band(&screen, &base, (2, 6), 2..4, &mut pixels), None);
        // Candidates past the picture's end stop at its last row.
        assert_eq!(band(&screen, &base, (2, 6), 0..100, &mut pixels), Some((1, 4)));
        assert_eq!(band(&screen, &base, (2, 6), 0..0, &mut pixels), None);
    }
}
