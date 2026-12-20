//! [`Shim::Win31DibCosts`]: the time Windows for Workgroups 3.11's GDI
//! takes to convert a DIB into a bitmap of the display's format, for
//! SetDIBits, CreateDIBitmap, SetDIBitsToDevice and StretchDIBits of a
//! Win16 task.
//!
//! Measured with `CAL16.EXE` on a 486DX2-66 with an S3 Trio64 and S3's
//! Windows 3.1 driver at 640x480 and 8 bits a pixel, in 86Box
//! (fixtures/probe-gdi-upload, `486-trio64-w16-wfw311.txt`, and its
//! README's "Windows for Workgroups 3.11"). Each colour of a DIB's table
//! (DIB_RGB_COLORS) is matched to the palette selected in the DC on every
//! call: 2.74 us a colour and 1.32 us for each entry of the palette it is
//! compared with, up to the one of its colour, or all of them where none
//! is. That one fit gives every case the probe timed within 0.5%: the
//! default palette's 20 entries (7.47 ms for a 256-colour table at 1x1),
//! a palette of the table's colours (63.9 ms at 416x158) and one of none
//! of them (107 ms). DIB_PAL_COLORS matches nothing: 1.10 us an entry.
//! RLE8 codes then take 56.2 us a call, 0.69 us a line end, 275 ns an
//! encoded pixel, 412 ns a run (or delta), 443 ns a literal pixel and 338
//! ns a literal packet; RLE4 codes 76 ns an encoded pixel and 263 ns a
//! run more (two cases). Uncompressed bits take the call's and the
//! lines' costs and 356, 390 and 398 ns a pixel of 1, 4 and 8 bits, and
//! 15.9 us a pixel of 24 and 32 bits, which Windows 3.1 matches to the
//! palette one by one. 16-bit bits failed there, so they keep Windows
//! 98's time, as do conversions into monochrome bitmaps and DIB sections
//! and those on a desktop of more colours, which weren't measured.
//!
//! CreateDIBitmap matches the table too, with or without CBM_INIT: 7.07
//! ms without bits, against the 7.41 ms the table's match takes in a
//! SetDIBits (CBM_INIT took 7.57 ms more than the SetDIBits of its bits).
//! SetDIBitsToDevice of RLE8 codes to the window took 37.5 ms, and
//! StretchDIBits at 1:1 43.5 ms into a bitmap and 44.9 ms to the window:
//! the conversion and the blit (`gdi32::draw::take_blit_time`, 2.89 ms
//! to the window, 0.85 ms into a bitmap) and 108 and 225 ns a pixel more.
//! Only that one size was timed.
//!
//! The costs are those nanoseconds of the 486, in its instructions
//! (13,569 a ms, `gdi32::upload::take`). Windows for Workgroups 3.11 ran
//! only on the 486: the 386 takes its costs, as it does Windows 98's,
//! and the other families take them in the ratio of their Windows 98 SE
//! costs for the same call to the 486's (`scaled`).
//!
//! Konami's NFL Football matches each frame of its helmet animation, an
//! RLE8 picture with 256 colours, through a DC with its palette
//! realized: some 57 ms a frame on Windows for Workgroups 3.11, where
//! Windows 98 SE took 7 (#4236, #4700).
//!
//! [`Shim::Win31DibCosts`]: crate::win32::shims::Shim::Win31DibCosts

use crate::cpu::CpuModel;
use crate::win32::gdi32::bitmap::DibInfo;
use crate::win32::gdi32::upload::rle_work;

const BI_RLE8: u32 = 1;
const BI_RLE4: u32 = 2;

/// The 486's instructions a ms (`gdi32::upload`'s rate for the family).
const RATE_486: f64 = 13_569.0;

/// A colour of a DIB_RGB_COLORS table, and an entry of the palette
/// compared with it, in ns.
const COLOR: f64 = 2_737.5;
const COMPARE: f64 = 1_315.8;
/// An entry of a DIB_PAL_COLORS table.
const PAL_ENTRY: f64 = 1_100.4;
/// A conversion's own time, a line end, an encoded pixel, a run or
/// delta, a literal pixel and a literal packet.
const CALL: f64 = 56_219.9;
const LINE: f64 = 686.7;
const PIXEL: f64 = 275.2;
const RUN: f64 = 411.9;
const LITERAL: f64 = 443.0;
const PACKET: f64 = 337.9;
/// What RLE4 codes take more than RLE8's: an encoded pixel, a run.
const RLE4_PIXEL: f64 = 75.7;
const RLE4_RUN: f64 = 262.7;
/// A pixel of uncompressed bits of 1, 4 and 8 bits, and of 24 or 32.
const RGB_PIXEL: [f64; 4] = [355.8, 390.2, 398.2, 15_900.2];
/// What SetDIBitsToDevice and StretchDIBits take more than the
/// conversion and the blit, a pixel drawn.
pub const TO_DEVICE_PIXEL: f64 = 108.4;
pub const STRETCH_PIXEL: f64 = 225.0;

/// The ns the colour table of `info` takes to match to `palette` (the
/// DC's palette's colours, as COLORREFs).
pub fn table_ns(info: &DibInfo, palette: &[u32]) -> f64 {
    if info.bpp > 8 {
        return 0.0;
    }
    if info.pal_indices.is_some() {
        return PAL_ENTRY * info.colors.len() as f64;
    }
    let compares: usize = info
        .colors
        .iter()
        .map(|c| {
            palette
                .iter()
                .position(|p| p == c)
                .map_or(palette.len(), |i| i + 1)
        })
        .sum();
    COLOR * info.colors.len() as f64 + COMPARE * compares as f64
}

