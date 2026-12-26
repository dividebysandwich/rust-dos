//! The 8-bit output of Intel's Indeo 5 codec: the palette it gives for
//! ICM_DECOMPRESS_GET_PALETTE, and the ordered dither that puts a YVU9
//! picture in it. Windows 98 SE's ir50_32.dll (R.5.04.15.2.41) answers with
//! Windows' default static colours (the first ten and the last ten) and 236
//! colours of its own between them, biClrUsed 256 and biClrImportant 0, for
//! an output of 8, 16, 24 or 32 bits, after a header of 40 bytes or 108.
//! The first 224 have PC_NOCOLLAPSE, the 12 after them don't, and its
//! dither never writes those 12. Whether it takes the statics from the
//! system palette as it stands wasn't probed; rust-dos's are the defaults.
//! Civilization II: Test of Time asks for the palette before its films and
//! gives it back with ICM_DECOMPRESS_SET_PALETTE (#3942). Transparent
//! pixels don't go through the dither (`transparent_index`).
//!
//! The DLL writes indexes of its own colours to an 8-bit output,
//! whatever the output's colour table holds, and the same after
//! ICM_DECOMPRESS_SET_PALETTE of its own palette
//! (fixtures/probe-indeo5-8-bit).
//!
//! Its 224 colours are 16 chroma points of 14 luma levels each
//! (`index`): a point's U and V each take one of four steps 32 apart,
//! U the fastest, and its levels are 16 apart. Which colour it writes
//! was read back from the probe's dump of 8 frames that the DLL
//! compressed and decoded itself, whose YVU9 planes were decoded by
//! FFmpeg, against the indexes the DLL wrote. At the frame's size this
//! model gives each of the 32768 pixels the DLL's index, with the planes
//! of FFmpeg and with those of the decoder rust-dos uses
//! (`the_model_matches_the_probe_dump`), and no other value of any one
//! threshold does (the probe's `check_model.py`):
//!
//! - The luma level is `(Y - t) / 16`, kept to 0..13, where `t` is one
//!   of a 4 by 4 matrix by the pixel's place (`LUMA`).
//! - A chroma step is `(c - t) / 32`, kept to 0..3, where `t` is one of a 4
//!   by 4 matrix for U (`CHROMA_U`) and another for V (`CHROMA_V`), and `c`
//!   is the block's U or V, averaged (rounding down) with the block to the
//!   right for the right half of the block, and then with the block below
//!   for its bottom half (`chroma`). Rounding up, or averaging with the
//!   block below first, misses pixels.
//!
//! At twice the frame's size, a source pixel covers 2 by 2 output pixels,
//! the matrices go by the output pixel's place, and the luma is averaged
//! with the source pixel to the right for an odd column, and then with the
//! row below for an odd row (`doubled_luma`). That gives 99.3% of the
//! pixels the DLL's index. The others are all in the last row, which here
//! averages with itself. The DLL's last row fits neither that nor rows of
//! zeros or the picture's first row, and the probe doesn't show what it
//! averages with.
//!
//! The matrices start at the frame's top left pixel, whichever way the
//! output DIB's rows run and wherever ICM_DECOMPRESSEX puts the frame in
//! it: a top-down DIB, and a frame at (1, 1) of a larger DIB of either
//! kind, at the frame's size or twice it, take the same indexes as the
//! frame's own bottom-up DIB (fixtures/probe-indeo5-8-bit). The probe's
//! frames are 64 by 64, a multiple of 4, so it can't tell a start at the
//! top left from one at another corner with the matrices turned to match.
//! For a frame whose size isn't a multiple of 4 that choice rests on no
//! evidence yet (#3960).

/// The first of the codec's own colours.
pub const FIRST: usize = 10;

/// How many of the codec's colours, from `FIRST`, have PC_NOCOLLAPSE:
/// those it writes for a picture (`transparent_index` has the others).
pub const WRITTEN: usize = 224;

