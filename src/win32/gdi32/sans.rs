//! MS Sans Serif's sizes over 8 points (`font::RASTERS`), drawn from the
//! outlines of the Liberation Sans that ships with the emulator.
//!
//! Windows' SSERIFE.FON has bitmaps for them, which rust-dos can't ship.
//! Liberation Sans has the proportions they have, those of Helvetica, and
//! its instructions give stems of whole pixels, so filled one bit a pixel
//! its letters read as Windows' do. Each keeps the width that Windows
//! gives its character, less a column between characters. Where the outline
//! is wider or narrower, columns between the stems go or are doubled, so
//! the stems stay as they are.

use super::ttf::{Drawn, Metrics, SizeKey, Ttf};

/// The pixels to the em of the size `height` pixels high, its points at 96
/// dots an inch, and the columns of a stem. None for 8 points, whose glyphs
/// `sans8` has.
fn size_of(height: i32) -> Option<(i32, i32)> {
    Some(match height {
        16 => (13, 1),
        20 => (16, 1),
        24 => (19, 2),
        29 => (24, 2),
        37 => (32, 3),
        _ => return None,
    })
}

/// The glyphs of `chars`, each a character and its width in pixels, in the
/// size `height` pixels high whose baseline is `ascent` rows down: their
/// rows, the leftmost pixel in bit 0. None for a character that `outlines`
/// lacks, and for all of them in a size that isn't drawn from outlines.
pub fn glyphs(
    outlines: &Ttf,
    height: i32,
    ascent: i32,
    chars: &[(u16, i32)],
) -> Vec<Option<Vec<u64>>> {
    let Some((ppem, stem)) = size_of(height) else {
        return vec![None; chars.len()];
    };
    let size = Metrics {
        key: SizeKey {
            ppem,
            x_ppem: ppem,
            bold: false,
        },
        height,
        ascent,
        internal: height - ppem,
        external: 0,
        average: 0,
        max: 0,
    };
    let known = |c: u16| Some(u32::from(c)).filter(|&c| outlines.has_char(c));
    let drawn = outlines.draw_chars(&size, chars.iter().map(|&(c, _)| known(c)).collect());
    chars
        .iter()
        .zip(drawn)
        .map(|(&(c, width), d)| {
            known(c)?;
            (d.stride == 1 && d.rows.len() == height as usize)
                .then(|| fit(d, width, stem, joins(c) || width <= NARROW))
        })
        .collect()
}

/// The widest letter that may take the column between characters: in fewer
/// columns the bar of an "f" or a "t" loses a side, and they read as an
/// "l".
const NARROW: i32 = 5;

/// Whether the character reaches both ends of its width, so that a row of
/// them is a line: the underscore, the dashes and the macron.
fn joins(c: u16) -> bool {
    matches!(c, 0x5F | 0xAF | 0x2013 | 0x2014)
}

/// The rows of the glyph `d` made to go `width` columns on, the last of
/// them free unless `whole` lets the glyph have it, and its stems `stem`
/// columns wide.
fn fit(d: Drawn, width: i32, stem: i32, whole: bool) -> Vec<u64> {
    let mut rows = d.rows;
    let all = rows.iter().fold(0, |a, r| a | r);
    if all == 0 {
        return rows;
    }
    let left = all.trailing_zeros();
    rows.iter_mut().for_each(|r| *r >>= left);
    let mut lit = 64 - (all >> left).leading_zeros() as i32;
    let most = (width - i32::from(!whole)).max(1);
    // A letter of two stems grows by what Windows' goes on further.
    let grown = if lit >= 4 { width - d.advance } else { 0 };
    let want = (lit + grown.max(0)).min((width - 1).max(lit)).min(most);
    lit += even_stems(&mut rows, lit, stem);
    while lit != want {
        let x = plainest(&rows, lit);
        if lit > want {
            drop_column(&mut rows, x);
        } else {
            double_column(&mut rows, x);
        }
        lit += (want - lit).signum();
    }
    let at = (d.offset + left as i32).clamp(0, (width - 1 - lit).max(0));
    rows.iter_mut().for_each(|r| *r <<= at);
    rows
}

/// The column `x` goes, and the one right of it has its pixels too.
fn drop_column(rows: &mut [u64], x: i32) {
    for r in rows {
        *r = *r & ((1 << x) - 1) | (*r >> (x + 1) | *r >> x & 1) << x;
    }
}

/// The column `x` is there twice.
fn double_column(rows: &mut [u64], x: i32) {
    for r in rows {
        *r = *r & ((2 << x) - 1) | (*r >> x) << (x + 1);
    }
}

/// Make each stem in the `lit` columns of `rows` `stem` columns wide: the
/// outlines' instructions round some letters' stems up and others' down at
/// a size between the two. How many columns wider the glyph is then.
fn even_stems(rows: &mut [u64], lit: i32, stem: i32) -> i32 {
    let high = rows.iter().filter(|&&r| r != 0).count();
    // The longest run of pixels in a column, in thirds of the glyph's
    // height: a stem's has two or more, and one in the side of a round
    // letter may have one, beside a longer one.
    let thirds = |rows: &[u64], x: i32| {
        let (mut run, mut most) = (0, 0);
        for r in rows {
            run = if r >> x & 1 != 0 { run + 1 } else { 0 };
            most = most.max(run);
        }
        if high >= 6 { 3 * most / high } else { 0 }
    };
    let (mut x, mut end) = (0, lit);
    while x < end {
        let mut wide = (x..end).take_while(|&x| thirds(rows, x) >= 2).count() as i32;
        let round = x > 0 && thirds(rows, x - 1) > 0 || thirds(rows, x + wide) > 0;
        while wide > stem {
            drop_column(rows, x);
            (wide, end) = (wide - 1, end - 1);
        }
        while wide > 0 && wide < stem && !round {
            double_column(rows, x);
            (wide, end) = (wide + 1, end + 1);
        }
        x += wide.max(1);
    }
    end - lit
}

/// Which of the `lit` columns of `rows` differs least from the one right
/// of it, with the fewest pixels, nearest to the middle.
fn plainest(rows: &[u64], lit: i32) -> i32 {
    let count = |bit: &dyn Fn(u64) -> u64| rows.iter().filter(|&&r| bit(r) & 1 != 0).count();
    (0..lit - 1)
        .min_by_key(|&x| {
            let differ = count(&|r| r >> x ^ r >> (x + 1));
            (differ, count(&|r| r >> x), (2 * x + 2 - lit).abs())
        })
        .unwrap_or(0)
}
