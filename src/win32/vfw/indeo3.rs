//! The 8-bit output of Intel's Indeo 3 codec: the palette it gives for
//! ICM_DECOMPRESS_GET_PALETTE, and the ordered dither that puts a YVU9
//! picture in it. Windows 98 SE's ir32_32.dll answers an 8-bit output
//! with the system palette's static colours (the first ten and the last
//! ten) and 236 colours of its own between them, each with
//! PC_NOCOLLAPSE, read here from its data. A Fork in the Tale builds
//! the palette of its films from that answer (#1153).
//!
//! The DLL writes indexes of its own colours to an 8-bit output,
//! whatever colours the output's colour table holds, and never the
//! static colours, unless ICM_DECOMPRESS_SET_PALETTE gave it a palette:
//! then it writes indexes of that one (fixtures/probe-indeo3-8-bit).
//!
//! Its own colours are a lattice in YUV (`index`): 16 chroma points, two
//! sets of eight (`POINTS`), each at luma levels 16 apart. The first set
//! is at indexes 12 to 123, eight to a level, from Y 16 up to 224; the
//! second at 124 to 243, from Y 240 down to 16. The four colours left
//! (10, 11, 244 and 245) are greys it doesn't write.
//!
//! What it writes for each pixel was read back from a probe that drives
//! the DLL on Windows 98 SE in 86Box (fixtures/probe-indeo3-dither):
//! 150 frames of A Fork in the Tale's films and 12 frames it compressed
//! itself, whose YVU9 planes were then decoded here, against the
//! indexes it wrote at the frames' size and at twice it.
//!
//! - The luma level is `16 * ((Y + t) / 16)`, kept to 16..240, where
//!   the threshold `t` is one of a 4 by 4 matrix by the output pixel's
//!   place, one matrix at the frame's size (`LUMA`) and another at twice
//!   it (`LUMA_DOUBLED`), where Y is the source pixel's. That gives
//!   99.8% of the films' pixels' levels at both sizes, and all of the
//!   synthetic frames'.
//! - The chroma point depends only on the block's U and V and the output
//!   pixel's place in a 4 by 4 matrix; the probe's synthetic frames show
//!   no effect of Y or of the blocks around. It is modelled here as the
//!   point nearest to U and V moved by an offset of the place
//!   (`CHROMA`, `CHROMA_DOUBLED`). For half the places that gives 98% of
//!   the films' pixels, for the others 65% to 93%: the DLL's choice
//!   there follows a rule not worked out. With the luma, 77% to 98% of
//!   the pixels of three films get the DLL's index, and their pictures,
//!   averaged over 4 by 4 pixels, are 0.3 to 3.2 apart per channel from
//!   the DLL's, where the nearest of the palette's colours without a
//!   dither, as rust-dos took before, is 3.4 to 10.1 apart (the probe's
//!   README).
//!
//! The matrices start at the frame's top left pixel. The probe's frames
//! are all a multiple of 4 high and fill bottom-up DIBs, so it can't
//! tell that from a start at the bottom row, or at the corner of a
//! larger DIB that ICM_DECOMPRESSEX puts the frame in.
//!
//! With `windows_indeo3_dither = smooth`, a setting of rust-dos's own, the
//! picture goes to the same colours by error diffusion in place of the
//! DLL's dither (`smooth_indexes`).

/// The first of the codec's own colours.
pub const FIRST: usize = 10;