/// The codec's colours, as COLORREFs, at `FIRST`. The last 12 aren't the
/// same on every machine: fixtures/probe-indeo5-transparent had others from
/// GET_PALETTE, and the rest the same, than fixtures/probe-indeo5-8-bit,
/// which these are from (#3960).
pub static COLOURS: [u32; 236] = [
    0x002F00, 0x004200, 0x005500, 0x00670E, 0x137A20, 0x258C33, 0x389F46, 0x4BB258, 0x5DC46B,
    0x70D77D, 0x82EA90, 0x95FCA3, 0xA8FFB5, 0xBAFFC8, 0x092300, 0x1B3500, 0x2E4800, 0x415B0E,
    0x536D20, 0x668033, 0x799345, 0x8BA558, 0x9EB86B, 0xB0CA7D, 0xC3DD90, 0xD6F0A3, 0xE8FFB5,
    0xFBFFC8, 0x491600, 0x5C2900, 0x6F3C00, 0x814E0E, 0x946120, 0xA67333, 0xB98645, 0xCC9958,
    0xDEAB6B, 0xF1BE7D, 0xFFD190, 0xFFE3A3, 0xFFF6B5, 0xFFFFC8, 0x8A0A00, 0x9C1C00, 0xAF2F00,
    0xC2420E, 0xD45420, 0xE76733, 0xFA7A45, 0xFF8C58, 0xFF9F6B, 0xFFB17D, 0xFFC490, 0xFFD7A3,
    0xFFE9B5, 0xFFFCC8, 0x001509, 0x00281B, 0x003B2E, 0x004D41, 0x136053, 0x257266, 0x388579,
    0x4B988B, 0x5DAA9E, 0x70BDB0, 0x83D0C3, 0x95E2D6, 0xA8F5E8, 0xBAFFFB, 0x090909, 0x1B1B1B,
    0x2E2E2E, 0x414141, 0x535353, 0x666666, 0x797979, 0x8B8B8B, 0x9E9E9E, 0xB0B0B0, 0xC3C3C3,
    0xD6D6D6, 0xE8E8E8, 0xFBFBFB, 0x490009, 0x5C0F1B, 0x6F222E, 0x813441, 0x944753, 0xA65966,
    0xB96C79, 0xCC7F8B, 0xDE919E, 0xF1A4B0, 0xFFB7C3, 0xFFC9D6, 0xFFDCE8, 0xFFEEFB, 0x8A0009,
    0x9D021B, 0xAF152E, 0xC22841, 0xD43A53, 0xE74D66, 0xFA6078, 0xFF728B, 0xFF859E, 0xFF97B0,
    0xFFAAC3, 0xFFBDD6, 0xFFCFE8, 0xFFE2FB, 0x00003C, 0x000E4F, 0x002161, 0x003374, 0x134686,
    0x255899, 0x386BAC, 0x4B7EBE, 0x5D90D1, 0x70A3E4, 0x83B6F6, 0x95C8FF, 0xA8DBFF, 0xBAEDFF,
    0x09003C, 0x1B014F, 0x2E1461, 0x412774, 0x533986, 0x664C99, 0x795FAC, 0x8B71BE, 0x9E84D1,
    0xB096E4, 0xC3A9F6, 0xD6BCFF, 0xE8CEFF, 0xFBE1FF, 0x49003C, 0x5C004E, 0x6F0861, 0x811A74,
    0x942D86, 0xA73F99, 0xB952AC, 0xCC65BE, 0xDE77D1, 0xF18AE3, 0xFF9DF6, 0xFFAFFF, 0xFFC2FF,
    0xFFD4FF, 0x8A003C, 0x9D004E, 0xAF0061, 0xC20E74, 0xD42086, 0xE73399, 0xFA46AC, 0xFF58BE,
    0xFF6BD1, 0xFF7DE3, 0xFF90F6, 0xFFA3FF, 0xFFB5FF, 0xFFC8FF, 0x00006F, 0x000082, 0x000794,
    0x0019A7, 0x132CB9, 0x253ECC, 0x3851DF, 0x4B64F1, 0x5D76FF, 0x7089FF, 0x839CFF, 0x95AEFF,
    0xA8C1FF, 0xBAD3FF, 0x09006F, 0x1C0082, 0x2E0094, 0x410DA7, 0x531FB9, 0x6632CC, 0x7945DF,
    0x8B57F1, 0x9E6AFF, 0xB07CFF, 0xC38FFF, 0xD6A2FF, 0xE8B4FF, 0xFBC7FF, 0x49006F, 0x5C0082,
    0x6F0094, 0x8100A7, 0x9413B9, 0xA725CC, 0xB938DF, 0xCC4BF1, 0xDE5DFF, 0xF170FF, 0xFF83FF,
    0xFF95FF, 0xFFA8FF, 0xFFBAFF, 0x8A006F, 0x9D0082, 0xAF0094, 0xC200A7, 0xD406B9, 0xE719CC,
    0xFA2CDF, 0xFF3EF1, 0xFF51FF, 0xFF63FF, 0xFF76FF, 0xFF89FF, 0xFF9BFF, 0xFFAEFF, 0xBFBF5F,
    0xBFBF7F, 0xBFBF9F, 0xBFBFBF, 0xBFBFDF, 0xBFBFFF, 0xBFDF3F, 0xBFDF5F, 0xBFDF7F, 0xBFDF9F,
    0xBFDFBF, 0xBFDFDF,
];

