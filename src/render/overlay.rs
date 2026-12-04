//! What the window draws over a 3D card's picture: the settings window,
//! messages, a cursor. The display hands a card the screen as the
//! window shows it and the card's own picture under it (`base`); the
//! card draws the pixels where the two differ over the picture it
//! composes, on the GPU. This finds the band of rows where they differ
//! and makes those rows' pixels, so that a card uploads that band and
//! no more.

use crate::video::Frame;

/// The rows of `screen` that differ from `base`, both of `size`, as a
/// band from the first such row to the last: in `pixels`, row after
/// row, each pixel `screen`'s colour, opaque where its colour differs
/// from `base`'s and clear (alpha 0) where it doesn't. The band's first
/// row and its number of rows, or None where the frames aren't of
/// `size` or nothing differs, `pixels` then left as it was.
pub fn band(
    screen: &Frame,
    base: &Frame,
    size: (u32, u32),
    pixels: &mut Vec<u8>,
) -> Option<(u32, u32)> {
    let fits = |frame: &Frame| (frame.width, frame.height) == size;
    if !fits(screen) || !fits(base) {
        return None;
    }
    let row = size.0 as usize * 4;
    let differs = |y: &usize| {
        let at = y * row..(y + 1) * row;
        screen.rgba[at.clone()] != base.rgba[at]
    };
    let rows = 0..size.1 as usize;
    let first = rows.clone().find(differs)?;
    let last = rows.rev().find(differs)?;
    let bytes = first * row..(last + 1) * row;
    pixels.clear();
    pixels.extend_from_slice(&screen.rgba[bytes.clone()]);
    let pairs = pixels.as_chunks_mut::<4>().0.iter_mut();
    for (pixel, under) in pairs.zip(base.rgba[bytes].as_chunks::<4>().0) {
        pixel[3] = if pixel[..3] == under[..3] { 0 } else { 0xFF };
    }
    Some((first as u32, (last + 1 - first) as u32))
}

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
        assert_eq!(band(&screen, &base, (4, 6), &mut pixels), Some((1, 3)));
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
        let base = frame(2, 2, 10);
        let mut screen = base.clone();
        screen.rgba[3] = 0;
        let mut pixels = Vec::new();
        assert_eq!(band(&screen, &base, (2, 2), &mut pixels), Some((0, 1)));
        assert!(pixels.as_chunks::<4>().0.iter().all(|p| p[3] == 0));
    }

    #[test]
    fn nothing_is_drawn_where_the_frames_agree_or_are_of_another_size() {
        let base = frame(2, 2, 10);
        let mut pixels = vec![1, 2, 3];
        assert_eq!(band(&base.clone(), &base, (2, 2), &mut pixels), None);
        assert_eq!(band(&frame(2, 3, 0), &base, (2, 2), &mut pixels), None);
        assert_eq!(pixels, [1, 2, 3]);
    }
}
