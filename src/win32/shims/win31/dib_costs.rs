//! [`Shim::Win31DibCosts`]: the time Windows for Workgroups 3.11 with
//! S3's Windows 3.1 driver for the Trio64 takes to convert a DIB into a
//! bitmap of the display's format, for
//! SetDIBits, CreateDIBitmap with CBM_INIT, SetDIBitsToDevice and
//! StretchDIBits of a Win16 task.
//!
//! Measured with `CAL16.EXE`, `CALS16.EXE`, `CALW16.EXE`, `CALV16.EXE`
//! and `CALU16.EXE` on two
//! machines in 86Box, each with an S3 Trio64 and S3's Windows 3.1 driver
//! at 640x480: a 486DX2-66 and a Pentium II 350, at 8, 16 and 32 bits a
//! pixel (fixtures/probe-gdi-upload, its README's "Windows for Workgroups
//! 3.11", and `fit_wfw.py`, which prints each [`Model`]'s costs). The
//! driver handles DIBs itself (its RASTERCAPS have RC_DI_BITMAP,
//! RC_DIBTODEV and RC_STRETCHDIB), so the costs are GDI's and the
//! driver's together, and other cards' drivers and Windows 3.10 weren't
//! measured: the shim charges these whatever card is emulated. On a
//! desktop of 256 colours each colour of a DIB's table (DIB_RGB_COLORS)
//! is matched to the palette selected in the DC on every call, realized
//! or not: a cost a colour and one for each entry of the palette it is
//! compared with, up to the one of its colour, or all of them where none
//! is. On the 486 that fit gives every case the probe timed within 0.5%:
//! the default palette's 20 entries (7.47 ms for a 256-colour table at
//! 1x1), a palette of the table's colours (63.9 ms at 416x158) and one of
//! none of them (107 ms). On a desktop of more colours there is no
//! palette: each colour costs the same whatever the DC holds. RLE codes
//! then take a cost a call, a line end, an encoded pixel, a run (or
//! delta), a literal pixel and a literal packet, and uncompressed bits a
//! cost a pixel for each depth. The fits miss the probe's RLE8 cases by
//! 1.9% or less, and CALV16's uncompressed 1-, 4- and 8-bit bits at six
//! sizes from 1x1 to 416x158 by 0.5% or less.
//!
//! Some calls end otherwise on WfW: SetDIBits of 16-bit bits failed on
//! desktops of 8 and 32 bits (`rgb16_set`), and of a top-down DIB on
//! all of them; SetDIBitsToDevice into a memory DC failed in 18 us
//! (`call_to_device`). rust-dos doesn't fail them (#4700), and they keep
//! Windows 98's time, as do conversions into DIB sections, which Windows
//! 3.1 doesn't have (`Model::convert_ns`). Uncompressed bits of up to 8
//! bits into a monochrome bitmap take WfW's time (`Model::mono_ns`), RLE
//! codes Windows 98's.
//!
//! SetDIBitsToDevice and StretchDIBits take the conversion's time of the
//! part they draw, the blit's (`gdi32::draw::take_blit_time`) and what
//! the probe measured beyond the two (`Model::drawing_ns`). StretchDIBits
//! into a bitmap, and one that scales a large source, also took a step
//! of 7.1 ms on the 486 in most runs, as large as the step resource
//! loads take (`win16::resource`); what decides it wasn't shown, and it
//! isn't charged (#4731). DrawDib's drawing, which goes through the same
//! StretchDIBits code (`gdi32::bitmap::stretch_dib`), keeps Windows 98's
//! time: WfW's DrawDib wasn't measured.
//!
//! Families between the two machines take the costs of the one whose
//! Windows 98 SE time for the same call is nearer, in the ratio of
//! their Windows 98 SE times (`instructions`).
//!
//! Konami's NFL Football converts each frame of its helmet animation, an
//! RLE8 picture of 416x158 with 256 colours, through a DC with its
//! palette realized, the case the probe timed at 63.9 ms for its own
//! picture of that size (#4236, #4700).
//!
//! [`Shim::Win31DibCosts`]: crate::win32::shims::Shim::Win31DibCosts

use crate::cpu::CpuModel;
use crate::win32::gdi32::bitmap::DibInfo;
use crate::win32::gdi32::upload::rle_work;

const BI_RGB: u32 = 0;
const BI_RLE8: u32 = 1;
const BI_RLE4: u32 = 2;

/// Windows for Workgroups 3.11's costs on one machine at one desktop
/// depth, in ns of that machine.
pub struct Model {
    /// The machine's instructions a ms (`gdi32::upload::take`).
    rate: f64,
    /// A colour of a DIB_RGB_COLORS table, and an entry of the palette
    /// compared with it (none on a desktop of more than 256 colours).
    color: f64,
    compare: f64,
    /// An entry of a DIB_PAL_COLORS table.
    pal_entry: f64,
    /// A conversion's own time, a line end, an encoded pixel, a run or
    /// delta, a literal pixel and a literal packet.
    call: f64,
    line: f64,
    pixel: f64,
    run: f64,
    literal: f64,
    packet: f64,
    /// What RLE4 codes take more than RLE8's: an encoded pixel, a run (a
    /// fit below zero, -0.1 ns, is 0).
    rle4: [f64; 2],
    /// A pixel of uncompressed bits of 1, 4, 8, 16, 24 and 32 bits;
    /// None where WfW refused them.
    rgb: [Option<f64>; 6],
    /// A line of uncompressed bits, in place of `line`: CALV16's six
    /// sizes of 1-, 4- and 8-bit bits, from 1x1 to 16x256 (`fit_wfw.py`'s
    /// `rgb line`, which also gives `rgb`'s first three). `rgb`'s last
    /// three, fitted at 416x158 with `line`, move by under 0.1% with it.
    rgb_line: f64,
    /// What each of `Draw`'s calls took beyond the conversion, the blit
    /// and, for StretchDIBits on 256 colours, the table's second match:
    /// a fixed cost, and one a pixel drawn of RLE codes and of
    /// uncompressed bits (`fit_wfw.py`'s `draw` lines of CALV16's logs),
    /// in `Draw`'s order. Below zero where WfW took less than rust-dos's
    /// blit and SetDIBits together: a call to the window converts
    /// straight to the screen, and doesn't pay both fixed costs.
    draw: [[f64; 3]; 3],
    /// A code of RLE codes passed over below the part a call draws to
    /// the window (`skip`).
    skip: f64,
    /// A StretchDIBits that scales to the window, in place of `draw`:
    /// fixed, a source pixel read for each line drawn, and a pixel drawn
    /// (`fit_wfw.py`'s `scale`).
    scale: [f64; 3],
    /// The same into a bitmap (`scale_bitmap`), from the same scalings
    /// but 104x40 to 416x160, the only one scaled 4 times and the only
    /// one the bitmap of 416x158 clips, which took far more than this
    /// gives; which of the two made it dear wasn't shown. It misses the
    /// other cases by 1.4 to 9.5% at 8 and 16 bits a pixel, and by up to
    /// 36% at 32 bits on both machines, where no such fit came closer
    /// (#4757).
    scale_bitmap: [f64; 3],
    /// Uncompressed bits into a monochrome bitmap: a call, a colour of
    /// the table, a line, and a pixel of 1, 4 and 8 bits (`mono`).
    mono: Mono,
}

