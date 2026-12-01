//! The 8-bit output of Intel's Indeo 4 codec: the palette it gives
//! for ICM_DECOMPRESS_GET_PALETTE, and the ordered dither that puts a
//! YVU9 picture in it. This is what Video for Windows 1.1e's IR41.DLL
//! (4.1, 1995, which Civilization II installs) gives on Windows 95, read
//! back from a probe that drives the driver through its DriverProc and
//! decodes Civilization II's OPENING.AVI: the palette as the driver
//! wrote it, and every pixel of 55 frames as it wrote them, against the
//! planes FFmpeg decodes from the same frames. The driver writes the
//! same indexes whether the program asked for its palette or not, gave
//! it back with ICM_DECOMPRESS_SET_PALETTE or not, and whatever colours
//! the output DIB has.
//!
//! - The palette is the 20 static colours (the first ten at 0 to 9, the
//!   last ten at 246 to 255), then 234 colours of the codec's own at 10
//!   to 243 and two blacks at 244 and 245.
//! - The 234 are 18 chroma points of 13 luma levels each: the colour at
//!   `10 + 13 * point + level`. The points lie on a lattice of 32 steps
//!   of U and V (`POINTS`); the levels are 15 steps of Y apart, the
//!   first for a Y of about 38, so black (Y 16) comes out as the
//!   darkest grey, (25, 25, 25).
//! - A pixel's level is `(Y - t + 15) / 15`, rounded down and kept to
//!   0..12, where the threshold `t` is one of four by the pixel's place
//!   in a 4 by 4 matrix (`LUMA`).
//! - Its chroma point is the lattice point `(U + du - 126) / 32` and
//!   `(V + dv - 126) / 32`, each rounded down and kept to -2..2, where
//!   `du` and `dv` are one of eight steps of 4 by the pixel's place
//!   (`CHROMA_U`, `CHROMA_V`). Seven of the 25 lattice points have no
//!   colour, and take one of a neighbour's (`GRID`).
//!
//! The matrices start at the picture's top left pixel. That gives all
//! but 10 of the 2,112,000 pixels of the 55 frames. The 10 are at the
//! two lattice points without a colour that the frames reach: of the
//! pixels at (-2, 2), 86 take (-2, 1) and 4 (-1, 2); of those at
//! (2, 1), 294 take (1, 1) and 6 (2, 0). The codec decides those by
//! values of U and V finer than the lattice, in a way not worked out;
//! here each takes the neighbour most of its pixels took. The other
//! five points without a colour, which the frames don't reach, take a
//! neighbour of theirs the same way.
//!
//! Windows 98 SE's 32-bit ir41_32.ax (4.31), run the same way, gives the
//! same palette and the same indexes for the frames it decodes as
//! IR41.DLL does (all of the key frame and frame 30 at 320 by 120). Its
//! later frames differ from IR41.DLL's in the decoded picture, which
//! isn't the dither's doing.

use std::cell::Cell;

use super::Picture;

/// The index of the codec's first colour.
pub const FIRST: usize = 10;

