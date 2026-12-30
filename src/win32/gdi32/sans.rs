//! The sizes over 8 points of MS Sans Serif and MS Serif
//! (`font::RASTERS`), drawn from the outlines of the Liberation Sans and
//! the Liberation Serif that ship with the emulator.
//!
//! Windows' SSERIFE.FON and SERIFE.FON have bitmaps for them, which
//! rust-dos can't ship. The Liberation fonts have the proportions they
//! have, those of Helvetica and Times, and their instructions give stems of
//! whole pixels, so filled one bit a pixel their letters read as Windows'
//! do. Each keeps the width that Windows gives its character, less a column
//! between characters. Where the outline is wider or narrower, columns
//! beside the stems go or are doubled, and the stems of a size are all as
//! wide.

use super::ttf::{Drawn, Metrics, SizeKey, Ttf};

/// The pixels to the em of MS Sans Serif's size `height` pixels high, or
/// of MS Serif's, and the columns of a stem: its points at 96 dots an inch,
/// or a pixel more where a serif letter's thin parts need it. None for the
/// sizes that `small` has the glyphs of. `sans8` has those of MS Sans
/// Serif's 8 points, but for most Greek and Cyrillic letters.
fn size_of(serif: bool, height: i32) -> Option<(i32, i32)> {
    Some(match (serif, height) {
        (false, 13) => (11, 1),
        (false, 16) => (13, 1),
        (false, 20) => (16, 1),
        (false, 24) => (19, 2),
        (false, 29) => (24, 2),
        (false, 37) => (32, 3),
        (true, 16) => (14, 1),
        (true, 19) => (16, 1),
        (true, 21) => (19, 1),
        (true, 27) => (24, 2),
        (true, 35) => (32, 3),
        _ => return None,
    })
}

/// The glyphs of `chars`, each a character and its width in pixels, in the
/// size `height` pixels high whose baseline is `ascent` rows down: their
/// rows, the leftmost pixel in bit 0. None for a character that `outlines`
/// lacks or whose width is far too small for it, and for all of them in a
/// size that isn't drawn from outlines.
pub fn glyphs(
    outlines: &Ttf,
    serif: bool,
    height: i32,
    ascent: i32,
    chars: &[(u16, i32)],
) -> Vec<Option<Vec<u64>>> {
    let Some((ppem, stem)) = size_of(serif, height) else {
        return vec![None; chars.len()];
    };
    let known = |c: u16| Some(u32::from(c)).filter(|&c| outlines.has_char(c));
    let draw = |ppem: i32, chars: &[(u16, i32)]| {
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
        outlines.draw_chars(&size, chars.iter().map(|&(c, _)| known(c)).collect())
    };
    let mut drawn = draw(ppem, chars);
    if serif && ppem == 14 {
        // Half of each of these lies between two columns at 14 pixels, and
        // the plus sign came out as a minus sign.
        for (i, &c) in chars.iter().enumerate() {
            if matches!(c.0, 0x2B | 0x5E | 0xB1) {
                drawn[i] = draw(ppem - 1, &[c]).remove(0);
            }
        }
    }
    chars
        .iter()
        .zip(drawn)
        .map(|(&(c, width), d)| {
            known(c)?;
            if d.stride != 1 || d.rows.len() != height as usize {
                return None;
            }
            // The 8-point size keeps the last column free, as `sans8` does.
            let small = ppem < 13;
            fit(d, width, stem, small, joins(c))
        })
        .collect()
}

/// The widest letter that may take the column between characters, where it
/// would lose two or more of its own; one of three columns always may. The
/// bar of an "f" or a "t" loses a side in fewer columns, and they read as
/// an "l".
const NARROW: i32 = 5;

/// Whether the character reaches both ends of its width, so that a row of
/// them is a line: the underscore, the dashes and the macron.
fn joins(c: u16) -> bool {
    matches!(c, 0x5F | 0xAF | 0x2013 | 0x2014)
}