/// The ns converting the scan lines `start` to `start + lines` of the
/// DIB `info` (its RLE `codes`) through a DC with `palette` takes into a
/// bitmap of the display's format, or None for bits whose time wasn't
/// measured (16 bits a pixel).
pub fn convert_ns(
    info: &DibInfo,
    codes: &[u8],
    start: u32,
    lines: u32,
    palette: &[u32],
) -> Option<f64> {
    let body = match (info.compression, info.bpp) {
        (BI_RLE8 | BI_RLE4, _) => {
            let four = info.compression == BI_RLE4;
            let w = rle_work(codes, four, start.into(), lines.into());
            let rle4 = if four {
                RLE4_PIXEL * w.pixels as f64 + RLE4_RUN * w.runs as f64
            } else {
                0.0
            };
            CALL + LINE * w.lines as f64
                + PIXEL * w.pixels as f64
                + RUN * w.runs as f64
                + LITERAL * w.literal as f64
                + PACKET * w.packets as f64
                + rle4
        }
        (_, bpp @ (1 | 4 | 8 | 24 | 32)) => {
            let rate = RGB_PIXEL[match bpp {
                1 => 0,
                4 => 1,
                8 => 2,
                _ => 3,
            }];
            let pixels = info.width.max(0) as f64 * f64::from(lines);
            CALL + LINE * f64::from(lines) + rate * pixels
        }
        _ => return None,
    };
    Some(body + table_ns(info, palette))
}

/// The instructions `wfw_ns` of the 486 come to on `model`: the 486's
/// on the 386 and 486, and on the other families in the ratio of their
/// Windows 98 SE costs for the call (`ninety_eight` of a model) to the
/// 486's, as Windows for Workgroups 3.11 was measured on the 486 alone.
pub fn scaled(model: CpuModel, wfw_ns: f64, ninety_eight: impl Fn(CpuModel) -> f64) -> f64 {
    let ins = wfw_ns * RATE_486 / 1_000_000.0;
    if matches!(model, CpuModel::I386 | CpuModel::I486) {
        return ins;
    }
    let base = ninety_eight(CpuModel::I486);
    if base > 0.0 {
        ins * ninety_eight(model) / base
    } else {
        ins
    }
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

    /// The probe's cases on Windows for Workgroups 3.11: a 256-colour
    /// table through the default palette at 1x1 and 416x158, through a
    /// palette of the table's colours and of none of them, and as
    /// DIB_PAL_COLORS (`486-trio64-w16-wfw311.txt`).
    #[test]
    fn the_probes_cases_take_windows_3_1s_time() {
        let default = static_colors().to_vec();
        let tiny = info(1, 1, 8, BI_RLE8, table(256));
        close(
            convert_ns(&tiny, &rle8(1, 1, 1), 0, 1, &default).unwrap(),
            7.47,
        );
        let two = info(1, 1, 8, BI_RLE8, table(2));
        close(
            convert_ns(&two, &rle8(1, 1, 1), 0, 1, &default).unwrap(),
            0.0908,
        );
        let codes = rle8(416, 158, 28);
        let frame = info(416, 158, 8, BI_RLE8, table(256));
        close(convert_ns(&frame, &codes, 0, 158, &default).unwrap(), 27.5);
        let same = table(256);
        close(convert_ns(&frame, &codes, 0, 158, &same).unwrap(), 63.875);
        let other: Vec<u32> = (0..256u32)
            .map(|i| (255 - i) | (((i * 3) & 0xFF) << 8) | ((i ^ 0x5A) << 16))
            .collect();
        close(convert_ns(&frame, &codes, 0, 158, &other).unwrap(), 107.25);
        let mut pal = frame.clone();
        pal.pal_indices = Some((0..256).collect());
        close(convert_ns(&pal, &codes, 0, 158, &same).unwrap(), 20.357);
        let rgb8 = info(416, 158, 8, 0, table(256));
        close(convert_ns(&rgb8, &[], 0, 158, &default).unwrap(), 33.75);
        let rgb24 = info(416, 158, 24, 0, Vec::new());
        close(convert_ns(&rgb24, &[], 0, 158, &default).unwrap(), 1045.5);
        let rgb16 = info(416, 158, 16, 0, Vec::new());
        assert_eq!(convert_ns(&rgb16, &[], 0, 158, &default), None);
    }

    /// The 486's time in its instructions; another family's in the ratio
    /// of Windows 98 SE's.
    #[test]
    fn other_families_take_windows_98s_ratio() {
        let ns = 7_000_000.0;
        let ninety_eight = |m: CpuModel| match m {
            CpuModel::I486 => 1000.0,
            _ => 250.0,
        };
        assert_eq!(scaled(CpuModel::I486, ns, ninety_eight), 7.0 * RATE_486);
        assert_eq!(scaled(CpuModel::I386, ns, ninety_eight), 7.0 * RATE_486);
        assert_eq!(
            scaled(CpuModel::PentiumII, ns, ninety_eight),
            7.0 * RATE_486 / 4.0
        );
    }
}
