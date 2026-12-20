//! [`Shim::Win31DibCosts`]: the time Windows for Workgroups 3.11 with
//! S3's Windows 3.1 driver for the Trio64 takes to convert a DIB into a
//! bitmap of the display's format, for
//! SetDIBits, CreateDIBitmap with CBM_INIT, SetDIBitsToDevice and
//! StretchDIBits of a Win16 task.
//!
//! Measured with `CAL16.EXE`, `CALS16.EXE` and `CALW16.EXE` on two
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
//! 1.9% or less.
//!
//! Some calls end otherwise on WfW: SetDIBits of 16-bit bits failed on
//! desktops of 8 and 32 bits (`rgb16_set`), and of a top-down DIB on
//! all of them; SetDIBitsToDevice into a memory DC failed in 18 us
//! (`call_to_device`). rust-dos doesn't fail them (#4700), and they keep
//! Windows 98's time, as do conversions into monochrome bitmaps and DIB
//! sections, the second of which Windows 3.1 doesn't have
//! (`Model::convert_ns`).
//!
//! SetDIBitsToDevice and StretchDIBits take the conversion's time, the
//! blit's (`gdi32::draw::take_blit_time`) and what the probe measured
//! beyond the two at 192x96 and 416x158, as a fixed cost and one a pixel
//! drawn (`Draw`). StretchDIBits also took a fixed 5 to 7.4 ms on the
//! 486, as large as the step resource loads take (`win16::resource`),
//! which the probe's loop paid on each call; what it is wasn't shown,
//! and it isn't charged (#4731). DrawDib's drawing, which goes
//! through the same StretchDIBits code (`gdi32::bitmap::stretch_dib`),
//! keeps Windows 98's time: WfW's DrawDib wasn't measured.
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
    /// What each of `Draw`'s calls took more than the conversion and the
    /// blit: fixed, and a pixel drawn, from two sizes (`fit_wfw.py`'s
    /// `draw` lines). The fixed costs are 0: those that came out below
    /// zero did by 0.1 ms or less, and StretchDIBits's 5 to 7.4 ms on the
    /// 486 (0.2 to 0.6 ms on the Pentium II) are as large as the step of
    /// resource loads; what they are wasn't shown (#4731).
    to_window: [f64; 2],
    stretch: [f64; 2],
    stretch_window: [f64; 2],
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
    rgb: [Some(355.8), Some(390.2), Some(398.2), None, Some(15_900.2), Some(15_900.2)],
    to_window: [0.0, 111.1],
    stretch: [0.0, 155.4],
    stretch_window: [0.0, 108.6],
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
    rgb: [Some(414.3), Some(404.9), Some(427.3), Some(504.3), Some(825.4), Some(825.4)],
    to_window: [0.0, 36.7],
    stretch: [0.0, 18.8],
    stretch_window: [0.0, 37.2],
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
    rgb: [Some(472.2), Some(488.9), Some(488.7), None, Some(527.2), Some(527.2)],
    to_window: [0.0, 13.4],
    stretch: [0.0, 34.4],
    stretch_window: [0.0, 13.0],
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
    rgb: [Some(10.0), Some(14.3), Some(14.3), None, Some(1_017.2), Some(986.8)],
    to_window: [0.0, 76.3],
    stretch: [0.0, 13.2],
    stretch_window: [0.0, 76.3],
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
    rgb: [Some(14.7), Some(12.9), Some(14.3), Some(20.1), Some(28.7), Some(28.6)],
    to_window: [0.0, 30.0],
    stretch: [0.0, 2.3],
    stretch_window: [0.0, 29.9],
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
    to_window: [0.0, 54.0],
    stretch: [0.0, 3.9],
    stretch_window: [0.0, 54.0],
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
    /// bits, only those are charged: the probe drew whole pictures alone,
    /// and a program that draws tiles from a large sheet would otherwise
    /// pay for the whole sheet on each call. RLE codes are charged for
    /// the lines `start` to `start + lines` alone. The probe converted
    /// whole pictures from line 0, so neither was measured (#4741).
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
                self.call + self.line * f64::from(rows) + rate * pixels
            }
            _ => return None,
        };
        Some(body + self.table_ns(info, palette))
    }

    /// The ns `draw` takes more than the conversion and the blit, for
    /// `pixels` drawn.
    pub fn draw_ns(&self, draw: Draw, pixels: u64) -> f64 {
        let [fixed, pixel] = match draw {
            Draw::ToWindow => self.to_window,
            Draw::Stretch => self.stretch,
            Draw::StretchWindow => self.stretch_window,
        };
        fixed + pixel * pixels as f64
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

    /// A drawing call is the conversion, rust-dos's blit (`draw.rs`'s
    /// costs, written out here) and `draw_ns`: SetDIBitsToDevice of the
    /// frame to the window on the 486 at 8 bits took 37.56 ms
    /// (`to_window_416x158` of `w31-486-trio64-w16-8-wfw311.txt`), and
    /// StretchDIBits to the window on the Pentium II 8.63 ms
    /// (`w31-pii350-...`), of which the model leaves out the 0.39 ms heap
    /// step. Only the uncompressed part drawn is converted.
    #[test]
    fn drawing_calls_take_the_conversion_the_blit_and_the_rest() {
        let default = static_colors().to_vec();
        let codes = rle8(416, 158, 28);
        let frame = info(416, 158, 8, BI_RLE8, table(256));
        let px = 416 * 158;
        let blit = 49_800.0 + px as f64 * 42.57 + 158.0 * 245.0;
        let m = &I486_8;
        let ns = m.convert_ns(&frame, &codes, 0, 158, &default, None).unwrap()
            + blit
            + m.draw_ns(Draw::ToWindow, px);
        assert!((ns / 37.5625e6 - 1.0).abs() < 0.01, "{ns} ns");
        let p = &PENTIUM_II_8;
        let blit = 12_500.0 + px as f64 * 18.0;
        let ns = p.convert_ns(&frame, &codes, 0, 158, &default, None).unwrap()
            + blit
            + p.draw_ns(Draw::StretchWindow, px);
        assert!((ns / 8.6333e6 - 1.0).abs() < 0.05, "{ns} ns");
        assert_eq!(m.draw_ns(Draw::Stretch, 0), 0.0);
        // A 32x32 tile of uncompressed bits from a 416x158 sheet.
        let sheet = info(416, 158, 8, 0, table(256));
        let whole = m.convert_ns(&sheet, &[], 0, 158, &default, None).unwrap();
        let tile = m.convert_ns(&sheet, &[], 0, 158, &default, Some((32, 32))).unwrap();
        assert!(whole - tile > 20e6, "{whole} against {tile}");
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