/// [`Model::mono`]'s costs.
struct Mono {
    call: f64,
    color: f64,
    line: f64,
    pixel: [f64; 3],
    /// What CreateDIBitmap with CBM_INIT took beyond CreateDIBitmap
    /// without it and SetDIBits into the new bitmap: fixed, and a pixel
    /// (`mono_init_rgb1_*` against `mono_empty_rgb1_*` and
    /// `mono_set_rgb1_*` of `m-*-trio64-w16-8-wfw311.txt`). Only 1-bit
    /// bits on a desktop of 256 colours were timed; each depth of a
    /// machine takes them.
    init: [f64; 2],
}

/// The 486DX2-66 (13,569 instructions a ms, #4248) at 8 bits a pixel:
/// `486-trio64-w16-wfw311.txt`, `w31-486-trio64-w16-8-wfw311.txt`.
const I486_8: Model = Model {
    rate: 13_569.0,
    color: 2_737.5,
    compare: 1_315.8,
    pal_entry: 1_100.4,
    call: 56_219.9,
    line: 686.7,
    pixel: 275.2,
    run: 411.9,
    literal: 443.0,
    packet: 337.9,
    rle4: [75.7, 262.7],
    rgb: [Some(355.5), Some(388.5), Some(397.1), None, Some(15_900.2), Some(15_900.2)],
    rgb_line: 778.9,
    draw: [
        [-58_100.0, 108.4, 48.5],
        [295_800.0, 4.7, 3.4],
        [-50_600.0, 108.2, 46.7],
    ],
    skip: 293.0,
    scale: [193_700.0, 158.8, 302.4],
    scale_bitmap: [132_700.0, 146.4, 281.5],
    mono: Mono {
        call: 57_267.7,
        color: 1_755.8,
        line: 912.1,
        pixel: [57.6, 314.2, 322.4],
        init: [22_000.0, 305.0],
    },
};

/// The 486 at 16 bits a pixel: `486-trio64-w16-16-wfw311.txt`,
/// `w31-486-trio64-w16-16-wfw311.txt`.
const I486_16: Model = Model {
    rate: 13_569.0,
    color: 1_559.6,
    compare: 0.0,
    pal_entry: 3_016.9,
    call: 43_165.0,
    line: 761.6,
    pixel: 321.0,
    run: 473.0,
    literal: 542.5,
    packet: 336.9,
    rle4: [46.2, 256.7],
    rgb: [Some(414.5), Some(405.0), Some(426.4), Some(504.3), Some(825.4), Some(825.4)],
    rgb_line: 800.4,
    draw: [
        [-51_000.0, 35.6, -25.7],
        [284_300.0, 16.4, 14.7],
        [-35_300.0, 36.1, -28.1],
    ],
    skip: 292.0,
    scale: [106_800.0, 173.0, 191.4],
    scale_bitmap: [177_800.0, 429.3, 130.9],
    mono: Mono {
        call: 43_433.4,
        color: 594.8,
        line: 907.5,
        pixel: [57.7, 313.9, 321.9],
        init: [22_000.0, 305.0],
    },
};

/// The 486 at 32 bits a pixel: `486-trio64-w16-32-wfw311.txt`,
/// `w31-486-trio64-w16-32-wfw311.txt`.
const I486_32: Model = Model {
    rate: 13_569.0,
    color: 1_093.4,
    compare: 0.0,
    pal_entry: 2_352.5,
    call: 43_142.5,
    line: 761.3,
    pixel: 336.3,
    run: 503.4,
    literal: 588.0,
    packet: 339.6,
    rle4: [76.2, 288.7],
    rgb: [Some(471.3), Some(488.8), Some(488.9), None, Some(527.2), Some(527.2)],
    rgb_line: 773.3,
    draw: [
        [-50_700.0, 11.2, -50.2],
        [270_000.0, 25.0, 16.6],
        [-39_200.0, 11.4, -53.2],
    ],
    skip: 292.0,
    scale: [14_200.0, 195.7, 282.2],
    scale_bitmap: [5_063_500.0, 2_010.9, 463.2],
    mono: Mono {
        call: 43_513.4,
        color: 595.0,
        line: 908.0,
        pixel: [57.7, 314.0, 322.0],
        init: [22_000.0, 305.0],
    },
};

/// The Pentium II 350 (102,494 instructions a ms, #4248) at 8 bits a
/// pixel: `pii350-trio64-w16-8-wfw311.txt`,
/// `w31-pii350-trio64-w16-8-wfw311.txt`.
const PENTIUM_II_8: Model = Model {
    rate: 102_494.0,
    color: 225.8,
    compare: 67.5,
    pal_entry: 58.7,
    call: 4_761.9,
    line: 68.7,
    pixel: 22.9,
    run: 22.9,
    literal: 23.0,
    packet: 28.5,
    rle4: [0.1, 7.6],
    rgb: [Some(10.1), Some(14.3), Some(14.3), None, Some(1_017.2), Some(986.8)],
    rgb_line: 64.2,
    draw: [
        [-12_600.0, 76.6, 71.1],
        [18_000.0, 0.7, 0.8],
        [-11_600.0, 76.6, 70.7],
    ],
    skip: 26.4,
    scale: [20_900.0, 15.3, 88.9],
    scale_bitmap: [4_300.0, 13.1, 18.4],
    mono: Mono {
        call: 4_766.8,
        color: 136.6,
        line: 69.9,
        pixel: [3.3, 11.3, 12.3],
        init: [700.0, 7.8],
    },
};