/// The rows of the glyph `d` made to go `width` columns on, the last of
/// them free unless `whole` or a narrow width lets the glyph have it, which
/// it never does with `apart`, and its stems `stem` columns wide. None
/// where the width would take over half of its columns, which leaves
/// nothing to read.
fn fit(d: Drawn, width: i32, stem: i32, apart: bool, whole: bool) -> Option<Vec<u64>> {
    let mut rows = d.rows;
    let all = rows.iter().fold(0, |a, r| a | r);
    if all == 0 {
        return Some(rows);
    }
    let left = all.trailing_zeros();
    rows.iter_mut().for_each(|r| *r >>= left);
    let drawn = 64 - (all >> left).leading_zeros() as i32;
    if 2 * (width - 1).max(1) < drawn {
        return None;
    }
    let mut lit = drawn + even_stems(&mut rows, drawn, stem);
    let whole = !apart && (whole || width <= 3 || width <= NARROW && lit > width);
    let most = (width - i32::from(!whole)).max(1);
    while lit > most {
        let x = plainest(&rows, lit, u32::MAX);
        drop_column(&mut rows, x);
        lit -= 1;
    }
    // Where Windows' letter goes on further, this one grows with it, but
    // for a sixth of its columns at most, and never at a stem.
    let room = (width - d.advance).max(0);
    let grown = (drawn + room.min((drawn / 6).max(1))).min(width - 1);
    let tallest = (0..lit).map(|x| run(&rows, x)).max().unwrap_or(0);
    while drawn >= 4 && lit < grown {
        let x = plainest(&rows, lit, tallest * 3 / 4);
        if run(&rows, x) > tallest * 3 / 4 {
            break;
        }
        double_column(&mut rows, x);
        lit += 1;
    }
    let beside = (room - (lit - drawn).max(0)).max(0) / 2;
    let at = (d.offset + left as i32 + beside).clamp(0, (width - 1 - lit).max(0));
    rows.iter_mut().for_each(|r| *r <<= at);
    Some(rows)
}

/// The longest run of pixels down the column `x`.
fn run(rows: &[u64], x: i32) -> u32 {
    let (mut run, mut most) = (0, 0);
    for r in rows {
        run = if r >> x & 1 != 0 { run + 1 } else { 0 };
        most = most.max(run);
    }
    most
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

/// Whether the longest run of pixels in the column `x` goes on in the
/// column `next` past both of its ends, as the side of a "0" does.
fn curves(rows: &[u64], x: i32, next: i32) -> bool {
    let lit = |y: usize, x: i32| rows[y] >> x & 1 != 0;
    let length = run(rows, x) as usize;
    let whole = |&y: &usize| (y..y + length).all(|y| lit(y, x));
    let Some(top) = (0..=rows.len() - length).find(whole) else {
        return false;
    };
    let end = top + length;
    top > 0 && end < rows.len() && lit(top - 1, next) && lit(end, next)
}

/// Make each stem in the `lit` columns of `rows` `stem` columns wide: the
/// outlines' instructions round some letters' stems up and others' down at
/// a size between the two. How many columns wider the glyph is then.
fn even_stems(rows: &mut [u64], lit: i32, stem: i32) -> i32 {
    let high = rows.iter().filter(|&&r| r != 0).count() as u32;
    // The longest run of pixels in a column, in thirds of the glyph's
    // height: a stem's has two or more, and one in the side of a round
    // letter may have one, beside a longer one.
    let thirds = |rows: &[u64], x: i32| {
        if high >= 6 {
            3 * run(rows, x) / high
        } else {
            0
        }
    };
    let (mut x, mut end) = (0, lit);
    while x < end {
        let mut wide = (x..end).take_while(|&x| thirds(rows, x) >= 2).count() as i32;
        let side = wide > 0
            && (curves(rows, x, x + wide) || x > 0 && curves(rows, x + wide - 1, x - 1));
        let round = side || x > 0 && thirds(rows, x - 1) > 0 || thirds(rows, x + wide) > 0;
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
/// of it, with the fewest pixels, nearest to the middle; one with a run of
/// over `longest` pixels only where all have.
fn plainest(rows: &[u64], lit: i32, longest: u32) -> i32 {
    let count = |bit: &dyn Fn(u64) -> u64| rows.iter().filter(|&&r| bit(r) & 1 != 0).count();
    (0..lit - 1)
        .min_by_key(|&x| {
            let differ = count(&|r| r >> x ^ r >> (x + 1));
            let middle = (2 * x + 2 - lit).abs();
            (run(rows, x) > longest, differ, count(&|r| r >> x), middle)
        })
        .unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rows(picture: &[&str]) -> Vec<u64> {
        let row = |r: &&str| r.bytes().rev().fold(0, |a, b| a << 1 | u64::from(b == b'#'));
        picture.iter().map(row).collect()
    }

    /// A stem gets two columns, and the side of a "0" keeps its one, though
    /// it is as long.
    #[test]
    fn only_stems_are_made_wider() {
        let mut one = rows(&[".#", "##", ".#", ".#", ".#", ".#", ".#", ".#", ".#"]);
        assert_eq!(even_stems(&mut one, 2, 2), 1);
        assert!(one.iter().all(|r| r & 0b110 == 0b110));
        let side = ".#..#.";
        let end = "..##..";
        let picture = [end, side, side, side, side, side, side, side, end];
        let mut zero = rows(&picture.map(|r| &r[1..5]));
        let drawn = zero.clone();
        assert_eq!(even_stems(&mut zero, 4, 2), 0);
        assert_eq!(zero, drawn);
    }
}