/// The codec's colours, as COLORREFs, at `FIRST`: 13 luma levels of
/// each chroma point in turn.
pub static COLOURS: [u32; 234] = [
    0x191919, 0x2B2B2B, 0x3C3C3C, 0x4D4D4D, 0x5F5F5F, 0x707070, 0x828282, 0x939393, 0xA5A5A5,
    0xB6B6B6, 0xC8C8C8, 0xD9D9D9, 0xEBEBEB, 0x193300, 0x2B4500, 0x3C5609, 0x4D681A, 0x5F792C,
    0x708A3D, 0x829C4F, 0x93AD60, 0xA5BF72, 0xB6D083, 0xC8E295, 0xD9F3A6, 0xEBFFB8, 0x002619,
    0x00372B, 0x00493C, 0x0D5A4E, 0x1E6B5F, 0x307D70, 0x418E82, 0x53A093, 0x64B1A5, 0x76C3B6,
    0x87D4C8, 0x99E6D9, 0xAAF7EB, 0x19004C, 0x2B115E, 0x3C226F, 0x4E3381, 0x5F4592, 0x7056A3,
    0x8268B5, 0x9379C6, 0xA58BD8, 0xB69CE9, 0xC8AEFB, 0xD9BFFF, 0xEBD1FF, 0x5A0D19, 0x6B1E2B,
    0x7D303C, 0x8E414D, 0x9F525F, 0xB16470, 0xC27582, 0xD48793, 0xE598A5, 0xF7AAB6, 0xFFBBC8,
    0xFFCDD9, 0xFFDEEB, 0x004000, 0x005100, 0x006309, 0x0D741A, 0x1E852C, 0x30973D, 0x41A84F,
    0x53BA60, 0x64CB72, 0x76DD83, 0x87EE95, 0x99FFA6, 0xAAFFB8, 0x5A2700, 0x6B3800, 0x7D4A09,
    0x8E5B1A, 0x9F6C2C, 0xB17E3D, 0xC28F4F, 0xD4A160, 0xE5B272, 0xF7C483, 0xFFD595, 0xFFE7A6,
    0xFFF8B8, 0x5A004C, 0x6B045E, 0x7D166F, 0x8E2781, 0xA03892, 0xB14AA3, 0xC25BB5, 0xD46DC6,
    0xE57ED8, 0xF790E9, 0xFFA1FB, 0xFFB3FF, 0xFFC4FF, 0x000C4C, 0x001D5E, 0x002F6F, 0x0D4081,
    0x1E5192, 0x3063A4, 0x4174B5, 0x5386C6, 0x6497D8, 0x76A9E9, 0x87BAFB, 0x99CCFF, 0xAADDFF,
    0x003219, 0x00442B, 0x00553C, 0x00674E, 0x00785F, 0x008970, 0x019B82, 0x12AC93, 0x24BEA5,
    0x35CFB6, 0x47E1C8, 0x58F2D9, 0x6AFFEB, 0x19007F, 0x2B0091, 0x3C08A2, 0x4E19B4, 0x5F2BC5,
    0x703CD7, 0x824EE8, 0x935FF9, 0xA571FF, 0xB682FF, 0xC894FF, 0xD9A5FF, 0xEBB7FF, 0x194D00,
    0x2B5F00, 0x3C7000, 0x4D8200, 0x5F9300, 0x70A40A, 0x82B61C, 0x93C72D, 0xA5D93F, 0xB6EA50,
    0xC8FC62, 0xD9FF73, 0xEBFF84, 0x9A0019, 0xAC122B, 0xBD233C, 0xCF344D, 0xE0465F, 0xF15770,
    0xFF6982, 0xFF7A93, 0xFF8CA5, 0xFF9DB6, 0xFFAFC8, 0xFFC0D9, 0xFFD2EB, 0x00184C, 0x002A5E,
    0x003B6F, 0x004C81, 0x005E92, 0x006FA4, 0x0181B5, 0x1292C6, 0x24A4D8, 0x35B5E9, 0x47C7FB,
    0x58D8FF, 0x6AEAFF, 0x00007F, 0x000391, 0x0015A2, 0x0D26B4, 0x1E37C5, 0x3049D7, 0x415AE8,
    0x536CFA, 0x647DFF, 0x768FFF, 0x87A0FF, 0x99B2FF, 0xAAC3FF, 0x004C00, 0x005E00, 0x006F09,
    0x00811A, 0x00922C, 0x00A33D, 0x01B54F, 0x12C660, 0x24D872, 0x35E983, 0x47FB95, 0x58FFA6,
    0x6AFFB8, 0x5A4100, 0x6B5200, 0x7D6400, 0x8E7500, 0x9F8600, 0xB1980A, 0xC2A91C, 0xD4BB2D,
    0xE5CC3F, 0xF7DE50, 0xFFEF62, 0xFFFF73, 0xFFFF84, 0x9A1A00, 0xAC2C00, 0xBD3D09, 0xCF4E1A,
    0xE0602C, 0xF1713D, 0xFF834F, 0xFF9460, 0xFFA672, 0xFFB783, 0xFFC995, 0xFFDAA6, 0xFFECB7,
];