/// The Pentium II at 16 bits a pixel: `pii350-trio64-w16-16-wfw311.txt`,
/// `w31-pii350-trio64-w16-16-wfw311.txt`.
const PENTIUM_II_16: Model = Model {
    rate: 102_494.0,
    color: 65.2,
    compare: 0.0,
    pal_entry: 128.8,
    call: 3_495.2,
    line: 76.6,
    pixel: 23.0,
    run: 20.0,
    literal: 21.5,
    packet: 31.6,
    rle4: [0.0, 5.8],
    rgb: [Some(14.7), Some(12.9), Some(14.2), Some(20.1), Some(28.7), Some(28.6)],
    rgb_line: 69.9,
    draw: [
        [-12_300.0, 30.0, 24.4],
        [16_600.0, 1.9, 1.6],
        [-10_300.0, 30.0, 23.9],
    ],
    skip: 26.7,
    scale: [37_100.0, 42.4, 28.2],
    scale_bitmap: [92_000.0, 19.7, 7.3],
    mono: Mono {
        call: 3_482.7,
        color: 37.0,
        line: 69.9,
        pixel: [3.3, 11.3, 12.4],
        init: [700.0, 7.8],
    },
};

/// The Pentium II at 32 bits a pixel: `pii350-trio64-w16-32-wfw311.txt`,
/// `w31-pii350-trio64-w16-32-wfw311.txt`.
const PENTIUM_II_32: Model = Model {
    rate: 102_494.0,
    color: 52.1,
    compare: 0.0,
    pal_entry: 93.6,
    call: 3_525.7,
    line: 62.2,
    pixel: 23.0,
    run: 22.9,
    literal: 20.1,
    packet: 31.5,
    rle4: [0.0, 2.6],
    rgb: [Some(9.4), Some(12.9), Some(14.4), None, Some(18.7), Some(18.7)],
    rgb_line: 62.0,
    draw: [
        [-12_200.0, 53.9, 48.6],
        [16_000.0, 3.3, 2.8],
        [-11_500.0, 54.0, 48.0],
    ],
    skip: 29.9,
    scale: [5_800.0, 21.6, 64.1],
    scale_bitmap: [431_700.0, 155.5, 28.2],
    mono: Mono {
        call: 3_485.6,
        color: 37.0,
        line: 70.1,
        pixel: [3.3, 11.3, 12.4],
        init: [700.0, 7.8],
    },
};

/// The machines measured: their family, and their models at 8, 16 and
/// 32 bits a pixel.
const MACHINES: [(CpuModel, [&Model; 3]); 2] = [
    (CpuModel::I486, [&I486_8, &I486_16, &I486_32]),
    (CpuModel::PentiumII, [&PENTIUM_II_8, &PENTIUM_II_16, &PENTIUM_II_32]),
];

/// The call that draws besides converting.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Draw {
    /// SetDIBitsToDevice to the screen or a window.
    ToWindow,
    /// StretchDIBits into a memory DC's bitmap.
    Stretch,
    /// StretchDIBits to the screen or a window.
    StretchWindow,
}

/// What a SetDIBitsToDevice or StretchDIBits draws of a DIB, for
/// [`Model::drawing_ns`].
#[derive(Clone, Copy, Debug)]
pub struct Drawing {
    pub draw: Draw,
    /// The scan lines, from the bottom, that the call's bits hold: a
    /// band's, or all of the DIB's.
    pub start: u32,
    pub lines: u32,
    /// The part of the DIB drawn: its columns, and its scan lines from
    /// `from`, counted from the bottom.
    pub cols: u32,
    pub from: u32,
    pub rows: u32,
    /// The rectangle drawn on, and the pixels of it drawn.
    pub width: u32,
    pub height: u32,
    pub pixels: u64,
    /// Whether a StretchDIBits's source and destination rectangles
    /// differ in size.
    pub scaled: bool,
}

impl Model {
    /// The ns the colour table of `info` takes to match to `palette`
    /// (the DC's palette's colours, as COLORREFs).
    pub fn table_ns(&self, info: &DibInfo, palette: &[u32]) -> f64 {
        if info.bpp > 8 {
            return 0.0;
        }
        if info.pal_indices.is_some() {
            return self.pal_entry * info.colors.len() as f64;
        }
        let compares: usize = if self.compare > 0.0 {
            info.colors
                .iter()
                .map(|c| {
                    palette
                        .iter()
                        .position(|p| p == c)
                        .map_or(palette.len(), |i| i + 1)
                })
                .sum()
        } else {
            0
        };
        self.color * info.colors.len() as f64 + self.compare * compares as f64
    }