/// The palette the codec gives, as COLORREFs, with the static colours
/// `statics` (the first ten, then the last ten).
pub fn palette_8(statics: &[u32; 20]) -> [u32; 256] {
    let mut colours = [0u32; 256];
    colours[..10].copy_from_slice(&statics[..10]);
    colours[246..].copy_from_slice(&statics[10..]);
    colours[FIRST..FIRST + COLOURS.len()].copy_from_slice(&COLOURS);
    colours
}

/// The index that transparent pixels of `colour` (red, green and blue)
/// get in 8 bits: the nearest colour of the palette the program gave
/// (`given`, COLORREFs), or of the codec's own, all 256 of either. Its own
/// palette given back is its own there too, also with others at the static
/// entries and at the 12 colours before the last ten
/// (fixtures/probe-indeo5-transparent).
pub fn transparent_index(given: Option<&[u32]>, statics: &[u32; 20], colour: [u8; 3]) -> u8 {
    let own;
    let palette = match given {
        Some(given) => given,
        None => {
            own = palette_8(statics);
            &own
        }
    };
    super::codec::nearest(palette, colour)
}

/// The luma thresholds, by row and column of the pixel's place.
const LUMA: [[i32; 4]; 4] = [
    [22, 10, 18, 14],
    [18, 14, 22, 10],
    [10, 22, 14, 18],
    [14, 18, 10, 22],
];

/// The U thresholds, by row and column.
const CHROMA_U: [[i32; 4]; 4] = [
    [94, 82, 90, 74],
    [78, 86, 66, 70],
    [90, 74, 94, 82],
    [66, 70, 78, 86],
];

/// The V thresholds, by row and column.
const CHROMA_V: [[i32; 4]; 4] = [
    [66, 74, 70, 82],
    [86, 78, 94, 70],
    [70, 82, 66, 74],
    [94, 70, 86, 78],
];

/// The palette index of luma `y`, U `u` and V `v` at the place `row`
/// and `column` (0 to 3) of the matrices.
fn index(y: i32, u: i32, v: i32, row: usize, column: usize) -> u8 {
    let level = ((y - LUMA[row][column]) >> 4).clamp(0, 13);
    let su = ((u - CHROMA_U[row][column]) >> 5).clamp(0, 3);
    let sv = ((v - CHROMA_V[row][column]) >> 5).clamp(0, 3);
    (FIRST as i32 + 14 * (4 * sv + su) + level) as u8
}

/// A plane of samples: data, width, height and stride.
pub type Plane<'a> = (&'a [u8], usize, usize, usize);

/// The sample of `plane` at `x` and `y`, kept inside it.
fn sample((data, width, height, stride): Plane, x: usize, y: usize) -> i32 {
    let (x, y) = (x.min(width.max(1) - 1), y.min(height.max(1) - 1));
    data.get(y * stride + x).map_or(128, |&s| i32::from(s))
}

/// The chroma the DLL takes for the source pixel at `x` and `y`, of
/// `plane`, each sample of which stands for `RATIO` pixels each way. The
/// probe's streams have 4; 2, a stream with half-size chroma, goes by the
/// same rule here. It is a constant since this runs for each pixel.
fn chroma<const RATIO: usize>(plane: Plane, x: usize, y: usize) -> i32 {
    let (bx, by) = (x / RATIO, y / RATIO);
    let across = |row: usize| {
        let c = sample(plane, bx, row);
        if x % RATIO >= RATIO / 2 {
            (c + sample(plane, bx + 1, row)) >> 1
        } else {
            c
        }
    };
    if y % RATIO >= RATIO / 2 {
        (across(by) + across(by + 1)) >> 1
    } else {
        across(by)
    }
}