/// The chroma points' lattice coordinates, U and V in steps of 32 from
/// 128, by point.
const POINTS: [(i8, i8); 18] = [
    (0, 0),
    (0, -1),
    (-1, 0),
    (0, 1),
    (1, 0),
    (-1, -1),
    (1, -1),
    (1, 1),
    (-1, 1),
    (-2, 0),
    (0, 2),
    (0, -2),
    (2, 0),
    (-2, 1),
    (-1, 2),
    (-2, -1),
    (1, -2),
    (2, -1),
];

/// The chroma point of each lattice point, at `GRID[u + 2][v + 2]`.
/// Of the seven with no colour of their own, (-2, 2) takes (-2, 1) and
/// (2, 1) takes (1, 1), as most of the codec's pixels there do;
/// (-2, -2) takes (-2, -1), (2, -2) (2, -1), (-1, -2) (-1, -1), and
/// (1, 2) and (2, 2) (1, 1).
const GRID: [[u8; 5]; 5] = grid();

const fn grid() -> [[u8; 5]; 5] {
    let mut grid = [[0u8; 5]; 5];
    let mut point = 0;
    while point < POINTS.len() {
        let (u, v) = POINTS[point];
        grid[(u + 2) as usize][(v + 2) as usize] = point as u8;
        point += 1;
    }
    // The points with no colour.
    grid[0][4] = 13;
    grid[4][3] = 7;
    grid[0][0] = 15;
    grid[4][0] = 17;
    grid[1][0] = 5;
    grid[3][4] = 7;
    grid[4][4] = 7;
    grid
}

/// The luma thresholds by the pixel's row and column in the 4 by 4
/// matrix: Y from it up takes level 1, from 15 more level 2, and so on.
const LUMA: [[i16; 4]; 4] = [
    [45, 49, 41, 52],
    [41, 52, 45, 49],
    [49, 45, 52, 41],
    [52, 41, 49, 45],
];