/// The codec's colours, as COLORREFs, at `FIRST`.
pub static COLOURS: [u32; 236] = [
    0x818181, 0x828181, 0x200019, 0x600000, 0x400D00, 0x001A00, 0x001F00, 0x000519, 0x00004C,
    0x00014C, 0x32002C, 0x730C00, 0x532000, 0x122C00, 0x003200, 0x00182C, 0x00005F, 0x00005E,
    0x45113E, 0x861F0B, 0x653200, 0x253F00, 0x00450B, 0x002B3E, 0x040471, 0x001071, 0x582451,
    0x98321E, 0x784504, 0x375104, 0x00571E, 0x003D51, 0x171784, 0x002384, 0x6A3764, 0xAB4430,
    0x8B5717, 0x4A6417, 0x006A30, 0x005064, 0x2A2997, 0x003697, 0x7D4976, 0xBD5743, 0x9D6A2A,
    0x5D772A, 0x007C43, 0x006276, 0x3C3CA9, 0x0048A9, 0x905C89, 0xD06956, 0xB07D3C, 0x6F893C,
    0x0E8F56, 0x0E7589, 0x4F4EBC, 0x0E5BBC, 0xA26F9B, 0xE37C68, 0xC28F4F, 0x829C4F, 0x21A268,
    0x21889B, 0x6261CE, 0x216ECE, 0xB581AE, 0xF58F7B, 0xD5A261, 0x94AF61, 0x34B47B, 0x349AAE,
    0x7474E1, 0x3480E1, 0xC794C1, 0xFFA18E, 0xE8B574, 0xA7C174, 0x46C78E, 0x46ADC1, 0x8786F4,
    0x4693F4, 0xDAA6D3, 0xFFB4A0, 0xFAC787, 0xBAD487, 0x59DAA0, 0x59BFD3, 0x9999FF, 0x59A5FF,
    0xEDB9E6, 0xFFC7B3, 0xFFDA99, 0xCCE699, 0x6CECB3, 0x6CD2E6, 0xACACFF, 0x6CB8FF, 0xFFCCF9,
    0xFFD9C5, 0xFFECAC, 0xDFF9AC, 0x7EFFC5, 0x7EE5F9, 0xBFBEFF, 0x7ECBFF, 0xFFDEFF, 0xFFECD8,
    0xFFFFBF, 0xF2FFBF, 0x91FFD8, 0x91F7FF, 0xD1D1FF, 0x91DDFF, 0xFFFEFF, 0xFFF8FF, 0xFFFFEB,
    0xE4FFEB, 0xC4FFFF, 0xE4FDFF, 0xFFEAFF, 0xC4F7FF, 0xF2F2F2, 0xFFE5F2, 0xFFF8D8, 0xD1FFD8,
    0xB1FEF2, 0xD1EBFF, 0xF2D8FF, 0xB1E4FF, 0xDFDFDF, 0xFFD2DF, 0xFFE6C5, 0xBFF2C5, 0x9EECDF,
    0xBFD8F9, 0xDFC5FF, 0x9ED1FF, 0xCCCCCC, 0xFFC0CC, 0xEDD3B3, 0xACE0B3, 0x8CD9CC, 0xACC6E6,
    0xCCB2FF, 0x8CBFFF, 0xBABABA, 0xFAADBA, 0xDAC0A0, 0x99CDA0, 0x79C6BA, 0x99B3D3, 0xBAA0ED,
    0x79ACED, 0xA7A7A7, 0xE89BA7, 0xC7AE8E, 0x87BA8E, 0x67B4A7, 0x87A0C1, 0xA78DDA, 0x679ADA,
    0x949494, 0xD58894, 0xB59B7B, 0x74A87B, 0x54A194, 0x748EAE, 0x947AC8, 0x5487C8, 0x828282,
    0xC27582, 0xA28968, 0x629568, 0x418E82, 0x627B9B, 0x8268B5, 0x4174B5, 0x6F6F6F, 0xB0636F,
    0x907656, 0x4F8356, 0x2F7C6F, 0x4F6889, 0x6F55A2, 0x2F62A2, 0x5D5D5D, 0x9D505D, 0x7D6343,
    0x3C7043, 0x1C695D, 0x3C5676, 0x5D4390, 0x1C4F90, 0x4A4A4A, 0x8B3D4A, 0x6A5130, 0x2A5D30,
    0x09574A, 0x2A4364, 0x4A307D, 0x093C7D, 0x373737, 0x782B37, 0x583E1E, 0x174B1E, 0x004437,
    0x173151, 0x371D6A, 0x002A6A, 0x252525, 0x651825, 0x452B0B, 0x04380B, 0x003125, 0x041E3E,
    0x250B58, 0x001758, 0x121212, 0x530612, 0x321900, 0x002500, 0x001F12, 0x000B2C, 0x120045,
    0x000545, 0x010000, 0x400000, 0x200600, 0x001300, 0x000C00, 0x000019, 0x000033, 0x000032,
    0x838181, 0x848181,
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

/// The 16 chroma points, U and V less 128: the first set's eight, then
/// the second's, in the order of their colours at each level.
const POINTS: [(i32, i32); 16] = [
    (16, 16),
    (48, -16),
    (32, -32),
    (0, -32),
    (-48, -16),
    (-48, 16),
    (-16, 48),
    (-48, 48),
    (0, 0),
    (32, 0),
    (16, -16),
    (-16, -16),
    (-32, 0),
    (-16, 16),
    (0, 32),
    (-32, 32),
];

/// The luma thresholds at the frame's size, by row and column.
const LUMA: [[i32; 4]; 4] = [[10, 2, 8, 0], [6, 14, 4, 12], [8, 0, 10, 2], [4, 12, 6, 14]];

/// The luma thresholds at twice the frame's size.
const LUMA_DOUBLED: [[i32; 4]; 4] = [
    [3, 15, 7, 11],
    [7, 11, 3, 15],
    [15, 7, 11, 3],
    [11, 3, 15, 7],
];

/// The offsets added to U and V before the nearest chroma point is
/// taken, at the frame's size, by row and column.
const CHROMA: [[(i32, i32); 4]; 4] = [
    [(-8, 2), (-10, 4), (0, 2), (2, 0)],
    [(0, 2), (2, 0), (-8, 2), (0, -14)],
    [(0, 14), (-8, 2), (2, 0), (0, 2)],
    [(2, 0), (0, 2), (0, -14), (-8, 2)],
];

/// The chroma offsets at twice the frame's size.
const CHROMA_DOUBLED: [[(i32, i32); 4]; 4] = [
    [(0, 2), (2, 0), (0, 2), (2, 0)],
    [(-8, 2), (0, -14), (-8, 2), (-10, 4)],
    [(2, 0), (0, 2), (2, 0), (0, 2)],
    [(0, -14), (-8, 2), (0, 14), (-8, 2)],
];

/// The chroma point nearest to `u` and `v` (less 128), the first of
/// those as near.
fn point(u: i32, v: i32) -> usize {
    let distance = |&(pu, pv): &(i32, i32)| (u - pu).pow(2) + (v - pv).pow(2);
    (0..POINTS.len())
        .min_by_key(|&p| distance(&POINTS[p]))
        .unwrap_or(0)
}

/// The palette index of chroma point `point` at luma `level` (16 to
/// 240 in steps of 16). The first set has no colour at 240 and takes
/// the one at 224.
fn index(point: usize, level: i32) -> u8 {
    let k = level / 16;
    let index = if point < 8 {
        12 + 8 * (k.min(14) - 1) + point as i32
    } else {
        124 + 8 * (15 - k) + (point as i32 - 8)
    };
    index as u8
}

/// A YVU9 picture of `width` by `height` as ir32_32.dll writes it in 8
/// bits at `zoom` (1 or 2) times its size: rows of indexes of its own
/// palette from the top. `luma` has `width` samples a row, `u` and `v`
/// `chroma_width`.
pub fn indexes(
    (luma, u, v): (&[u8], &[u8], &[u8]),
    (width, height): (usize, usize),
    chroma_width: usize,
    zoom: usize,
) -> Vec<u8> {
    let (luma_t, chroma_t) = if zoom == 2 {
        (&LUMA_DOUBLED, &CHROMA_DOUBLED)
    } else {
        (&LUMA, &CHROMA)
    };
    let z = zoom.max(1);
    let (w, h) = (z * width, z * height);
    let mut out = vec![0; w * h];
    // Each chroma block's point for each of the 16 places.
    let mut points = vec![[0u8; 16]; u.len().min(v.len())];
    for (b, places) in points.iter_mut().enumerate() {
        let (cu, cv) = (i32::from(u[b]) - 128, i32::from(v[b]) - 128);
        for (place, p) in places.iter_mut().enumerate() {
            let (du, dv) = chroma_t[place / 4][place % 4];
            *p = point(cu + du, cv + dv) as u8;
        }
    }
    for (oy, row) in out.chunks_exact_mut(w.max(1)).enumerate() {
        let (sy, ty) = (oy / z, oy % 4);
        for (ox, o) in row.iter_mut().enumerate() {
            let (sx, tx) = (ox / z, ox % 4);
            let y = i32::from(luma[sy * width + sx]);
            let level = (16 * ((y + luma_t[ty][tx]) / 16)).clamp(16, 240);
            let block = (sy / 4) * chroma_width + sx / 4;
            let p = points.get(block).map_or(8, |p| usize::from(p[ty * 4 + tx]));
            *o = index(p, level);
        }
    }
    out
}

/// The colour of the codec's index `index` (at `FIRST` or later) as blue,
/// green and red.
fn bgr_of(index: usize) -> [i32; 3] {
    let c = COLOURS[index - FIRST];
    [(c >> 16) & 0xFF, (c >> 8) & 0xFF, c & 0xFF].map(|c| c as i32)
}

/// The bits of each channel that pick a cell of `nearest`'s table.
const CELL_BITS: u32 = 6;

/// The nearest of the codec's colours to `bgr` (blue, green and red),
/// as an index of its palette. It is looked up in a table of the colour
/// cube's cells, `CELL_BITS` bits a channel, with the colour nearest to
/// each cell's centre (the first of those as near). Each cell is filled
/// the first time a pixel falls in it: filling all 262144 at once would
/// measure 62 million distances inside the first frame's ICDecompress.
/// 0, which is no colour of the codec's, marks a cell not filled yet. A
/// cell's colour depends only on the cell, so the result doesn't depend
/// on which cells were filled before.
fn nearest(bgr: [i32; 3]) -> u8 {
    use std::sync::atomic::{AtomicU8, Ordering::Relaxed};
    const CELLS: usize = 1 << (3 * CELL_BITS);
    static TABLE: [AtomicU8; CELLS] = [const { AtomicU8::new(0) }; CELLS];
    let [b, g, r] = bgr.map(|c| (c.clamp(0, 255) >> (8 - CELL_BITS)) as usize);
    let cell = (b << (2 * CELL_BITS)) | (g << CELL_BITS) | r;
    match TABLE[cell].load(Relaxed) {
        0 => {
            let half = 1 << (7 - CELL_BITS);
            let centre = [b, g, r].map(|c| ((c as i32) << (8 - CELL_BITS)) + half);
            let distance = |i: usize| {
                let c = bgr_of(i);
                (0..3).map(|k| (c[k] - centre[k]).pow(2)).sum::<i32>()
            };
            let best = (FIRST..FIRST + COLOURS.len()).min_by_key(|&i| distance(i));
            let index = best.unwrap_or(FIRST) as u8;
            TABLE[cell].store(index, Relaxed);
            index
        }
        index => index,
    }
}

/// What the smooth dither keeps of the last picture it put in 8 bits,
/// so that the pixels whose colour stays keep their index
/// (`smooth_indexes`).
#[derive(Debug, Default)]
pub struct Smooth {
    /// The output's width, height and zoom.
    size: (usize, usize, usize),
    /// The source picture's colours, blue, green and red, by pixel.
    source: Vec<[u8; 3]>,
    /// The indexes written, by output pixel from the top.
    indexes: Vec<u8>,
}

/// A YVU9 picture of `width` by `height` in 8 bits at `zoom` (1 or 2)
/// times its size, as indexes of the codec's own palette from the top,
/// by error diffusion (`windows_indeo3_dither = smooth`) in place of the
/// codec's ordered dither (`indexes`).
///
/// Each output pixel takes the nearest of the palette's colours to its
/// own plus the error carried to it, and passes its error on to the
/// pixels after it by Floyd and Steinberg's weights, along rows that go
/// left and right in turn. Averaged over 4 by 4 pixels, A Fork in the
/// Tale's films come out about half as far from their colours as with
/// the codec's dither. A pixel whose source colour is that of the last
/// picture (`last`) keeps the last picture's index, and passes its own
/// error on: without that, the pattern in the still parts of a film
/// changes from frame to frame.
pub fn smooth_indexes(
    (luma, u, v): (&[u8], &[u8], &[u8]),
    (width, height): (usize, usize),
    chroma_width: usize,
    zoom: usize,
    last: &mut Smooth,
) -> Vec<u8> {
    let z = zoom.max(1);
    let (w, h) = (z * width, z * height);
    let source: Vec<[u8; 3]> = (0..width * height)
        .map(|i| {
            let (x, y) = (i % width, i / width);
            let block = (y / 4) * chroma_width + x / 4;
            let (cu, cv) = (u.get(block).copied(), v.get(block).copied());
            super::codec::bgr(luma[i], cu.unwrap_or(128), cv.unwrap_or(128))
        })
        .collect();
    let keep = last.size == (w, h, z) && last.source.len() == source.len();
    let mut out = vec![0u8; w * h];
    // The error carried to this row and to the next, in sixteenths, by
    // output column, with a column of room on each side.
    let mut here = vec![[0i32; 3]; w + 2];
    let mut next = vec![[0i32; 3]; w + 2];
    for oy in 0..h {
        let forward = oy % 2 == 0;
        for step in 0..w {
            let ox = if forward { step } else { w - 1 - step };
            let s = (oy / z) * width + ox / z;
            let c: [i32; 3] = std::array::from_fn(|k| {
                (i32::from(source[s][k]) + here[ox + 1][k] / 16).clamp(0, 255)
            });
            let index = if keep && last.source[s] == source[s] {
                last.indexes[oy * w + ox]
            } else {
                nearest(c)
            };
            out[oy * w + ox] = index;
            let colour = bgr_of(usize::from(index));
            let (ahead, behind) = if forward { (ox + 2, ox) } else { (ox, ox + 2) };
            for k in 0..3 {
                let error = c[k] - colour[k];
                here[ahead][k] += 7 * error;
                next[behind][k] += 3 * error;
                next[ox + 1][k] += 5 * error;
                next[ahead][k] += error;
            }
        }
        std::mem::swap(&mut here, &mut next);
        next.fill([0; 3]);
    }
    *last = Smooth {
        size: (w, h, z),
        source,
        indexes: out.clone(),
    };
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Each of the palette's colours finds itself, or one within a
    /// cell's width of it in each channel.
    #[test]
    fn the_nearest_of_a_palette_colour_is_close() {
        let cell = 1 << (8 - CELL_BITS);
        for i in FIRST..FIRST + COLOURS.len() {
            let c = bgr_of(i);
            let n = bgr_of(usize::from(nearest(c)));
            let d: i32 = (0..3).map(|k| (n[k] - c[k]).pow(2)).sum();
            assert!(d <= 3 * cell * cell, "index {i}: {n:?} for {c:?}");
        }
    }

    /// A flat colour between the palette's comes out as a mix of them
    /// whose average is the colour.
    #[test]
    fn smooth_dither_averages_to_the_source_colour() {
        let (luma, u, v) = ([136u8; 64 * 64], [140u8; 256], [120u8; 256]);
        let mut last = Smooth::default();
        let out = smooth_indexes((&luma, &u, &v), (64, 64), 16, 1, &mut last);
        let want = super::super::codec::bgr(136, 140, 120).map(i32::from);
        let mut sum = [0i64; 3];
        for &i in &out {
            let c = bgr_of(usize::from(i));
            (0..3).for_each(|k| sum[k] += i64::from(c[k]));
        }
        for k in 0..3 {
            let mean = sum[k] as f64 / out.len() as f64;
            assert!(
                (mean - f64::from(want[k])).abs() < 1.0,
                "{k}: {mean} vs {want:?}"
            );
        }
        assert!(out.iter().any(|&i| i != out[0]), "no dither");
    }

    /// The pixels whose colour stays keep their index from the last
    /// picture, and the result depends on nothing but the two pictures.
    #[test]
    fn smooth_dither_keeps_still_pixels() {
        let mut luma = [100u8; 32 * 32];
        let (u, v) = ([140u8; 64], [120u8; 64]);
        let mut last = Smooth::default();
        let first = smooth_indexes((&luma, &u, &v), (32, 32), 8, 2, &mut last);
        luma[..32].fill(200);
        let second = smooth_indexes((&luma, &u, &v), (32, 32), 8, 2, &mut last);
        // At twice the size, output rows 2 to 63 come from the source
        // rows that didn't change.
        assert_eq!(first[2 * 64..], second[2 * 64..]);
        assert_ne!(first[..2 * 64], second[..2 * 64]);
        let mut again = Smooth::default();
        smooth_indexes((&[100u8; 32 * 32], &u, &v), (32, 32), 8, 2, &mut again);
        let repeat = smooth_indexes((&luma, &u, &v), (32, 32), 8, 2, &mut again);
        assert_eq!(repeat, second);
    }

    /// A grey picture of 4 by 4: every pixel is the second set's grey
    /// (point 8), at the level the luma threshold of its place gives.
    #[test]
    fn grey_takes_the_grey_column_by_the_luma_matrix() {
        let (luma, u, v) = ([136u8; 16], [128u8], [128u8]);
        let out = indexes((&luma, &u, &v), (4, 4), 1, 1);
        // 136 + t reaches 144 for t of 8 and more: index 172, else 128:
        // index 180.
        let expected: Vec<u8> = LUMA
            .iter()
            .flatten()
            .map(|&t| if t >= 8 { 172 } else { 180 })
            .collect();
        assert_eq!(out, expected);
        assert_eq!(COLOURS[180 - FIRST], 0x828282);
    }

    #[test]
    fn the_first_set_has_no_colour_at_240() {
        assert_eq!(index(0, 16), 12);
        assert_eq!(index(0, 224), 116);
        assert_eq!(index(0, 240), 116);
        assert_eq!(index(8, 240), 124);
        assert_eq!(index(15, 16), 243);
    }

    /// At twice the size each source pixel covers 2 by 2 output pixels,
    /// with the doubled matrices over the output.
    #[test]
    fn doubled_output_uses_the_output_places() {
        let (luma, u, v) = ([136u8; 16], [128u8], [128u8]);
        let out = indexes((&luma, &u, &v), (4, 4), 1, 2);
        assert_eq!(out.len(), 64);
        for (i, &o) in out.iter().enumerate() {
            let t = LUMA_DOUBLED[(i / 8) % 4][i % 4];
            assert_eq!(o, if t >= 8 { 172 } else { 180 }, "pixel {i}");
        }
    }
}