/// The luma of output pixel `ox`, `oy` at twice the size of `plane`.
fn doubled_luma(plane: Plane, ox: usize, oy: usize) -> i32 {
    let (x, y, dx, dy) = (ox / 2, oy / 2, ox % 2, oy % 2);
    let top = (sample(plane, x, y) + sample(plane, x + dx, y)) >> 1;
    let bottom = (sample(plane, x, y + dy) + sample(plane, x + dx, y + dy)) >> 1;
    (top + bottom) >> 1
}

/// A picture as ir50_32.dll writes it in 8 bits at `zoom` (1 or 2) times
/// its size: rows of indexes of its own palette from the top. Its luma, U
/// and V planes are each its samples, width, height and stride, and a
/// chroma sample stands for `ratio` pixels each way, 2 or 4.
pub fn indexes(planes: [Plane; 3], ratio: usize, zoom: usize) -> Vec<u8> {
    match ratio {
        2 => indexes_of::<2>(planes, zoom),
        _ => indexes_of::<4>(planes, zoom),
    }
}

fn indexes_of<const RATIO: usize>([luma, u, v]: [Plane; 3], zoom: usize) -> Vec<u8> {
    let z = zoom.clamp(1, 2);
    let (w, h) = (z * luma.1, z * luma.2);
    let mut out = vec![0; w * h];
    for (oy, row) in out.chunks_exact_mut(w.max(1)).enumerate() {
        let sy = oy / z;
        for (ox, o) in row.iter_mut().enumerate() {
            let sx = ox / z;
            let y = if z == 2 {
                doubled_luma(luma, ox, oy)
            } else {
                sample(luma, sx, sy)
            };
            let (cu, cv) = (chroma::<RATIO>(u, sx, sy), chroma::<RATIO>(v, sx, sy));
            *o = index(y, cu, cv, oy % 4, ox % 4);
        }
    }
    out
}

#[cfg(test)]
pub(super) mod tests {
    use super::*;

    /// The colours' chroma points and levels as the probe showed them:
    /// index 10 is point 0's darkest, and the greys are point 5's.
    #[test]
    fn the_greys_are_the_sixth_point() {
        assert_eq!(COLOURS[0], 0x002F00);
        assert_eq!(COLOURS[80 - FIRST], 0x090909);
        assert_eq!(COLOURS[93 - FIRST], 0xFBFBFB);
        assert_eq!(index(16, 128, 128, 0, 1), 80);
        assert_eq!(index(255, 128, 128, 0, 0), 93);
    }

    /// A grey picture of 4 by 4 at Y 144: the grey point, at level 7
    /// (index 87) where the place's luma threshold is 18 or more, and 8
    /// (index 88) where it is 14 or less. Worked by hand from the
    /// thresholds the probe gave.
    #[test]
    fn grey_takes_the_grey_point_by_the_luma_matrix() {
        let (luma, c) = ([144u8; 16], [128u8]);
        let out = indexes([(&luma, 4, 4, 4), (&c, 1, 1, 1), (&c, 1, 1, 1)], 4, 1);
        #[rustfmt::skip]
        let expected = [
            87, 88, 87, 88,
            87, 88, 87, 88,
            88, 87, 88, 87,
            88, 87, 88, 87,
        ];
        assert_eq!(out, expected);
    }

    /// Two blocks side by side, U 96 and 160, V 128, at Y 16 (level 0).
    /// In the first row: pixel 0 takes U 96, step 0 against 94, and V
    /// step 1, index 66; pixel 2 takes U 128, the two blocks' average,
    /// step 1 against 90, index 80; pixel 4 takes U 160, step 2 against
    /// 94, index 94; pixel 6, in the last block, averages it with
    /// itself, step 2 against 90, index 94.
    #[test]
    fn a_picture_takes_the_averaged_chroma() {
        let (luma, u, v) = ([16u8; 32], [96u8, 160], [128u8, 128]);
        let out = indexes([(&luma, 8, 4, 8), (&u, 2, 1, 2), (&v, 2, 1, 2)], 4, 1);
        assert_eq!([out[0], out[2], out[4], out[6]], [66, 80, 94, 94]);
    }