/// What each pixel adds to U and to V before they go to the lattice, by
/// its row and column.
const CHROMA_U: [[i16; 4]; 4] = [
    [20, 4, 12, 0],
    [24, 28, 8, 16],
    [12, 0, 20, 4],
    [8, 16, 24, 28],
];
const CHROMA_V: [[i16; 4]; 4] = [
    [12, 4, 20, 28],
    [24, 0, 16, 8],
    [20, 28, 12, 4],
    [16, 8, 24, 0],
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

/// The index of the pixel of luma `y` and chroma `u` and `v` at `column`
/// and `row` from the picture's top left.
pub fn index(y: u8, u: u8, v: u8, column: usize, row: usize) -> u8 {
    let (r, c) = (row & 3, column & 3);
    let level = ((i16::from(y) - LUMA[r][c] + 15).div_euclid(15)).clamp(0, 12);
    let lattice = |value: u8, add: i16| (i16::from(value) + add - 126).div_euclid(32).clamp(-2, 2);
    let u = lattice(u, CHROMA_U[r][c]);
    let v = lattice(v, CHROMA_V[r][c]);
    let point = GRID[(u + 2) as usize][(v + 2) as usize];
    (FIRST as i16 + 13 * i16::from(point) + level) as u8
}

/// The picture as the codec gives it in 8 bits with its own palette,
/// `zoom` times its size: rows of indexes from the top. At twice the
/// size (ICM_DECOMPRESSEX to an output twice as large) each pixel's Y,
/// U and V make four pixels of the output, and each of those takes the
/// dither of its own place in the output, as IR41.DLL does: of the
/// 2,918,400 pixels of 19 frames at 640 by 240 all but 24 come out so,
/// the 24 at the lattice points without a colour.
pub fn indexes(picture: &Picture, zoom: usize) -> Vec<u8> {
    each_pixel(picture, zoom, index)
}

/// The picture in 8 bits in a palette the program gave the codec,
/// `zoom` times its size, as `indexes` makes it in the codec's own.
pub fn dithered(picture: &Picture, zoom: usize, dither: &Dither) -> Vec<u8> {
    each_pixel(picture, zoom, |y, u, v, column, row| {
        dither.index(y, u, v, column, row)
    })
}

/// Rows of what `pixel` gives for each pixel of `picture`, `zoom` times
/// its size, from the top: its Y, U and V, and its column and row in the
/// output.
fn each_pixel(
    picture: &Picture,
    zoom: usize,
    pixel: impl Fn(u8, u8, u8, usize, usize) -> u8,
) -> Vec<u8> {
    let (w, h, z) = (picture.width, picture.height, zoom.max(1));
    let cw = picture.chroma_width();
    let mut out = vec![0; w * z * h * z];
    for (row, line) in out.chunks_exact_mut((w * z).max(1)).enumerate() {
        let r = row / z;
        let ys = &picture.y[r * w..][..w];
        let us = &picture.u[r / 4 * cw..][..cw];
        let vs = &picture.v[r / 4 * cw..][..cw];
        for (column, o) in line.iter_mut().enumerate() {
            let c = column / z;
            *o = pixel(ys[c], us[c / 4], vs[c / 4], column, row);
        }
    }
    out
}

/// How the codec dithers to a palette a program gave it with
/// ICM_DECOMPRESS_SET_PALETTE (#2354). This is a model, made from the
/// output of Civilization II: Multiplayer Gold Edition's ir41_32.dll
/// (4.11.15.86), driven by a probe of ours, with three palettes: a cube
/// of 6 by 6 by 6 colours with 20 greys, 236 random colours, and the
/// game's own. What the probe showed for all three:
///
/// - A pixel's index is a function of its Y, U and V and its place in a
///   4 by 4 matrix.
/// - The codec adds 0 to 28, in steps of 4, to Y by the place
///   (`LUMA_ADD`), the same for each palette.
/// - It adds a multiple of a step to U by the place in a 2 by 2 matrix,
///   and takes it from V (`CHROMA_ADD`), and then U and V change the
///   index only at steps of 16. The step is about 8.7 for the cube, 6.3
///   for the random colours and 6.7 for the game's; how the codec gets it
///   from the palette wasn't worked out, and this takes 7 for every
///   palette.
/// - It picks from all 256 colours, the static ones too.
///
/// How the codec picks the colour for a Y, U and V wasn't worked out.
/// Here it is the colour nearest to them in studio-range YUV, with U and
/// V weighed 0.7 against Y, looked up in a table of the palette's cells:
/// Y in steps of 2, U and V in steps of 4. Over the 429,517 keys (a Y,
/// U, V and place) of 48 frames of the game's heralds' movies, that gives
/// the codec's index for 69 % of the cube's keys, 68 % of the random
/// colours' and 59 % of the game's, against 25 %, 37 % and 18 % for the
/// nearest colour without a dither; the colour it gives is off from the
/// codec's by 6, 8 and 9 levels a channel on average, against 16, 16 and
/// 18.
///
/// The codec's own cells of U and V are 16 wide, but where they start
/// depends on the palette, in a way not worked out either. In a variant
/// of this model, cells of 16 from 0 gave the codec's index for 47 % of
/// the game's keys, and cells of 4 for 61 %.
pub struct Dither {
    colours: Vec<u32>,
    /// The colours in studio-range YUV (`studio_yuv`).
    yuv: Vec<[f32; 3]>,
    /// The index for each cell of Y, U and V, at
    /// `(cy * UV_CELLS + cu) * UV_CELLS + cv`, or `UNSET` for a cell no
    /// pixel has reached yet. Each cell is found when a pixel first
    /// reaches it (`index`): finding all 524,288 at once takes a sum for
    /// each colour in each, about 134 million for 256 colours, on the
    /// emulator's thread, and a film's frames reach a small part of them.
    table: Box<[Cell<u16>]>,
}

/// A cell of `Dither::table` whose index isn't found yet.
const UNSET: u16 = u16::MAX;

/// What the codec adds to Y, by the pixel's row and column in the 4 by
/// 4 matrix.
const LUMA_ADD: [[i16; 4]; 4] = [
    [0, 16, 4, 20],
    [24, 8, 28, 12],
    [4, 20, 0, 16],
    [28, 12, 24, 8],
];

/// What the codec adds to U, and takes from V, in halves, by the
/// pixel's row and column in the 2 by 2 matrix: -1.5, -0.5, 0.5 and 1.5
/// steps of 7.
const CHROMA_ADD: [[i16; 2]; 2] = [[-21, 21], [7, -7]];

/// The cells of the table: Y in steps of 2, U and V in steps of 4.
const Y_CELLS: usize = 128;
const UV_CELLS: usize = 64;

impl Dither {
    /// The dither to `colours`, as COLORREFs: the palette's 256.
    pub fn new(colours: &[u32]) -> Dither {
        Dither {
            colours: colours.to_vec(),
            yuv: colours.iter().map(|&c| studio_yuv(c)).collect(),
            table: vec![Cell::new(UNSET); Y_CELLS * UV_CELLS * UV_CELLS].into_boxed_slice(),
        }
    }

    /// The index of the colour nearest to the centre of the cell `cy`,
    /// `cu` and `cv`, with U and V weighed 0.7 against Y: the first of
    /// the nearest, or 0 for no colours.
    fn nearest(&self, cy: usize, cu: usize, cv: usize) -> u8 {
        let centre = |cell: usize, step: f32| cell as f32 * step + (step - 1.0) / 2.0;
        let (y, u, v) = (centre(cy, 2.0), centre(cu, 4.0), centre(cv, 4.0));
        let mut best = (f32::INFINITY, 0);
        for (i, [l, pu, pv]) in self.yuv.iter().enumerate() {
            let chroma = 0.7 * ((pu - u) * (pu - u) + (pv - v) * (pv - v));
            let distance = (l - y) * (l - y) + chroma;
            if distance < best.0 {
                best = (distance, i);
            }
        }
        best.1 as u8
    }

    /// The palette's colours, as COLORREFs.
    pub fn colours(&self) -> &[u32] {
        &self.colours
    }

    /// The index of the pixel of luma `y` and chroma `u` and `v` at
    /// `column` and `row` from the picture's top left.
    pub fn index(&self, y: u8, u: u8, v: u8, column: usize, row: usize) -> u8 {
        // The codec adds 0 to 28 to Y (`LUMA_ADD`); this takes 14, the
        // middle, back off, so that the offsets come to none on average.
        let luma = i16::from(y) + LUMA_ADD[row & 3][column & 3] - 14;
        let add = CHROMA_ADD[row & 1][column & 1];
        let chroma = |value: u8, add: i16| (2 * i16::from(value) + add).clamp(0, 511) as usize >> 3;
        let cy = luma.clamp(0, 255) as usize >> 1;
        let (cu, cv) = (chroma(u, add), chroma(v, -add));
        let cell = &self.table[(cy * UV_CELLS + cu) * UV_CELLS + cv];
        if cell.get() == UNSET {
            cell.set(u16::from(self.nearest(cy, cu, cv)));
        }
        cell.get() as u8
    }
}

/// A COLORREF's Y, U and V in BT.601's studio range.
fn studio_yuv(colour: u32) -> [f32; 3] {
    let [r, g, b, _] = colour.to_le_bytes().map(f32::from);
    [
        16.0 + (65.738 * r + 129.057 * g + 25.064 * b) / 256.0,
        128.0 + (-37.945 * r - 74.494 * g + 112.439 * b) / 256.0,
        128.0 + (112.439 * r - 94.154 * g - 18.285 * b) / 256.0,
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every chroma point's colours are 13 levels of luma, darkest first.
    #[test]
    fn each_points_colours_get_brighter() {
        for point in COLOURS.as_chunks::<13>().0 {
            let luma = |c: u32| 299 * (c & 0xFF) + 587 * (c >> 8 & 0xFF) + 114 * (c >> 16);
            assert!(point.windows(2).all(|w| luma(w[0]) < luma(w[1])));
        }
    }

    /// The grid gives each point with a colour its own.
    #[test]
    fn the_grid_keeps_the_points() {
        for (point, &(u, v)) in POINTS.iter().enumerate() {
            assert_eq!(GRID[(u + 2) as usize][(v + 2) as usize] as usize, point);
        }
    }

    /// Pixels the codec gave on Windows 95, from Civilization II's
    /// OPENING.AVI: black takes the darkest grey, a dark grey the two
    /// darkest by the pixel's place, and a blue (U far above 128) a blue
    /// point.
    #[test]
    fn pixels_take_the_codecs_indexes() {
        // Black (Y 16, no chroma): level 0 of grey everywhere.
        for row in 0..4 {
            for column in 0..4 {
                assert_eq!(index(16, 128, 128, column, row), 10);
            }
        }
        // Y 47 is level 1 where the threshold is 41 or 45, else level 0.
        let levels: Vec<u8> = (0..4).map(|c| index(47, 128, 128, c, 0)).collect();
        assert_eq!(levels, [11, 10, 11, 10]);
        // U far above 128, V at it: the point (2, 0), the 13th, blue.
        assert_eq!(index(130, 200, 128, 3, 0), 10 + 13 * 12 + 6);
        // The palette has the codec's colours between the statics.
        let palette = palette_8(&[0x0012_3456; 20]);
        assert_eq!(palette[9], 0x0012_3456);
        assert_eq!(palette[10], 0x0019_1919);
        assert_eq!(palette[243], 0x00FF_ECB7);
        assert_eq!(palette[10 + 13 * 12 + 6], 0x00FF_6982);
        assert_eq!(palette[244], 0);
        assert_eq!(palette[246], 0x0012_3456);
    }

    /// A picture's indexes go by each pixel's place from the top left:
    /// a picture of Y 47 all over has the dither's pattern of levels 0
    /// and 1, the same in each block of 4 by 4, and its chroma comes from
    /// the planes at a quarter of the size.
    #[test]
    fn a_pictures_indexes_follow_the_matrix() {
        let picture = Picture {
            width: 8,
            height: 4,
            y: vec![47; 32],
            u: vec![128, 200],
            v: vec![128, 128],
            transparency: None,
        };
        let out = indexes(&picture, 1);
        for row in 0..4 {
            for column in 0..8 {
                let u = if column < 4 { 128 } else { 200 };
                assert_eq!(out[row * 8 + column], index(47, u, 128, column, row));
            }
        }
        assert_eq!(&out[..4], [11, 10, 11, 10]);
        assert_eq!(out[4], 10 + 13 * 12 + 1);
    }

    /// At twice the size each of a pixel's four takes the dither of its
    /// own place in the output: a picture of Y 47 all over has the same
    /// pattern of levels as at its own size, over twice the area.
    #[test]
    fn a_zoomed_pictures_indexes_follow_the_matrix_of_the_output() {
        let picture = Picture {
            width: 4,
            height: 4,
            y: vec![47; 16],
            u: vec![128],
            v: vec![128],
            transparency: None,
        };
        let out = indexes(&picture, 2);
        assert_eq!(out.len(), 64);
        for row in 0..8 {
            for column in 0..8 {
                assert_eq!(out[row * 8 + column], index(47, 128, 128, column, row));
            }
        }
        assert_eq!(&out[..8], [11, 10, 11, 10, 11, 10, 11, 10]);
    }

    /// A flat picture of `y`, `u` and `v`, 4 by 4.
    fn flat(y: u8, u: u8, v: u8) -> Picture {
        Picture {
            width: 4,
            height: 4,
            y: vec![y; 16],
            u: vec![u],
            v: vec![v],
            transparency: None,
        }
    }

    /// The COLORREF of a Y, U and V.
    fn colour(y: u8, u: u8, v: u8) -> u32 {
        let [b, g, r] = crate::win32::vfw::codec::bgr(y, u, v);
        u32::from(r) | u32::from(g) << 8 | u32::from(b) << 16
    }

    /// A grey halfway between two of the palette's comes out as both, by
    /// the places of the 4 by 4 matrix, half and half, as the codec
    /// dithers luma: the nearest colour alone would give one of them all
    /// over. Each place takes the lighter grey from a Y of its own up,
    /// 140 less what the codec adds there, which pins the whole matrix.
    #[test]
    fn a_grey_between_two_of_the_palettes_takes_both() {
        let mut colours = [0x00FF_FFFF; 256];
        colours[0] = 0;
        colours[1] = 0x0060_6060;
        colours[2] = 0x00A0_A0A0;
        let dither = Dither::new(&colours);
        // Y 126 is (128, 128, 128), halfway between 96 and 160.
        let out = dithered(&flat(126, 128, 128), 1, &dither);
        let count = |i: u8| out.iter().filter(|&&o| o == i).count();
        assert_eq!((count(1), count(2)), (8, 8), "{out:?}");
        // The Y from which each place takes the lighter grey.
        let lighter_from: [[u8; 4]; 4] = [
            [140, 124, 136, 120],
            [116, 132, 112, 128],
            [136, 120, 140, 124],
            [112, 128, 116, 132],
        ];
        for y in 100..=150 {
            let out = dithered(&flat(y, 128, 128), 1, &dither);
            for (at, &o) in out.iter().enumerate() {
                let lighter = y >= lighter_from[at / 4][at % 4];
                assert_eq!(o, if lighter { 2 } else { 1 }, "Y {y} at {at}");
            }
        }
    }

    /// A chroma halfway between two of the palette's colours of the same
    /// luma comes out as both, in a 2 by 2 pattern: the codec adds to U
    /// by the place, most at the top right and least at the top left,
    /// and takes the same from V, so V's pattern is the other way round.
    #[test]
    fn a_chroma_between_two_of_the_palettes_takes_both() {
        let (less, more) = (colour(126, 116, 128), colour(126, 140, 128));
        let mut colours = [less; 256];
        colours[1] = more;
        let dither = Dither::new(&colours);
        let out = dithered(&flat(126, 128, 128), 1, &dither);
        for (at, &o) in out.iter().enumerate() {
            let (row, column) = (at / 4, at % 4);
            let expected = if (row & 1) != (column & 1) { 1 } else { 0 };
            assert_eq!(o, expected, "U at {at}: {out:?}");
        }
        let (less, more) = (colour(126, 128, 116), colour(126, 128, 140));
        let mut colours = [less; 256];
        colours[1] = more;
        let dither = Dither::new(&colours);
        let out = dithered(&flat(126, 128, 128), 1, &dither);
        for (at, &o) in out.iter().enumerate() {
            let (row, column) = (at / 4, at % 4);
            let expected = if (row & 1) == (column & 1) { 1 } else { 0 };
            assert_eq!(o, expected, "V at {at}: {out:?}");
        }
    }

    /// Every colour of the palette may be picked, the static ones'
    /// places too.
    #[test]
    fn the_dither_picks_from_all_the_colours() {
        let mut colours = [0; 256];
        colours[250] = 0x0080_8080;
        let dither = Dither::new(&colours);
        let out = dithered(&flat(126, 128, 128), 1, &dither);
        assert_eq!(out, [250; 16]);
    }

    /// At twice the size each of a pixel's four takes the dither of its
    /// own place in the output.
    #[test]
    fn a_zoomed_picture_is_dithered_by_the_places_of_the_output() {
        let mut colours = [0x00FF_FFFF; 256];
        colours[0] = 0;
        colours[1] = 0x0060_6060;
        colours[2] = 0x00A0_A0A0;
        let dither = Dither::new(&colours);
        let out = dithered(&flat(126, 128, 128), 2, &dither);
        assert_eq!(out.len(), 64);
        for row in 0..8 {
            for column in 0..8 {
                let expected = dither.index(126, 128, 128, column, row);
                assert_eq!(out[row * 8 + column], expected, "at {row}, {column}");
            }
        }
        assert_ne!(out[0], out[1]);
    }
}