    /// The ns converting the scan lines `start` to `start + lines` of
    /// the DIB `info` (its RLE `codes`) through a DC with `palette`
    /// takes into a bitmap of the display's format, or None where WfW
    /// didn't convert or the time doesn't follow the model: 16-bit bits
    /// where WfW refused them, and top-down DIBs, which WfW's SetDIBits
    /// refused in 15 us (`rgb8_set_topdown`), and 0x8000 lines or more,
    /// of which WfW took 93.6 ms for one RLE8 DIB of 158 lines on the 486
    /// (`scan_lines_ffff`). rust-dos doesn't refuse those calls (#4700),
    /// so they keep Windows 98's time. With `part`, the columns and rows
    /// that a SetDIBitsToDevice or StretchDIBits draws of uncompressed
    /// bits, only those are charged (`drawing_ns`). RLE codes are charged
    /// for the lines `start` to `start + lines` alone: SetDIBits of 79 or
    /// 8 lines from scan 0 or from past it took the same time
    /// (`rle8_set_79+79`, `rle4_set_150+8`).
    pub fn convert_ns(
        &self,
        info: &DibInfo,
        codes: &[u8],
        start: u32,
        lines: u32,
        palette: &[u32],
        part: Option<(u32, u32)>,
    ) -> Option<f64> {
        if info.top_down() || lines >= 0x8000 {
            return None;
        }
        let body = match (info.compression, info.bpp) {
            (BI_RLE8 | BI_RLE4, _) => {
                let four = info.compression == BI_RLE4;
                let w = rle_work(codes, four, start.into(), lines.into());
                let rle4 = if four {
                    self.rle4[0] * w.pixels as f64 + self.rle4[1] * w.runs as f64
                } else {
                    0.0
                };
                self.call
                    + self.line * w.lines as f64
                    + self.pixel * w.pixels as f64
                    + self.run * w.runs as f64
                    + self.literal * w.literal as f64
                    + self.packet * w.packets as f64
                    + rle4
            }
            // Windows 3.1 has no BI_BITFIELDS: what it would cost is
            // unknown.
            (BI_RGB, bpp @ (1 | 4 | 8 | 16 | 24 | 32)) => {
                let slot = [1, 4, 8, 16, 24, 32].iter().position(|&b| b == bpp)?;
                let rate = self.rgb[slot]?;
                let (cols, rows) = part.unwrap_or((info.width.max(0) as u32, lines));
                let pixels = f64::from(cols) * f64::from(rows);
                self.call + self.rgb_line * f64::from(rows) + rate * pixels
            }
            _ => return None,
        };
        Some(body + self.table_ns(info, palette))
    }

    /// The ns a SetDIBitsToDevice or StretchDIBits `d` of the DIB `info`
    /// (its RLE `codes`) through a DC with `palette` takes beyond
    /// rust-dos's blit, or None where the conversion's time doesn't
    /// follow the model (`convert_ns`). CALV16 and CALU16 showed:
    ///
    /// - One to the window converts only the part drawn: of uncompressed
    ///   bits its columns and rows, a band's or the whole DIB's alike
    ///   (`rgb4_part_to_window_*`: 0.63 ms for 16x16 of 16x16, 16x256,
    ///   a band of 16x256 and 128x128 on the 486), and of RLE codes the
    ///   whole lines of the part, after passing over the codes below it
    ///   in the call's bits (`skip`, `rle8_part_to_window_*_at_*`). That
    ///   gives the 486 at 8 bits within 4% for RLE8; a 16x16 part took
    ///   up to 21% less at 32 bits and 20% more on the Pentium II at 16,
    ///   which a cost for the columns drawn may explain (#4757). The
    ///   probe's codes are encoded runs alike on every line, so what a
    ///   literal packet or a delta below the part takes wasn't shown.
    /// - StretchDIBits into a bitmap converts the whole DIB whatever part
    ///   it draws (`rgb4_part_stretch_16x16_of_128x128` took the whole
    ///   128x128's time).
    /// - On a desktop of 256 colours StretchDIBits matches the colour
    ///   table a second time, through the same palette
    ///   (`*_pal_*_stretch*`, `*_part_stretch_window_*`), and
    ///   SetDIBitsToDevice once. On one of 16 or 32 bits StretchDIBits to
    ///   the window took SetDIBitsToDevice's time.
    /// - Each call then takes a cost a pixel drawn, of RLE codes and of
    ///   uncompressed bits (`draw`), or where StretchDIBits scales,
    ///   `scale`'s.
    ///
    /// The step that StretchDIBits into a bitmap, and one that scales a
    /// large source, took in most runs (7.1 ms on the 486, 0.6 ms on the
    /// Pentium II) isn't charged: what decides it wasn't shown (#4731).
    pub fn drawing_ns(
        &self,
        info: &DibInfo,
        codes: &[u8],
        d: &Drawing,
        palette: &[u32],
    ) -> Option<f64> {
        let rle = matches!(info.compression, BI_RLE8 | BI_RLE4);
        let convert = if d.draw == Draw::Stretch {
            self.convert_ns(info, codes, d.start, d.lines, palette, None)?
        } else if rle {
            let four = info.compression == BI_RLE4;
            let below = d.from.saturating_sub(d.start);
            let w = rle_work(codes, four, d.start.into(), below.into());
            let passed = w.runs + w.lines + w.packets;
            self.convert_ns(info, codes, d.from, d.rows, palette, None)?
                + self.skip * passed as f64
        } else {
            let part = Some((d.cols, d.rows));
            self.convert_ns(info, codes, d.start, d.lines, palette, part)?
        };
        // Only a desktop of 256 colours compares with a palette.
        let again = match d.draw {
            Draw::Stretch | Draw::StretchWindow if self.compare > 0.0 => {
                self.table_ns(info, palette)
            }
            _ => 0.0,
        };
        let scale = match d.draw {
            Draw::Stretch => Some(self.scale_bitmap),
            Draw::StretchWindow => Some(self.scale),
            Draw::ToWindow => None,
        };
        let draw = if let (true, Some([fixed, read, pixel])) = (d.scaled, scale) {
            fixed + read * f64::from(d.height) * f64::from(d.cols) + pixel * d.pixels as f64
        } else {
            let [fixed, rle_px, rgb_px] = self.draw[d.draw as usize];
            fixed + if rle { rle_px } else { rgb_px } * d.pixels as f64
        };
        Some((convert + again + draw).max(0.0))
    }

    /// The ns SetDIBits of `lines` scan lines of the DIB `info` into a
    /// monochrome bitmap takes, or None where WfW's time wasn't measured
    /// or doesn't follow the model, which keeps Windows 98's: RLE codes,
    /// which took the uncompressed bits' time, their decoding and in some
    /// runs the step (#4731), bits of more than 8 bits, DIB_PAL_COLORS
    /// and top-down DIBs. CALV16 and CALU16 timed 1-, 4- and 8-bit bits
    /// at six sizes, their tables of 2, 16 and 256 colours.
    pub fn mono_ns(&self, info: &DibInfo, lines: u32) -> Option<f64> {
        if info.compression != BI_RGB
            || info.pal_indices.is_some()
            || info.top_down()
            || lines >= 0x8000
        {
            return None;
        }
        let slot = [1, 4, 8].iter().position(|&b| b == info.bpp)?;
        let m = &self.mono;
        let pixels = f64::from(info.width.max(0) as u32) * f64::from(lines);
        Some(
            m.call
                + m.color * info.colors.len() as f64
                + m.line * f64::from(lines)
                + m.pixel[slot] * pixels,
        )
    }