    /// The right half of a block averages its chroma with the block to
    /// its right.
    #[test]
    fn chroma_averages_with_the_next_block() {
        let u = [0u8, 200];
        let plane = (&u[..], 2, 1, 2);
        assert_eq!(chroma::<4>(plane, 1, 0), 0);
        assert_eq!(chroma::<4>(plane, 2, 0), 100);
        // The last block averages with itself.
        assert_eq!(chroma::<4>(plane, 6, 3), 200);
        // With half-size chroma a block is 2 wide.
        let half = [0, 1, 2, 3].map(|x| chroma::<2>(plane, x, 0));
        assert_eq!(half, [0, 100, 200, 200]);
    }

    /// At twice the size, a grey of Y 144 fills 8 by 8 with the
    /// thresholds by the output pixel's place: the first row is the
    /// first row of the grey test twice over.
    #[test]
    fn doubled_output_goes_by_the_output_place() {
        let (luma, c) = ([144u8; 16], [128u8]);
        let out = indexes([(&luma, 4, 4, 4), (&c, 1, 1, 1), (&c, 1, 1, 1)], 4, 2);
        assert_eq!(out.len(), 64);
        assert_eq!(out[..8], [87, 88, 87, 88, 87, 88, 87, 88]);
        assert_eq!(out[16..24], [88, 87, 88, 87, 88, 87, 88, 87]);
    }

    /// The palette that fixtures/probe-indeo5-transparent gives the codec:
    /// 40 greys, a cube of 6 levels with black at its end, and one colour
    /// twice.
    pub fn probe_cube() -> Vec<u32> {
        let mut cube: Vec<u32> = (0..256)
            .map(|i| match i {
                0..40 => (i * 6 + 3) * 0x01_0101,
                _ => {
                    let n = 255 - i;
                    ((n / 36) | ((n / 6 % 6) << 8) | ((n % 6) << 16)) * 51
                }
            })
            .collect();
        cube[5] = 0x93_934B;
        cube[200] = 0x93_934B;
        cube
    }

    /// The index of a transparency colour is Windows' in each palette of
    /// fixtures/probe-indeo5-transparent: the one that the probe gave the
    /// codec, and the codec's own there, for 128 colours and for a grid of
    /// 4096. The codec's own had other colours at 234 to 245 in that run
    /// than `COLOURS`.
    #[test]
    fn transparent_colours_take_the_indexes_of_windows() {
        let results = include_str!(
            "../../../fixtures/probe-indeo5-transparent/results-win98se-86box.txt"
        );
        let part = |start: &str| results.split_once(&format!("\n{start}\n")).unwrap().1;
        let hex = |s: &str| u8::from_str_radix(s, 16).unwrap();
        let rgb = |s: &str| [0, 2, 4].map(|i| hex(&s[i..i + 2]));
        let words = part("GET_PALETTE's colours, as red, green and blue").split_whitespace();
        let own = words.take(256).map(rgb);
        let own: Vec<u32> = own.map(|[r, g, b]| u32::from_le_bytes([r, g, b, 0])).collect();
        let statics = crate::win32::gdi32::static_colors();
        let ours = palette_8(statics);
        let differ: Vec<usize> = (0..256).filter(|&i| own[i] != ours[i]).collect();
        assert_eq!(differ, (234..246).collect::<Vec<_>>());
        let index = |palette: &[u32], colour| transparent_index(Some(palette), statics, colour);
        let check = |list: &str, palette: &[u32]| {
            let words: Vec<&str> = part(list).split_whitespace().take(256).collect();
            for [colour, windows] in words.as_chunks::<2>().0 {
                let ours = index(palette, rgb(colour));
                assert_eq!(ours, hex(windows), "{colour} in {list}");
            }
        };
        check("indexes of the cube", &probe_cube());
        let mut changed = own.clone();
        changed[100] = u32::from_le_bytes([0x03, 0x4B, 0x27, 0]);
        check("indexes of its own palette, given back with another at 100", &changed);
        // `COLOURS` has other colours at 234 to 245 than that run, so
        // these get another index here.
        let words: Vec<&str> = part("indexes of its own palette").split_whitespace().collect();
        let pairs = words.as_chunks::<2>().0[..128].iter();
        let differ = pairs.filter(|[c, i]| transparent_index(None, statics, rgb(c)) != hex(i));
        assert_eq!(
            differ.map(|p| p[0]).collect::<Vec<_>>(),
            [
                "03ff93", "6fdbb7", "dbb7db", "27b7b7", "6f6f93", "4bffb7", "03dbb7", "03ff6f",
                "dbb7b7"
            ]
        );
        // The codec's own palette given back is its own, whatever stands
        // at the entries that aren't its 224
        // (`indeo_5s_own_palette_given_back_is_its_own`).
        for list in [
            "indexes of its own palette",
            "indexes of its own palette, given back",
            "indexes of its own palette, given back with others at 234 to 245",
            "indexes of its own palette, given back with others at 3 and 250",
            "indexes of its own palette, given back with others at 0 to 9 and 234 to 255",
        ] {
            check(list, &own);
        }
        let grid: String = part("indexes of a grid").split_whitespace().take(64).collect();
        assert_eq!(grid.len(), 2 * 4096);
        for i in 0..4096 {
            let colour = [i / 256, i / 16 % 16, i % 16].map(|c| 17 * c as u8);
            let windows = hex(&grid[2 * i..2 * i + 2]);
            assert_eq!(index(&own, colour), windows, "{colour:?}");
        }
    }