    /// What CreateDIBitmap with CBM_INIT of `info`'s uncompressed bits
    /// into a monochrome bitmap of `pixels` takes beyond its SetDIBits
    /// (`mono_ns`), or None where `mono_ns` gives none.
    pub fn mono_init_ns(&self, info: &DibInfo, lines: u32, pixels: u64) -> Option<f64> {
        self.mono_ns(info, lines)?;
        let [fixed, pixel] = self.mono.init;
        Some(fixed + pixel * pixels as f64)
    }
}

/// The instructions the time `wfw_ns` gives on a measured machine come
/// to on `model` with the display at `depth` bits a pixel, or None
/// where `wfw_ns` gives none or the depth wasn't measured (only 8, 15
/// or 16, and 24 or 32 were). The 386 takes the 486's instructions, as
/// it does Windows 98's. Another family takes the instructions of the
/// machine whose Windows 98 SE time for the call (`ninety_eight` of a
/// family) is nearer its own, in the ratio of the two.
pub fn instructions(
    model: CpuModel,
    depth: u32,
    wfw_ns: impl Fn(&Model) -> Option<f64>,
    ninety_eight: impl Fn(CpuModel) -> f64,
) -> Option<f64> {
    let at = match depth {
        8 => 0,
        15 | 16 => 1,
        24 | 32 => 2,
        _ => return None,
    };
    let of = |m: &Model| wfw_ns(m).map(|ns| ns * m.rate / 1_000_000.0);
    let own = if model == CpuModel::I386 {
        CpuModel::I486
    } else {
        model
    };
    if let Some((_, models)) = MACHINES.iter().find(|(m, _)| *m == own) {
        return of(models[at]);
    }
    let mine = ninety_eight(model);
    let (anchor, models) = MACHINES.iter().min_by(|a, b| {
        let far = |m: CpuModel| (ninety_eight(m) / mine).ln().abs();
        far(a.0).total_cmp(&far(b.0))
    })?;
    let base = ninety_eight(*anchor);
    let ratio = if base > 0.0 && mine > 0.0 {
        mine / base
    } else {
        1.0
    };
    of(models[at]).map(|ins| ins * ratio)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::win32::gdi32::static_colors;

    /// The probe's colour table (cal.c's `make_table`): black, white and
    /// a ramp that has none of the default palette's colours.
    fn table(n: usize) -> Vec<u32> {
        (0..n)
            .map(|i| match i {
                0 => 0,
                1 => 0xFF_FFFF,
                _ => {
                    let i = i as u32;
                    i | ((i ^ 0x31) << 8) | ((255 - i) << 16)
                }
            })
            .collect()
    }

    fn info(width: i32, height: i32, bpp: u32, compression: u32, colors: Vec<u32>) -> DibInfo {
        DibInfo {
            width,
            height,
            bpp,
            compression,
            table_len: colors.len() as u32,
            colors,
            masks: [0; 3],
            header_size: 40,
            image_size: 0,
            core: false,
            pal_indices: None,
        }
    }

    /// The probe's RLE8 codes: `runs` encoded runs a row of `width`
    /// pixels, `height` rows.
    fn rle8(width: u32, height: u32, runs: u32) -> Vec<u8> {
        let mut out = Vec::new();
        for row in 0..height {
            for part in 0..runs {
                let len = width / runs + u32::from(part < width % runs);
                out.extend([len as u8, (row + part * 7) as u8]);
            }
            out.extend([0, 0]);
        }
        out.extend([0, 1]);
        out
    }

    fn close(got: f64, measured_ms: f64) {
        let err = got / (measured_ms * 1e6) - 1.0;
        assert!(
            err.abs() < 0.01,
            "{:.3} ms against {measured_ms}",
            got / 1e6
        );
    }

    /// The probe's cases on Windows for Workgroups 3.11's 486 at 8 bits a
    /// pixel: a 256-colour table through the default palette at 1x1 and
    /// 416x158, through a palette of the table's colours and of none of
    /// them, and as DIB_PAL_COLORS (`486-trio64-w16-wfw311.txt`).
    #[test]
    fn the_probes_cases_take_windows_3_1s_time() {
        let m = &I486_8;
        let default = static_colors().to_vec();
        let tiny = info(1, 1, 8, BI_RLE8, table(256));
        close(
            m.convert_ns(&tiny, &rle8(1, 1, 1), 0, 1, &default, None).unwrap(),
            7.47,
        );
        let two = info(1, 1, 8, BI_RLE8, table(2));
        close(
            m.convert_ns(&two, &rle8(1, 1, 1), 0, 1, &default, None).unwrap(),
            0.0908,
        );
        let codes = rle8(416, 158, 28);
        let frame = info(416, 158, 8, BI_RLE8, table(256));
        close(m.convert_ns(&frame, &codes, 0, 158, &default, None).unwrap(), 27.5);
        let same = table(256);
        close(m.convert_ns(&frame, &codes, 0, 158, &same, None).unwrap(), 63.875);
        let other: Vec<u32> = (0..256u32)
            .map(|i| (255 - i) | (((i * 3) & 0xFF) << 8) | ((i ^ 0x5A) << 16))
            .collect();
        close(m.convert_ns(&frame, &codes, 0, 158, &other, None).unwrap(), 107.25);
        let mut pal = frame.clone();
        pal.pal_indices = Some((0..256).collect());
        close(m.convert_ns(&pal, &codes, 0, 158, &same, None).unwrap(), 20.357);
        let rgb8 = info(416, 158, 8, 0, table(256));
        close(m.convert_ns(&rgb8, &[], 0, 158, &default, None).unwrap(), 33.75);
        let rgb24 = info(416, 158, 24, 0, Vec::new());
        close(m.convert_ns(&rgb24, &[], 0, 158, &default, None).unwrap(), 1045.5);
        let rgb16 = info(416, 158, 16, 0, Vec::new());
        assert_eq!(m.convert_ns(&rgb16, &[], 0, 158, &default, None), None);
    }

    /// On a desktop of 16 bits a pixel the palette in the DC makes no
    /// difference, and 16-bit bits convert: 23.75 ms for the RLE8 frame
    /// through any palette, 33.31 ms for 16-bit bits
    /// (`486-trio64-w16-16-wfw311.txt`). On the Pentium II at 8 bits the
    /// frame took 2.03 ms (`pii350-trio64-w16-8-wfw311.txt`).
    #[test]
    fn other_depths_and_machines_take_their_own_time() {
        let default = static_colors().to_vec();
        let codes = rle8(416, 158, 28);
        let frame = info(416, 158, 8, BI_RLE8, table(256));
        let m = &I486_16;
        close(m.convert_ns(&frame, &codes, 0, 158, &default, None).unwrap(), 23.75);
        close(m.convert_ns(&frame, &codes, 0, 158, &table(256), None).unwrap(), 23.75);
        let rgb16 = info(416, 158, 16, 0, Vec::new());
        close(m.convert_ns(&rgb16, &[], 0, 158, &default, None).unwrap(), 33.31);
        let p = &PENTIUM_II_8;
        close(p.convert_ns(&frame, &codes, 0, 158, &default, None).unwrap(), 2.028);
    }

    /// The 416x158 RLE8 frame through the default palette on the models
    /// the other tests leave out: the 486 at 32 bits a pixel and the
    /// Pentium II at 16 and 32 (`table_256` of their logs).
    #[test]
    fn the_other_models_take_their_logs_time() {
        let default = static_colors().to_vec();
        let codes = rle8(416, 158, 28);
        let frame = info(416, 158, 8, BI_RLE8, table(256));
        for (m, ms) in [
            (&I486_32, 24.792),
            (&PENTIUM_II_16, 1.6396),
            (&PENTIUM_II_32, 1.6364),
        ] {
            close(m.convert_ns(&frame, &codes, 0, 158, &default, None).unwrap(), ms);
        }
    }

    /// rust-dos's blit on the 486 at 8 bits a pixel (`draw.rs`'s I486
    /// costs, written out here): to the screen, stretched to it, and into
    /// a bitmap, of `w` x `h` pixels.
    fn blit(target: &str, w: u64, h: u64) -> f64 {
        let px = (w * h) as f64;
        match target {
            "screen" => 49_800.0 + px * 42.57 + h as f64 * 245.0,
            "stretched" => 49_800.0 + px * (42.57 + 27.2) + h as f64 * 245.0,
            _ => 43_300.0 + px * 11.54 + h as f64 * 318.0,
        }
    }

    /// `d` drawing all of a `w` x `h` DIB at 1:1.
    fn whole(draw: Draw, w: u32, h: u32) -> Drawing {
        Drawing {
            draw,
            start: 0,
            lines: h,
            cols: w,
            from: 0,
            rows: h,
            width: w,
            height: h,
            pixels: u64::from(w) * u64::from(h),
            scaled: false,
        }
    }

    /// The probe's RLE4 codes: `runs` encoded runs a row of two
    /// alternating colours.
    fn rle4(width: u32, height: u32, runs: u32) -> Vec<u8> {
        let mut out = Vec::new();
        for row in 0..height {
            for part in 0..runs {
                let len = width / runs + u32::from(part < width % runs);
                let hi = (row + part) & 15;
                let lo = (row + part + 3) & 15;
                out.extend([len as u8, (hi << 4 | lo) as u8]);
            }
            out.extend([0, 0]);
        }
        out.extend([0, 1]);
        out
    }

    /// `got` ns is within `by` of `measured_ms`, or 2 us of it, the
    /// probe's log's resolution at 1x1.
    fn within(got: f64, measured_ms: f64, by: f64, what: &str) {
        let off = (got - measured_ms * 1e6).abs();
        assert!(
            off < by * measured_ms * 1e6 || off < 2_000.0,
            "{what}: {:.3} ms against {measured_ms}",
            got / 1e6
        );
    }

    /// SetDIBits of uncompressed 1-, 4- and 8-bit bits at six sizes on
    /// the 486 at 8 bits a pixel (`rgb*_set_*` of
    /// `v-486-trio64-w16-8-wfw311.txt`). With the RLE codes' cost a line
    /// in place of `rgb_line` 16x256 took 1.4% more than the model gave.
    #[test]
    fn uncompressed_bits_take_their_time_at_each_size() {
        let m = &I486_8;
        let default = static_colors().to_vec();
        let measured = [
            (1, [0.091, 0.193, 6.711, 23.542, 1.747, 6.012]),
            (4, [0.496, 0.607, 7.735, 26.200, 2.277, 6.972]),
            (8, [7.471, 7.588, 14.861, 33.688, 9.286, 14.083]),
        ];
        let sizes = [(1, 1), (16, 16), (192, 96), (416, 158), (16, 256), (128, 128)];
        for (bpp, ms) in measured {
            for ((w, h), ms) in sizes.into_iter().zip(ms) {
                let dib = info(w, h, bpp, BI_RGB, table(1 << bpp));
                let ns = m.convert_ns(&dib, &[], 0, h as u32, &default, None).unwrap();
                within(ns, ms, 0.01, &format!("{bpp} bits at {w}x{h}"));
            }
        }
    }

    /// SetDIBitsToDevice to the window converts only the part drawn: a
    /// 16x16 part of a 16x256 4-bit DIB took 0.63 ms, as the 16x16 DIB
    /// whole did, where the 16x256 DIB whole took 2.70 ms
    /// (`rgb4_part_to_window_*` of `v-486-trio64-w16-8-wfw311.txt`). Of
    /// RLE8 codes of 416x158 it converts the lines of the part, after
    /// passing over the codes below them: 9.23, 9.77 and 10.44 ms for 16x16
    /// at scan 0, 64 and 142, 11.06 ms for 416x16 at 64
    /// (`rle8_part_to_window_*` of `u-486-trio64-w16-8-wfw311.txt`),
    /// against 37.5 ms for the whole picture. The model converts the
    /// part's whole lines, which a narrow part took 3% less than.
    #[test]
    fn drawing_to_the_window_converts_only_the_part() {
        let m = &I486_8;
        let default = static_colors().to_vec();
        let sheet = info(16, 256, 4, BI_RGB, table(16));
        let mut d = whole(Draw::ToWindow, 16, 256);
        d.cols = 16;
        d.rows = 16;
        d.from = 128;
        d.width = 16;
        d.height = 16;
        d.pixels = 256;
        let ns = m.drawing_ns(&sheet, &[], &d, &default).unwrap() + blit("screen", 16, 16);
        within(ns, 0.626, 0.02, "16x16 of 16x256");
        let ns = m.drawing_ns(&sheet, &[], &whole(Draw::ToWindow, 16, 256), &default).unwrap()
            + blit("screen", 16, 256);
        within(ns, 2.697, 0.02, "16x256 whole");

        let codes = rle8(416, 158, 28);
        let frame = info(416, 158, 8, BI_RLE8, table(256));
        for (from, cols, ms, by) in [
            (0, 16, 9.232, 0.04),
            (64, 16, 9.769, 0.04),
            (142, 16, 10.438, 0.04),
            (64, 416, 11.062, 0.01),
        ] {
            let d = Drawing {
                cols,
                from,
                rows: 16,
                width: cols,
                height: 16,
                pixels: u64::from(cols) * 16,
                ..whole(Draw::ToWindow, 416, 158)
            };
            let ns = m.drawing_ns(&frame, &codes, &d, &default).unwrap()
                + blit("screen", cols.into(), 16);
            within(ns, ms, by, &format!("{cols}x16 at {from}"));
        }
    }

    /// StretchDIBits into a bitmap converts the whole DIB whatever part it
    /// draws: 16x16 of a 128x128 4-bit DIB took 14.83 ms, the whole one
    /// 15.08 (`rgb4_part_stretch_*_128x128`), both with the 7.1 ms step
    /// the model leaves out (#4731).
    #[test]
    fn stretch_dibits_into_a_bitmap_converts_the_whole_dib() {
        let m = &I486_8;
        let default = static_colors().to_vec();
        let sheet = info(128, 128, 4, BI_RGB, table(16));
        let d = Drawing {
            cols: 16,
            from: 64,
            rows: 16,
            width: 16,
            height: 16,
            pixels: 256,
            ..whole(Draw::Stretch, 128, 128)
        };
        let ns = m.drawing_ns(&sheet, &[], &d, &default).unwrap() + blit("memory", 16, 16);
        within(ns, 14.833 - 7.085, 0.03, "16x16 of 128x128");
    }

    /// On a desktop of 256 colours StretchDIBits matches the table a
    /// second time through the DC's palette: RLE8 codes of 416x158 to the
    /// window took 117.75 ms through a palette of the table's colours and
    /// 204.5 through another, where SetDIBits took 64.0 and 107.1
    /// (`rle8_pal_*` of `v-486-trio64-w16-8-wfw311.txt`). On one of 16
    /// bits StretchDIBits to the window took SetDIBitsToDevice's time,
    /// 9.55 ms for 8-bit bits of 192x96 (`rgb8_*_192x96` of
    /// `v-486-trio64-w16-16-wfw311.txt`).
    #[test]
    fn stretch_dibits_matches_the_table_twice_on_256_colours() {
        let m = &I486_8;
        let codes = rle8(416, 158, 28);
        let frame = info(416, 158, 8, BI_RLE8, table(256));
        let other: Vec<u32> = (0..256u32)
            .map(|i| (255 - i) | (((i * 3) & 0xFF) << 8) | ((i ^ 0x5A) << 16))
            .collect();
        let d = whole(Draw::StretchWindow, 416, 158);
        for (palette, ms) in [(table(256), 117.75), (other, 204.5)] {
            let ns = m.drawing_ns(&frame, &codes, &d, &palette).unwrap()
                + blit("screen", 416, 158);
            within(ns, ms, 0.02, "through a palette");
        }
        let deep = &I486_16;
        let bits = info(192, 96, 8, BI_RGB, table(256));
        let default = static_colors().to_vec();
        let stretch = deep.drawing_ns(&bits, &[], &whole(Draw::StretchWindow, 192, 96), &default);
        let to = deep.drawing_ns(&bits, &[], &whole(Draw::ToWindow, 192, 96), &default);
        assert!((stretch.unwrap() / to.unwrap() - 1.0).abs() < 0.01);
    }

    /// Each drawing call's cost a pixel goes by what it draws: to the
    /// window 8-bit bits of 416x158 took 39.75 ms and RLE4 codes 36.63
    /// (`rgb8_to_window_416x158`, `rle4_to_window_416x158` of
    /// `v-486-trio64-w16-8-wfw311.txt`), 6.06 and 9.93 ms more than their
    /// SetDIBits; StretchDIBits to the window of the same 47.08 and 37.13.
    #[test]
    fn drawing_costs_go_by_what_is_drawn() {
        let m = &I486_8;
        let default = static_colors().to_vec();
        let bits = info(416, 158, 8, BI_RGB, table(256));
        let codes = rle4(416, 158, 28);
        let four = info(416, 158, 4, BI_RLE4, table(16));
        for (draw, dib, codes, target, ms) in [
            (Draw::ToWindow, &bits, &[][..], "screen", 39.75),
            (Draw::ToWindow, &four, &codes[..], "screen", 36.625),
            (Draw::StretchWindow, &bits, &[][..], "screen", 47.083),
            (Draw::StretchWindow, &four, &codes[..], "screen", 37.125),
        ] {
            let d = whole(draw, 416, 158);
            let ns = m.drawing_ns(dib, codes, &d, &default).unwrap() + blit(target, 416, 158);
            within(ns, ms, 0.01, &format!("{draw:?} of {} bits", dib.bpp));
        }
    }

    /// StretchDIBits that scales takes a cost a source pixel read for each
    /// line drawn and one a pixel drawn: 8-bit bits of 96x48 to 192x96 took
    /// 25.3 ms to the window and 23.6 ms into a bitmap, 104x40 to 416x160
    /// 44.0 ms to the window (`rgb8_scale_*` of
    /// `u-486-trio64-w16-8-wfw311.txt`).
    #[test]
    fn stretch_dibits_that_scales_takes_its_own_time() {
        let m = &I486_8;
        let default = static_colors().to_vec();
        for (draw, target, sw, sh, dw, dh, ms) in [
            (Draw::StretchWindow, "stretched", 96, 48, 192, 96, 25.3),
            (Draw::StretchWindow, "stretched", 104, 40, 416, 160, 44.0),
            (Draw::Stretch, "memory", 96, 48, 192, 96, 23.625),
        ] {
            let bits = info(sw, sh, 8, BI_RGB, table(256));
            let d = Drawing {
                width: dw,
                height: dh,
                pixels: u64::from(dw) * u64::from(dh),
                scaled: true,
                ..whole(draw, sw as u32, sh as u32)
            };
            let ns = m.drawing_ns(&bits, &[], &d, &default).unwrap()
                + blit(target, dw.into(), dh.into());
            within(ns, ms, 0.02, &format!("{sw}x{sh} to {dw}x{dh}, {draw:?}"));
        }
    }

    /// SetDIBits into a monochrome bitmap: 1-bit bits of 2 colours took
    /// 0.06, 1.21 and 3.98 ms at 1x1, 192x96 and 416x158 on the 486, 8-bit
    /// bits 0.51, 6.56 and 21.96 (`mono_rgb*` of
    /// `v-486-trio64-w16-8-wfw311.txt`), where Windows 98 SE took 0.62 ms
    /// for the 2-colour 416x158 and 24.7 for the 8-bit. RLE codes keep
    /// Windows 98's time, with CreateDIBitmap's CBM_INIT too.
    #[test]
    fn monochrome_targets_take_wfw_s_time() {
        let m = &I486_8;
        for (bpp, colors, ms) in [(1, 2, [0.062, 1.209, 3.977]), (8, 256, [0.509, 6.562, 21.958])] {
            for ((w, h), ms) in [(1, 1), (192, 96), (416, 158)].into_iter().zip(ms) {
                let dib = info(w, h, bpp, BI_RGB, table(colors));
                let ns = m.mono_ns(&dib, h as u32).unwrap();
                within(ns, ms, 0.03, &format!("{bpp} bits at {w}x{h}"));
            }
        }
        let rle = info(416, 158, 8, BI_RLE8, table(256));
        assert_eq!(m.mono_ns(&rle, 158), None);
        // CreateDIBitmap with CBM_INIT took 20.05 ms more than without it
        // and SetDIBits together at 416x158 (`mono_init_rgb1_416x158` of
        // `m-486-trio64-w16-8-wfw311.txt`), 5.60 ms at 192x96.
        for (w, h, ms) in [(192, 96, 5.596), (416, 158, 20.054)] {
            let dib = info(w, h, 1, BI_RGB, table(2));
            let ns = m.mono_init_ns(&dib, h as u32, (w * h) as u64).unwrap();
            within(ns, ms, 0.02, &format!("CBM_INIT at {w}x{h}"));
        }
        assert_eq!(m.mono_init_ns(&rle, 158, 416 * 158), None);
    }

    /// What WfW refused or did otherwise keeps Windows 98's time: a
    /// top-down DIB (`rgb8_set_topdown`), 0xFFFF lines
    /// (`scan_lines_ffff`) and BI_BITFIELDS, which Windows 3.1 lacks.
    #[test]
    fn what_wfw_refused_is_not_charged_its_conversion() {
        let m = &I486_8;
        let default = static_colors().to_vec();
        let top_down = info(416, -158, 8, 0, table(256));
        assert_eq!(m.convert_ns(&top_down, &[], 0, 158, &default, None), None);
        let codes = rle8(416, 158, 28);
        let rle = info(416, 158, 8, BI_RLE8, table(256));
        assert_eq!(m.convert_ns(&rle, &codes, 0, 0xFFFF, &default, None), None);
        assert!(m.convert_ns(&rle, &codes, 0, 159, &default, None).is_some());
        let fields = info(416, 158, 32, 3, Vec::new());
        assert_eq!(m.convert_ns(&fields, &[], 0, 158, &default, None), None);
    }

    /// The 486 and the Pentium II take their own machine's instructions,
    /// the 386 the 486's; a Pentium those of the machine whose Windows 98
    /// time is nearer its own, in the ratio of the two. A depth that
    /// wasn't measured takes none.
    #[test]
    fn each_family_takes_the_nearer_machines_time() {
        let ns = |m: &Model| Some(m.call);
        let ninety_eight = |m: CpuModel| match m {
            CpuModel::I386 | CpuModel::I486 => 1000.0,
            CpuModel::Pentium => 400.0,
            _ => 100.0,
        };
        let i486 = I486_8.call * I486_8.rate / 1e6;
        let p2 = PENTIUM_II_8.call * PENTIUM_II_8.rate / 1e6;
        let at = |m, depth| instructions(m, depth, ns, ninety_eight).unwrap();
        assert!((at(CpuModel::I486, 8) - i486).abs() < 1e-6);
        assert!((at(CpuModel::I386, 8) - i486).abs() < 1e-6);
        assert!((at(CpuModel::PentiumII, 8) - p2).abs() < 1e-6);
        // 400 is nearer 1000 than 100 by ratio: the 486's, times 0.4.
        assert!((at(CpuModel::Pentium, 8) - i486 * 0.4).abs() < 1e-6);
        // 150 is nearer 100: the Pentium II's, times 1.5.
        let near = |m: CpuModel| if m == CpuModel::PentiumPro { 150.0 } else { ninety_eight(m) };
        let pro = instructions(CpuModel::PentiumPro, 8, ns, near).unwrap();
        assert!((pro - p2 * 1.5).abs() < 1e-6);
        let deep = I486_32.call * I486_32.rate / 1e6;
        assert!((at(CpuModel::I486, 24) - deep).abs() < 1e-6);
        assert_eq!(instructions(CpuModel::I486, 4, ns, ninety_eight), None);
    }
}