    /// Checks the model against a dump of fixtures/probe-indeo5-8-bit
    /// (its `C:\\IR50PAL.BIN`, named by `IR50PAL_BIN`): decodes each
    /// compressed frame with the decoder rust-dos uses and counts the
    /// pixels whose index differs from what ir50_32.dll wrote, at the
    /// frame's size (case 1) and at twice it (case 5). The dump is the
    /// DLL's output, so it isn't committed; run this by hand with
    /// `IR50PAL_BIN=... cargo test --lib indeo5 -- --ignored --nocapture`.
    #[test]
    #[ignore]
    fn the_model_matches_the_probe_dump() {
        let Ok(path) = std::env::var("IR50PAL_BIN") else {
            return;
        };
        let dump = std::fs::read(path).unwrap();
        let mut records = Vec::new();
        let mut at = 0;
        while at + 8 <= dump.len() {
            let tag = String::from_utf8_lossy(&dump[at..at + 4]).into_owned();
            let n = u32::from_le_bytes(dump[at + 4..at + 8].try_into().unwrap()) as usize;
            records.push((tag, &dump[at + 8..at + 8 + n]));
            at += 8 + n;
        }
        let picture = |tag: &str| records.iter().find(|(t, _)| t == tag).map(|r| r.1);
        let mut frame = 0;
        let (mut missed, mut missed_doubled, mut last_row) = (0, 0, 0);
        for (_, packed) in records.iter().filter(|(t, _)| t == "pack") {
            let mut d = oxideav_indeo::indeo5::Iv50Decoder::new();
            d.decode(packed).unwrap();
            let p = |p: oxideav_indeo::indeo5::Iv50Plane<'_>| -> Vec<u8> {
                (0..p.height).flat_map(|r| p.row(r).to_vec()).collect()
            };
            let (y, u, v) = (d.y().unwrap(), d.u().unwrap(), d.v().unwrap());
            let (yd, ud, vd) = (p(y), p(u), p(v));
            let plane = |data: &[u8], q: &oxideav_indeo::indeo5::Iv50Plane<'_>| {
                (data.to_vec(), q.width, q.height)
            };
            let (yp, up, vp) = (plane(&yd, &y), plane(&ud, &u), plane(&vd, &v));
            for (zoom, case) in [(1, '1'), (2, '5')] {
                let planes = [&yp, &up, &vp].map(|p| (&p.0[..], p.1, p.2, p.1));
                let out = indexes(planes, 4, zoom);
                let dll = picture(&format!("{case}{frame:03X}")).unwrap();
                let (w, h) = (zoom * yp.1, zoom * yp.2);
                for row in 0..h {
                    for x in 0..w {
                        if out[row * w + x] != dll[(h - 1 - row) * w + x] {
                            if zoom == 1 {
                                missed += 1;
                            } else {
                                missed_doubled += 1;
                                last_row += usize::from(row == h - 1);
                            }
                        }
                    }
                }
            }
            frame += 1;
        }
        println!(
            "{frame} frames: {missed} pixels missed at the frame's size, \
             {missed_doubled} at twice it, {last_row} of them in the last row"
        );
    }

}
