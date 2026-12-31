//! Enhanced metafiles: their handles, and what PlayEnhMetaFile draws.
//! The expected pixels are Windows 98 SE's, from
//! fixtures/probe-enh-metafile, whose metafiles these are: a frame of
//! 100 by 100 pixels of a device of 640 by 400 pixels and 320 by 200 mm.

use super::*;
use crate::exec::{NoHook, run_batch};
use rust_dos_pe::{self as pe, Builder};

const BASE: u32 = 0x40_0000;
/// The last error before a call that mustn't set one.
const NO_ERROR: u32 = 0;
const SRCCOPY: u32 = 0x00CC_0020;
const NOTSRCCOPY: u32 = 0x0033_0008;
const PATCOPY: u32 = 0x00F0_0021;
const RED: u32 = 0xFF;
/// 1.0, as a record has it.
const F1: u32 = 0x3F80_0000;

/// A memory DC of 256 by 256 pixels, 24 bits each, in a Win32 program
/// that only spins, and guest memory for the calls' arguments.
pub(super) struct Machine {
    pub(super) cpu: Box<Cpu>,
    pub(super) hdc: u32,
    at: u32,
}

/// What the DC shows: the bounds of what isn't white, right and bottom
/// inside, and how many pixels that is.
type Shown = Option<([i32; 4], usize)>;

const SIDE: i32 = 256;

impl Machine {
    pub(super) fn new(test: &str) -> Machine {
        let mut b = Builder::exe(BASE);
        b.subsystem(pe::SUBSYSTEM_CONSOLE);
        let flags = pe::SCN_CODE | pe::SCN_EXECUTE | pe::SCN_READ;
        let code = b.section(".text", &[0xEB, 0xFE], flags);
        b.entry(code);
        let dir = crate::test_dir::path(&format!("emf-{test}"));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("T.EXE"), b.build()).unwrap();
        let mut cpu = Cpu::new(dir);
        cpu.bus.win32.enabled = true;
        cpu.host_console = Some(Default::default());
        cpu.load_shell();
        assert!(cpu.load_executable("T.EXE", None));
        for _ in 0..400 {
            cpu.bus.start_batch(cpu.bus.clock.icount + 100_000);
            run_batch(&mut cpu, &mut NoHook, false);
            if cpu.cr0 & 0x8000_0001 == 0x8000_0001 && cpu.eip() == BASE + code {
                cpu.bus.guest_paging = Some(cpu.guest_paging(true));
                let at = crate::win32::ole32::task_alloc(&mut cpu, 0x1_0000);
                assert_ne!(at, 0);
                let mut m = Machine { cpu, hdc: 0, at };
                m.hdc = m.call("CreateCompatibleDC", &[0]);
                // BITMAPINFOHEADER: top down.
                m.words(
                    0,
                    &[
                        40,
                        SIDE as u32,
                        -SIDE as u32,
                        24 << 16 | 1,
                        0,
                        0,
                        0,
                        0,
                        0,
                        0,
                    ],
                );
                let bitmap = m.call("CreateDIBSection", &[m.hdc, at, 0, at + 64, 0, 0]);
                assert_ne!(bitmap, 0);
                m.call("SelectObject", &[m.hdc, bitmap]);
                // Windows 98 SE left error 87 from the first DIB drawn at
                // another size into the probe's DC ("StretchDIBits: 1 err
                // 87" in results-win98se-86box.txt), which a new DC
                // doesn't usually do (`bitmap::stretch_report`): these
                // tests follow that DC, so theirs starts as one that has
                // stretched.
                *crate::win32::gdi32::gdi(&mut m.cpu)
                    .dc_mut(m.hdc)
                    .unwrap()
                    .stretched = true;
                return m;
            }
        }
        panic!("the program didn't start, at {:X}", cpu.eip());
    }

    /// GDI32's function `name` with `args`.
    pub(super) fn call(&mut self, name: &str, args: &[u32]) -> u32 {
        let api = APIS
            .iter()
            .find(|a| a.name == name)
            .unwrap_or_else(|| panic!("GDI32 has no {name}"));
        assert_eq!(api.args as usize, args.len(), "{name}");
        (api.handler)(&mut self.cpu, args).unwrap_or_else(|| panic!("{name} didn't return"))
    }

    /// The call's result and the last error after it.
    pub(super) fn result(&mut self, name: &str, args: &[u32]) -> (u32, u32) {
        set_error(&mut self.cpu, NO_ERROR);
        let r = self.call(name, args);
        (r, crate::win32::last_error(&mut self.cpu))
    }

    /// Write `words` `offset` bytes into the scratch memory: their address.
    pub(super) fn words(&mut self, offset: u32, words: &[u32]) -> u32 {
        for (i, &w) in words.iter().enumerate() {
            self.cpu
                .bus
                .guest_write_32(self.at + offset + 4 * i as u32, w);
        }
        self.at + offset
    }

    /// SetEnhMetaFileBits of the metafile `data`.
    fn load(&mut self, data: &[u32]) -> u32 {
        let at = self.words(0x1000, data);
        let h = self.call("SetEnhMetaFileBits", &[4 * data.len() as u32, at]);
        assert_ne!(h, 0);
        h
    }

    /// Make the bitmap white.
    pub(super) fn clear(&mut self) {
        let bits = self.cpu.bus.guest_read_32(self.at + 64);
        let white = vec![0xFF; (3 * SIDE * SIDE) as usize];
        self.cpu.bus.guest_write_bytes(bits, &white);
    }

    /// The bitmap's bytes.
    pub(super) fn picture(&mut self) -> Vec<u8> {
        let bits = self.cpu.bus.guest_read_32(self.at + 64);
        let mut bytes = vec![0; (3 * SIDE * SIDE) as usize];
        self.cpu.bus.guest_read_bytes(bits, &mut bytes);
        bytes
    }

    /// Play the metafile `data` into `target` on white: what
    /// PlayEnhMetaFile returned and set, and what it shows.
    fn play(&mut self, data: &[u32], target: [i32; 4]) -> ((u32, u32), Shown) {
        let h = self.load(data);
        self.clear();
        let rect = self.words(0x200, &target.map(|v| v as u32));
        let result = self.result("PlayEnhMetaFile", &[self.hdc, h, rect]);
        assert_eq!(self.call("DeleteEnhMetaFile", &[h]), 1);
        (result, self.shown())
    }

    /// The color of the bitmap's pixel (`x`, `y`).
    fn pixel(&mut self, x: i32, y: i32) -> u32 {
        let bits = self.cpu.bus.guest_read_32(self.at + 64);
        let at = bits + (3 * (y * SIDE + x)) as u32;
        let [b, g, r] = [0, 1, 2].map(|i| self.cpu.bus.guest_read_8(at + i) as u32);
        r | g << 8 | b << 16
    }

    fn shown(&mut self) -> Shown {
        let mut area = [SIDE, SIDE, -1, -1];
        let mut n = 0;
        for y in 0..SIDE {
            for x in 0..SIDE {
                if self.pixel(x, y) != 0xFF_FFFF {
                    area = [
                        area[0].min(x),
                        area[1].min(y),
                        area[2].max(x),
                        area[3].max(y),
                    ];
                    n += 1;
                }
            }
        }
        (n != 0).then_some((area, n))
    }
}

/// An enhanced metafile of `records` (type, parameters), its frame
/// `frame` in pixels of the recording device, with up to 3 objects.
fn metafile_of(frame: [i32; 4], records: &[(u32, &[u32])]) -> Vec<u32> {
    let mut data = vec![0u32; 25];
    for &(kind, params) in records.iter().chain(&[(14, &[0, 16, 20][..])]) {
        data.push(kind);
        data.push(8 + 4 * params.len() as u32);
        data.extend(params);
    }
    data[0] = 1;
    data[1] = 100;
    for (i, v) in frame.into_iter().enumerate() {
        data[6 + i] = (50 * v) as u32;
    }
    data[10] = 0x464D_4520;
    data[11] = 0x1_0000;
    data[12] = 4 * data.len() as u32;
    data[13] = records.len() as u32 + 2;
    data[14] = 4;
    (data[18], data[19], data[20], data[21]) = (640, 400, 320, 200);
    data
}

fn metafile(records: &[(u32, &[u32])]) -> Vec<u32> {
    metafile_of([0, 0, 100, 100], records)
}

/// The stock NULL_PEN and BLACK_BRUSH.
const NULL_PEN: (u32, &[u32]) = (37, &[0x8000_0008]);
const BLACK: (u32, &[u32]) = (37, &[0x8000_0004]);
/// A square of 41 pixels with its corner at 10, 10.
const SQUARE: (u32, &[u32]) = (43, &[10, 10, 51, 51]);
const FULL: [i32; 4] = [0, 0, 100, 100];
const TWICE: [i32; 4] = [0, 0, 200, 200];
const OK: (u32, u32) = (1, 0);
/// What PlayEnhMetaFile gives when a record failed.
const FAILED: (u32, u32) = (0, 87);

/// Two signed words as a record has a point.
const fn point(x: i32, y: i32) -> u32 {
    x as u16 as u32 | (y as u16 as u32) << 16
}

#[test]
fn a_metafile_fills_the_rectangle_with_its_frame() {
    let mut m = Machine::new("frame");
    let square = metafile(&[NULL_PEN, BLACK, SQUARE]);
    for (target, shown) in [
        (FULL, ([10, 10, 50, 50], 1681)),
        (TWICE, ([20, 20, 102, 102], 6889)),
        ([0, 0, 50, 50], ([5, 5, 24, 24], 400)),
        ([0, 0, 30, 30], ([3, 3, 14, 14], 144)),
        ([0, 0, 150, 150], ([15, 15, 76, 76], 3844)),
        ([0, 0, 221, 221], ([22, 22, 113, 113], 8464)),
        ([20, 30, 320, 130], ([50, 40, 171, 80], 5002)),
        // Right to left, and bottom to top.
        ([100, 0, 0, 100], ([49, 10, 89, 50], 1681)),
        ([0, 100, 100, 0], ([10, 49, 50, 89], 1681)),
        ([200, 0, 0, 200], ([98, 20, 178, 102], 6723)),
    ] {
        assert_eq!(m.play(&square, target), (OK, Some(shown)), "{target:?}");
    }
    // Nothing to fill or no frame draws nothing, without an error.
    assert_eq!(m.play(&square, [10, 10, 10, 50]), (OK, None));
    let empty = metafile_of([5, 5, 5, 5], &[NULL_PEN, BLACK, SQUARE]);
    assert_eq!(m.play(&empty, FULL), (OK, None));
    let moved = metafile_of([5, 10, 105, 110], &[NULL_PEN, BLACK, SQUARE]);
    assert_eq!(m.play(&moved, FULL), (OK, Some(([5, 0, 45, 40], 1681))));
    // The DC's own mapping scales the rectangle.
    let hdc = m.hdc;
    m.call("SetMapMode", &[hdc, 8]);
    m.call("SetWindowExtEx", &[hdc, 1, 1, 0]);
    m.call("SetViewportExtEx", &[hdc, 2, 2, 0]);
    m.call("SetViewportOrgEx", &[hdc, 7, 9, 0]);
    assert_eq!(
        m.play(&square, FULL),
        (OK, Some(([27, 29, 109, 111], 6889)))
    );
}

#[test]
fn a_metafiles_own_mapping_and_world_transform_count() {
    let mut m = Machine::new("mapping");
    let hundreds: (u32, &[u32]) = (43, &[100, 100, 510, 510]);
    let f = |v: f32| v.to_bits();
    let down = |v: i32| -v as u32;
    for (what, records, target, shown) in [
        (
            "MM_ANISOTROPIC",
            vec![
                (17, &[8][..]),
                (9, &[1000, 1000]),
                (11, &[100, 100]),
                NULL_PEN,
                BLACK,
                hundreds,
            ],
            TWICE,
            ([20, 20, 101, 101], 6724),
        ),
        (
            "origins",
            vec![(10, &[5, 5][..]), (12, &[20, 30]), NULL_PEN, BLACK, SQUARE],
            TWICE,
            ([50, 70, 132, 152], 6889),
        ),
        (
            "MM_HIMETRIC",
            vec![
                (17, &[3][..]),
                NULL_PEN,
                BLACK,
                (43, &[500, down(500), 2550, down(2550)]),
            ],
            FULL,
            ([10, 10, 50, 50], 1681),
        ),
        (
            "world scale 2, then moved by 10 before it",
            vec![
                (35, &[f(2.0), 0, 0, f(2.0), 0, 0][..]),
                (36, &[F1, 0, 0, F1, f(10.0), f(10.0), 2]),
                NULL_PEN,
                BLACK,
                SQUARE,
            ],
            FULL,
            ([40, 40, 122, 122], 6889),
        ),
        (
            "world scale 2, then moved by 10 after it",
            vec![
                (35, &[f(2.0), 0, 0, f(2.0), 0, 0][..]),
                (36, &[F1, 0, 0, F1, f(10.0), f(10.0), 3]),
                NULL_PEN,
                BLACK,
                SQUARE,
            ],
            FULL,
            ([30, 30, 112, 112], 6889),
        ),
    ] {
        let data = metafile(&records);
        assert_eq!(m.play(&data, target), (OK, Some(shown)), "{what}");
    }
}

#[test]
fn the_programs_attributes_dont_count_and_come_back() {
    let mut m = Machine::new("attributes");
    let hdc = m.hdc;
    let red = m.call("CreateSolidBrush", &[RED]);
    m.call("SelectObject", &[hdc, red]);
    m.call("SetROP2", &[hdc, 16]); // R2_WHITE
    m.call("SetTextColor", &[hdc, RED]);
    m.call("MoveToEx", &[hdc, 5, 20, 0]);
    let level = m.call("SaveDC", &[hdc]);
    // Default pen and brush: a white square in a black line.
    let outline = metafile(&[SQUARE]);
    assert_eq!(m.play(&outline, FULL), (OK, Some(([10, 10, 51, 51], 164))));
    // Changes everything, and saves once more than it restores.
    let changes = metafile(&[
        (33, &[]),
        (39, &[1, 0, 0xFF00, 0]),
        (37, &[1]),
        (17, &[8]),
        (9, &[7, 7]),
        (20, &[6]),
        (24, &[0xFF00]),
        (27, &[70, 80]),
        (30, &[0, 0, 5, 5]),
    ]);
    assert_eq!(m.play(&changes, FULL), (OK, None));
    // One state too many: the program's own saved state stays.
    let restores = metafile(&[(34, &[-1i32 as u32]), NULL_PEN, BLACK, SQUARE]);
    assert_eq!(
        m.play(&restores, FULL),
        (FAILED, Some(([10, 10, 50, 50], 1681)))
    );
    assert_eq!(m.call("SaveDC", &[hdc]), level + 1);
    assert_eq!(m.call("GetCurrentObject", &[hdc, OBJ_BRUSH]), red);
    assert_eq!(m.call("GetROP2", &[hdc]), 16);
    assert_eq!(m.call("GetTextColor", &[hdc]), RED);
    assert_eq!(m.call("GetMapMode", &[hdc]), 1);
    let at = m.at;
    m.call("GetCurrentPositionEx", &[hdc, at]);
    assert_eq!(m.cpu.bus.guest_read_32(at), 5);
    assert_eq!(m.cpu.bus.guest_read_32(at + 4), 20);
}

#[test]
fn a_metafiles_clip_stays_in_the_programs() {
    let mut m = Machine::new("clip");
    let hdc = m.hdc;
    let none: (u32, &[u32]) = (75, &[0, 5]);
    let strip: (u32, &[u32]) = (75, &[48, 5, 32, 1, 1, 16, 0, 20, 100, 40, 0, 20, 100, 40]);
    let plain = metafile(&[none, NULL_PEN, BLACK, SQUARE]);
    let clipped = metafile(&[strip, NULL_PEN, BLACK, SQUARE]);
    assert_eq!(
        m.play(&clipped, TWICE),
        (OK, Some(([20, 40, 102, 79], 3320)))
    );
    m.call("IntersectClipRect", &[hdc, 0, 0, 30, 200]);
    assert_eq!(m.play(&plain, FULL), (OK, Some(([10, 10, 29, 50], 820))));
    assert_eq!(m.play(&clipped, FULL), (OK, Some(([10, 20, 29, 39], 400))));
    // Only the program's is left.
    let at = m.at;
    m.call("GetClipBox", &[hdc, at]);
    let box_ = [0, 4, 8, 12].map(|i| m.cpu.bus.guest_read_32(at + i));
    assert_eq!(box_, [0, 0, 30, 200]);
}

#[test]
fn shapes_paths_and_regions_draw_as_on_windows_98() {
    let mut m = Machine::new("shapes");
    let triangle = [point(10, 10), point(60, 10), point(10, 60)];
    let hole: Vec<u32> = [0, 0, 0, 0, 4]
        .into_iter()
        .chain([point(20, 20), point(41, 20), point(41, 41), point(20, 41)])
        .collect();
    let rgn = [48, 32, 1, 1, 16, 10, 10, 30, 30, 10, 10, 30, 30];
    let with = |head: &[u32]| -> Vec<u32> { head.iter().chain(&rgn).copied().collect() };
    let bounds = [10, 10, 30, 30];
    let paint = with(&bounds);
    let frame: Vec<u32> = bounds
        .iter()
        .chain(&[48, 1, 2, 3])
        .chain(&rgn[1..])
        .copied()
        .collect();
    let red: (u32, &[u32]) = (39, &[1, 0, RED, 0]);
    let polygon = [&[0, 0, 0, 0, 3][..], &triangle].concat();
    let open = [&[0, 0, 0, 0, 1, 3, 3][..], &triangle].concat();
    let shut = [&[0, 0, 0, 0, 1, 4, 4][..], &triangle, &triangle[..1]].concat();
    for (what, records, target, result, shown) in [
        (
            "a path's lines end before their last point",
            vec![(27, &[0, 0][..]), (54, &[50, 30])],
            TWICE,
            OK,
            Some(([0, 0, 99, 59], 100)),
        ),
        (
            "halves round down where it shrinks",
            vec![(27, &[1, 1][..]), (54, &[51, 1]), (54, &[51, 35])],
            [0, 0, 50, 50],
            OK,
            Some(([0, 0, 25, 16], 42)),
        ),
        (
            "a path as the clip",
            vec![
                (59, &[][..]),
                (86, &hole),
                (60, &[]),
                (67, &[5]),
                NULL_PEN,
                BLACK,
                SQUARE,
            ],
            FULL,
            OK,
            Some(([20, 20, 40, 40], 441)),
        ),
        (
            "Windows 9x's paths take no rectangles",
            vec![BLACK, (59, &[]), SQUARE, (60, &[]), (62, &[0, 0, 0, 0])],
            FULL,
            FAILED,
            None,
        ),
        (
            "polygons of 32-bit points",
            vec![BLACK, (3, &[0, 0, 0, 0, 3, 10, 10, 60, 10, 10, 60])],
            FULL,
            FAILED,
            None,
        ),
        (
            "an open figure of PolyPolygon has no inside",
            vec![red, (37, &[1]), NULL_PEN, (91, &open)],
            FULL,
            OK,
            None,
        ),
        (
            "PaintRgn",
            vec![BLACK, (74, &paint)],
            TWICE,
            OK,
            Some(([20, 20, 59, 59], 1600)),
        ),
        (
            "FrameRgn, its frame scaled twice",
            vec![red, (72, &frame)],
            TWICE,
            OK,
            Some(([20, 20, 59, 59], 1216)),
        ),
        (
            "a record with no path, and the one after it",
            vec![(62, &[0, 0, 0, 0][..]), NULL_PEN, BLACK, SQUARE],
            FULL,
            FAILED,
            Some(([10, 10, 50, 50], 1681)),
        ),
        (
            "a record Windows doesn't know",
            vec![(200, &[0][..]), NULL_PEN, BLACK, SQUARE],
            FULL,
            OK,
            Some(([10, 10, 50, 50], 1681)),
        ),
    ] {
        let data = metafile(&records);
        assert_eq!(m.play(&data, target), (result, shown), "{what}");
    }
    for (what, record) in [("Polygon16", (86, &polygon[..])), ("closed", (91, &shut))] {
        let (result, shown) = m.play(&metafile(&[BLACK, record]), FULL);
        assert_eq!((result, shown.map(|s| s.0)), (OK, Some([10, 10, 60, 60])));
        assert_eq!(m.pixel(20, 20), 0, "{what} is filled");
    }
}

#[test]
fn bitmaps_and_brushes_scale_with_the_frame() {
    let mut m = Machine::new("bitmaps");
    // A 24-bit DIB of 4 by 2 pixels, red below and blue above.
    let header = [40, 4, 2, 24 << 16 | 1, 0, 0, 0, 0, 0, 0];
    let rows = [
        0x00FF_0000u32,
        0x0000_FF00,
        0x00FF_0000,
        0x0000_00FF,
        0xFF00_0000u32,
        0x00FF_0000,
    ];
    let mut stretch = vec![0, 0, 50, 50, 10, 20, 0, 0, 4, 2, 80, 40, 120, 24, 0];
    stretch.extend([SRCCOPY, 40, 60]);
    stretch.extend(header);
    stretch.extend(rows);
    let data = metafile(&[(81, &stretch)]);
    // Windows 98 SE leaves error 87 after a DIB it stretched, here 4 by
    // 2 pixels to 40 by 60, and returns 1.
    assert_eq!(
        m.play(&data, FULL),
        ((1, 87), Some(([10, 20, 49, 79], 2400))),
        "StretchDIBits"
    );
    assert_ne!(m.pixel(30, 25), m.pixel(30, 75), "its two rows");
    assert_eq!(m.play(&data, TWICE).1, Some(([20, 40, 99, 159], 9600)));
    // Windows 98 SE draws none of a bitmap that is turned over.
    assert_eq!(m.play(&data, [0, 100, 100, 0]), (OK, None));
    // A header whose rows or color table are larger than the record's
    // sizes for them fails, instead of drawing the memory after them.
    for (what, header) in [
        ("rows", [40, 1000, 1000, 24 << 16 | 1, 0, 0, 0, 0, 0, 0]),
        ("color table", [40, 4, 2, 8 << 16 | 1, 0, 0, 0, 0, 0, 0]),
    ] {
        let mut big = stretch[..18].to_vec();
        big.extend(header);
        big.extend(rows);
        let data = metafile(&[(81, &big)]);
        assert_eq!(m.play(&data, FULL), ((0, 87), None), "{what}");
    }
    // SetDIBitsToDevice of the same DIB at 10, 20: pixel for pixel it
    // leaves no error, twice as large 87 (Windows 98 SE).
    let mut set = vec![0, 0, 50, 50, 10, 20, 0, 0, 4, 2, 76, 40, 116, 24, 0, 0, 2];
    set.extend(header);
    set.extend(rows);
    let data = metafile(&[(80, &set)]);
    assert_eq!(m.play(&data, FULL), (OK, Some(([10, 20, 13, 21], 8))));
    assert_eq!(
        m.play(&data, TWICE),
        ((1, 87), Some(([20, 40, 27, 43], 32)))
    );
    // On a new bottom-up section or bitmap of GDI's the first of the same
    // stretched DIBs leaves no error and the second 87 (Windows 98 SE,
    // "first StretchDIBits into" and "first STRETCHDIBITS record into" in
    // results-depth-win98se-86box.txt).
    let stretched = metafile(&[(81, &stretch)]);
    for bottom_up in [true, false] {
        let hdc = m.call("CreateCompatibleDC", &[0]);
        let bitmap = if bottom_up {
            let info = m.words(0x300, &[40, 64, 64, 24 << 16 | 1, 0, 0, 0, 0, 0, 0]);
            m.call("CreateDIBSection", &[hdc, info, 0, m.at + 0x380, 0, 0])
        } else {
            m.call("CreateCompatibleBitmap", &[hdc, 64, 64])
        };
        assert_ne!(bitmap, 0);
        m.call("SelectObject", &[hdc, bitmap]);
        for (what, data, error) in [
            ("StretchDIBits", &stretched, 0),
            ("SetDIBitsToDevice", &data, 87),
        ] {
            let h = m.load(data);
            let rect = m.words(0x200, &TWICE.map(|v| v as u32));
            let played = m.result("PlayEnhMetaFile", &[hdc, h, rect]);
            assert_eq!(played, (1, error), "{what}, bottom-up {bottom_up}");
            m.call("DeleteEnhMetaFile", &[h]);
        }
        m.call("DeleteDC", &[hdc]);
        m.call("DeleteObject", &[bitmap]);
    }
    // StretchBlt without a source, as the game's pages have their boxes.
    let mut fill = vec![0, 0, 50, 50, 10, 10, 41, 41, PATCOPY, 0, 0];
    fill.extend([F1, 0, 0, F1, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0]);
    let data = metafile(&[(39, &[1, 0, RED, 0]), (37, &[1]), (77, &fill)]);
    assert_eq!(m.play(&data, TWICE), (OK, Some(([20, 20, 101, 101], 6724))));
    assert_eq!(m.pixel(60, 60), RED);
}

/// A SETDIBITSTODEVICE record plays a top-down DIB as if it were
/// bottom-up, its first row at the bottom, banded or not, where the call
/// itself turns it (Windows 98 SE, "SetDIBitsToDevice top-down" in
/// fixtures/probe-enh-metafile). Its rows are red, green, blue and black.
#[test]
fn a_records_top_down_dib_plays_bottom_up() {
    let mut m = Machine::new("top-down");
    let rows = [0x00FF_0000u32, 0x0000_FF00, 0x0000_00FF, 0];
    let (green, blue) = (0xFF00, 0xFF_0000);
    for (what, height, ys, cy, start, scans, shown) in [
        ("all", -4, 0, 4, 0, 4, vec![0, blue, green, RED]),
        ("rows 0-1", -4, 0, 2, 0, 4, vec![green, RED]),
        ("rows 2-3", -4, 2, 2, 0, 4, vec![0, blue]),
        ("band 1-2", -4, 1, 2, 1, 2, vec![blue, green]),
        ("band 1-2, row 1", -4, 1, 1, 1, 2, vec![green]),
        ("bottom-up, rows 0-1", 4, 0, 2, 0, 4, vec![green, RED]),
    ] {
        let header = [40, 1, height as u32, 24 << 16 | 1, 0, 0, 0, 0, 0, 0];
        let mut set = vec![0, 0, 50, 50, 10, 20, 0, ys, 1, cy, 76, 40, 116];
        set.extend([4 * scans, 0, start, scans]);
        set.extend(header);
        set.extend(&rows[start as usize..(start + scans) as usize]);
        let data = metafile(&[(80, &set)]);
        assert_eq!(m.play(&data, FULL).0, OK, "{what}");
        let drawn: Vec<u32> = (0..cy as i32).map(|y| m.pixel(10, 20 + y)).collect();
        assert_eq!(drawn, shown, "{what}");
    }
}

/// A SETDIBITSTODEVICE record with a BITMAPCOREHEADER draws nothing
/// and plays on, as on Windows 98 SE ("SETDIBITSTODEVICE core 1 by 1"),
/// and reads none of the 32000 rows its header gives, which ran past the
/// record, out of the program's memory, where the fault went to the
/// program. Windows 98 SE didn't come back from this one in the probe.
#[test]
fn a_core_dibs_record_reads_only_its_scan_lines() {
    let mut m = Machine::new("core-lines");
    // BITMAPCOREHEADER: 600 by 32000 pixels, 24 bits each, and its bottom
    // scan line, green.
    let header = [12, 600 | 32000 << 16, 1 | 24 << 16];
    let row: Vec<u8> = [0, 0xFF, 0].repeat(600);
    let row: Vec<u32> = row
        .as_chunks::<4>()
        .0
        .iter()
        .map(|b| u32::from_le_bytes(*b))
        .collect();
    let mut set = vec![0, 0, 50, 50, 10, 20, 0, 0, 1, 1, 76, 12, 88, 1800, 0, 0, 1];
    set.extend(header);
    set.extend(&row);
    let data = metafile(&[(80, &set), NULL_PEN, BLACK, SQUARE]);
    assert_eq!(m.play(&data, FULL), (OK, Some(([10, 10, 50, 50], 41 * 41))));
}

/// A STRETCHDIBITS record of an RLE8 DIB without a size, which Windows
/// 98 SE's StretchDIBits refuses (fixtures/probe-rle-size-zero), draws
/// with the record's size and leaves error 87, as Windows 98 SE plays it
/// ("STRETCHDIBITS of RLE8 without a size").
#[test]
fn an_rle_records_dib_without_a_size_is_drawn() {
    let mut m = Machine::new("gdi-error");
    // 1 by 1 pixel, RLE8 without a size, one color: red.
    let header = [40, 1, 1, 8 << 16 | 1, 1, 0, 0, 0, 1, 0];
    let mut stretch = vec![0, 0, 50, 50, 10, 20, 0, 0, 1, 1, 80, 44, 124, 4];
    stretch.extend([0, SRCCOPY, 1, 1]);
    stretch.extend(header);
    stretch.extend([0x00FF_0000, 0x0100_0001]);
    let data = metafile(&[(81, &stretch)]);
    assert_eq!(m.play(&data, FULL), ((1, 87), Some(([10, 20, 10, 20], 1))));
    assert_eq!(m.pixel(10, 20), RED);
}

/// A STRETCHDIBITS record of a DIB with no rows of it to draw draws
/// nothing and plays: StretchDIBits gives back the source's height, 0,
/// and that failed the record, where before it gave the DIB's.
#[test]
fn a_dib_record_of_no_rows_plays() {
    let mut m = Machine::new("no-rows");
    let header = [40, 1, 1, 24 << 16 | 1, 0, 0, 0, 0, 0, 0];
    let mut stretch = vec![0, 0, 50, 50, 10, 20, 0, 0, 1, 0, 80, 40, 120, 4];
    stretch.extend([0, SRCCOPY, 1, 1]);
    stretch.extend(header);
    stretch.push(0x00FF_0000);
    let data = metafile(&[(81, &stretch)]);
    let ((result, _), shown) = m.play(&data, FULL);
    assert_eq!((result, shown), (1, None));
}

/// Playback takes guest memory for its longest record, and twice that
/// again only after a record whose points it widens: one with a DIB of
/// a page took three times the DIB from the program's heap, and one too
/// large for it drew nothing.
#[test]
fn playback_takes_a_dibs_bytes_once() {
    let bytes = |records: &[(u32, &[u32])]| -> Vec<u8> {
        metafile(records)
            .iter()
            .flat_map(|v| v.to_le_bytes())
            .collect()
    };
    // A STRETCHDIBITS record of 4008 bytes.
    let dib = vec![0; 1000];
    assert_eq!(emf::scratch_size(&bytes(&[(81, &dib)])), 4008 + 64);
    // A POLYLINE16 record of 36 bytes: its bounds, 2 points.
    let line = [0, 0, 9, 9, 2, point(0, 0), point(9, 9)];
    let size = emf::scratch_size(&bytes(&[(87, &line)]));
    assert_eq!(size, 3 * 36 + 64);
}

/// A RESTOREDC record's number counts back, and one that isn't
/// negative fails, however large: one that made the level i32::MAX
/// overflowed adding 1.
#[test]
fn a_restore_dc_record_far_back_fails() {
    let mut m = Machine::new("restore-far");
    let near_max = (0..8).map(|k| (i32::MAX - k) as u32);
    for back in near_max.chain([1, 0, i32::MIN as u32]) {
        let data = metafile(&[(34, &[back]), NULL_PEN, BLACK, SQUARE]);
        let shown = Some(([10, 10, 50, 50], 41 * 41));
        assert_eq!(m.play(&data, FULL), (FAILED, shown), "{back:X}");
    }
}

/// Mapping and OFFSETCLIPRGN records whose values don't fit in 16 bits
/// fail and change nothing, as on Windows 98 SE ("clip moved past the
/// end, then a square"): the clip of the pixel at 0, 0 moves 10000 to
/// the right, where the square isn't.
#[test]
fn records_past_16_bits_fail() {
    let mut m = Machine::new("clip-far");
    let data = metafile(&[
        (17, &[8]),
        (9, &[1, 1]),
        (11, &[1_000_000, 1_000_000]),
        (12, &[-2_000_000_000i32 as u32, 0]),
        (30, &[0, 0, 1, 1]),
        (26, &[10_000, 0]),
        (17, &[1]),
        NULL_PEN,
        BLACK,
        SQUARE,
    ]);
    assert_eq!(m.play(&data, FULL), (FAILED, None));
    let data = metafile(&[(26, &[40_000, 0]), NULL_PEN, BLACK, SQUARE]);
    assert_eq!(
        m.play(&data, FULL),
        (FAILED, Some(([10, 10, 50, 50], 1681)))
    );
}

/// EXTCREATEFONTINDIRECTW's parameters for Arial 20 pixels high as
/// object 1.
fn arial_20() -> Vec<u32> {
    let mut font = vec![1, -20i32 as u32, 0, 0, 0, 400, 0, 0];
    let face: Vec<u16> = "Arial".encode_utf16().chain([0]).collect();
    let mut face: Vec<u32> = face
        .chunks(2)
        .map(|c| c[0] as u32 | (c[1] as u32) << 16)
        .collect();
    face.resize(16 + 59, 0);
    font.extend(face);
    font
}

#[test]
fn text_scales_with_the_frame() {
    let mut m = Machine::new("text");
    let font = arial_20();
    // ExtTextOutW of "HHHH" with 18 units a character.
    let hh = 0x48_0048;
    let mut text = vec![0, 0, 99, 99, 1, F1, F1, 10, 10, 4, 76, 0, 0, 0, 0, 0, 84];
    text.extend([hh, hh, 18, 18, 18, 18]);
    let data = metafile(&[(82, &font), (37, &[1]), (18, &[1]), (84, &text)]);
    // Windows 98 SE's boxes (the probe's "text 20 high, dx 18" lines),
    // which the emulator's Arial has within 2 pixels.
    for (target, want) in [
        (FULL, [11, 14, 75, 28]),
        (TWICE, [23, 27, 153, 55]),
        ([0, 0, 200, 100], [23, 14, 153, 28]),
        ([0, 0, 100, 200], [11, 27, 75, 55]),
        // Turned over, the text stays upright.
        ([0, 100, 100, 0], [11, 94, 75, 108]),
    ] {
        let (result, shown) = m.play(&data, target);
        let got = shown.expect("text").0;
        assert_eq!(result, OK, "{target:?}");
        for (g, w) in got.into_iter().zip(want) {
            assert!((g - w).abs() <= 2, "{target:?}: {got:?}, not {want:?}");
        }
    }
}

/// Skipper & Skito's text lines drifted right by up to 12 pixels on
/// their printed pages, where each advance was rounded on its own.
#[test]
fn spaced_text_keeps_its_place_at_any_scale() {
    let mut m = Machine::new("spaced");
    // ExtTextOutW of 20 letters I, 7 units apart.
    let mut text = vec![0, 0, 99, 99, 1, F1, F1, 10, 10, 20, 76, 0, 0, 0, 0, 0, 116];
    text.extend([0x49_0049; 10]);
    text.extend([7; 20]);
    let font = arial_20();
    let data = metafile(&[(82, &font), (37, &[1]), (84, &text)]);
    // Windows 98 SE's right edges: 7 units are 7.28 pixels at 1.04 and
    // 10.5 at 1.5, which rounded one by one gave 146 and 228.
    for (side, right) in [(100, 146), (104, 151), (150, 219)] {
        let (result, shown) = m.play(&data, [0, 0, side, side]);
        assert_eq!(result, OK, "{side}");
        let got = shown.expect("text").0[2];
        assert!(
            (got - right).abs() <= 1,
            "{side}: right edge {got}, not {right}"
        );
    }
}

/// A text record without advances (offDx 0), which Windows 98 SE plays
/// ("text without dx" in fixtures/probe-enh-metafile), plays at any
/// length: one of 30 letters failed, as if its advances were there.
#[test]
fn text_without_advances_plays_at_any_length() {
    let mut m = Machine::new("nodx");
    // ExtTextOutA of 30 letters H at 10, 10, offDx 0.
    let mut text = vec![0, 0, 99, 99, 1, F1, F1, 10, 10, 30, 76, 0, 0, 0, 0, 0, 0];
    text.extend([0x4848_4848; 8]);
    let font = arial_20();
    let data = metafile(&[(82, &font), (37, &[1]), (83, &text)]);
    let (result, shown) = m.play(&data, FULL);
    assert_eq!(result, OK);
    // Where Windows 98 SE starts the probe's 4 letters at 10, 10.
    let [left, top, ..] = shown.expect("text").0;
    assert!(
        (left - 11).abs() <= 2 && (top - 14).abs() <= 2,
        "{left}, {top}"
    );
}

/// Windows 98 SE (fixtures/probe-enh-metafile, "ExtTextOutW II at 100,
/// dx -40 10"): unscaled, a negative advance doesn't take the next
/// character back; scaled by 1.5, it takes it 60 pixels right.
#[test]
fn a_negative_advance_never_moves_back() {
    let mut m = Machine::new("backdx");
    let (hdc, at) = (m.hdc, m.at);
    let bits = m.cpu.bus.guest_read_32(at + 64);
    let white = vec![0xFF; (3 * SIDE * SIDE) as usize];
    let text = m.words(0x300, &[0x4949]);
    let dx = m.words(0x320, &[-40i32 as u32, 10]);
    let args = [hdc, 100, 10, 0, 0, text, 2, dx];
    m.cpu.bus.guest_write_bytes(bits, &white);
    assert_eq!(m.call("ExtTextOutA", &args), 1);
    let [left, _, right, _] = m.shown().expect("text").0;
    assert!(left >= 100 && right < 110, "{left}..{right}");
    m.call("SetMapMode", &[hdc, 8]);
    m.call("SetWindowExtEx", &[hdc, 100, 100, 0]);
    m.call("SetViewportExtEx", &[hdc, 150, 150, 0]);
    m.cpu.bus.guest_write_bytes(bits, &white);
    assert_eq!(m.call("ExtTextOutA", &args), 1);
    let [left, _, right, _] = m.shown().expect("text").0;
    assert!((150..156).contains(&left), "{left}");
    assert!((210..218).contains(&right), "{right}");
    // Scaled on y only, it moves right by 40; mapped 1 to 1, not at all.
    m.call("SetViewportExtEx", &[hdc, 100, 150, 0]);
    m.cpu.bus.guest_write_bytes(bits, &white);
    m.call("ExtTextOutA", &args);
    let [left, _, right, _] = m.shown().expect("text").0;
    assert!(
        left >= 100 && (140..146).contains(&right),
        "{left}..{right}"
    );
    m.call("SetViewportExtEx", &[hdc, 100, 100, 0]);
    m.cpu.bus.guest_write_bytes(bits, &white);
    m.call("ExtTextOutA", &args);
    let [left, _, right, _] = m.shown().expect("text").0;
    assert!(left >= 100 && right < 110, "{left}..{right}");
    // Each character at the total so far: never left of the first, 1 to
    // 1; scaled, as far from it as the total's size (Windows 98 SE's "III
    // at 100" and "IIII at 100": right edges 103, 113, 214 and 199).
    let three = m.words(0x300, &[0x49_4949]);
    let back = m.words(0x320, &[-40i32 as u32, 10, 10]);
    let four = m.words(0x340, &[0x4949_4949]);
    let forth = m.words(0x360, &[10, -40i32 as u32, 10, 10]);
    m.call("SetMapMode", &[hdc, 1]);
    for (text, n, dx, scale, edge) in [
        (three, 3, back, false, 103),
        (four, 4, forth, false, 113),
        (three, 3, back, true, 214),
        (four, 4, forth, true, 199),
    ] {
        if scale {
            m.call("SetMapMode", &[hdc, 8]);
            m.call("SetWindowExtEx", &[hdc, 100, 100, 0]);
            m.call("SetViewportExtEx", &[hdc, 150, 150, 0]);
        }
        m.cpu.bus.guest_write_bytes(bits, &white);
        m.call("ExtTextOutA", &[hdc, 100, 10, 0, 0, text, n, dx]);
        let right = m.shown().expect("text").0[2];
        assert!(
            (edge - 2..=edge + 2).contains(&right),
            "{n}, {scale}: {right}"
        );
    }
}

/// Windows 98 SE (fixtures/probe-enh-metafile, "path left open" and the
/// two after it): playback gives the program's path back as it was.
#[test]
fn playback_keeps_the_programs_path() {
    let mut m = Machine::new("path");
    let hdc = m.hdc;
    let line: [(u32, &[u32]); 3] = [(59, &[]), (27, &[10, 10]), (54, &[60, 60])];
    // A path the metafile leaves open goes.
    assert_eq!(m.play(&metafile(&line), FULL).0, OK);
    assert_eq!(m.result("GetPath", &[hdc, 0, 0, 0]), (u32::MAX, 87));
    assert_eq!(m.result("EndPath", &[hdc]).0, 0);
    let black = m.call("GetStockObject", &[4]);
    m.call("SelectObject", &[hdc, black]);
    let rect = [hdc, 10, 10, 51, 51];
    assert_eq!(m.call("Rectangle", &rect), 1);
    assert!(m.shown().is_some(), "the rectangle went into a path");
    // The program's open path stays as it was, and the metafile's
    // shapes fail in it.
    let program = |m: &mut Machine| {
        m.call("BeginPath", &[hdc]);
        m.call("MoveToEx", &[hdc, 5, 80, 0]);
        m.call("LineTo", &[hdc, 95, 80]);
    };
    program(&mut m);
    let square = metafile(&[NULL_PEN, BLACK, SQUARE]);
    assert_eq!(m.play(&square, FULL), ((0, 87), None));
    assert_eq!(m.call("EndPath", &[hdc]), 1);
    assert_eq!(m.call("GetPath", &[hdc, 0, 0, 0]), 2);
    program(&mut m);
    let paths = metafile(&[line[0], line[1], (54, &[60, 10]), (60, &[]), (68, &[])]);
    assert_eq!(m.play(&paths, FULL), (OK, None));
    assert_eq!(m.call("EndPath", &[hdc]), 1);
    assert_eq!(m.call("GetPath", &[hdc, 0, 0, 0]), 2);
}

/// Two of Skipper & Skito's worksheets have SETBKMODE 0 records, which
/// failed their PlayEnhMetaFile.
#[test]
fn set_bk_mode_takes_any_mode() {
    let mut m = Machine::new("bkmode");
    let hdc = m.hdc;
    // Windows 98 SE: the low word 2 is OPAQUE, anything else TRANSPARENT,
    // and the old mode comes back.
    for (mode, now) in [
        (0, 1),
        (3, 1),
        (5, 1),
        (0x1_0002, 2),
        (0x1_0001, 1),
        (u32::MAX, 1),
    ] {
        m.call("SetBkMode", &[hdc, 2]);
        assert_eq!(
            m.result("SetBkMode", &[hdc, mode]),
            (2, NO_ERROR),
            "{mode:X}"
        );
        assert_eq!(m.call("GetBkMode", &[hdc]), now, "{mode:X}");
    }
    let data = metafile(&[(18, &[0]), (18, &[0]), NULL_PEN, BLACK, SQUARE]);
    assert_eq!(m.play(&data, FULL), (OK, Some(([10, 10, 50, 50], 41 * 41))));
}

#[test]
fn handles_behave_as_on_windows_98() {
    let mut m = Machine::new("handles");
    let data = metafile(&[SQUARE]);
    let size = 4 * data.len() as u32;
    let h = m.load(&data);
    let (hdc, at) = (m.hdc, m.at);
    assert_eq!(m.call("GetObjectType", &[h]), OBJ_ENHMETAFILE);
    // The header: 88 bytes or none; without a buffer its size if asked
    // with a size of 0, else 0 ("header of size 0, no buffer" and
    // "header no buffer").
    m.words(0, &[0xCCCC_CCCC; 64]);
    assert_eq!(m.result("GetEnhMetaFileHeader", &[h, 0, 0]), (88, 0));
    assert_eq!(m.result("GetEnhMetaFileHeader", &[h, 100, 0]), (0, 0));
    assert_eq!(m.result("GetEnhMetaFileHeader", &[h, 87, at]), (0, 0));
    assert_eq!(m.cpu.bus.guest_read_32(at), 0xCCCC_CCCC);
    assert_eq!(m.result("GetEnhMetaFileHeader", &[h, 108, at]), (88, 0));
    assert_eq!(m.cpu.bus.guest_read_32(at + 84), 200);
    assert_eq!(m.cpu.bus.guest_read_32(at + 88), 0xCCCC_CCCC);
    // The bits: all or none.
    assert_eq!(m.result("GetEnhMetaFileBits", &[h, 0, 0]), (size, 0));
    assert_eq!(m.result("GetEnhMetaFileBits", &[h, 64, at]), (0, 87));
    assert_eq!(m.result("GetEnhMetaFileBits", &[h, size, at]), (size, 0));
    assert_eq!(m.cpu.bus.guest_read_32(at + 48), size);
    // Only DeleteEnhMetaFile deletes it.
    assert_eq!(m.result("GetObjectA", &[h, 64, at]), (0, 87));
    assert_eq!(m.result("DeleteObject", &[h]), (0, 0));
    assert_eq!(m.result("DeleteMetaFile", &[h]), (0, 87));
    assert_eq!(m.call("GetObjectType", &[h]), OBJ_ENHMETAFILE);
    let rect = m.words(0, &[0, 0, 100, 100]);
    assert_eq!(m.result("PlayEnhMetaFile", &[hdc, h, 0]), (0, 13));
    assert_eq!(m.result("PlayEnhMetaFile", &[hdc, 0, rect]), (0, 13));
    assert_eq!(m.result("PlayEnhMetaFile", &[0, h, rect]), (0, 87));
    assert_eq!(m.result("DeleteEnhMetaFile", &[h]), (1, 0));
    assert_eq!(m.result("DeleteEnhMetaFile", &[h]), (0, 0));
    let brush = m.call("CreateSolidBrush", &[RED]);
    assert_eq!(m.result("DeleteEnhMetaFile", &[brush]), (0, 0));
    // DeleteMetaFile of a brush leaves error 87, and of a stock object 87
    // or none by which it is ("DeleteMetaFile of a brush" and "of stock
    // object").
    assert_eq!(m.result("DeleteMetaFile", &[brush]), (0, 87));
    for i in [0, 1, 2, 3, 4, 5, 6, 7, 8, 10, 11, 12, 13, 14, 15, 16, 17] {
        let stock = m.call("GetStockObject", &[i]);
        assert_ne!(stock, 0, "{i}");
        let error = if matches!(i, 0 | 2 | 4 | 6 | 8 | 15) {
            0
        } else {
            87
        };
        assert_eq!(m.result("DeleteMetaFile", &[stock]), (0, error), "{i}");
    }
    assert_eq!(m.call("GetObjectType", &[brush]), OBJ_BRUSH);
    // Fewer bytes than the header says make no metafile.
    let bytes = m.words(0x1000, &data);
    assert_eq!(m.result("SetEnhMetaFileBits", &[size - 4, bytes]), (0, 87));
    // Too few for a header, or none, fail with error 87.
    assert_eq!(m.result("SetEnhMetaFileBits", &[0, bytes]), (0, 87));
    assert_eq!(m.result("SetEnhMetaFileBits", &[50, bytes]), (0, 87));
}

#[test]
fn a_metafiles_file_stays_open_with_its_handle() {
    let data: Vec<u8> = metafile(&[SQUARE])
        .iter()
        .flat_map(|w| w.to_le_bytes())
        .collect();
    let dir = crate::test_dir::path("emf-file");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("A.EMF"), &data).unwrap();
    std::fs::write(
        dir.join("B.EMF"),
        "not a metafile, whatever its name says it is",
    )
    .unwrap();
    let mut m = Machine::new("file");
    let get = |m: &mut Machine, name: &str| {
        let at = m.at;
        m.cpu.bus.guest_write_bytes(at, name.as_bytes());
        m.cpu.bus.guest_write_8(at + name.len() as u32, 0);
        m.result("GetEnhMetaFileA", &[at])
    };
    assert_eq!(get(&mut m, "C:\\C.EMF"), (0, 2));
    assert_eq!(get(&mut m, ""), (0, 161));
    assert_eq!(get(&mut m, "C:\\B.EMF"), (0, 0));
    let (h, _) = get(&mut m, "C:\\A.EMF");
    assert_ne!(h, 0);
    assert_eq!(m.call("GetEnhMetaFileBits", &[h, 0, 0]), data.len() as u32);
    // Open for writing: a sharing violation until the handle goes.
    const GENERIC_WRITE: u32 = 0x4000_0000;
    let write = |m: &mut Machine, name: &str| {
        crate::win32::kernel32::open_handle(&mut m.cpu, name, GENERIC_WRITE, 3, 3)
    };
    assert_eq!(write(&mut m, "C:\\A.EMF"), Err(32));
    let delete =
        |m: &mut Machine| crate::win32::kernel32::files::delete_file(&mut m.cpu, "C:\\A.EMF").err();
    assert_eq!(delete(&mut m), Some(5));
    // OpenFile's OF_DELETE gives 16 with error 5 and leaves it, with
    // the OFSTRUCT's size, nErrCode 5 and the path, as on Windows 98 SE
    // ("OpenFile OF_DELETE while a handle has it" in
    // results-win98se-86box.txt and results-pass-win98se-86box.txt).
    let (name, of) = (m.at + 0x600, m.at + 0x700);
    m.cpu.bus.guest_write_bytes(name, b"C:\\A.EMF\0");
    set_error(&mut m.cpu, NO_ERROR);
    let k = crate::win32::kernel32::files::open_file(&mut m.cpu, &[name, of, 0x200]);
    assert_eq!((k, crate::win32::last_error(&mut m.cpu)), (Some(16), 5));
    assert_eq!(m.cpu.bus.guest_read_8(of), 136);
    assert_eq!(m.cpu.bus.guest_read_16(of + 2), 5, "nErrCode");
    assert_eq!(m.cpu.bus.guest_read_8(of + 8), b'C');
    assert!(dir.join("A.EMF").exists());
    assert!(write(&mut m, "C:\\B.EMF").is_ok(), "that file was closed");
    assert_eq!(m.call("DeleteEnhMetaFile", &[h]), 1);
    // On the clipboard, the metafile and its file go with EmptyClipboard.
    let (h, _) = get(&mut m, "C:\\A.EMF");
    assert_ne!(h, 0);
    use crate::win32::user32::input as clip;
    assert_eq!(clip::open_clipboard(&mut m.cpu, &[0]), Some(1));
    let pid = gdi(&mut m.cpu).get(h).unwrap().pid;
    assert_ne!(pid, 0);
    assert_eq!(clip::set_clipboard_data(&mut m.cpu, &[14, h]), Some(h));
    // It outlives the program that put it there.
    super::process_ended(&mut m.cpu, pid);
    assert_eq!(m.call("GetObjectType", &[h]), 13);
    assert_eq!(delete(&mut m), Some(5));
    assert_eq!(clip::empty_clipboard(&mut m.cpu, &[]), Some(1));
    assert_eq!(m.call("GetObjectType", &[h]), 0);
    assert_eq!(delete(&mut m), None);
}

/// One metafile put on the clipboard as both enhanced metafile formats
/// goes when one of them is set again, as on Windows 98 SE (the probe's
/// "one in both formats, the first replaced"), and emptying the
/// clipboard after that deletes nothing twice.
#[test]
fn a_metafile_in_both_clipboard_formats_goes_with_either() {
    use crate::win32::user32::input as clip;
    let mut m = Machine::new("clip-both");
    let data = metafile(&[NULL_PEN, BLACK, SQUARE]);
    let h = m.load(&data);
    let other = m.load(&data);
    assert_eq!(clip::open_clipboard(&mut m.cpu, &[0]), Some(1));
    for format in [14, 0x8E] {
        let set = clip::set_clipboard_data(&mut m.cpu, &[format, h]);
        assert_eq!(set, Some(h));
    }
    let set = clip::set_clipboard_data(&mut m.cpu, &[14, other]);
    assert_eq!(set, Some(other));
    assert_eq!(m.call("GetObjectType", &[h]), 0);
    assert_eq!(m.call("GetObjectType", &[other]), 13);
    assert_eq!(clip::empty_clipboard(&mut m.cpu, &[]), Some(1));
    assert_eq!(m.call("GetObjectType", &[h]), 0);
    assert_eq!(m.call("GetObjectType", &[other]), 0);
}

/// IPicture::Render of a metafile puts the source rectangle, HIMETRIC
/// with y up, onto the destination, clipped to it (Windows 98 SE,
/// "Render" in fixtures/probe-enh-metafile, where the frame is 5000 by
/// 5000 and the square 10, 10 to 50, 50 of 100 by 100).
#[test]
fn a_pictures_source_rectangle_is_drawn_into_the_destination() {
    use crate::win32::oleaut32::picture;
    let mut m = Machine::new("render");
    let h = m.load(&metafile(&[NULL_PEN, BLACK, SQUARE]));
    let desc = m.words(0x400, &[16, 4, h, 0]);
    let iid = m.words(0x410, &[0x7BF8_0980, 0x101A_BF32, 0xAA00_BB8B, 0xAB0C_3000]);
    let out = m.words(0x420, &[0]);
    let made = picture::create_picture_indirect(&mut m.cpu, &[desc, iid, 1, out]);
    assert_eq!(made, Some(0));
    let pic = m.cpu.bus.guest_read_32(out);
    for (what, src, shown) in [
        (
            "all, y up",
            [0, 5000, 5000, -5000],
            ([10, 10, 50, 50], 1681),
        ),
        ("all, y down", [0, 0, 5000, 5000], ([10, 49, 50, 89], 1681)),
        (
            "left half",
            [0, 5000, 2500, -5000],
            ([20, 10, 99, 50], 3280),
        ),
        (
            "right half",
            [2500, 5000, 2500, -5000],
            ([0, 10, 2, 50], 123),
        ),
        ("top half", [0, 5000, 5000, -2500], ([10, 20, 50, 99], 3280)),
        (
            "twice its size",
            [0, 5000, 10000, -10000],
            ([5, 5, 24, 24], 400),
        ),
    ] {
        m.clear();
        let [xs, ys, cxs, cys] = src.map(|v: i32| v as u32);
        let args = [pic, m.hdc, 0, 0, 100, 100, xs, ys, cxs, cys, 0];
        assert_eq!(picture::render(&mut m.cpu, &args), Some(0), "{what}");
        assert_eq!(m.shown(), Some(shown), "{what}");
    }
}

/// BITBLT and STRETCHBLT records with a DIB leave error 87 on a top-down
/// section, at the DIB's size too, and on a new bottom-up one none the
/// first time and 87 after (Windows 98 SE, "BITBLT" and "STRETCHBLT ...
/// at its size" in fixtures/probe-enh-metafile/results-win98se-86box.txt
/// and "first BITBLT record into" in results-depth-win98se-86box.txt).
#[test]
fn a_blit_records_dib_leaves_error_87_on_a_top_down_section() {
    let mut m = Machine::new("blit-error");
    let header = [40, 1, 4, 24 << 16 | 1, 0, 0, 0, 0, 0, 0];
    let rows = [0x00FF_0000u32, 0x0000_FF00, 0x0000_00FF, 0];
    let mut bitblt = vec![0, 0, 50, 50, 10, 20, 1, 4, SRCCOPY, 0, 0];
    bitblt.extend([F1, 0, 0, F1, 0, 0, 0, 0, 100, 40, 140, 16]);
    let mut stretchblt = bitblt[..19].to_vec();
    stretchblt.extend([108, 40, 148, 16, 1, 4]);
    bitblt.extend(header);
    bitblt.extend(rows);
    stretchblt.extend(header);
    stretchblt.extend(rows);
    let hdc = m.call("CreateCompatibleDC", &[0]);
    let info = m.words(0x300, &[40, 64, 64, 24 << 16 | 1, 0, 0, 0, 0, 0, 0]);
    let section = m.call("CreateDIBSection", &[hdc, info, 0, m.at + 0x380, 0, 0]);
    m.call("SelectObject", &[hdc, section]);
    for (what, record, error) in [
        ("BITBLT", (76, &bitblt[..]), 0),
        ("STRETCHBLT", (77, &stretchblt[..]), 87),
    ] {
        let data = metafile(&[record]);
        let shown = Some(([10, 20, 10, 23], 4));
        assert_eq!(m.play(&data, FULL), ((1, 87), shown), "{what}");
        let h = m.load(&data);
        let rect = m.words(0x200, &FULL.map(|v| v as u32));
        let played = m.result("PlayEnhMetaFile", &[hdc, h, rect]);
        assert_eq!(played, (1, error), "{what}, bottom-up");
        m.call("DeleteEnhMetaFile", &[h]);
    }
}

/// A BITBLT record of an 8-bit DIB into a bitmap of the 16-bit desktop
/// gets no exemption for its depth, as a STRETCHDIBITS record of it does:
/// it leaves no error the first time and 87 after, as on Windows 98 SE
/// ("BITBLT record of 8 bits into a bitmap: err 0, again 87" and
/// "STRETCHDIBITS record of 8 bits into a bitmap: err 0, again 0" in
/// fixtures/probe-enh-metafile/results-depth-win98se-86box.txt), and a
/// SETDIBITSTODEVICE record at twice its size follows the STRETCHDIBITS
/// record's rule ("SETDIBITSTODEVICE record of 8 bits at twice its
/// size into a bitmap: err 0, again 0" and "of 32 bits at twice its
/// size into a bitmap: err 0, again 87").
#[test]
fn a_blit_record_of_8_bits_gets_no_exemption_for_its_depth() {
    let mut m = Machine::new("blit-8");
    set_depth(&mut m, 16);
    let mut header = vec![40, 4, 2, 8 << 16 | 1, 0, 0, 0, 0, 256, 0];
    header.extend((0..256u32).map(|i| i * 0x01_0101));
    let mut bitblt = vec![10, 10, 13, 11, 10, 10, 4, 2, SRCCOPY, 0, 0];
    bitblt.extend([F1, 0, 0, F1, 0, 0, 0, 0, 100, 1064, 1164, 8]);
    bitblt.extend(&header);
    bitblt.extend([0, 0]);
    let mut stretch = vec![10, 10, 14, 11, 10, 10, 0, 0, 4, 2, 80, 1064, 1144, 8, 0];
    stretch.extend([SRCCOPY, 5, 2]);
    stretch.extend(&header);
    stretch.extend([0, 0]);
    // A SETDIBITSTODEVICE record played at twice its size follows the
    // call's rule for its depth ("SETDIBITSTODEVICE record of 8 bits at
    // twice its size into").
    let mut set = vec![10, 10, 13, 11, 10, 10, 0, 0, 4, 2, 76];
    set.extend([1064, 1140, 8, 0, 0, 2]);
    set.extend(&header);
    set.extend([0, 0]);
    let mut deep = vec![10, 10, 13, 11, 10, 10, 0, 0, 4, 2, 76, 40, 116, 32, 0, 0, 2];
    deep.extend([40, 4, 2, 32 << 16 | 1, 0, 0, 0, 0, 0, 0]);
    deep.extend([0; 8]);
    for (what, record, errors, frame) in [
        ("BITBLT", (76, &bitblt[..]), [0, 87], FULL),
        ("STRETCHDIBITS", (81, &stretch[..]), [0, 0], FULL),
        ("SETDIBITSTODEVICE", (80, &set[..]), [0, 0], TWICE),
        ("SETDIBITSTODEVICE 32", (80, &deep[..]), [0, 87], TWICE),
    ] {
        let data = metafile(&[record]);
        let hdc = m.call("CreateCompatibleDC", &[0]);
        let bitmap = m.call("CreateBitmap", &[64, 64, 1, 16, 0]);
        m.call("SelectObject", &[hdc, bitmap]);
        let h = m.load(&data);
        let rect = m.words(0x200, &frame.map(|v| v as u32));
        for error in errors {
            let played = m.result("PlayEnhMetaFile", &[hdc, h, rect]);
            assert_eq!(played, (1, error), "{what}");
        }
        m.call("DeleteEnhMetaFile", &[h]);
    }
}

/// A row of `n` 24-bit pixels, pixel k white but for bit k, as the
/// probe's sweep has them: the words of its bits.
fn bit_pixels(n: usize) -> Vec<u32> {
    let mut bytes: Vec<u8> = (0..n)
        .flat_map(|k| (!(1u32 << k) & 0xFF_FFFF).to_le_bytes()[..3].to_vec())
        .collect();
    bytes.resize(bytes.len().next_multiple_of(4), 0);
    bytes
        .chunks(4)
        .map(|c| u32::from_le_bytes(c.try_into().unwrap()))
        .collect()
}

impl Machine {
    /// StretchDIBits of `bit_pixels(s)` to `d` pixels across, or down
    /// from a column whose rows are a doubleword each, in stretch mode
    /// `mode`: the source pixels each pixel shows, as bits.
    fn sweep(&mut self, s: usize, d: i32, down: bool, mode: u32) -> Vec<u32> {
        self.clear();
        self.call("SetStretchBltMode", &[self.hdc, mode]);
        let (bits, header) = if down {
            // Bottom-up: the last pixel first.
            let rows: Vec<u32> = (0..s).rev().map(|k| !(1u32 << k) & 0xFF_FFFF).collect();
            (rows, [40, 1, s as u32, 24 << 16 | 1, 0, 0, 0, 0, 0, 0])
        } else {
            (
                bit_pixels(s),
                [40, s as u32, 1, 24 << 16 | 1, 0, 0, 0, 0, 0, 0],
            )
        };
        let info = self.words(0x300, &header);
        let at = self.words(0x400, &bits);
        let (w, h, sw, sh) = if down {
            (1, d as u32, 1, s as u32)
        } else {
            (d as u32, 1, s as u32, 1)
        };
        let args = [self.hdc, 10, 40, w, h, 0, 0, sw, sh, at, info, 0, SRCCOPY];
        assert_eq!(self.call("StretchDIBits", &args), sh);
        (0..d)
            .map(|i| {
                let (x, y) = if down { (10, 40 + i) } else { (10 + i, 40) };
                // The pixel's bits as they are in memory, cleared ones set.
                let c = self.pixel(x, y);
                !((c & 0xFF) << 16 | (c & 0xFF00) | c >> 16) & 0xFF_FFFF
            })
            .collect()
    }
}

/// The source pixels StretchDIBits shows where it grows or shrinks a
/// picture: those Windows 98 SE shows, across and down, for growing and
/// shrinking by one pixel too (the probe's sweep, COLORONCOLOR, 8
/// pixels).
#[test]
fn stretches_show_the_pixels_windows_98_does() {
    let mut m = Machine::new("stretch-picks");
    for (down, d, shown) in [
        (false, 1, vec![7]),
        (false, 3, vec![2, 5, 7]),
        (false, 5, vec![1, 2, 4, 6, 7]),
        (false, 7, vec![0, 1, 2, 3, 4, 5, 6]),
        (false, 9, vec![0, 1, 2, 3, 4, 5, 6, 7, 7]),
        (false, 10, vec![0, 1, 1, 2, 3, 4, 5, 5, 6, 7]),
        (false, 13, vec![0, 0, 1, 2, 2, 3, 3, 4, 5, 5, 6, 7, 7]),
        (true, 3, vec![2, 4, 7]),
        (true, 5, vec![1, 2, 4, 5, 7]),
        (true, 10, vec![0, 1, 2, 2, 3, 4, 5, 6, 6, 7]),
        (true, 13, vec![0, 0, 1, 2, 2, 3, 4, 4, 5, 5, 6, 7, 7]),
    ] {
        let bits: Vec<u32> = shown.iter().map(|k| 1 << k).collect();
        assert_eq!(m.sweep(8, d, down, 3), bits, "8 to {d}, down {down}");
    }
}

/// StretchBlt from a DIB section of `ws` by `hs` pixels, pixel k (across,
/// then down) grey but for bit k, into another at `wd` by `hd`, in
/// stretch mode `mode`: the source pixels each pixel shows, as bits.
fn pick_more(m: &mut Machine, s: (u32, u32), d: (u32, u32), mode: u32) -> Vec<u32> {
    pick_between(m, s, d, mode, false, Blt::Plain)
}

/// How `pick_between` stretches: plainly, the target running back across
/// (into the columns 1 to `wd`, as Windows draws a target running from
/// `wd` to 0) or down (the rows 1 to `hd`), the source running back
/// across, or through NOTSRCCOPY.
#[derive(Clone, Copy, PartialEq)]
enum Blt {
    Plain,
    Mirrored,
    MirroredDown,
    SourceMirrored,
    NotSrc,
}

/// A display DC that CreateDCA makes.
fn display_dc(m: &mut Machine) -> u32 {
    let display = [u32::from_le_bytes(*b"DISP"), u32::from_le_bytes(*b"LAY\0")];
    let name = m.words(0x280, &display);
    m.call("CreateDCA", &[name, 0, 0, 0])
}

/// `pick_more` between DIB sections, or if `bitmaps` between bitmaps of
/// the screen's format.
fn pick_between(
    m: &mut Machine,
    (ws, hs): (u32, u32),
    (wd, hd): (u32, u32),
    mode: u32,
    bitmaps: bool,
    how: Blt,
) -> Vec<u32> {
    let make = |m: &mut Machine, w: u32, h: u32| {
        let dc = m.call("CreateCompatibleDC", &[0]);
        let header = [40, w, h.wrapping_neg(), 24 << 16 | 1, 0, 0, 0, 0, 0, 0];
        let info = m.words(0x300, &header);
        let bitmap = if bitmaps {
            let screen = display_dc(m);
            let bitmap = m.call("CreateCompatibleBitmap", &[screen, w, h]);
            m.call("DeleteDC", &[screen]);
            bitmap
        } else {
            m.call("CreateDIBSection", &[dc, info, 0, m.at + 0x380, 0, 0])
        };
        m.call("SelectObject", &[dc, bitmap]);
        (dc, info)
    };
    let (from, info) = make(m, ws, hs);
    let stride = (ws * 3).next_multiple_of(4) as usize;
    let mut bytes = vec![0u8; stride * hs as usize];
    for k in 0..ws * hs {
        let at = (k / ws) as usize * stride + (k % ws) as usize * 3;
        bytes[at..at + 3].fill(!(1u8 << k));
    }
    let words: Vec<u32> = bytes
        .chunks(4)
        .map(|c| u32::from_le_bytes(c.try_into().unwrap()))
        .collect();
    let bits = m.words(0x400, &words);
    let args = [from, 0, 0, ws, hs, 0, 0, 0, hs, bits, info, 0];
    m.call("SetDIBitsToDevice", &args);
    let (to, _) = make(m, 16, 16);
    m.call("PatBlt", &[to, 0, 0, 16, 16, 0x00FF_0062]);
    m.call("SetStretchBltMode", &[to, mode]);
    let back = |n: u32| n.wrapping_neg();
    let (x, y, w, h, sx, sw, rop) = match how {
        Blt::Plain => (0, 0, wd, hd, 0, ws, SRCCOPY),
        Blt::Mirrored => (wd, 0, back(wd), hd, 0, ws, SRCCOPY),
        Blt::MirroredDown => (0, hd, wd, back(hd), 0, ws, SRCCOPY),
        Blt::SourceMirrored => (0, 0, wd, hd, ws - 1, back(ws), SRCCOPY),
        Blt::NotSrc => (0, 0, wd, hd, 0, ws, NOTSRCCOPY),
    };
    let args = [to, x, y, w, h, from, sx, 0, sw, hs, rop];
    m.call("StretchBlt", &args);
    let (left, top) = match how {
        Blt::Mirrored => (1, 0),
        Blt::MirroredDown => (0, 1),
        _ => (0, 0),
    };
    let shown = (0..wd * hd)
        .map(|i| !m.call("GetPixel", &[to, left + i % wd, top + i / wd]) & 0xFF)
        .collect();
    m.call("DeleteDC", &[from]);
    m.call("DeleteDC", &[to]);
    shown
}

/// Between DIB sections, a stretch by one pixel leaves the last pixel
/// out and merges none only if it stretches neither way by more: shrunk
/// 2 to 1 down while 4 to 2 across, it shows the second row and, in
/// BLACKONWHITE, merges both ("pick more section to section", in
/// results-printer-win98se-86box.txt).
#[test]
fn a_shrink_by_one_pixel_picks_as_others_do_if_the_other_way_stretches_more() {
    let mut m = Machine::new("stretch-both-ways");
    let b = |groups: &[&[u32]]| -> Vec<u32> {
        groups
            .iter()
            .map(|g| g.iter().map(|k| 1 << k).sum())
            .collect()
    };
    for (s, d, mode, shown) in [
        ((4, 2), (2, 1), 3, b(&[&[5], &[7]])),
        ((4, 2), (4, 1), 3, b(&[&[0], &[1], &[2], &[3]])),
        ((2, 4), (1, 2), 3, b(&[&[3], &[7]])),
        ((2, 2), (4, 1), 3, b(&[&[2], &[2], &[3], &[3]])),
        ((2, 2), (3, 1), 3, b(&[&[0], &[1], &[1]])),
        ((2, 4), (3, 2), 3, b(&[&[2], &[2], &[3], &[6], &[6], &[7]])),
        ((2, 3), (1, 1), 3, b(&[&[5]])),
        ((4, 2), (2, 1), 1, b(&[&[0, 1, 4, 5], &[2, 3, 6, 7]])),
        ((2, 2), (4, 1), 1, b(&[&[0, 2], &[0, 2], &[1, 3], &[1, 3]])),
        ((4, 2), (3, 1), 1, b(&[&[0], &[1], &[2]])),
    ] {
        let what = format!("{s:?} to {d:?}, mode {mode}");
        assert_eq!(pick_more(&mut m, s, d, mode), shown, "{what}");
    }
}

/// Between bitmaps of the screen's format a BLACKONWHITE shrink merges
/// on the S3 ViRGE's 24-bit desktop and not on the S3 Trio64's 32-bit
/// one ("pick more bitmap to bitmap BLACKONWHITE 4x2 to 2x1: 0145 2367"
/// in results-depth-win98se-86box.txt, ": 5 7" in
/// results-depth-trio64-win98se-86box.txt): every such line of those
/// desktops, in COLORONCOLOR too, each target pixel's source pixels.
#[test]
fn a_shrink_between_bitmaps_merges_on_the_24_bit_desktop() {
    let logs = [
        (
            32,
            include_str!(
                "../../../fixtures/probe-enh-metafile/results-depth-trio64-win98se-86box.txt"
            ),
        ),
        (
            24,
            include_str!("../../../fixtures/probe-enh-metafile/results-depth-win98se-86box.txt"),
        ),
    ];
    let mut m = Machine::new("stretch-bitmaps-merge");
    let mut lines = 0;
    for (bits, log) in logs {
        if bits == 24 {
            // The ViRGE's True Color is 24 bits.
            *m.cpu.bus.vga.adapter = crate::video::adapter::Adapter::S3Virge;
            m.cpu.bus.win32.desktop_depth = crate::config::DesktopDepth::TrueColor24;
            crate::win32::user32::paint::ensure_desktop(&mut m.cpu);
        } else {
            set_depth(&mut m, bits);
        }
        let screen = display_dc(&mut m);
        assert_eq!(m.call("GetDeviceCaps", &[screen, 12]), bits);
        m.call("DeleteDC", &[screen]);
        let at = format!("ChangeDisplaySettings to {bits} bits: 0");
        let section = log.split(at.as_str()).nth(1).unwrap();
        let section = section.split("ChangeDisplaySettings").next().unwrap();
        let prefix = "pick more bitmap to bitmap ";
        for line in section
            .lines()
            .filter_map(|l| l.trim_end().strip_prefix(prefix))
        {
            let (case, shown) = line.split_once(": ").unwrap();
            let mut words = case.split(' ');
            let mode = match words.next().unwrap() {
                "BLACKONWHITE" => 1,
                "COLORONCOLOR" => 3,
                other => panic!("{other}"),
            };
            let size = |w: &str| {
                let (x, y) = w.split_once('x').unwrap();
                (x.parse().unwrap(), y.parse().unwrap())
            };
            let from = size(words.next().unwrap());
            let to = size(words.nth(1).unwrap());
            let want: Vec<u32> = shown
                .split(' ')
                .map(|g| g.bytes().fold(0, |b, d| b | 1 << (d - b'0')))
                .collect();
            let got = pick_between(&mut m, from, to, mode, true, Blt::Plain);
            assert_eq!(got, want, "{bits} bits: {line}");
            lines += 1;
        }
    }
    assert_eq!(lines, 104);
}

/// The probe's sweep into a target of the depth `sweep_targets` in
/// emfprb.c makes: `s` pixels, pixel k blue and green F8 and red k * 8,
/// drawn by StretchBlt from a bitmap of the screen's format (`blt`) or
/// by StretchDIBits into `d` pixels across or `down` from (10, 40) or
/// (40, 10) of `to`, after WHITENESS: each pixel's red / 8, as the
/// probe's line has it.
fn sweep_into(m: &mut Machine, to: u32, blt: bool, s: u32, d: u32, down: bool) -> Vec<u32> {
    let code = |k: u32| 0xF8F8 | k << 19;
    let (header, bits) = if down {
        // A row a doubleword, bottom-up.
        let rows: Vec<u32> = (0..s).rev().map(code).collect();
        ([40, 1, s, 24 << 16 | 1, 0, 0, 0, 0, 0, 0], rows)
    } else {
        let mut bytes: Vec<u8> = (0..s)
            .flat_map(|k| code(k).to_le_bytes()[..3].to_vec())
            .collect();
        bytes.resize(bytes.len().next_multiple_of(4), 0);
        let words = bytes
            .chunks(4)
            .map(|c| u32::from_le_bytes(c.try_into().unwrap()))
            .collect();
        ([40, s, 1, 24 << 16 | 1, 0, 0, 0, 0, 0, 0], words)
    };
    let info = m.words(0x300, &header);
    let at = m.words(0x400, &bits);
    m.call("PatBlt", &[to, 0, 0, 100, 100, 0x00FF_0062]);
    let (x, y, w, h, sw, sh) = if down {
        (40, 10, 1, d, 1, s)
    } else {
        (10, 40, d, 1, s, 1)
    };
    if blt {
        let screen = display_dc(m);
        let from = m.call("CreateCompatibleDC", &[screen]);
        let bitmap = m.call("CreateCompatibleBitmap", &[screen, sw, sh]);
        m.call("SelectObject", &[from, bitmap]);
        let set = [from, 0, 0, sw, sh, 0, 0, 0, sh, at, info, 0];
        m.call("SetDIBitsToDevice", &set);
        m.call("StretchBlt", &[to, x, y, w, h, from, 0, 0, sw, sh, SRCCOPY]);
        m.call("DeleteDC", &[from]);
        m.call("DeleteObject", &[bitmap]);
        m.call("DeleteDC", &[screen]);
    } else {
        let args = [to, x, y, w, h, 0, 0, sw, sh, at, info, 0, SRCCOPY];
        m.call("StretchDIBits", &args);
    }
    (0..d)
        .map(|i| {
            let (px, py) = if down { (40, 10 + i) } else { (10 + i, 40) };
            (m.call("GetPixel", &[to, px, py]) & 0xFF) >> 3
        })
        .collect()
}

/// StretchBlt from a bitmap of the screen's format and StretchDIBits
/// into a bottom-up 24-bit DIB section and into such a bitmap show the
/// pixels Windows 98 SE shows, and merge the same in BLACKONWHITE, on
/// the S3 ViRGE's 24-bit desktop and the S3 Trio64's 32-bit one: every
/// "sweep bitmap" and "sweep bottom-up" line of StretchBlt and
/// StretchDIBits of those desktops, 1 to 3 times 5, 8 and 13 pixels, but
/// four of #4681 ("sweep bitmap StretchBlt BLACKONWHITE across 8 to 4: 0
/// 2 4 6", the ViRGE merging, "1 3 5 7" on the Trio64, in
/// results-depth-win98se-86box.txt and
/// results-depth-trio64-win98se-86box.txt).
#[test]
fn stretches_on_the_24_and_32_bit_desktops_show_what_windows_98_does() {
    let logs = [
        (
            32,
            include_str!(
                "../../../fixtures/probe-enh-metafile/results-depth-trio64-win98se-86box.txt"
            ),
        ),
        (
            24,
            include_str!("../../../fixtures/probe-enh-metafile/results-depth-win98se-86box.txt"),
        ),
    ];
    let mut m = Machine::new("sweeps-deep");
    let (mut lines, mut left_out) = (0, 0);
    for (bits, log) in logs {
        if bits == 24 {
            *m.cpu.bus.vga.adapter = crate::video::adapter::Adapter::S3Virge;
            m.cpu.bus.win32.desktop_depth = crate::config::DesktopDepth::TrueColor24;
            crate::win32::user32::paint::ensure_desktop(&mut m.cpu);
        } else {
            set_depth(&mut m, bits);
        }
        let screen = display_dc(&mut m);
        assert_eq!(m.call("GetDeviceCaps", &[screen, 12]), bits);
        // The targets: a bottom-up 24-bit section and a bitmap of the
        // screen's format, 100 by 100 each, in memory DCs.
        let section = m.call("CreateCompatibleDC", &[screen]);
        let info = m.words(0x300, &[40, 100, 100, 24 << 16 | 1, 0, 0, 0, 0, 0, 0]);
        let up = m.call("CreateDIBSection", &[section, info, 0, m.at + 0x380, 0, 0]);
        m.call("SelectObject", &[section, up]);
        let bitmap = m.call("CreateCompatibleDC", &[screen]);
        let ddb = m.call("CreateCompatibleBitmap", &[screen, 100, 100]);
        m.call("SelectObject", &[bitmap, ddb]);
        m.call("DeleteDC", &[screen]);
        let at = format!("ChangeDisplaySettings to {bits} bits: 0");
        let part = log.split(at.as_str()).nth(1).unwrap();
        let part = part.split("ChangeDisplaySettings").next().unwrap();
        for line in part
            .lines()
            .filter_map(|l| l.trim_end().strip_prefix("sweep "))
        {
            let (case, shown) = line.split_once(": ").unwrap();
            let words: Vec<&str> = case.split(' ').collect();
            let [target, how, mode, way, s, "to", d] = words[..] else {
                continue;
            };
            let blt = match how {
                "StretchBlt" => true,
                "StretchDIBits" => false,
                _ => continue,
            };
            let to = match target {
                "bitmap" => bitmap,
                "bottom-up" => section,
                _ => continue,
            };
            let mode = match mode {
                "BLACKONWHITE" => 1,
                "COLORONCOLOR" => 3,
                other => panic!("{other}"),
            };
            m.call("SetStretchBltMode", &[to, mode]);
            let (s, d) = (s.parse().unwrap(), d.parse().unwrap());
            // Four shrinks between such bitmaps that the Trio64's driver
            // picks its own way on the 32-bit desktop, its first pixel
            // one source pixel back (#4681).
            let driver = [(5, 2), (13, 2), (13, 3), (13, 9)];
            if bits == 32
                && blt
                && target == "bitmap"
                && way == "across"
                && driver.contains(&(s, d))
            {
                left_out += 1;
                continue;
            }
            let want: Vec<u32> = shown.split(' ').map(|v| v.parse().unwrap()).collect();
            let got = sweep_into(&mut m, to, blt, s, d, way == "down");
            assert_eq!(got, want, "{bits} bits: {line}");
            lines += 1;
        }
        for h in [section, bitmap] {
            m.call("DeleteDC", &[h]);
        }
        m.call("DeleteObject", &[up]);
        m.call("DeleteObject", &[ddb]);
    }
    assert_eq!((lines, left_out), (2 * 16 * 78 - 8, 8));
}

/// Between bitmaps of the screen's format on the 32-bit desktop, a
/// shrink mirrored or through NOTSRCCOPY merges in BLACKONWHITE, where
/// one through SRCCOPY not mirrored picks; mirrored, it turns the source
/// round before it picks, so the first pixel shows source pixel 2 of 4,
/// not 3 ("merge more 32 bits bitmap to bitmap COLORONCOLOR 4x1 to 2x1
/// mirrored: - 2 0", "BLACKONWHITE 4x2 to 2x1 mirrored: - 2367 0145",
/// "BLACKONWHITE 4x2 to 2x1 NOTSRCCOPY: 2367 0145" in
/// results-depth-trio64-win98se-86box.txt).
#[test]
fn a_shrink_mirrored_or_not_through_srccopy_merges_between_bitmaps() {
    let mut m = Machine::new("stretch-mirrored-merge");
    set_depth(&mut m, 32);
    let got = pick_between(&mut m, (4, 1), (2, 1), 3, true, Blt::Mirrored);
    assert_eq!(got, [1 << 2, 1 << 0], "COLORONCOLOR mirrored");
    let got = pick_between(&mut m, (4, 2), (2, 1), 1, true, Blt::Mirrored);
    assert_eq!(got, [0xCC, 0x33], "BLACKONWHITE mirrored");
    // NOTSRCCOPY turns the merged pixel's bits round.
    let got = pick_between(&mut m, (4, 2), (2, 1), 1, true, Blt::NotSrc);
    assert_eq!(got, [0xCC, 0x33], "BLACKONWHITE NOTSRCCOPY");
    let got = pick_between(&mut m, (4, 2), (2, 1), 1, true, Blt::Plain);
    assert_eq!(got, [1 << 5, 1 << 7], "BLACKONWHITE");
}

/// A stretch of the probe's (`shrink_from`): the source's size and the
/// target's, whether both run right to left, the stretch mode and the
/// raster operation.
#[derive(Clone, Copy, Debug)]
struct Shrink {
    from: (u32, u32),
    to: (u32, u32),
    back: bool,
    mode: u32,
    rop: u32,
}

/// A BLACKONWHITE shrink from a DIB or a DIB section merges the pixels it
/// leaves out where Windows 98 SE does, mostly where their format changes
/// (`draw::shrinks_unmerged`): every SRCCOPY and SRCAND column of the
/// probe on the Trio64's desktops and the ViRGE's 24-bit one, and of its
/// "more" lines, RLE8 DIBs among them, the shrink not mirrored, with both
/// sides mirrored, and one pixel less and more in COLORONCOLOR, which
/// shows whether it leaves out or repeats the last. 3-D Ultra Pinball
/// shrinks its table from an 8-bit section, and merged indices were streaks
/// of other colors.
#[test]
fn a_shrink_from_a_section_merges_where_the_format_changes() {
    let trio =
        include_str!("../../../fixtures/probe-stretch-sections/results-trio64-win98se-86box.txt");
    let virge = include_str!("../../../fixtures/probe-stretch-sections/results-win98se-86box.txt");
    let plain = Shrink {
        from: (4, 2),
        to: (2, 1),
        back: false,
        mode: 1,
        rop: SRCCOPY,
    };
    let and = Shrink {
        rop: 0x0088_00C6,
        ..plain
    };
    let back = Shrink {
        back: true,
        ..plain
    };
    let by_one = Shrink {
        from: (5, 1),
        to: (4, 1),
        mode: 3,
        ..plain
    };
    let longer = Shrink {
        from: (4, 1),
        to: (5, 1),
        ..by_one
    };
    let mut m = Machine::new("stretch-sections-merge");
    let (mut first, mut more) = (0, 0);
    for (bits, log) in [(8, trio), (16, trio), (32, trio), (24, virge)] {
        if bits == 24 {
            // The ViRGE's True Color is 24 bits.
            *m.cpu.bus.vga.adapter = crate::video::adapter::Adapter::S3Virge;
            m.cpu.bus.win32.desktop_depth = crate::config::DesktopDepth::TrueColor24;
            crate::win32::user32::paint::ensure_desktop(&mut m.cpu);
        } else {
            set_depth(&mut m, bits);
        }
        let part = log.split(&format!("desktop {bits} bits")).nth(1).unwrap();
        for line in part.lines().skip(1) {
            if line.starts_with("desktop") || line == "done" {
                break;
            }
            let (case, shown) = line.split_once(": ").unwrap();
            // The columns after the first part's COLORONCOLOR, or of a
            // "more" line, and the shrinks they are of.
            let (case, shown, columns, count) = match case.strip_prefix("more ") {
                // PatBlt fills its section with other indices than on
                // Windows (#5337).
                Some(case) if case.contains("8 other") => continue,
                Some(case) => {
                    let columns = vec![(0, plain), (2, back), (8, by_one), (11, longer)];
                    (case, shown, columns, &mut more)
                }
                None => {
                    let shown = shown.split_once(" | ").unwrap().1;
                    (case, shown, vec![(0, plain), (1, and)], &mut first)
                }
            };
            let shown: Vec<&str> = shown.split(", ").collect();
            let way = match case.starts_with("StretchDIBits ") {
                true => Way::Given,
                false => Way::Dc,
            };
            let (from, to) = case
                .trim_start_matches("StretchDIBits ")
                .split_once(" to ")
                .unwrap();
            for (column, how) in columns {
                let got = shrink_from(&mut m, from, to, way, how);
                assert_eq!(got, shown[column], "{bits} bits, {case}, column {column}");
                *count += 1;
            }
        }
    }
    assert_eq!((first, more), (840, 1040));
}

/// A DIB that an enhanced metafile's STRETCHBLT record has is stretched as
/// pixels of the target's own kind, whatever its format, as Windows 98 SE
/// does it: each such line of the probe on the ViRGE's desktops. Main
/// merged the pixels a shrink left out into sections and windows.
#[test]
fn a_metafiles_blit_stretches_as_pixels_of_the_targets_kind() {
    let log = include_str!("../../../fixtures/probe-stretch-sections/reach-win98se-86box.txt");
    let plain = Shrink {
        from: (4, 2),
        to: (2, 1),
        back: false,
        mode: 1,
        rop: SRCCOPY,
    };
    let and = Shrink {
        rop: 0x0088_00C6,
        ..plain
    };
    let color = Shrink { mode: 3, ..plain };
    let by_one = Shrink {
        from: (5, 1),
        to: (4, 1),
        ..color
    };
    let longer = Shrink {
        from: (4, 1),
        to: (5, 1),
        ..color
    };
    let mut m = Machine::new("metafile-blit-stretch");
    let mut count = 0;
    for bits in [8, 16, 24] {
        if bits == 24 {
            // The ViRGE's True Color is 24 bits.
            *m.cpu.bus.vga.adapter = crate::video::adapter::Adapter::S3Virge;
            m.cpu.bus.win32.desktop_depth = crate::config::DesktopDepth::TrueColor24;
            crate::win32::user32::paint::ensure_desktop(&mut m.cpu);
        } else {
            set_depth(&mut m, bits);
        }
        let part = log.split(&format!("desktop {bits} bits")).nth(1).unwrap();
        let part = part.split("desktop ").next().unwrap();
        for line in part.lines() {
            let Some(line) = line.strip_prefix("record STRETCHBLT of ") else {
                continue;
            };
            let (kinds, shown) = line.split_once(": ").unwrap();
            let (from, to) = kinds.split_once(" to ").unwrap();
            if from == "RLE8" {
                continue;
            }
            for (how, shown) in [plain, and, color, by_one, longer]
                .into_iter()
                .zip(shown.split(", "))
            {
                let got = shrink_from(&mut m, from, to, Way::Record, how);
                assert_eq!(got, shown, "{bits} bits, {kinds}, {how:?}");
                count += 1;
            }
        }
    }
    assert_eq!(count, 3 * 5 * 7 * 5);
}

/// How the probe's shrinks are made: from a DC, with StretchDIBits, or by
/// playing a STRETCHBLT record.
#[derive(Clone, Copy, PartialEq)]
enum Way {
    Dc,
    Given,
    Record,
}

/// An enhanced metafile that sets the stretch mode and has a STRETCHBLT
/// record of the DIB with the header and table `info` and the pixels
/// `bits`, from its top left corner.
fn blit_record(how: Shrink, info: &[u32], bits: &[u32]) -> Vec<u32> {
    const SETSTRETCHBLTMODE: u32 = 21;
    const STRETCHBLT: u32 = 77;
    /// The record up to its DIB, in bytes.
    const HEAD: u32 = 108;
    let ((sw, sh), (dw, dh)) = (how.from, how.to);
    let (one, size) = (1f32.to_bits(), 4 * info.len() as u32);
    let mut blit = vec![0, 0, dw - 1, dh - 1, 0, 0, dw, dh, how.rop, 0, 0];
    blit.extend([one, 0, 0, one, 0, 0, 0xFF_FFFF, 0]);
    blit.extend([HEAD, size, HEAD + size, 4 * bits.len() as u32, sw, sh]);
    blit.extend(info.iter().chain(bits));
    metafile(&[(SETSTRETCHBLTMODE, &[how.mode]), (STRETCHBLT, &blit)])
}

/// The shrink `how` from the probe's kind `from` to the kind `to`: which
/// source pixels, counted across, then down, each target pixel has, as the
/// probe writes it.
fn shrink_from(m: &mut Machine, from: &str, to: &str, way: Way, how: Shrink) -> String {
    let ((sw, sh), (dw, dh)) = (how.from, how.to);
    let across = |size: u32| match how.back {
        true => (size - 1, size.wrapping_neg()),
        false => (0, size),
    };
    let ((tx, tw), (sx, fw)) = (across(dw), across(sw));
    let screen = display_dc(m);
    let make = |m: &mut Machine, kind: &str| {
        if kind == "window" {
            return (screen, 0, 0);
        }
        let dc = m.call("CreateCompatibleDC", &[screen]);
        let bitmap = if kind == "bitmap" {
            m.call("CreateCompatibleBitmap", &[screen, 8, 8])
        } else if kind == "mono" {
            m.call("CreateBitmap", &[8, 8, 1, 1, 0])
        } else {
            let bits: u32 = kind.split(' ').next().unwrap().parse().unwrap();
            let fields = if kind == "16 565" { 3 } else { 0 };
            let mut info = vec![40, 8, 8, bits << 16 | 1, fields, 0, 0, 0, 0, 0];
            if fields == 3 {
                info.extend([0xF800, 0x07E0, 0x001F]);
            } else if bits <= 8 {
                let last = (1 << bits) - 1;
                info.extend((0..=last).map(|i| (i * 255 / last) * 0x01_0101));
            }
            let info = m.words(0x400, &info);
            m.call("CreateDIBSection", &[dc, info, 0, m.at + 0x380, 0, 0])
        };
        m.call("SelectObject", &[dc, bitmap]);
        let pixels = m.cpu.bus.guest_read_32(m.at + 0x380);
        (dc, bitmap, pixels)
    };
    let (to_dc, to_bitmap, _) = make(m, to);
    let rle = from == "RLE8";
    let (from_dc, from_bitmap, pixels) = make(m, if rle { "8" } else { from });
    // The codes go past the header and its color table, whose biCompression
    // (BI_RLE8) and biSizeImage they change.
    let codes = m.at + 0x900;
    if rle {
        m.words(0x410, &[1, rle_but_one(None).len() as u32]);
    }
    let bits = if rle { codes } else { pixels };
    let (white, black) = (0x00FF_0062, 0x42);
    let mut shown = vec![String::new(); (dw * dh) as usize];
    // What all white pixels give, which is a gray from 5:5:5 bits.
    let mut blank = vec![0; shown.len()];
    for k in std::iter::once(None).chain((0..sw * sh).map(Some)) {
        let dark = k.map(|k| (k % sw, k / sw));
        m.call("PatBlt", &[from_dc, 0, 0, 8, 8, white]);
        if let Some((x, y)) = dark {
            m.call("PatBlt", &[from_dc, x, y, 1, 1, black]);
        }
        if rle {
            m.cpu.bus.guest_write_bytes(codes, &rle_but_one(dark));
        }
        m.call("PatBlt", &[to_dc, 0, 0, 8, 8, white]);
        m.call("SetStretchBltMode", &[to_dc, how.mode]);
        if way == Way::Record {
            let words = |m: &mut Machine, at: u32, n: u32| -> Vec<u32> {
                (0..n)
                    .map(|i| m.cpu.bus.guest_read_32(at + 4 * i))
                    .collect()
            };
            let depth = m.cpu.bus.guest_read_32(m.at + 0x40C) >> 16;
            let colors = match depth {
                8 => 256,
                _ if from == "16 565" => 3,
                _ => 0,
            };
            let info = words(m, m.at + 0x400, 10 + colors);
            let dib = words(m, pixels, 8 * depth / 4);
            let data = blit_record(how, &info, &dib);
            let h = m.load(&data);
            let rect = m.words(0x200, &FULL.map(|v| v as u32));
            m.call("PlayEnhMetaFile", &[to_dc, h, rect]);
            m.call("DeleteEnhMetaFile", &[h]);
        } else if way == Way::Given {
            let info = m.at + 0x400;
            let up = 8 - sh;
            let args = [to_dc, tx, 0, tw, dh, sx, up, fw, sh, bits, info, 0, how.rop];
            m.call("StretchDIBits", &args);
        } else {
            let args = [to_dc, tx, 0, tw, dh, from_dc, sx, 0, fw, sh, how.rop];
            m.call("StretchBlt", &args);
        }
        for (i, (shown, blank)) in (0u32..).zip(shown.iter_mut().zip(&mut blank)) {
            let color = m.call("GetPixel", &[to_dc, i % dw, i / dw]);
            match k {
                None => *blank = color,
                Some(k) if color != *blank => *shown += &k.to_string(),
                Some(_) => {}
            }
        }
    }
    for (dc, bitmap) in [(from_dc, from_bitmap), (to_dc, to_bitmap)] {
        if dc != screen {
            m.call("DeleteDC", &[dc]);
            m.call("DeleteObject", &[bitmap]);
        }
    }
    m.call("DeleteDC", &[screen]);
    shown.join(" ")
}

/// The codes of the probe's RLE8 DIB: 8 by 8 pixels of index 255, each a
/// run of its own, but for the pixel `dark`, across and down from the top,
/// of index 0.
fn rle_but_one(dark: Option<(u32, u32)>) -> Vec<u8> {
    let mut codes: Vec<u8> = Vec::new();
    for y in (0..8).rev() {
        for x in 0..8 {
            codes.extend([1, if dark == Some((x, y)) { 0 } else { 255 }]);
        }
        codes.extend([0, 0]);
    }
    codes.extend([0, 1]);
    codes
}

/// Mirrored one way, a stretch by one pixel picks as other sizes do, not
/// leaving the last pixel out: across from the source turned round,
/// down turned round after ("mirror sweep 24 bits section COLORONCOLOR
/// SRCCOPY 5x1 to 4x1 target -x+y source +x+y: FFFFFF 800080 008080
/// 008000 000080", "target +x+y source -x+y", "1x5 to 1x4 target +x-y
/// source +x+y: FFFFFF 800080 800000 008000 000080" in
/// results-depth-win98se-86box.txt: source pixels 4 2 1 0 across, 4 3 1
/// 0 down, where not mirrored shows 0 1 2 3).
#[test]
fn a_stretch_by_one_pixel_mirrored_one_way_picks_as_others() {
    let mut m = Machine::new("stretch-mirrored-by-one");
    let b = |ks: &[u32]| ks.iter().map(|k| 1 << k).collect::<Vec<u32>>();
    let got = pick_between(&mut m, (5, 1), (4, 1), 3, false, Blt::Plain);
    assert_eq!(got, b(&[0, 1, 2, 3]), "not mirrored");
    let got = pick_between(&mut m, (5, 1), (4, 1), 3, false, Blt::Mirrored);
    assert_eq!(got, b(&[4, 2, 1, 0]), "target across");
    let got = pick_between(&mut m, (5, 1), (4, 1), 3, false, Blt::SourceMirrored);
    assert_eq!(got, b(&[4, 2, 1, 0]), "source across");
    let got = pick_between(&mut m, (1, 5), (1, 4), 3, false, Blt::MirroredDown);
    assert_eq!(got, b(&[4, 3, 1, 0]), "target down");
}

/// Between DCs of the screen a BLACKONWHITE or WHITEONBLACK shrink
/// merges on every desktop probed, where between a window and a bitmap it
/// merges only on the S3 ViRGE's 24-bit one: a display DC into itself
/// ("merge more 32 bits display to display BLACKONWHITE 4x2 to 2x1:
/// 0145 2367", "bitmap to window BLACKONWHITE 4x2 to 2x1: 5 7" in
/// results-depth-trio64-win98se-86box.txt).
#[test]
fn a_shrink_from_the_screen_to_the_screen_merges() {
    let mut m = Machine::new("stretch-screen-merge");
    set_depth(&mut m, 32);
    let screen = display_dc(&mut m);
    let header = [40, 4, -2i32 as u32, 24 << 16 | 1, 0, 0, 0, 0, 0, 0];
    let info = m.words(0x300, &header);
    // COLORONCOLOR, BLACKONWHITE and WHITEONBLACK: the codes are the
    // pixels' clear bits, but WHITEONBLACK's set ones.
    let modes = [
        (3, false, [1 << 5, 1 << 7]),
        (1, false, [0x33, 0xCC]),
        (2, true, [0x33, 0xCC]),
    ];
    for (mode, set_bits, shown) in modes {
        // Source pixel k at k, 0 and k - 4, 1, its code bit k.
        let mut bytes = [0u8; 24];
        for k in 0..8 {
            let at = (k / 4) * 12 + (k % 4) * 3;
            let code = 1u8 << k;
            bytes[at..at + 3].fill(if set_bits { code } else { !code });
        }
        let words: Vec<u32> = bytes
            .chunks(4)
            .map(|c| u32::from_le_bytes(c.try_into().unwrap()))
            .collect();
        let bits = m.words(0x400, &words);
        let set = [screen, 0, 0, 4, 2, 0, 0, 0, 2, bits, info, 0];
        m.call("SetDIBitsToDevice", &set);
        m.call("SetStretchBltMode", &[screen, mode]);
        let args = [screen, 100, 0, 2, 1, screen, 0, 0, 4, 2, SRCCOPY];
        assert_eq!(m.call("StretchBlt", &args), 1);
        let got = [0, 1].map(|x| {
            let pixel = m.call("GetPixel", &[screen, 100 + x, 0]);
            if set_bits {
                pixel & 0xFF
            } else {
                !pixel & 0xFF
            }
        });
        assert_eq!(got, shown, "mode {mode}");
    }
    m.call("DeleteDC", &[screen]);
}

/// A shrink in BLACKONWHITE mode ANDs the pixels it leaves out into
/// those it keeps, as Windows 98 SE does: 8 pixels to 3 and 5 across,
/// 13 to 4 down. A shrink by one pixel, the other way at its size,
/// leaves the last out.
#[test]
fn a_black_on_white_shrink_ands_the_pixels_it_leaves_out() {
    let mut m = Machine::new("stretch-and");
    let bits = |groups: &[&[u32]]| -> Vec<u32> {
        groups
            .iter()
            .map(|g| g.iter().map(|k| 1 << k).sum())
            .collect()
    };
    let shown = bits(&[&[0, 1, 2], &[3, 4, 5], &[6, 7]]);
    assert_eq!(m.sweep(8, 3, false, 1), shown);
    let shown = bits(&[&[0, 1], &[2], &[3, 4], &[5, 6], &[7]]);
    assert_eq!(m.sweep(8, 5, false, 1), shown);
    let shown = bits(&[&[0, 1, 2], &[3, 4, 5], &[6, 7, 8, 9], &[10, 11, 12]]);
    assert_eq!(m.sweep(13, 4, true, 1), shown);
    let shown = bits(&[&[0], &[1], &[2], &[3], &[4], &[5], &[6]]);
    assert_eq!(m.sweep(8, 7, false, 1), shown);
}

/// SetDIBitsToDevice and StretchDIBits with coordinates near i32's ends
/// don't overflow: a source of 32 pixels from 0x7FFFFFF0 draws nothing,
/// and a destination there wraps. In a debug build the blit's shift,
/// StretchDIBits' sums and the span overflowed.
#[test]
fn dib_calls_near_i32s_ends_draw_nothing() {
    let mut m = Machine::new("dib-ends");
    m.clear();
    let info = m.words(0x300, &[40, 1, 1, 24 << 16 | 1, 0, 0, 0, 0, 0, 0]);
    let bits = m.words(0x400, &[0x00FF_0000]);
    let (hdc, far) = (m.hdc, 0x7FFF_FFF0);
    let args = [hdc, 10, 10, 0x20, 1, far, 0, 0, 1, bits, info, 0];
    assert_eq!(m.call("SetDIBitsToDevice", &args), 1);
    assert_eq!(m.shown(), None, "SetDIBitsToDevice");
    let args = [
        hdc, 10, 10, 0x20, 1, far, 0, 0x20, 1, bits, info, 0, SRCCOPY,
    ];
    m.call("StretchDIBits", &args);
    assert_eq!(m.shown(), None);
    // A destination whose end wraps runs backwards across the whole
    // surface: no overflow is what this checks.
    let args = [
        hdc, far, far, 0x20, 0x20, 0, 0, 1, 1, bits, info, 0, SRCCOPY,
    ];
    m.call("StretchDIBits", &args);
}

/// What SetDIBitsToDevice and StretchDIBits give back for a DIB of 1 by
/// 4, bottom-up and top-down, whole, in part and banded, and which rows
/// SetDIBitsToDevice draws of a top-down one: Windows 98 SE's (the
/// probe's `stretch_tests` and `top_down_calls`).
#[test]
fn dib_calls_count_rows_from_the_bottom_and_give_back_windows_98s() {
    let mut m = Machine::new("dib-calls");
    let rows = m.words(0x400, &[0x00FF_0000, 0x0000_FF00, 0x0000_00FF, 0]);
    for top_down in [false, true] {
        let height = if top_down { -4i32 } else { 4 };
        let info = m.words(
            0x300,
            &[40, 1, height as u32, 24 << 16 | 1, 0, 0, 0, 0, 0, 0],
        );
        let set = |m: &mut Machine, cy: u32, ys: u32, start: u32, lines: u32, at: u32| {
            let args = [m.hdc, 10, 20, 1, cy, 0, ys, start, lines, at, info, 0];
            m.call("SetDIBitsToDevice", &args)
        };
        let stretch = |m: &mut Machine, cy: u32, ys: u32, sh: u32| {
            let args = [m.hdc, 10, 20, 1, cy, 0, ys, 1, sh, rows, info, 0, SRCCOPY];
            m.call("StretchDIBits", &args)
        };
        assert_eq!(set(&mut m, 4, 0, 0, 4, rows), 4, "all, top-down {top_down}");
        assert_eq!(
            set(&mut m, 2, 0, 0, 4, rows),
            2,
            "cy 2, top-down {top_down}"
        );
        assert_eq!(
            set(&mut m, 1, 1, 0, 4, rows),
            1,
            "ys 1, top-down {top_down}"
        );
        assert_eq!(
            set(&mut m, 4, 0, 0, 2, rows),
            2,
            "lines 2, top-down {top_down}"
        );
        assert_eq!(
            set(&mut m, 2, 1, 1, 2, rows + 4),
            2,
            "band, top-down {top_down}"
        );
        assert_eq!(
            set(&mut m, 9, 0, 0, 4, rows),
            4,
            "cy 9, top-down {top_down}"
        );
        assert_eq!(stretch(&mut m, 4, 0, 4), 4, "all, top-down {top_down}");
        assert_eq!(stretch(&mut m, 2, 0, 2), 2, "cy 2, top-down {top_down}");
        assert_eq!(
            stretch(&mut m, 3, 1, 1),
            1,
            "cy 1 to 3, top-down {top_down}"
        );
        assert_eq!(stretch(&mut m, 9, 0, 9), 9, "cy 9, top-down {top_down}");
    }
    // Rows 0 and 1 of a top-down DIB are its bottom two.
    let info = m.words(
        0x300,
        &[40, 1, -4i32 as u32, 24 << 16 | 1, 0, 0, 0, 0, 0, 0],
    );
    m.clear();
    let args = [m.hdc, 10, 20, 1, 2, 0, 0, 0, 4, rows, info, 0];
    assert_eq!(m.call("SetDIBitsToDevice", &args), 2);
    let drawn: Vec<u32> = (0..2).map(|y| m.pixel(10, 20 + y)).collect();
    assert_eq!(drawn, [0xFF_0000, 0]);
}

/// SetDIBitsToDevice of a band of a DIB of 8 rows: below the band the
/// rows start at it with the height kept, past its top they end there,
/// and a top-down DIB reads scan lines past the band, as Windows 98 SE
/// draws them (fixtures/probe-enh-metafile, "API SetDIBitsToDevice
/// bottom-up, ys 3 cy 2 start 0 lines 4" and the lines after it).
#[test]
fn set_dibits_to_device_cuts_the_rows_to_the_band_as_windows_98_does() {
    let mut m = Machine::new("dib-band");
    // Rows 0 to 7, then what follows them in memory.
    let colors: [u32; 10] = [
        0x0000FF, 0x00FF00, 0xFF0000, 0x00FFFF, 0xFF00FF, 0xFFFF00, 0x000080, 0x008000, 0x030000,
        0x020000,
    ];
    let rows = m.words(0x400, &colors);
    // Rows 20 to 25 drawn: the DIB's row (or what follows) by its index,
    // as GetPixel gives its color, or '-' for none.
    for (top_down, ys, cy, start, lines, count, want) in [
        (false, 3, 2, 0, 4, 1, "3-----"),
        (false, 0, 4, 4, 3, 3, "-654--"),
        (false, 1, 6, 2, 3, 3, "---432"),
        (true, 3, 2, 0, 4, 1, "4-----"),
        (true, 1, 6, 2, 3, 3, "---789"),
        (true, 6, 2, 1, 7, 2, "23----"),
    ] {
        let height = if top_down { -8i32 } else { 8 };
        let info = m.words(
            0x300,
            &[40, 1, height as u32, 24 << 16 | 1, 0, 0, 0, 0, 0, 0],
        );
        m.clear();
        let at = rows + 4 * start;
        let args = [m.hdc, 10, 20, 1, cy, 0, ys, start, lines, at, info, 0];
        let what = format!("top-down {top_down}, ys {ys} cy {cy} start {start} lines {lines}");
        assert_eq!(m.call("SetDIBitsToDevice", &args), count, "{what}");
        let drawn: Vec<u32> = (0..6).map(|y| m.pixel(10, 20 + y)).collect();
        let want: Vec<u32> = want
            .chars()
            .map(|c| match c.to_digit(10) {
                Some(i) => colors[i as usize].swap_bytes() >> 8,
                None => 0xFF_FFFF,
            })
            .collect();
        assert_eq!(drawn, want, "{what}");
    }
}

/// SetDIBitsToDevice of rows the band doesn't have, as Windows 98 SE
/// draws them: rows below it are drawn further down, and rows above it
/// cut the height to 0 or less, which fails with error 87 and comes
/// back, and a height under 0 draws the rows past the band up from the
/// destination (results-depth-win98se-86box.txt, "API SetDIBitsToDevice
/// bottom-up, ys 6 cy 2 start 0 lines 4" and the lines after it).
#[test]
fn set_dibits_to_device_of_rows_off_the_band_draws_as_windows_98_does() {
    let mut m = Machine::new("dib-off-band");
    let colors: [u32; 8] = [
        0x0000FF, 0x00FF00, 0xFF0000, 0x00FFFF, 0xFF00FF, 0xFFFF00, 0x000080, 0x008000,
    ];
    let rows = m.words(0x400, &colors);
    // Rows 16 to 25 drawn: the DIB's row by its index, or '-' for none.
    for (top_down, ys, cy, start, lines, result, want) in [
        (false, 6, 2, 0, 4, (-2, 87), "---43-----"),
        (false, 4, 4, 0, 4, (0, 87), "----------"),
        (false, 7, 1, 0, 2, (-5, 87), "54321-----"),
        (false, 0, 2, 4, 4, (2, 0), "------54--"),
        (false, 0, 1, 2, 6, (1, 0), "---------2"),
        (false, 2, 1, 5, 2, (1, 0), "------5---"),
        (false, 1, 2, 5, 3, (2, 0), "-----65---"),
        (false, 0, 3, 5, 3, (3, 0), "----765---"),
        (true, 6, 2, 0, 4, (-2, 87), "---34-----"),
        (true, 7, 1, 0, 2, (-5, 87), "23456-----"),
    ] {
        let height = if top_down { -8i32 } else { 8 };
        let info = m.words(
            0x300,
            &[40, 1, height as u32, 24 << 16 | 1, 0, 0, 0, 0, 0, 0],
        );
        m.clear();
        let at = rows + 4 * start;
        let args = [m.hdc, 10, 20, 1, cy, 0, ys, start, lines, at, info, 0];
        let what = format!("top-down {top_down}, ys {ys} cy {cy} start {start} lines {lines}");
        let (r, error) = m.result("SetDIBitsToDevice", &args);
        assert_eq!((r as i32, error), result, "{what}");
        let drawn: Vec<u32> = (0..10).map(|y| m.pixel(10, 16 + y)).collect();
        let want: Vec<u32> = want
            .chars()
            .map(|c| match c.to_digit(10) {
                Some(i) => colors[i as usize].swap_bytes() >> 8,
                None => 0xFF_FFFF,
            })
            .collect();
        assert_eq!(drawn, want, "{what}");
    }
}

/// SetDIBitsToDevice reads only the scan lines it draws. A program can
/// give each band the DIB's height as its scan lines, and memory that ends
/// with the band's last one: this one has 4, before a page that can't be
/// read, and reading all 8 made the call fault.
#[test]
fn set_dibits_to_device_reads_only_the_scan_lines_it_draws() {
    use crate::win32::memory::PAGE_NOACCESS;
    let mut m = Machine::new("dib-band-read");
    m.clear();
    let colors: [u32; 4] = [0x0000FF, 0x00FF00, 0xFF0000, 0x00FFFF];
    let info = m.words(0x300, &[40, 1, 8, 24 << 16 | 1, 0, 0, 0, 0, 0, 0]);
    // The first page after 0x8000 bytes of the scratch memory.
    let page = (m.at + 0x8FFF) & !0xFFF;
    let bits = m.words(page - m.at - 16, &colors);
    let set = crate::win32::with_process(&mut m.cpu, |p, bus| {
        p.memory.set_protection(bus, page, PAGE_NOACCESS)
    });
    assert!(set);
    let args = [m.hdc, 10, 20, 1, 4, 0, 4, 4, 8, bits, info, 0];
    assert_eq!(m.call("SetDIBitsToDevice", &args), 4);
    assert!(!m.cpu.bus.guest_faulted());
    let drawn: Vec<u32> = (0..4).map(|y| m.pixel(10, 20 + y)).collect();
    let want: Vec<u32> = colors.iter().rev().map(|c| c.swap_bytes() >> 8).collect();
    assert_eq!(drawn, want);
}

/// GetObjectType of an extended pen is OBJ_PEN, as Windows 98 SE gives
/// it for a geometric one (the probe's "its type").
#[test]
fn an_extended_pen_is_a_pen_to_get_object_type() {
    let mut m = Machine::new("ext-pen-type");
    let brush = m.words(0x300, &[0, RED, 0]);
    let pen = m.call("ExtCreatePen", &[0x0001_0200, 5, brush, 0, 0]);
    assert_ne!(pen, 0);
    assert_eq!(m.call("GetObjectType", &[pen]), 1);
}

/// Every pen is a LOGPEN of 16 bytes to GetObject, as on Windows 98 SE:
/// an ExtCreatePen one with its line style alone and its width both ways,
/// a cosmetic one 0 wide, as much of it as the buffer takes, the LOGPEN
/// in an EXTLOGPEN's buffer, and GetObjectW fails with error 120
/// (fixtures/probe-enh-metafile/results-extpen-win98se-86box.txt). The
/// emulator gave an EXTLOGPEN, and 0 for a smaller buffer.
#[test]
fn every_pen_is_a_logpen_to_get_object() {
    let mut m = Machine::new("pen-logpen");
    let brush = m.words(0x300, &[0, 0x56_3412, 0]);
    let buf = m.words(0x400, &[0xAAAA_AAAA; 8]);
    // PS_GEOMETRIC | PS_DASH | PS_ENDCAP_SQUARE | PS_JOIN_MITER, 4 wide.
    let pen = m.call("ExtCreatePen", &[0x0001_2101, 4, brush, 0, 0]);
    assert_eq!(m.call("GetObjectA", &[pen, 0, 0]), 16);
    assert_eq!(m.call("GetObjectA", &[pen, 28, buf]), 16);
    let read = |m: &mut Machine, n: u32| -> Vec<u32> {
        (0..n).map(|i| m.cpu.bus.guest_read_32(buf + 4 * i)).collect()
    };
    assert_eq!(read(&mut m, 5), [1, 4, 4, 0x56_3412, 0xAAAA_AAAA]);
    m.words(0x400, &[0xAAAA_AAAA; 8]);
    assert_eq!(m.call("GetObjectA", &[pen, 12, buf]), 12);
    assert_eq!(read(&mut m, 4), [1, 4, 4, 0xAAAA_AAAA]);
    assert_eq!(m.result("GetObjectW", &[pen, 16, buf]), (0, 120));
    // A cosmetic pen of any width is 0 wide.
    let pen = m.call("ExtCreatePen", &[0, 2, brush, 0, 0]);
    assert_eq!(m.call("GetObjectA", &[pen, 16, buf]), 16);
    assert_eq!(read(&mut m, 4), [0, 0, 0, 0x56_3412]);
    // CreatePen keeps the style's low 16 bits and the width as passed;
    // CreatePenIndirect the width's y too.
    let pen = m.call("CreatePen", &[0x0001_0201, -3i32 as u32, 0x56_3412]);
    m.call("GetObjectA", &[pen, 16, buf]);
    assert_eq!(read(&mut m, 4), [0x201, -3i32 as u32, 0, 0x56_3412]);
    let lp = m.words(0x380, &[0, 2, 7, 0x56_3412]);
    let pen = m.call("CreatePenIndirect", &[lp]);
    m.call("GetObjectA", &[pen, 16, buf]);
    assert_eq!(read(&mut m, 4), [0, 2, 7, 0x56_3412]);
}

/// ExtCreatePen fails without an error for PS_USERSTYLE, PS_ALTERNATE,
/// a brush that isn't solid and a geometric width below 0, and a PS_NULL
/// pen of it or of CreatePen is a new one, not the stock NULL_PEN, as on
/// Windows 98 SE ("ExtCreatePen cosmetic userstyle: no pen, err 0",
/// "CreatePen null: ... stock-null 0"). The emulator made the first two
/// and gave the stock pen for PS_NULL.
#[test]
fn ext_create_pen_refuses_what_windows_98_does() {
    let mut m = Machine::new("pen-refused");
    let brush = m.words(0x300, &[0, 0x56_3412, 0]);
    let hatched = m.words(0x320, &[2, 0x56_3412, 5]);
    let dashes = m.words(0x340, &[0xABC, 0xDEF]);
    for (style, width, b, count, d) in [
        (0x0000_0007, 1, brush, 2, dashes),
        (0x0001_0007, 3, brush, 2, dashes),
        (0x0000_0008, 1, brush, 0, 0),
        (0x0001_0008, 3, brush, 0, 0),
        (0x0001_0009, 3, brush, 0, 0),
        (0x0001_0000, 3, hatched, 0, 0),
        (0x0001_0005, 3, hatched, 0, 0),
        (0x0001_0000, -3i32 as u32, brush, 0, 0),
    ] {
        let got = m.result("ExtCreatePen", &[style, width, b, count, d]);
        assert_eq!(got, (0, 0), "style {style:X} width {width}");
    }
    let stock = m.call("GetStockObject", &[8]);
    let null = m.call("CreatePen", &[5, 1, 0]);
    assert_ne!(null, 0);
    assert_ne!(null, stock);
    let null = m.call("ExtCreatePen", &[0x0001_0005, 3, brush, 0, 0]);
    assert_ne!(null, 0);
    assert_ne!(null, stock);
    // Dashes given with another style are ignored.
    assert_ne!(m.call("ExtCreatePen", &[0x0001_0000, 3, brush, 2, dashes]), 0);
}

/// GetEnhMetaFileA's metafile has its header's nBytes, fewer than the
/// file's or more, as on Windows 98 SE ("file nBytes 80", "file short by
/// 5000"), and one of 80 bytes plays without a fault. Its header is the
/// file's whole one: the emulator panicked on GetEnhMetaFileHeader of
/// one with fewer bytes than a header.
#[test]
fn a_files_metafile_has_the_bytes_its_header_gives() {
    let mut data: Vec<u8> = metafile(&[NULL_PEN, BLACK, SQUARE])
        .iter()
        .flat_map(|w| w.to_le_bytes())
        .collect();
    let dir = crate::test_dir::path("emf-nbytes");
    std::fs::create_dir_all(&dir).unwrap();
    let len = data.len() as u32;
    for (name, bytes) in [("A.EMF", 80), ("B.EMF", len + 5000)] {
        data[48..52].copy_from_slice(&bytes.to_le_bytes());
        std::fs::write(dir.join(name), &data).unwrap();
    }
    let mut m = Machine::new("nbytes");
    for (name, bytes) in [("C:\\A.EMF", 80), ("C:\\B.EMF", len + 5000)] {
        let at = m.at + 0x800;
        m.cpu.bus.guest_write_bytes(at, name.as_bytes());
        m.cpu.bus.guest_write_8(at + name.len() as u32, 0);
        let h = m.call("GetEnhMetaFileA", &[at]);
        assert_ne!(h, 0, "{name}");
        assert_eq!(m.call("GetEnhMetaFileBits", &[h, 0, 0]), bytes, "{name}");
        let head = m.at + 0x900;
        let got = m.call("GetEnhMetaFileHeader", &[h, 100, head]);
        assert_eq!(got, 88, "{name}");
        let mut header = [0u8; 88];
        m.cpu.bus.guest_read_bytes(head, &mut header);
        assert_eq!(header[..48], data[..48], "{name}");
        assert_eq!(header[48..52], bytes.to_le_bytes(), "{name}");
        assert_eq!(header[52..], data[52..88], "{name}");
        // Both play their square, A.EMF's past its nBytes too
        // (fixtures/probe-enh-metafile, "PlayEnhMetaFile of nBytes 80").
        let rect = m.words(0x200, &FULL.map(|v| v as u32));
        assert_eq!(m.call("PlayEnhMetaFile", &[m.hdc, h, rect]), 1, "{name}");
        assert_eq!(m.pixel(30, 30), 0, "{name}");
        m.clear();
        assert_eq!(m.call("DeleteEnhMetaFile", &[h]), 1);
    }
}

/// A header whose device has no width or height fails with error 13; one
/// whose device is negative draws nothing and plays, as on Windows 98 SE
/// (the probe's "device 0 by 400", "device -640 by 400").
#[test]
fn a_header_without_a_device_fails_and_a_negative_one_draws_nothing() {
    let mut m = Machine::new("device");
    let mut data = metafile(&[NULL_PEN, BLACK, SQUARE]);
    for (cx, cy, result) in [(0, 400, (0, 13)), (640, 0, (0, 13)), (-640, 400, OK)] {
        (data[18], data[19]) = (cx as u32, cy as u32);
        assert_eq!(m.play(&data, FULL), (result, None), "{cx} by {cy}");
    }
}

/// A STRETCHDIBITS record without a DIB draws nothing, not even its
/// pattern, as on Windows 98 SE ("STRETCHDIBITS PATCOPY without a DIB").
#[test]
fn a_stretch_dib_record_without_a_dib_draws_nothing() {
    let mut m = Machine::new("no-dib");
    let mut stretch = vec![0, 0, 50, 50, 10, 20, 0, 0, 4, 2, 0, 0, 0, 0];
    stretch.extend([0, 0x00F0_0021, 40, 60]);
    let data = metafile(&[BLACK, (81, &stretch)]);
    assert_eq!(m.play(&data, FULL), (OK, None));
}

/// A WIDENPATH record makes the path the outline of the pen's stroke,
/// which FILLPATH fills: Windows 98 SE filled a 10 wide line from 10, 10
/// to 60, 60 as 5,6-64,64 and 764 pixels ("WIDENPATH of a line,
/// filled"); the emulator's fill 823 (#4622).
#[test]
fn a_widened_line_is_filled() {
    let mut m = Machine::new("widen");
    let data = metafile(&[
        (38, &[1, 0, 10, 0, 0]),
        (37, &[1]),
        (59, &[]),
        (27, &[10, 10]),
        (54, &[60, 60]),
        (60, &[]),
        (66, &[]),
        BLACK,
        (62, &[0, 0, 0, 0]),
    ]);
    let (result, shown) = m.play(&data, FULL);
    assert_eq!(result, OK);
    let ([left, top, right, bottom], n) = shown.expect("the widened line");
    assert!(
        (4..=6).contains(&left) && (5..=7).contains(&top),
        "{left},{top}"
    );
    assert!(
        (63..=65).contains(&right) && (63..=65).contains(&bottom),
        "{right},{bottom}"
    );
    assert_eq!(n, 823);
}

/// WidenPath with an ExtCreatePen pen keeps its flat or square ends, as
/// on Windows 98 SE, and a CreatePen pen 9 wide has the box of Windows
/// 98 SE's nib, as many pixels across as the pen less one and 4 rows
/// above and below the line, its points running one further below
/// ("WidenPath across, ExtCreatePen flat,
/// mitred 10 wide" and "square, bevelled", "WidenPath across, CreatePen
/// 9 wide"). Its pixels are 593 where Windows has 590 (#4622).
#[test]
fn widened_ends_are_the_pens() {
    let mut m = Machine::new("widen-ends");
    let brush = m.words(0x300, &[0, 0, 0]);
    // PS_GEOMETRIC, then the end (PS_ENDCAP_*) and join (PS_JOIN_*).
    let flat = m.call("ExtCreatePen", &[0x0001_2200, 10, brush, 0, 0]);
    let square = m.call("ExtCreatePen", &[0x0001_1100, 10, brush, 0, 0]);
    let round = m.call("CreatePen", &[0, 9, 0]);
    let black = m.call("GetStockObject", &[4]);
    m.call("SelectObject", &[m.hdc, black]);
    for (pen, want) in [
        (flat, ([20, 15, 79, 24], 600)),
        (square, ([15, 15, 84, 24], 700)),
        (round, ([16, 16, 83, 24], 593)),
    ] {
        m.clear();
        m.call("SelectObject", &[m.hdc, pen]);
        m.call("BeginPath", &[m.hdc]);
        m.call("MoveToEx", &[m.hdc, 20, 20, 0]);
        m.call("LineTo", &[m.hdc, 80, 20]);
        m.call("EndPath", &[m.hdc]);
        assert_eq!(m.call("WidenPath", &[m.hdc]), 1);
        assert_eq!(m.call("FillPath", &[m.hdc]), 1);
        assert_eq!(m.shown(), Some(want));
    }
}

/// A widened line stroked with a pen a pixel wide is its outline, as the
/// Platform SDK's WidenPath has it: the middle stays white. A figure for
/// each row of the line, as the path was, stroked every row.
#[test]
fn a_widened_line_is_stroked_round() {
    let mut m = Machine::new("widen-stroke");
    let data = metafile(&[
        (38, &[1, 0, 10, 0, 0]),
        (37, &[1]),
        (59, &[]),
        (27, &[10, 10]),
        (54, &[60, 60]),
        (60, &[]),
        (66, &[]),
        (37, &[0x8000_0007]),
        (64, &[0, 0, 0, 0]),
    ]);
    let (result, shown) = m.play(&data, FULL);
    assert_eq!(result, OK);
    let ([left, top, right, bottom], n) = shown.expect("the outline");
    assert!((4..=6).contains(&left) && (5..=7).contains(&top));
    assert!((63..=65).contains(&right) && (63..=65).contains(&bottom));
    assert!(n < 400, "{n}");
    assert_eq!(m.pixel(35, 35), 0xFF_FFFF);
}

/// A WIDENPATH record under a pen 0 wide fails and leaves the path, a
/// line that FILLPATH fills nothing of; under a CreatePen pen 1 wide it
/// widens the line to one a pixel wide, 50 pixels, as on Windows 98 SE
/// ("WIDENPATH with a pen 1 wide, filled" and "0 wide").
#[test]
fn a_path_widened_with_a_thin_pen_fails() {
    let mut m = Machine::new("widen-thin");
    let data = metafile(&[
        (59, &[]),
        (27, &[10, 10]),
        (54, &[60, 60]),
        (60, &[]),
        (66, &[]),
        BLACK,
        (62, &[0, 0, 0, 0]),
    ]);
    assert_eq!(m.play(&data, FULL), (FAILED, None));
    let data = metafile(&[
        (38, &[1, 0, 1, 0, 0]),
        (37, &[1]),
        (59, &[]),
        (27, &[10, 10]),
        (54, &[60, 60]),
        (60, &[]),
        (66, &[]),
        BLACK,
        (62, &[0, 0, 0, 0]),
    ]);
    assert_eq!(m.play(&data, FULL), (OK, Some(([10, 10, 59, 59], 50))));
}

/// OffsetRgn and OffsetClipRgn move a region as Windows 98 SE's 16-bit
/// regions move ("OffsetRgn by", "OffsetClipRgn by"): the offset cut to
/// 16 bits and each coordinate wrapping.
#[test]
fn regions_move_in_16_bits() {
    let mut m = Machine::new("offset-rgn");
    let at = m.at + 0x400;
    for (offset, left) in [
        (30000, 30000),
        (40000, -25536),
        (0x7FFF_0000, 0),
        (0x7FFF_FFF0, -16),
    ] {
        let r = m.call("CreateRectRgn", &[0, 0, 10, 10]);
        assert_eq!(m.call("OffsetRgn", &[r, offset, 0]), 2);
        m.call("GetRgnBox", &[r, at]);
        assert_eq!(m.cpu.bus.guest_read_32(at) as i32, left, "{offset}");
        m.call("DeleteObject", &[r]);
        let hdc = m.hdc;
        m.call("IntersectClipRect", &[hdc, 0, 0, 10, 10]);
        let kind = m.call("OffsetClipRgn", &[hdc, offset, 0]);
        assert_eq!(kind, if offset == 0x7FFF_0000 { 2 } else { 1 }, "{offset}");
        m.call("SelectClipRgn", &[hdc, 0]);
    }
}

/// A record whose size is 0 ends playback with error 87, and one whose
/// size is under 8, not a multiple of 4 or past the end with error 1064,
/// as on Windows 98 SE ("a RECTANGLE record of size"): the records after
/// it aren't drawn.
#[test]
fn a_record_of_a_bad_size_ends_playback() {
    let mut m = Machine::new("bad-size");
    // Past the end: the record is drawn and nothing after it; 0, under 8
    // or not a multiple of 4: nothing. Windows 98 SE draws such records
    // or not by the run, mostly so (`records`).
    let square = Some(([10, 10, 50, 50], 1681));
    for (size, error, drawn) in [
        (0, 87, None),
        (4, 1064, None),
        (10, 1064, None),
        (4096, 1064, square),
    ] {
        let mut data = metafile(&[NULL_PEN, BLACK, SQUARE, (43, &[60, 60, 91, 91])]);
        // The square's record is the third after the header.
        let at = 25 + 3 + 3;
        assert_eq!(data[at], 43);
        data[at + 1] = size;
        assert_eq!(m.play(&data, FULL), ((0, error), drawn), "size {size}");
    }
}

/// A BLACKONWHITE shrink between monochrome bitmaps, GDI's own pixels
/// rather than the display driver's, keeps a black pixel it leaves out.
#[test]
fn a_monochrome_shrink_in_black_on_white_keeps_black() {
    let mut m = Machine::new("mono-shrink");
    let bits = m.words(0x300, &[0b1101_1111]);
    let src = m.call("CreateBitmap", &[4, 1, 1, 1, bits]);
    let dst = m.call("CreateBitmap", &[2, 1, 1, 1, 0]);
    let (from, to) = (
        m.call("CreateCompatibleDC", &[0]),
        m.call("CreateCompatibleDC", &[0]),
    );
    m.call("SelectObject", &[from, src]);
    m.call("SelectObject", &[to, dst]);
    m.call("SetStretchBltMode", &[to, 1]);
    let args = [to, 0, 0, 2, 1, from, 0, 0, 4, 1, 0x00CC_0020];
    assert_eq!(m.call("StretchBlt", &args), 1);
    let out = m.at + 0x340;
    assert_eq!(m.call("GetBitmapBits", &[dst, 2, out]), 2);
    // Pixel 1 has source pixels 2 and 3, the first of them black.
    assert_eq!(m.cpu.bus.guest_read_8(out) & 0xC0, 0x80);
}

/// A program's SetViewportExtEx and the other three keep 16 bits of each
/// value, and so do the offsets and scales of them; a CreateRectRgn or
/// SetRectRgn keeps 16 bits of its corners put in order, and is empty
/// if that turns it inside out (fixtures/probe-enh-metafile,
/// "SetViewportExtEx 1000000" to "OffsetRgn by 10", "OffsetWindowOrgEx
/// 40000", "ScaleWindowExtEx 1 by 40000", and EMF16.EXE's
/// "CreateRectRgn" and "ScaleWindowExtEx of" lines).
#[test]
fn mapping_calls_and_rect_regions_keep_16_bits() {
    let mut m = Machine::new("map-16");
    m.call("SetMapMode", &[m.hdc, 8]);
    let p = m.at + 0x400;
    for (set, get) in [
        ("SetViewportExtEx", "GetViewportExtEx"),
        ("SetWindowExtEx", "GetWindowExtEx"),
    ] {
        assert_eq!(m.call(set, &[m.hdc, 1_000_000, 1_000_000, 0]), 1);
        m.call(get, &[m.hdc, p]);
        assert_eq!(m.cpu.bus.guest_read_32(p), 16960, "{set}");
    }
    let far = -2_000_000_000i32 as u32;
    for (set, get) in [
        ("SetViewportOrgEx", "GetViewportOrgEx"),
        ("SetWindowOrgEx", "GetWindowOrgEx"),
    ] {
        assert_eq!(m.call(set, &[m.hdc, far, 0, 0]), 1);
        m.call(get, &[m.hdc, p]);
        assert_eq!(m.cpu.bus.guest_read_32(p), 27648, "{set}");
    }
    for left in [0, -40000i32 as u32] {
        let r = m.call("CreateRectRgn", &[left, 0, 40000, 10]);
        assert_eq!(m.call("GetRgnBox", &[r, p]), 1);
        assert_eq!(m.call("OffsetRgn", &[r, 10, 0]), 1);
        m.call("DeleteObject", &[r]);
    }
    let box_of = |m: &mut Machine, r: u32| {
        let kind = m.call("GetRgnBox", &[r, p]);
        let b: Vec<i32> = (0..4)
            .map(|i| m.cpu.bus.guest_read_32(p + 4 * i) as i32)
            .collect();
        (kind, [b[0], b[1], b[2], b[3]])
    };
    for (left, right, want) in [
        (0, 131_082, (2, [0, 0, 10, 10])),
        (131_082, 0, (2, [0, 0, 10, 10])),
        (20, 131_082, (1, [0, 0, 0, 0])),
        (20, -65_526, (2, [10, 0, 20, 10])),
        (0, -65_526, (1, [0, 0, 0, 0])),
        (20, -98_294, (2, [-32758, 0, 20, 10])),
        (20, -65_536, (2, [0, 0, 20, 10])),
    ] {
        let r = m.call("CreateRectRgn", &[left as u32, 0, right as u32, 10]);
        assert_eq!(box_of(&mut m, r), want, "CreateRectRgn {left} to {right}");
        assert_eq!(
            m.call("SetRectRgn", &[r, left as u32, 0, right as u32, 10]),
            1
        );
        assert_eq!(box_of(&mut m, r), want, "SetRectRgn {left} to {right}");
        m.call("DeleteObject", &[r]);
    }
    let (x, y) = (m.at + 0x480, m.at + 0x484);
    m.call("SetWindowOrgEx", &[m.hdc, 30000, 0, 0]);
    m.call("OffsetWindowOrgEx", &[m.hdc, 30000, 40000, 0]);
    m.call("GetWindowOrgEx", &[m.hdc, x]);
    let org = (m.cpu.bus.guest_read_32(x), m.cpu.bus.guest_read_32(y));
    assert_eq!(org, (-5536i32 as u32, -25536i32 as u32));
    m.call("SetWindowExtEx", &[m.hdc, 1, 1, 0]);
    m.call("ScaleWindowExtEx", &[m.hdc, 40000, 1, 65546, 1, 0]);
    m.call("GetWindowExtEx", &[m.hdc, x]);
    let ext = (m.cpu.bus.guest_read_32(x), m.cpu.bus.guest_read_32(y));
    assert_eq!(ext, (-25536i32 as u32, 10));
    for (n, d, want) in [(20000, 1, 32767), (65540, 2, 6), (-3i32 as u32, 0, -32768)] {
        m.call("SetWindowExtEx", &[m.hdc, 3, 3, 0]);
        assert_eq!(m.call("ScaleWindowExtEx", &[m.hdc, n, d, n, d, 0]), 1);
        m.call("GetWindowExtEx", &[m.hdc, x]);
        assert_eq!(m.cpu.bus.guest_read_32(x) as i32, want, "3 by {n}/{d}");
    }
}

/// A SETWINDOWEXTEX record of -32768 fails, where SETVIEWPORTEXTEX and
/// the origins take it, but sets the extent, so the square after it
/// isn't drawn, as on Windows 98 SE (EMF16.EXE, "record 9 of -32768,1").
#[test]
fn a_window_extent_record_of_minus_32768_fails() {
    let mut m = Machine::new("ext-32768");
    let low = -32768i32 as u32;
    for (record, values, want) in [
        (9, [low, 1], FAILED),
        (9, [1, low], FAILED),
        (11, [low, 1], OK),
        (10, [1, low], OK),
    ] {
        let data = metafile(&[(17, &[8]), (record, &values), NULL_PEN, BLACK, SQUARE]);
        let (result, shown) = m.play(&data, FULL);
        assert_eq!(result, want, "record {record} of {values:?}");
        if record == 9 {
            assert_eq!(shown, None, "record 9 of {values:?}");
        }
    }
}

/// A SETDIBITSTODEVICE record of an RLE8 DIB without a size draws, and
/// unlike a STRETCHDIBITS record leaves no error, as on Windows 98 SE
/// ("SETDIBITSTODEVICE of RLE8 without a size").
#[test]
fn a_set_dib_record_of_rle_without_a_size_leaves_no_error() {
    let mut m = Machine::new("set-rle");
    let mut set = vec![0, 0, 50, 50, 10, 20, 0, 0, 1, 1, 76, 44, 120, 4, 0, 0, 1];
    set.extend([40, 1, 1, 8 << 16 | 1, 1, 0, 0, 0, 1, 0]);
    set.extend([0x00FF_0000, 0x0100_0001]);
    let data = metafile(&[(80, &set)]);
    assert_eq!(m.play(&data, FULL), (OK, Some(([10, 20, 10, 20], 1))));
    assert_eq!(m.pixel(10, 20), RED);
}

/// Shrinks in BLACKONWHITE and WHITEONBLACK merge a palette's indices
/// before they become colors: indices 1 (red) and 2 (green) give index
/// 0, white, and index 3, gray, as on Windows 98 SE ("8-bit 1 2 1 2 to
/// 1"), where merging the colors gave black and yellow.
#[test]
fn a_merging_shrink_merges_a_palettes_indices() {
    let mut m = Machine::new("merge-indices");
    let bits = m.words(0x300, &[0x0201_0201]);
    let mut info = vec![40, 4, 1, 8 << 16 | 1, 0, 0, 0, 0, 4, 0];
    info.extend([0x00FF_FFFF, 0x00FF_0000, 0x0000_FF00, 0x0080_8080]);
    let info = m.words(0x340, &info);
    for (mode, want) in [(1, 0xFF_FFFF), (2, 0x80_8080), (3, 0x00_FF00)] {
        m.call("SetStretchBltMode", &[m.hdc, mode]);
        let args = [m.hdc, 10, 12, 1, 1, 0, 0, 4, 1, bits, info, 0, 0x00CC_0020];
        assert_eq!(m.call("StretchDIBits", &args), 1);
        assert_eq!(m.pixel(10, 12), want, "mode {mode}");
    }
}

/// A shrink down between monochrome bitmaps picks as one across: rows
/// 1, 0, 1, 1 to 2 show rows 0 and 2, and in BLACKONWHITE AND rows 0 and
/// 1, and 2 and 3, as on Windows 98 SE ("mono COLORONCOLOR 1011 to 2
/// down" and "mono BLACKONWHITE ..." in results-win98se-86box.txt).
#[test]
fn a_monochrome_shrink_down_picks_as_one_across() {
    let mut m = Machine::new("mono-down");
    let bits = m.words(0x300, &[0x0000_0080, 0x0080_0080]);
    let src = m.call("CreateBitmap", &[1, 4, 1, 1, bits]);
    let dst = m.call("CreateBitmap", &[1, 2, 1, 1, 0]);
    let (from, to) = (
        m.call("CreateCompatibleDC", &[0]),
        m.call("CreateCompatibleDC", &[0]),
    );
    m.call("SelectObject", &[from, src]);
    m.call("SelectObject", &[to, dst]);
    let out = m.at + 0x340;
    for (mode, want) in [(3, [0x80, 0x80]), (1, [0x00, 0x80])] {
        m.call("SetStretchBltMode", &[to, mode]);
        let args = [to, 0, 0, 1, 2, from, 0, 0, 1, 4, 0x00CC_0020];
        assert_eq!(m.call("StretchBlt", &args), 1);
        assert_eq!(m.call("GetBitmapBits", &[dst, 4, out]), 4);
        let rows = [m.cpu.bus.guest_read_8(out), m.cpu.bus.guest_read_8(out + 2)];
        assert_eq!(rows, want, "mode {mode}");
    }
}

/// A program's StretchDIBits keeps 16 bits of its destination: at x
/// 0x7FFFFFF0, 32 wide, it draws the columns from -16 to 16, as Windows
/// 98 SE does ("StretchDIBits at x 0x7FFFFFF0, 32 wide").
#[test]
fn stretch_di_bits_keeps_16_bits_of_its_destination() {
    let mut m = Machine::new("stretch-16");
    let bits = m.words(0x300, &[0x0201_0201]);
    let mut info = vec![40, 4, 1, 8 << 16 | 1, 0, 0, 0, 0, 4, 0];
    info.extend([0x00FF_FFFF, 0x00FF_0000, 0x0000_FF00, 0x0080_8080]);
    let info = m.words(0x340, &info);
    m.clear();
    let args = [
        m.hdc,
        0x7FFF_FFF0,
        10,
        32,
        10,
        0,
        0,
        2,
        1,
        bits,
        info,
        0,
        0x00CC_0020,
    ];
    assert_eq!(m.call("StretchDIBits", &args), 1);
    assert_eq!(m.shown().map(|(b, _)| b), Some([0, 10, 15, 19]));
}

/// A program's StretchDIBits drawn at another size on a top-down DIB
/// section leaves error 87, and at its size none, as on Windows 98 SE
/// ("StretchDIBits at x 10, 32 wide").
#[test]
fn stretch_di_bits_at_another_size_leaves_error_87() {
    let mut m = Machine::new("stretch-87");
    let bits = m.words(0x300, &[0x0201_0201]);
    let mut info = vec![40, 4, 1, 8 << 16 | 1, 0, 0, 0, 0, 4, 0];
    info.extend([0x00FF_FFFF, 0x00FF_0000, 0x0000_FF00, 0x0080_8080]);
    let info = m.words(0x340, &info);
    for (w, err) in [(32, 87), (2, 0)] {
        crate::win32::gdi32::set_error(&mut m.cpu, 0);
        let args = [m.hdc, 10, 10, w, 1, 0, 0, 2, 1, bits, info, 0, 0x00CC_0020];
        assert_eq!(m.call("StretchDIBits", &args), 1);
        assert_eq!(crate::win32::last_error(&mut m.cpu), err, "{w}");
    }
    // Where none of it shows, past the surface or the clip region, it
    // leaves none (EMF16.EXE, "StretchDIBits at 300,10, 8 by 4" and
    // "StretchDIBits clipped to 100,100-120,120").
    let clip = m.call("CreateRectRgn", &[100, 100, 120, 120]);
    m.call("SelectClipRgn", &[m.hdc, clip]);
    for (x, err) in [(10_000, 0), (10, 0), (105, 87)] {
        crate::win32::gdi32::set_error(&mut m.cpu, 0);
        let args = [m.hdc, x, x, 32, 1, 0, 0, 2, 1, bits, info, 0, 0x00CC_0020];
        assert_eq!(m.call("StretchDIBits", &args), 1);
        assert_eq!(crate::win32::last_error(&mut m.cpu), err, "at {x}");
    }
    // Its far edge past 32767 wraps over the surface, and it leaves 87
    // though it draws nothing ("StretchDIBits at y 32767, 8 by 4").
    m.call("SelectClipRgn", &[m.hdc, 0]);
    crate::win32::gdi32::set_error(&mut m.cpu, 0);
    let args = [
        m.hdc,
        10,
        32767,
        8,
        4,
        0,
        0,
        2,
        1,
        bits,
        info,
        0,
        0x00CC_0020,
    ];
    m.call("StretchDIBits", &args);
    assert_eq!(crate::win32::last_error(&mut m.cpu), 87);
}

/// A STRETCHDIBITS record's far edge keeps 32 bits: drawn at x 32764 or
/// 32767, 8 wide, it is past the surface and leaves no error, where the
/// call's wraps over it, as on Windows 98 SE and 95 (EMF16.EXE,
/// "STRETCHDIBITS record at 32764,10, 8 by 4" and those by it).
#[test]
fn a_dib_records_far_edge_keeps_32_bits() {
    let mut m = Machine::new("record-far-edge");
    let header = [40, 4, 2, 24 << 16 | 1, 0, 0, 0, 0, 0, 0];
    let rows = [0x0000_00FF, 0, 0, 0x0000_00FF, 0, 0];
    for (x, error, shown) in [
        (10, 87, Some(([10, 10, 17, 13], 32))),
        (32764, 0, None),
        (32767, 0, None),
        (40000, 0, None),
    ] {
        let mut stretch = vec![x, 10, x + 7, 13, x, 10, 0, 0, 4, 2, 80, 40, 120, 24, 0];
        stretch.extend([SRCCOPY, 8, 4]);
        stretch.extend(header);
        stretch.extend(rows);
        let data = metafile(&[(81, &stretch)]);
        assert_eq!(m.play(&data, FULL), ((1, error), shown), "at {x}");
    }
}

/// StretchDIBits drawn at another size or mirrored leaves error 87 by
/// the DIB, the target and the desktop's depth, as on Windows 98 SE on
/// the S3 ViRGE's desktops of 8, 16 and 24 bits and the S3 Trio64's of
/// 32 ("API StretchDIBits", results-win98se-86box.txt,
/// results-depth-win98se-86box.txt and results-depth-trio64-win98se-
/// 86box.txt), but for the first such call into each memory DC
/// ("first StretchDIBits into"), though the same picture's
/// STRETCHDIBITS record leaves none on a bottom-up section or a bitmap.
#[test]
fn stretch_di_bits_leaves_error_87_by_the_dib_and_the_target() {
    for bpp in [8, 16, 32] {
        stretch_di_bits_at_depth(bpp);
    }
}

/// Change the desktop to `bits` bits a pixel, with a DEVMODE of dmSize,
/// dmFields DM_BITSPERPEL and dmBitsPerPel.
fn set_depth(m: &mut Machine, bits: u32) {
    let mut mode = vec![0; 39];
    mode[9] = 156;
    mode[10] = 0x4_0000;
    mode[26] = bits;
    let mode = m.words(0x100, &mode);
    let changed = crate::win32::user32::sysparams::change_display_settings(&mut m.cpu, &[mode, 0]);
    assert_eq!(changed, Some(0));
}

fn stretch_di_bits_at_depth(desktop: u32) {
    let mut m = Machine::new(&format!("stretch-87-targets-{desktop}"));
    set_depth(&mut m, desktop);
    let name = m.words(
        0x200,
        &[u32::from_le_bytes(*b"DISP"), u32::from_le_bytes(*b"LAY\0")],
    );
    let screen = m.call("CreateDCA", &[name, 0, 0, 0]);
    assert_ne!(screen, 0);
    let depth = m.call("GetDeviceCaps", &[screen, 12]);
    assert_eq!(depth, desktop);
    // Whether a DIB of `bits` stretched without a mirror into GDI's own
    // targets leaves none.
    let gdis = |bits: u32| matches!((bits, depth), (8, 8 | 16) | (16, 16) | (32, 32));
    let bottom_up = m.call("CreateCompatibleDC", &[0]);
    let info = m.words(0x300, &[40, 64, 64, 24 << 16 | 1, 0, 0, 0, 0, 0, 0]);
    let section = m.call(
        "CreateDIBSection",
        &[bottom_up, info, 0, m.at + 0x380, 0, 0],
    );
    m.call("SelectObject", &[bottom_up, section]);
    let bitmap_dc = m.call("CreateCompatibleDC", &[0]);
    let bitmap = m.call("CreateCompatibleBitmap", &[screen, 64, 64]);
    m.call("SelectObject", &[bitmap_dc, bitmap]);
    let mono_dc = m.call("CreateCompatibleDC", &[0]);
    let mono = m.call("CreateBitmap", &[64, 64, 1, 1, 0]);
    m.call("SelectObject", &[mono_dc, mono]);
    let bits = m.words(0x400, &[0; 16]);
    for (target, own, dc) in [
        ("a top-down section", false, m.hdc),
        ("a bottom-up section", false, bottom_up),
        ("a bitmap", true, bitmap_dc),
        ("a monochrome bitmap", false, mono_dc),
        ("the screen", true, screen),
    ] {
        // The first call into a new memory DC leaves none.
        let mut first = !matches!(target, "the screen" | "a top-down section");
        for bpp in [1, 4, 8, 16, 24, 32] {
            let sizes = [
                (2, 8, 4),
                (2, 2, 1),
                (2, 4, -2),
                (-2, 8, 4),
                (2, 12, 6),
                (2, 16, 8),
            ];
            for (rows, w, h) in sizes {
                // A DIB of 4 by `rows`, its color table all black.
                let mut header = vec![40, 4, rows as u32, bpp << 16 | 1, 0, 0, 0, 0, 0, 0];
                header.extend(vec![0; if bpp <= 8 { 1 << bpp } else { 0 }]);
                let header = m.words(0x500, &header);
                let args = [
                    dc, 10, 10, w as u32, h as u32, 0, 0, 4, 2, bits, header, 0, SRCCOPY,
                ];
                let (_, error) = m.result("StretchDIBits", &args);
                let none = (own && h > 0 && gdis(bpp)) || std::mem::take(&mut first);
                let want = if none { 0 } else { 87 };
                assert_eq!(
                    error, want,
                    "{target}, {bpp} bits, {rows} rows to {w} by {h}"
                );
            }
        }
    }
}

/// A blit from another memory DC counts as the target's first stretch
/// at once where it is stretched and the source or the target is a DIB
/// section, and is mirrored; otherwise only once DeleteDC deletes the
/// source, a failed blit too ("rule21 first StretchBlt from a monochrome
/// bitmap across only into a bottom-up section: 1, then StretchDIBits
/// err 87", "into a bitmap: 1, then StretchDIBits err 0", "from a 24-bit
/// section across only into a bitmap", "rule26", "rule27 StretchBlt
/// mirrored at its size from a monochrome bitmap, kept,", "a failing
/// StretchBlt past its edge, the source deleted", "BitBlt from A and from
/// B, B deleted", in results-new-win98se-86box.txt and
/// results-new-trio64-win98se-86box.txt).
#[test]
fn a_blit_from_a_memory_dc_counts_when_stretched_into_or_from_a_section_or_its_source_goes() {
    let mut m = Machine::new("first source");
    set_depth(&mut m, 16);
    let header = m.words(0x500, &[40, 4, 2, 24 << 16 | 1, 0, 0, 0, 0, 0, 0]);
    let bits = m.words(0x400, &[0; 8]);
    let after = |m: &mut Machine, dc: u32| {
        let args = [dc, 10, 10, 5, 2, 0, 0, 4, 2, bits, header, 0, SRCCOPY];
        m.result("StretchDIBits", &args).1
    };
    // Kind 0 a monochrome bitmap, 1 a 24-bit DIB section.
    let made = |m: &mut Machine, kind: u32| {
        let dc = m.call("CreateCompatibleDC", &[0]);
        let bm = if kind == 0 {
            m.call("CreateBitmap", &[64, 64, 1, 1, 0])
        } else {
            let info = m.words(0xB00, &[40, 64, 64, 24 << 16 | 1, 0, 0, 0, 0, 0, 0]);
            m.call("CreateDIBSection", &[dc, info, 0, m.at + 0xC00, 0, 0])
        };
        m.call("SelectObject", &[dc, bm]);
        dc
    };
    // (source, target, target rectangle, source deleted, error after).
    let cases: [(u32, u32, [i32; 4], bool, u32); 9] = [
        (0, 1, [0, 0, 8, 4], false, 87),
        (0, 0, [0, 0, 8, 4], false, 0),
        (1, 0, [0, 0, 8, 4], false, 87),
        (1, 1, [0, 0, 4, 4], false, 0),
        (0, 0, [4, 0, -4, 4], false, 87),
        (0, 0, [0, 0, 8, 4], true, 87),
        (1, 1, [0, 0, 4, 4], true, 87),
        // Past the monochrome bitmap's edge: fails, and counts only once
        // the source is deleted.
        (0, 1, [0, 0, 16, 1], false, 0),
        (0, 1, [0, 0, 16, 1], true, 87),
    ];
    for (source, target, [x, y, w, h], gone, want) in cases {
        let to = made(&mut m, target);
        let from = made(&mut m, source);
        let (sw, sh) = if w == 16 { (80, 1) } else { (4, 4) };
        let to_args = [x, y, w, h].map(|v| v as u32);
        m.call(
            "StretchBlt",
            &[
                to, to_args[0], to_args[1], to_args[2], to_args[3], from, 0, 0, sw, sh, SRCCOPY,
            ],
        );
        if gone {
            m.call("DeleteDC", &[from]);
        }
        assert_eq!(
            after(&mut m, to),
            want,
            "{source} to {target} {:?}, deleted {gone}",
            [x, y, w, h]
        );
    }
}

/// A Windows metafile's STRETCHDIB record draws as StretchDIBits does,
/// but leaves no error 87 and doesn't use up the DC's first stretch: what
/// PlayMetaFile does there wasn't probed (#4792).
#[test]
fn a_wmf_dib_record_leaves_no_error_87() {
    let mut m = Machine::new("wmf-stretch-dib");
    set_depth(&mut m, 16);
    // A 24-bit DIB of 4 by 2.
    let mut dib: Vec<u32> = vec![40, 4, 2, 24 << 16 | 1, 0, 0, 0, 0, 0, 0];
    dib.extend([0; 6]);
    let wmf = wmf_stretch_dib(&mut m, &dib);
    let dc = m.call("CreateCompatibleDC", &[0]);
    let bitmap = m.call("CreateBitmap", &[64, 64, 1, 16, 0]);
    m.call("SelectObject", &[dc, bitmap]);
    m.call("PatBlt", &[dc, 0, 0, 64, 64, 0x00FF_0062]);
    assert_eq!(m.result("PlayMetaFile", &[dc, wmf]), (1, 0));
    assert_eq!(m.result("PlayMetaFile", &[dc, wmf]), (1, 0));
    assert_eq!(m.call("GetPixel", &[dc, 12, 10]), 0, "the record drew");
    let header = m.words(0x500, &[40, 4, 2, 24 << 16 | 1, 0, 0, 0, 0, 0, 0]);
    let bits = m.words(0x400, &[0; 8]);
    let args = [dc, 10, 10, 5, 2, 0, 0, 4, 2, bits, header, 0, SRCCOPY];
    assert_eq!(m.result("StretchDIBits", &args).1, 0, "still the first");
    assert_eq!(m.result("StretchDIBits", &args).1, 87);
    m.call("DeleteMetaFile", &[wmf]);
}

/// A Windows metafile of a STRETCHDIB record, SRCCOPY and DIB_RGB_COLORS
/// from the source's 4 by 2 at 0,0 to 5 by 2 at 10,10, of the DIB `dib`.
fn wmf_stretch_dib(m: &mut Machine, dib: &[u32]) -> u32 {
    let mut params: Vec<u16> = vec![0x0020, 0x00CC, 0, 2, 4, 0, 0, 2, 5, 10, 10];
    params.extend(dib.iter().flat_map(|&d| [d as u16, (d >> 16) as u16]));
    let mut data: Vec<u16> = vec![1, 9, 0x300, 0, 0, 0, 0, 0, 0];
    data.extend([3 + params.len() as u16, 0, 0x0F43]);
    data.extend(&params);
    data.extend([3, 0, 0]);
    data[3] = data.len() as u16;
    let words: Vec<u32> = data
        .chunks(2)
        .map(|c| u32::from(c[0]) | u32::from(*c.get(1).unwrap_or(&0)) << 16)
        .collect();
    let at = m.words(0x1000, &words);
    let wmf = m.call("SetMetaFileBitsEx", &[2 * data.len() as u32, at]);
    assert_ne!(wmf, 0);
    wmf
}

/// A Windows metafile's STRETCHDIB record of an RLE8 DIB without the
/// size of its codes leaves no error, as on main, where the call leaves
/// 87 ("first after RLE8 without a size"): what PlayMetaFile does there
/// wasn't probed (#4792).
#[test]
fn a_wmf_dib_record_of_rle_without_a_size_leaves_no_error() {
    let mut m = Machine::new("wmf-rle");
    let mut dib = vec![40, 4, 2, 8 << 16 | 1, 1, 0, 0, 0, 1, 0];
    dib.extend([0x00FF_0000, 0x0100_0004]);
    let wmf = wmf_stretch_dib(&mut m, &dib);
    let dc = m.call("CreateCompatibleDC", &[0]);
    let bitmap = m.call("CreateBitmap", &[64, 64, 1, 32, 0]);
    m.call("SelectObject", &[dc, bitmap]);
    assert_eq!(m.result("PlayMetaFile", &[dc, wmf]), (1, 0));
    m.call("DeleteMetaFile", &[wmf]);
}

/// The first StretchDIBits at another size or mirrored into a memory DC
/// leaves no error and the DC's later ones do, as on Windows 98 SE
/// ("first StretchDIBits into" and "first STRETCHDIBITS record into" in
/// results-depth-win98se-86box.txt): a call at the DIB's size doesn't
/// count, nor one that leaves none for its DIB's depth; a record counts
/// as a call; a new DC with the same bitmap starts again, and a new
/// bitmap in the same DC doesn't.
#[test]
fn stretch_di_bits_leaves_no_error_the_first_time_into_a_dc() {
    let mut m = Machine::new("stretch-first");
    set_depth(&mut m, 16);
    let header = m.words(0x500, &[40, 4, 2, 24 << 16 | 1, 0, 0, 0, 0, 0, 0]);
    let mut eight = vec![40, 4, 2, 8 << 16 | 1, 0, 0, 0, 0, 256, 0];
    eight.extend(vec![0; 256]);
    let eight = m.words(0x600, &eight);
    let bits = m.words(0x400, &[0; 8]);
    let stretch_of = |m: &mut Machine, dc: u32, w: i32, header: u32| {
        let args = [
            dc, 10, 10, w as u32, 2, 0, 0, 4, 2, bits, header, 0, SRCCOPY,
        ];
        m.result("StretchDIBits", &args).1
    };
    let stretch = |m: &mut Machine, dc: u32, w: i32| stretch_of(m, dc, w, header);
    let new_dc = |m: &mut Machine| {
        let dc = m.call("CreateCompatibleDC", &[0]);
        let bitmap = m.call("CreateBitmap", &[64, 64, 1, 16, 0]);
        m.call("SelectObject", &[dc, bitmap]);
        (dc, bitmap)
    };
    // A DIB of 8 bits into a bitmap of the 16-bit desktop leaves none,
    // and the next call is still the first.
    let (dc, _) = new_dc(&mut m);
    assert_eq!(stretch_of(&mut m, dc, 5, eight), 0);
    assert_eq!(stretch(&mut m, dc, 5), 0);
    assert_eq!(stretch(&mut m, dc, 5), 87);
    // A STRETCHDIBITS record of a DIB drawn at another size is the first.
    let mut record = vec![10, 10, 17, 13, 10, 10, 0, 0, 4, 2, 80, 40, 120, 24, 0];
    record.extend([SRCCOPY, 8, 4]);
    record.extend([40, 4, 2, 24 << 16 | 1, 0, 0, 0, 0, 0, 0]);
    record.extend([0; 6]);
    let data = metafile(&[(81, &record)]);
    let (dc, _) = new_dc(&mut m);
    let h = m.load(&data);
    let rect = m.words(0x200, &FULL.map(|v| v as u32));
    assert_eq!(m.result("PlayEnhMetaFile", &[dc, h, rect]), OK);
    assert_eq!(m.result("PlayEnhMetaFile", &[dc, h, rect]), (1, 87));
    assert_eq!(stretch(&mut m, dc, 5), 87);
    m.call("DeleteEnhMetaFile", &[h]);
    let (dc, bitmap) = new_dc(&mut m);
    assert_eq!(stretch(&mut m, dc, 4), 0);
    assert_eq!(stretch(&mut m, dc, -5), 0, "mirrored, the first");
    assert_eq!(stretch(&mut m, dc, 5), 87);
    // The same bitmap in a new DC.
    let spare = m.call("CreateBitmap", &[1, 1, 1, 1, 0]);
    m.call("SelectObject", &[dc, spare]);
    let again = m.call("CreateCompatibleDC", &[0]);
    m.call("SelectObject", &[again, bitmap]);
    assert_eq!(stretch(&mut m, again, 5), 0);
    // A call that fails doesn't use up the first, which is the next that
    // draws: with no BITMAPINFO, a header of 20 bytes, or an RLE DIB
    // without its size.
    let mut rle = vec![40, 4, 2, 4 << 16 | 1, 2, 0, 0, 0, 16, 0];
    rle.extend([0; 16]);
    let rle = m.words(0x900, &rle);
    let short = m.words(0x9A0, &[20, 4, 2, 24 << 16 | 1, 0, 0, 0, 0, 0, 0]);
    for (what, info) in [("no BITMAPINFO", 0), ("20 bytes", short), ("RLE", rle)] {
        let (dc, _) = new_dc(&mut m);
        let args = [dc, 10, 10, 5, 2, 0, 0, 4, 2, bits, info, 0, SRCCOPY];
        let (drawn, _) = m.result("StretchDIBits", &args);
        assert!(drawn == 0 || drawn == GDI_ERROR, "{what}");
        assert_eq!(stretch(&mut m, dc, 5), 0, "{what}");
        assert_eq!(stretch(&mut m, dc, 5), 87, "{what}");
    }
    // After a BitBlt from another memory DC that DeleteDC then deleted or
    // a StretchBlt from the DC itself at another size the first leaves
    // 87, after a BitBlt from a memory DC still there, a PatBlt, a BitBlt
    // from the DC itself or from the screen none ("first BitBlt from a
    // bitmap into", "rule26 BitBlt from a monochrome bitmap, then
    // nothing" in results-new-win98se-86box.txt, "first StretchBlt from
    // itself at another size into", "first PatBlt into", "first BitBlt
    // from itself into", "first BitBlt from the screen into").
    for (blit, error) in [
        ("BitBlt", 0),
        ("BitBlt, the source deleted", 87),
        ("StretchBlt itself", 87),
        ("PatBlt", 0),
        ("itself", 0),
        ("screen", 0),
    ] {
        let (to, _) = new_dc(&mut m);
        let from = m.call("CreateCompatibleDC", &[0]);
        let mono = m.call("CreateBitmap", &[4, 4, 1, 1, 0]);
        m.call("SelectObject", &[from, mono]);
        if blit.starts_with("BitBlt") {
            m.call("BitBlt", &[to, 0, 0, 4, 4, from, 0, 0, SRCCOPY]);
            if blit.ends_with("deleted") {
                m.call("DeleteDC", &[from]);
            }
        } else if blit == "StretchBlt itself" {
            m.call("StretchBlt", &[to, 0, 0, 8, 8, to, 20, 20, 4, 4, SRCCOPY]);
        } else if blit == "itself" {
            m.call("BitBlt", &[to, 0, 0, 4, 4, to, 20, 20, SRCCOPY]);
        } else if blit == "screen" {
            let display = [u32::from_le_bytes(*b"DISP"), u32::from_le_bytes(*b"LAY\0")];
            let name = m.words(0x200, &display);
            let screen = m.call("CreateDCA", &[name, 0, 0, 0]);
            m.call("BitBlt", &[to, 0, 0, 4, 4, screen, 0, 0, SRCCOPY]);
            m.call("DeleteDC", &[screen]);
        } else {
            m.call("PatBlt", &[to, 0, 0, 4, 4, 0x00FF_0062]);
        }
        assert_eq!(stretch(&mut m, to, 5), error, "after {blit}");
    }
    // Into a monochrome bitmap a StretchBlt from the DC itself doesn't
    // count unless mirrored ("first StretchBlt from itself at another
    // size into a monochrome bitmap", "first StretchBlt from itself
    // shrinking" and "mirrored into a monochrome bitmap").
    for (dst, error) in [([0, 0, 8, 8], 0), ([0, 0, 2, 2], 0), ([4, 0, -4, 4], 87)] {
        let to = m.call("CreateCompatibleDC", &[0]);
        let mono = m.call("CreateBitmap", &[64, 64, 1, 1, 0]);
        m.call("SelectObject", &[to, mono]);
        let [x, y, w, h] = dst.map(|v: i32| v as u32);
        m.call("StretchBlt", &[to, x, y, w, h, to, 20, 20, 4, 4, SRCCOPY]);
        assert_eq!(stretch(&mut m, to, 5), error, "{dst:?}");
    }
    // StretchBlt from a display DC at another size counts into a DIB
    // section, not into a bitmap of the 16-bit desktop, and BitBlt from
    // it doesn't ("first StretchBlt at another size from a display DC
    // into", "first BitBlt from a display DC into").
    let display = [u32::from_le_bytes(*b"DISP"), u32::from_le_bytes(*b"LAY\0")];
    let name = m.words(0x200, &display);
    let screen = m.call("CreateDCA", &[name, 0, 0, 0]);
    let info = m.words(0xB00, &[40, 64, 64, 24 << 16 | 1, 0, 0, 0, 0, 0, 0]);
    for (section, n, error) in [(true, 8, 87), (false, 8, 0), (true, 4, 0)] {
        let to = m.call("CreateCompatibleDC", &[0]);
        let bitmap = if section {
            m.call("CreateDIBSection", &[to, info, 0, m.at + 0x380, 0, 0])
        } else {
            m.call("CreateBitmap", &[64, 64, 1, 16, 0])
        };
        assert_ne!(bitmap, 0);
        m.call("SelectObject", &[to, bitmap]);
        if n == 4 {
            m.call("BitBlt", &[to, 0, 0, 4, 4, screen, 0, 0, SRCCOPY]);
        } else {
            m.call("StretchBlt", &[to, 0, 0, n, n, screen, 0, 0, 4, 4, SRCCOPY]);
        }
        assert_eq!(stretch(&mut m, to, 5), error, "{section} {n}");
    }
    // Mirrored from any DC it counts, into a monochrome bitmap too
    // ("first StretchBlt from the screen mirrored into" in
    // results-depth-win98se-86box.txt); from a
    // printer's DC into a section it counts at its size too, and into a
    // bitmap, as from the HP LaserJet, only mirrored ("first BitBlt from
    // a printer into" in results-printer-win98se-86box.txt; the Canon's
    // counts stretched into a bitmap too, which the emulator's printer
    // doesn't follow).
    let mut name = b"rust-dos Printer".to_vec();
    name.resize(20, 0);
    let words: Vec<u32> = name
        .chunks(4)
        .map(|c| u32::from_le_bytes(c.try_into().unwrap()))
        .collect();
    let name = m.words(0xB40, &words);
    let dir = crate::test_dir::path("gdi-first-stretch-printer");
    let settings = crate::printer::PrinterSettings {
        output: crate::printer::PrinterOutput::Png,
        docpath: dir.clone(),
        ..Default::default()
    };
    m.cpu.bus.configure_printer(&settings, &dir);
    let printer = m.call("CreateDCA", &[0, name, 0, 0]);
    assert_ne!(printer, 0);
    // Blits from the LaserJet return 0 but for a StretchBlt at another
    // size, not mirrored, into a bitmap ("(its DC 1): 1 err 0").
    for (from, target, dst, done, error) in [
        (screen, 1, [4, 0, -4, 4], 1, 87),
        (screen, 16, [4, 0, -4, 4], 1, 87),
        (printer, 24, [0, 0, 4, 4], 0, 87),
        (printer, 24, [0, 0, 8, 8], 0, 87),
        (printer, 16, [0, 0, 4, 4], 0, 0),
        (printer, 16, [0, 0, 8, 8], 1, 0),
        (printer, 16, [0, 0, 2, 2], 1, 0),
        (printer, 1, [0, 0, 8, 4], 1, 0),
        (printer, 1, [4, 0, -4, 4], 0, 87),
    ] {
        let to = m.call("CreateCompatibleDC", &[0]);
        let bitmap = if target == 24 {
            m.call("CreateDIBSection", &[to, info, 0, m.at + 0x380, 0, 0])
        } else {
            m.call("CreateBitmap", &[64, 64, 1, target, 0])
        };
        m.call("SelectObject", &[to, bitmap]);
        let [x, y, w, h] = dst.map(|v: i32| v as u32);
        let blit = if w == 4 && h == 4 {
            m.result("BitBlt", &[to, x, y, 4, 4, from, 0, 0, SRCCOPY])
        } else {
            m.result("StretchBlt", &[to, x, y, w, h, from, 0, 0, 4, 4, SRCCOPY])
        };
        let what = format!("{from:X} into {target} bits, {dst:?}");
        assert_eq!(blit, (done, 0), "{what}");
        assert_eq!(stretch(&mut m, to, 5), error, "{what}");
    }
    // From the printer into its own DC a blit returns 1 ("BitBlt from a
    // printer into its own DC: 1 err 0"), and the one it does into a
    // bitmap draws 1-bit zeros, which a color bitmap takes as its DC's
    // text color ("pixels after StretchBlt from a printer at another size
    // into a bitmap: on black 1 000000, on white 1 000000", "NOTSRCCOPY,
    // into a bitmap: on black 1 FFFFFF", "SRCCOPY, text red, background
    // green, into a bitmap: on black 1 0000FF").
    let blit = m.result("BitBlt", &[printer, 10, 10, 4, 4, printer, 0, 0, SRCCOPY]);
    assert_eq!(blit, (1, 0));
    // There the LaserJet reads as white paper: a copy erases a square,
    // mirrored all but its first column, and NOTSRCCOPY leaves it
    // ("printer Probe printer page 0 with both squares, white paper
    // copied onto the second with BitBlt", "with StretchBlt mirrored",
    // "with BitBlt NOTSRCCOPY", in results-printer-win98se-86box.txt;
    // not every time, README.md). From another DC of the printer it reads as
    // black: on blank paper the copy is a black square ("a square,
    // another DC of the printer copied onto blank paper with BitBlt",
    // but for a few stray bits that change from run to run).
    let other = m.call("CreateDCA", &[0, name, 0, 0]);
    let (black, white) = (0x0000_0042, 0x00FF_0062);
    for (fill, rop, mirrored, from, kept) in [
        (black, SRCCOPY, false, printer, [false, false]),
        (black, SRCCOPY, true, printer, [true, false]),
        (black, 0x0033_0008, false, printer, [true, true]),
        (white, SRCCOPY, false, other, [true, true]),
    ] {
        m.call("PatBlt", &[printer, 200, 200, 40, 40, fill]);
        let blit = if mirrored {
            let w = -40i32 as u32;
            let args = [printer, 240, 200, w, 40, from, 500, 500, 40, 40, rop];
            m.call("StretchBlt", &args)
        } else {
            m.call("BitBlt", &[printer, 200, 200, 40, 40, from, 500, 500, rop])
        };
        assert_eq!(blit, 1);
        let left = m.call("GetPixel", &[printer, 200, 210]) == 0;
        let right = m.call("GetPixel", &[printer, 230, 210]) == 0;
        let what = format!("{rop:X}, mirrored {mirrored}, from {from:X}");
        assert_eq!([left, right], kept, "{what}");
    }
    m.call("DeleteDC", &[other]);
    let to = m.call("CreateCompatibleDC", &[0]);
    let bitmap = m.call("CreateBitmap", &[64, 64, 1, 16, 0]);
    m.call("SelectObject", &[to, bitmap]);
    m.call("PatBlt", &[to, 0, 0, 8, 8, 0x00FF_0062]);
    assert_eq!(m.call("GetPixel", &[to, 1, 1]), 0xFF_FFFF);
    let blit = m.result(
        "StretchBlt",
        &[to, 0, 0, 8, 8, printer, 0, 0, 4, 4, SRCCOPY],
    );
    assert_eq!(blit, (1, 0));
    assert_eq!(m.call("GetPixel", &[to, 1, 1]), 0);
    let not = 0x0033_0008;
    m.call("StretchBlt", &[to, 0, 0, 8, 8, printer, 0, 0, 4, 4, not]);
    assert_eq!(m.call("GetPixel", &[to, 1, 1]), 0xFF_FFFF);
    m.call("SetTextColor", &[to, 0x00_00FF]);
    let copy = SRCCOPY;
    m.call("StretchBlt", &[to, 0, 0, 8, 8, printer, 0, 0, 4, 4, copy]);
    assert_eq!(m.call("GetPixel", &[to, 1, 1]), 0x00_00FF);
    m.call("SetTextColor", &[to, 0]);
    // One that fails leaves the target as it was ("pixels after BitBlt
    // from a printer into a bitmap: on black 0 000000, on white 0
    // FFFFFF").
    m.call("PatBlt", &[to, 0, 0, 8, 8, 0x00FF_0062]);
    m.call("BitBlt", &[to, 0, 0, 4, 4, printer, 0, 0, SRCCOPY]);
    assert_eq!(m.call("GetPixel", &[to, 1, 1]), 0xFF_FFFF);
    // Into a display DC it fails ("BitBlt from a printer into a display
    // DC: 0").
    let blit = m.result("BitBlt", &[screen, 10, 10, 4, 4, printer, 0, 0, SRCCOPY]);
    assert_eq!(blit, (0, 0));
    // A deleted printer DC's blit fails and doesn't count ("first BitBlt
    // from a deleted printer DC into a bitmap: 0 err 0, then StretchDIBits
    // 5 by 2 0").
    let gone = m.call("CreateDCA", &[0, name, 0, 0]);
    m.call("DeleteDC", &[gone]);
    let to = m.call("CreateCompatibleDC", &[0]);
    let bitmap = m.call("CreateBitmap", &[64, 64, 1, 16, 0]);
    m.call("SelectObject", &[to, bitmap]);
    let blit = m.result("StretchBlt", &[to, 0, 0, 8, 8, gone, 0, 0, 4, 4, SRCCOPY]);
    assert_eq!(blit, (0, 0));
    assert_eq!(stretch(&mut m, to, 5), 0);
    m.call("DeleteDC", &[printer]);
    m.call("DeleteDC", &[screen]);
    // A blit from a DC that was deleted fails with no error and counts,
    // into a monochrome bitmap too, at any size ("first BitBlt from a
    // deleted DC into", "first blit from a deleted DC"); one from a
    // handle that never was a DC fails the same way and doesn't ("first
    // blit from a bitmap handle", "the value 1234").
    for (bits, size, deleted) in [
        (16, 4i32, true),
        (1, 4, true),
        (16, 8, true),
        (16, -4, true),
        (16, 4, false),
        (16, 8, false),
    ] {
        let to = m.call("CreateCompatibleDC", &[0]);
        let bitmap = m.call("CreateBitmap", &[64, 64, 1, bits, 0]);
        m.call("SelectObject", &[to, bitmap]);
        let from = if deleted {
            let gone = m.call("CreateCompatibleDC", &[0]);
            m.call("DeleteDC", &[gone]);
            gone
        } else {
            m.call("CreateBitmap", &[8, 8, 1, 1, 0])
        };
        let x = if size < 0 { 4 } else { 0 };
        let (w, h) = (size as u32, size.unsigned_abs());
        let blit = m.result("StretchBlt", &[to, x, 0, w, h, from, 0, 0, 4, 4, SRCCOPY]);
        let what = format!("{bits} bits, {size}, deleted {deleted}");
        assert_eq!(blit, (0, 0), "{what}");
        let error = if deleted { 87 } else { 0 };
        assert_eq!(stretch(&mut m, to, 5), error, "{what}");
    }
    // A window whose handle has a deleted DC's number is a window's: a
    // blit from it doesn't count ("first blit from a window handle").
    let mut dcs = Vec::new();
    let gone = loop {
        let dc = m.call("CreateCompatibleDC", &[0]);
        dcs.push(dc);
        if dc >= 0x500 {
            break dc;
        }
    };
    for dc in dcs {
        m.call("DeleteDC", &[dc]);
    }
    let user = &mut m.cpu.bus.win32.user;
    let mut window = 0;
    while window != gone {
        window = user.new_window(Default::default()).expect("a window");
    }
    assert!(user.is_window(gone));
    let to = m.call("CreateCompatibleDC", &[0]);
    let bitmap = m.call("CreateBitmap", &[64, 64, 1, 16, 0]);
    m.call("SelectObject", &[to, bitmap]);
    let blit = m.result("BitBlt", &[to, 0, 0, 4, 4, gone, 0, 0, SRCCOPY]);
    assert_eq!(blit, (0, 0));
    assert_eq!(stretch(&mut m, to, 5), 0);
    // A deleted DC's handle that holds another object again is that
    // object's: GDI forgets the DC.
    let gone = m.call("CreateCompatibleDC", &[0]);
    m.call("DeleteDC", &[gone]);
    assert!(m.cpu.bus.win32.gdi.deleted_dcs.contains(&gone));
    let mut made = Vec::new();
    while !made.contains(&gone) && made.len() < 20_000 {
        made.push(m.call("CreatePen", &[0, 1, 0]));
    }
    assert!(made.contains(&gone));
    assert!(!m.cpu.bus.win32.gdi.deleted_dcs.contains(&gone));
    // Into a DC's own 1 by 1 bitmap it leaves none ("first StretchDIBits
    // at 0,0 into a DC of its own 1 by 1 bitmap").
    let own = m.call("CreateCompatibleDC", &[0]);
    for _ in 0..2 {
        let args = [own, 0, 0, 5, 2, 0, 0, 4, 2, bits, header, 0, SRCCOPY];
        assert_eq!(m.result("StretchDIBits", &args).1, 0);
    }
    // SetDIBitsToDevice of rows above its band is the first, with no
    // error, and the next leaves 87; rows in its band don't count ("first
    // SetDIBitsToDevice ys 7 cy 1 start 0 lines 2 into", "ys 0 cy 2 start
    // 0 lines 4").
    let tall = m.words(0x700, &[40, 1, 8, 24 << 16 | 1, 0, 0, 0, 0, 0, 0]);
    let set = |m: &mut Machine, dc: u32, band: [u32; 4]| {
        let [ys, cy, start, lines] = band;
        let args = [dc, 10, 20, 1, cy, 0, ys, start, lines, bits, tall, 0];
        m.result("SetDIBitsToDevice", &args).1
    };
    let (to, _) = new_dc(&mut m);
    assert_eq!(set(&mut m, to, [0, 2, 0, 4]), 0);
    assert_eq!(stretch(&mut m, to, 5), 0, "after rows in the band");
    let (to, _) = new_dc(&mut m);
    assert_eq!(set(&mut m, to, [7, 1, 0, 2]), 0, "above the band");
    assert_eq!(set(&mut m, to, [7, 1, 0, 2]), 87, "above the band again");
    assert_eq!(stretch(&mut m, to, 5), 87, "after rows above the band");
    // A new bitmap in the DC that stretched.
    let other = m.call("CreateBitmap", &[64, 64, 1, 16, 0]);
    m.call("SelectObject", &[dc, other]);
    assert_eq!(stretch(&mut m, dc, 5), 87);
}

/// DrawDibDraw at another size into a memory DC counts as its first
/// stretch, so StretchDIBits at another size after it leaves error 87, and
/// a 24-bit DIB at its size counts on the 8-bit desktop, and on the 16-bit
/// desktop into a bottom-up DIB section of 24 bits only, as on Windows 98
/// SE ("first DrawDibDraw at another size into", "at its size into" and "of
/// 24 bits at its size into a bottom-up section of 16 bits" in
/// results-depth-win98se-86box.txt).
#[test]
fn drawdib_counts_as_the_dcs_first_stretch() {
    use crate::win32::vfw::msvfw32::{draw_dib_draw, draw_dib_open};
    let mut m = Machine::new("drawdib-first");
    set_depth(&mut m, 16);
    let info = m.words(0x500, &[40, 2, 2, 24 << 16 | 1, 0, 0, 0, 0, 0, 0]);
    let bits = m.words(0x400, &[0; 4]);
    let hdd = draw_dib_open(&mut m.cpu, &[]).unwrap();
    for (dxd, height, depth, error) in [
        (2, 0, 0, 0),
        (5, 0, 0, 87),
        (2, 64, 24, 87),
        (2, -64, 24, 0),
        (2, 64, 16, 0),
    ] {
        let hdc = m.call("CreateCompatibleDC", &[0]);
        let made = if height == 0 {
            m.call("CreateBitmap", &[64, 64, 1, 16, 0])
        } else {
            let section = m.words(
                0x600,
                &[40, 64, height as u32, depth << 16 | 1, 0, 0, 0, 0, 0, 0],
            );
            m.call("CreateDIBSection", &[hdc, section, 0, m.at + 0x700, 0, 0])
        };
        assert_ne!(made, 0);
        m.call("SelectObject", &[hdc, made]);
        let args = [hdd, hdc, 0, 0, dxd, 2, info, bits, 0, 0, 2, 2, 0];
        assert_eq!(draw_dib_draw(&mut m.cpu, &args), Some(1));
        let stretch = [hdc, 10, 10, 5, 2, 0, 0, 2, 2, bits, info, 0, SRCCOPY];
        let got = m.result("StretchDIBits", &stretch).1;
        assert_eq!(got, error, "DrawDibDraw {dxd} wide into {height}, {depth}");
    }
    // On the 8-bit desktop DrawDib dithers a DIB of 24 bits, which counts
    // at its size, and one of 32 bits doesn't ("first DrawDibDraw at its
    // size into a bitmap" and "of 32 bits at its size into").
    set_depth(&mut m, 8);
    let deep = m.words(0x580, &[40, 2, 2, 32 << 16 | 1, 0, 0, 0, 0, 0, 0]);
    for (dib, error) in [(info, 87), (deep, 0)] {
        let hdc = m.call("CreateCompatibleDC", &[0]);
        let made = m.call("CreateBitmap", &[64, 64, 1, 8, 0]);
        assert_ne!(made, 0);
        m.call("SelectObject", &[hdc, made]);
        let args = [hdd, hdc, 0, 0, 2, 2, dib, bits, 0, 0, 2, 2, 0];
        assert_eq!(draw_dib_draw(&mut m.cpu, &args), Some(1));
        let stretch = [hdc, 10, 10, 5, 2, 0, 0, 2, 2, bits, info, 0, SRCCOPY];
        assert_eq!(m.result("StretchDIBits", &stretch).1, error, "{dib:X}");
    }
}

/// CreatePolygonRgn and CreatePolyPolygonRgn cut their points to 16
/// bits, as Windows 98 SE and 95 do ("CreatePolygonRgn to x",
/// "CreatePolyPolygonRgn of 1" and "of 2"): a square to x 40000 runs
/// from -25536 to 0, one to 65546 from 0 to 10.
#[test]
fn polygon_regions_cut_their_points_to_16_bits() {
    let mut m = Machine::new("polygon-16");
    for (x, want) in [
        (40000, [-25536, 0, 0, 10]),
        (65546, [0, 0, 10, 10]),
        (70000, [0, 0, 4464, 10]),
    ] {
        let square = [0, 0, x, 0, x, 10, 0, 10];
        let points = m.words(0x300, &[square, square].concat());
        let counts = m.words(0x380, &[4, 4]);
        for (name, args) in [
            ("CreatePolygonRgn", [points, 4, 1, 0]),
            ("CreatePolyPolygonRgn", [points, counts, 1, 2]),
            ("CreatePolyPolygonRgn", [points, counts, 2, 2]),
        ] {
            let n = if name == "CreatePolygonRgn" { 3 } else { 4 };
            let region = m.call(name, &args[..n]);
            assert_ne!(region, 0);
            let rect = m.at + 0x400;
            assert_eq!(m.call("GetRgnBox", &[region, rect]), 2, "{name} {x}");
            let got: Vec<i32> = (0..4)
                .map(|i| m.cpu.bus.guest_read_32(rect + 4 * i) as i32)
                .collect();
            assert_eq!(got, want, "{name} {args:?} {x}");
        }
    }
}

/// A monochrome bitmap stretched into a DIB section is black and white,
/// not the DC's text and background colors, which a blit at its size
/// takes ("mono 1001 to 8" and "mono 1001 BitBlt").
#[test]
fn a_stretched_monochrome_bitmap_is_black_and_white_in_a_dib_section() {
    let mut m = Machine::new("mono-colors");
    let bits = m.words(0x300, &[0x90]);
    let src = m.call("CreateBitmap", &[4, 1, 1, 1, bits]);
    let from = m.call("CreateCompatibleDC", &[0]);
    m.call("SelectObject", &[from, src]);
    m.call("SetTextColor", &[m.hdc, 0x00_00FF]);
    m.call("SetBkColor", &[m.hdc, 0x00_FF00]);
    let args = [m.hdc, 10, 10, 4, 1, from, 0, 0, 0x00CC_0020];
    assert_eq!(m.call("BitBlt", &args), 1);
    assert_eq!([m.pixel(10, 10), m.pixel(11, 10)], [0x00_FF00, 0x00_00FF]);
    let args = [m.hdc, 10, 12, 8, 1, from, 0, 0, 4, 1, 0x00CC_0020];
    assert_eq!(m.call("StretchBlt", &args), 1);
    assert_eq!([m.pixel(10, 12), m.pixel(12, 12)], [0xFF_FFFF, 0]);
}

/// GetEnhMetaFileA reads no further than the first bytes of a file that
/// isn't a metafile, and fails without an error, as before.
#[test]
fn a_file_that_isnt_a_metafile_fails() {
    let dir = crate::test_dir::path("emf-not");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("BIG.BIN"), vec![0x55u8; 0x20000]).unwrap();
    let mut m = Machine::new("not");
    let name = "C:\\BIG.BIN";
    let at = m.at + 0x800;
    m.cpu.bus.guest_write_bytes(at, name.as_bytes());
    m.cpu.bus.guest_write_8(at + name.len() as u32, 0);
    assert_eq!(m.call("GetEnhMetaFileA", &[at]), 0);
}

/// Between two monochrome bitmaps, `ws` pixels stretched to `wd` across
/// or `down` in `mode`, one white source pixel on black at a time: for
/// each, the target pixels it lights, as the probe's "mono more" lines
/// print them.
fn mono_lines(m: &mut Machine, mode: u32, ws: u32, wd: u32, down: bool) -> String {
    (0..ws)
        .map(|k| {
            // A row is a word: across pixel k of the first, down pixel 0
            // of row k.
            let words: Vec<u32> = if down {
                (0..8)
                    .map(|r| (0x80 * (2 * r == k) as u32) | (0x80_0000 * (2 * r + 1 == k) as u32))
                    .collect()
            } else {
                vec![(0x80u32 >> (k % 8)) << (8 * (k / 8))]
            };
            let bits = m.words(0x400, &words);
            let from = m.call("CreateCompatibleDC", &[0]);
            let to = m.call("CreateCompatibleDC", &[0]);
            let (sw, sh) = if down { (1, ws) } else { (ws, 1) };
            let (tw, th) = if down { (1, 32) } else { (32, 1) };
            let sbm = m.call("CreateBitmap", &[sw, sh, 1, 1, bits]);
            let dbm = m.call("CreateBitmap", &[tw, th, 1, 1, 0]);
            m.call("SelectObject", &[from, sbm]);
            m.call("SelectObject", &[to, dbm]);
            m.call("PatBlt", &[to, 0, 0, tw, th, 0x0000_0042]);
            m.call("SetStretchBltMode", &[to, mode]);
            let (dw, dh) = if down { (1, wd) } else { (wd, 1) };
            let args = [to, 0, 0, dw, dh, from, 0, 0, sw, sh, SRCCOPY];
            m.call("StretchBlt", &args);
            let got = (0..wd)
                .map(|x| {
                    let (px, py) = if down { (0, x) } else { (x, 0) };
                    if m.call("GetPixel", &[to, px, py]) & 0xFF_FFFF != 0 {
                        '1'
                    } else {
                        '0'
                    }
                })
                .collect::<String>();
            for h in [from, to] {
                m.call("DeleteDC", &[h]);
            }
            for h in [sbm, dbm] {
                m.call("DeleteObject", &[h]);
            }
            got
        })
        .collect::<Vec<_>>()
        .join(" ")
}

/// Between monochrome bitmaps a shrink in BLACKONWHITE merges every
/// target pixel's source pixels, the last one's too: one white source
/// pixel among black ones leaves the target black but where a target
/// pixel shows it alone ("mono mirror BLACKONWHITE 4 to 2: 00 00 00 00",
/// "5 to 3: 100 000 000 000 000", "8 to 5: 10000 00000 00000 00000
/// 00000 00010 00000 00000" in results-depth-win98se-86box.txt).
#[test]
fn a_monochrome_shrink_merges_into_its_last_pixel_too() {
    let mut m = Machine::new("mono-shrink-merge");
    assert_eq!(mono_lines(&mut m, 1, 4, 2, false), "00 00 00 00");
    assert_eq!(mono_lines(&mut m, 1, 5, 3, false), "100 000 000 000 000");
    assert_eq!(
        mono_lines(&mut m, 1, 8, 5, false),
        "10000 00000 00000 00000 00000 00010 00000 00000"
    );
}

/// Between monochrome bitmaps a stretch picks across otherwise than
/// down: 9 to 7 leaves out source pixels 2 and 6 across and 2 and 7
/// down, and 2 to 5 grows pixel 0 to two pixels across and to three
/// down ("mono more COLORONCOLOR 9 to 7", "9 to 7 down", "2 to 5", "2
/// to 5 down" in results-depth-win98se-86box.txt).
#[test]
fn a_monochrome_stretch_picks_across_otherwise_than_down() {
    let mut m = Machine::new("mono-across-down");
    // COLORONCOLOR
    let c = 3;
    assert_eq!(
        mono_lines(&mut m, c, 9, 7, false),
        "1000000 0100000 0000000 0010000 0001000 0000100 0000000 0000010 0000001"
    );
    assert_eq!(
        mono_lines(&mut m, c, 9, 7, true),
        "1000000 0100000 0000000 0010000 0001000 0000100 0000010 0000000 0000001"
    );
    assert_eq!(mono_lines(&mut m, c, 2, 5, false), "11000 00111");
    assert_eq!(mono_lines(&mut m, c, 2, 5, true), "11100 00011");
    assert_eq!(
        mono_lines(&mut m, c, 5, 21, false),
        "111100000000000000000 000011111000000000000 000000000111100000000 \
         000000000000011110000 000000000000000001111"
    );
}

/// A stretch between monochrome bitmaps, black, from `src` (left, top,
/// width, height) of a `size` bitmap with only `white` (a row, or a
/// column where `column`) white, to `dst` of a 16 by 16 one: where the
/// target is white.
fn mono_blit(
    m: &mut Machine,
    size: (u32, u32),
    white: u32,
    column: bool,
    dst: [u32; 4],
    src: [u32; 4],
) -> Vec<(u32, u32)> {
    let (w, h) = size;
    // Rows of a word each, two to a u32.
    let row = |y: u32| -> u32 {
        match (column, y == white) {
            (true, _) => 0x80 >> white,
            (false, true) => 0xFFFF,
            (false, false) => 0,
        }
    };
    let words: Vec<u32> = (0..h.div_ceil(2))
        .map(|i| row(2 * i) | (row(2 * i + 1) << 16))
        .collect();
    let bits = m.words(0x400, &words);
    let from = m.call("CreateCompatibleDC", &[0]);
    let to = m.call("CreateCompatibleDC", &[0]);
    let sbm = m.call("CreateBitmap", &[w, h, 1, 1, bits]);
    let dbm = m.call("CreateBitmap", &[16, 16, 1, 1, 0]);
    m.call("SelectObject", &[from, sbm]);
    m.call("SelectObject", &[to, dbm]);
    m.call("PatBlt", &[to, 0, 0, 16, 16, 0x0000_0042]);
    // COLORONCOLOR
    m.call("SetStretchBltMode", &[to, 3]);
    let [dx, dy, dw, dh] = dst;
    let [sx, sy, sw, sh] = src;
    let args = [to, dx, dy, dw, dh, from, sx, sy, sw, sh, SRCCOPY];
    m.call("StretchBlt", &args);
    let mut lit = Vec::new();
    for y in 0..16 {
        for x in 0..16 {
            if m.call("GetPixel", &[to, x, y]) & 0xFF_FFFF != 0 {
                lit.push((x, y));
            }
        }
    }
    for h in [from, to] {
        m.call("DeleteDC", &[h]);
    }
    for h in [sbm, dbm] {
        m.call("DeleteObject", &[h]);
    }
    lit
}

/// Between monochrome bitmaps a stretch mirrored one way across picks
/// down as other bitmaps do: 9 by 5 to 7 by 3, the target running back
/// across, shows source rows 1, 2 and 4, where not mirrored it shows 0,
/// 2 and 3 ("mono two COLORONCOLOR 9x5 to 7x3 target back across" and
/// "9x5 to 7x3" in results-depth-win98se-86box.txt). And 5 pixels to 5,
/// mirrored both ways, turns round, which leaves the pixel it starts
/// from as it was ("mono
/// more COLORONCOLOR 5 to 5 target back source back: 010000 001000
/// 000100 000010 000000"), but not stretched on the other axis.
#[test]
fn a_monochrome_stretch_mirrored_one_way_picks_as_other_bitmaps() {
    let mut m = Machine::new("mono-mirrored");
    let back = 7u32.wrapping_neg();
    // The source row each target row shows, at a column both cover.
    let rows = |m: &mut Machine, dst: [u32; 4]| -> Vec<u32> {
        let mut shown = vec![u32::MAX; 3];
        for k in 0..5 {
            for (x, y) in mono_blit(m, (9, 5), k, false, dst, [0, 0, 9, 5]) {
                if x == 3 {
                    shown[y as usize] = k;
                }
            }
        }
        shown
    };
    assert_eq!(rows(&mut m, [0, 0, 7, 3]), [0, 2, 3], "not mirrored");
    let mirrored = rows(&mut m, [7, 0, back, 3]);
    assert_eq!(mirrored, [1, 2, 4], "target back across");
    // Each source pixel's target columns, 5 to 5 both running back.
    let back = 5u32.wrapping_neg();
    let cols: Vec<Vec<(u32, u32)>> = (0..5)
        .map(|k| mono_blit(&mut m, (5, 1), k, true, [5, 0, back, 1], [4, 0, back, 1]))
        .collect();
    let want: Vec<Vec<(u32, u32)>> = (1..5).map(|x| vec![(x, 0)]).chain([vec![]]).collect();
    assert_eq!(cols, want);
    // Stretched down, 3 rows to 5, it leaves none: source column 4 lights
    // column 5 ("mono gen 5x3 to 5x5 both back across").
    let lit = mono_blit(&mut m, (5, 3), 4, true, [5, 0, back, 5], [4, 0, back, 3]);
    let column: Vec<(u32, u32)> = (0..5).map(|y| (5, y)).collect();
    assert_eq!(lit, column, "stretched down");
}

/// A copy at its size mirrored both ways turns round into a plain copy of
/// the pixels at the rectangles' other ends between two bitmaps of the
/// screen's format and between two DIB sections, but not from one kind to
/// the other ("mono gen pair screen-format to screen-format BitBlt 5 back:
/// 10 20 30 40 -", "pair 24-bit section to 24-bit section 5 to 5 both
/// back: 10 20 30 40 -", "pair screen-format to 24-bit section 5 to 5 both
/// back: 10 20 30 40 50", and between monochrome bitmaps at twice the
/// size through the mapping "BitBlt 3 mirrored by the mapping at twice
/// the size: - 90 A0 B0 C0 D0 E0 -" in results-kept-win98se-86box.txt).
#[test]
fn a_copy_mirrored_at_its_size_turns_round_between_bitmaps_of_one_kind() {
    let mut m = Machine::new("turns-round");
    let name = m.words(
        0x200,
        &[u32::from_le_bytes(*b"DISP"), u32::from_le_bytes(*b"LAY\0")],
    );
    let screen = m.call("CreateDCA", &[name, 0, 0, 0]);
    let info = m.words(0x300, &[40, 16, 1, 24 << 16 | 1, 0, 0, 0, 0, 0, 0]);
    let bitmap = |m: &mut Machine, section: bool| {
        let dc = m.call("CreateCompatibleDC", &[0]);
        let bm = if section {
            m.call("CreateDIBSection", &[dc, info, 0, m.at + 0x380, 0, 0])
        } else {
            m.call("CreateCompatibleBitmap", &[screen, 16, 1])
        };
        m.call("SelectObject", &[dc, bm]);
        m.call("PatBlt", &[dc, 0, 0, 16, 1, 0x0000_0042]);
        dc
    };
    let white = |m: &mut Machine, dc: u32, x: u32| m.call("GetPixel", &[dc, x, 0]) & 0xFF_FFFF != 0;
    // Source pixel 4 white, copied from 4 back to 0 into 5 back to 1:
    // whether column 5 shows it.
    let start_shown = |m: &mut Machine, from_section: bool, to_section: bool, bitblt: bool| {
        let from = bitmap(m, from_section);
        let to = bitmap(m, to_section);
        m.call("SetPixel", &[from, 4, 0, 0xFF_FFFF]);
        let back = 5u32.wrapping_neg();
        if bitblt {
            m.call("BitBlt", &[to, 5, 0, back, 1, from, 4, 0, SRCCOPY]);
        } else {
            let args = [to, 5, 0, back, 1, from, 4, 0, back, 1, SRCCOPY];
            m.call("StretchBlt", &args);
        }
        white(m, to, 5)
    };
    assert!(!start_shown(&mut m, false, false, true), "bitmaps, BitBlt");
    let shown = start_shown(&mut m, false, false, false);
    assert!(!shown, "bitmaps, StretchBlt");
    assert!(!start_shown(&mut m, true, true, false), "sections");
    assert!(start_shown(&mut m, false, true, false), "bitmap to section");
    assert!(start_shown(&mut m, true, false, true), "section to bitmap");
    // Between monochrome bitmaps, both DCs mirrored by their mapping at
    // two device pixels a logical one: the copy of 3 logical pixels runs
    // over device pixels 9 to 14 of the target from 1 to 6 of the
    // source, so source pixel 1 lights 9.
    let mono = |m: &mut Machine| {
        let dc = m.call("CreateCompatibleDC", &[0]);
        let bm = m.call("CreateBitmap", &[16, 1, 1, 1, 0]);
        m.call("SelectObject", &[dc, bm]);
        m.call("PatBlt", &[dc, 0, 0, 16, 1, 0x0000_0042]);
        dc
    };
    let from = mono(&mut m);
    let to = mono(&mut m);
    m.call("SetPixel", &[from, 1, 0, 0xFF_FFFF]);
    for (dc, org) in [(from, 7), (to, 15)] {
        m.call("SetMapMode", &[dc, 8]);
        m.call("SetWindowExtEx", &[dc, 1, 1, 0]);
        m.call("SetViewportExtEx", &[dc, 2u32.wrapping_neg(), 2, 0]);
        m.call("SetViewportOrgEx", &[dc, org, 0, 0]);
    }
    m.call("BitBlt", &[to, 0, 0, 3, 1, from, 0, 0, SRCCOPY]);
    m.call("SetMapMode", &[to, 1]);
    m.call("SetViewportOrgEx", &[to, 0, 0, 0]);
    let lit: Vec<u32> = (0..16).filter(|&x| white(&mut m, to, x)).collect();
    assert_eq!(lit, [9], "at twice the size through the mapping");
}

/// 24-bit pixels into a 1-bit target, the copy within one byte of its row
/// and past its first bit, the widths within one pixel: each target pixel
/// shows the source pixel its bit in the byte further on, and black past
/// the smaller width ("rule2 24 to 1 width 5 at 3: - - - 30 40", "width
/// 8 at 1: 10 20 30 40 50 60 70 80", "rule3 24 to 1 5 to 4 at 2: - - 20
/// 30 -" in results-kept-win98se-86box.txt).
#[test]
fn twenty_four_bits_into_one_within_a_byte_shift_by_its_bit() {
    let mut m = Machine::new("nudge");
    let section = |m: &mut Machine, bits: u32, w: u32| {
        let info = m.words(
            0x300,
            &[40, w, 1, bits << 16 | 1, 0, 0, 0, 0, 2, 0, 0, 0xFF_FFFF],
        );
        let dc = m.call("CreateCompatibleDC", &[0]);
        let bm = m.call("CreateDIBSection", &[dc, info, 0, m.at + 0x380, 0, 0]);
        m.call("SelectObject", &[dc, bm]);
        m.call("PatBlt", &[dc, 0, 0, w, 1, 0x0000_0042]);
        dc
    };
    // The target pixels source pixel k lights, copying `sw` pixels to
    // `tw` at `at`.
    let lit = |m: &mut Machine, sw: u32, tw: u32, at: u32, k: u32| -> Vec<u32> {
        let from = section(m, 24, sw);
        let to = section(m, 1, 16);
        m.call("SetPixel", &[from, k, 0, 0xFF_FFFF]);
        // COLORONCOLOR, as the probe's lines.
        m.call("SetStretchBltMode", &[to, 3]);
        m.call(
            "StretchBlt",
            &[to, at, 0, tw, 1, from, 0, 0, sw, 1, SRCCOPY],
        );
        (0..16)
            .filter(|&x| m.call("GetPixel", &[to, x, 0]) & 0xFF_FFFF != 0)
            .collect()
    };
    let width_5_at_3: Vec<Vec<u32>> = (0..5).map(|k| lit(&mut m, 5, 5, 3, k)).collect();
    assert_eq!(width_5_at_3, [vec![], vec![], vec![], vec![3], vec![4]]);
    let width_8_at_1: Vec<Vec<u32>> = (0..8).map(|k| lit(&mut m, 8, 8, 1, k)).collect();
    assert_eq!(width_8_at_1, (1..9).map(|x| vec![x]).collect::<Vec<_>>());
    let five_to_four_at_2: Vec<Vec<u32>> = (0..5).map(|k| lit(&mut m, 5, 4, 2, k)).collect();
    assert_eq!(
        five_to_four_at_2,
        [vec![], vec![], vec![2], vec![3], vec![]]
    );
}

/// The 24-bit shift into 1 bit: none where one rectangle is mirrored
/// down ("rule15 24 to 1 5x2 to 5x2 at 1 target down: 11 21 31 41 51 10
/// 20 30 40 50", "source down"), and by StretchDIBits mirrored both ways
/// at its size, which doesn't turn round, as it is ("rule17 StretchDIBits
/// 24-bit to 1-bit section 5,-5 from 4,-5: - 10 20 30 40"; in
/// results-kept-win98se-86box.txt and results-new-win98se-86box.txt).
#[test]
fn twenty_four_bits_into_one_mirrored_down_or_by_stretch_di_bits() {
    let mut m = Machine::new("nudge more");
    // Each source pixel k of 5 (row 0, or rows 0 and 1), white alone:
    // the target pixels it lights, as x + 16 * y.
    let lit = |m: &mut Machine, to: u32, rows: u32| -> Vec<u32> {
        (0..16 * rows)
            .filter(|&i| m.call("GetPixel", &[to, i % 16, i / 16]) & 0xFF_FFFF != 0)
            .collect()
    };
    let down = |m: &mut Machine, target: bool, k: u32| -> Vec<u32> {
        let from = two_colour_section(m, 24, 5, 2);
        m.call("SetPixel", &[from, k % 5, k / 5, 0xFF_FFFF]);
        let to = two_colour_section(m, 1, 16, 2);
        m.call("SetStretchBltMode", &[to, 3]);
        let (dy, dh, sy, sh) = if target {
            (1, -2i32, 0, 2i32)
        } else {
            (0, 2, 1, -2)
        };
        m.call(
            "StretchBlt",
            &[to, 1, dy, 5, dh as u32, from, 0, sy, 5, sh as u32, SRCCOPY],
        );
        lit(m, to, 2)
    };
    for target in [true, false] {
        let got: Vec<Vec<u32>> = (0..10).map(|k| down(&mut m, target, k)).collect();
        // Row 0 of the source to row 1 and the other way, each pixel one
        // to the right as it is placed: no shift.
        let want: Vec<Vec<u32>> = (0..10)
            .map(|k| vec![k % 5 + 1 + 16 * (1 - k / 5)])
            .collect();
        assert_eq!(got, want, "mirrored down, the target {target}");
    }
    let dib = |m: &mut Machine, k: u32| -> Vec<u32> {
        let info = m.words(0x500, &[40, 5, 1, 24 << 16 | 1, 0, 0, 0, 0, 0, 0]);
        let mut pixels = [0u32; 4];
        for b in 3 * k..3 * k + 3 {
            pixels[(b / 4) as usize] |= 0xFF << (8 * (b % 4));
        }
        let bits = m.words(0x540, &pixels);
        let to = two_colour_section(m, 1, 16, 1);
        m.call("SetStretchBltMode", &[to, 3]);
        let back = -5i32 as u32;
        m.call(
            "StretchDIBits",
            &[to, 5, 0, back, 1, 4, 0, back, 1, bits, info, 0, SRCCOPY],
        );
        lit(m, to, 1)
    };
    let got: Vec<Vec<u32>> = (0..5).map(|k| dib(&mut m, k)).collect();
    assert_eq!(got, [vec![], vec![1], vec![2], vec![3], vec![4]]);
}

/// Its shift from 24 bits into one at its size goes by the pixels the
/// target's clip and edges leave of it. In results-new-win98se-86box.txt:
/// "mono gen rule21 24 to 1 5 to 5 at 1 clipped: - 10 - - -", "at 2
/// clipped: - - - - -", "5 to 5 at 13: - - - - -", "5 to 5 at -2: - -
/// 00 10 20" (clipped to x 0 to 3).
#[test]
fn twenty_four_bits_into_one_shift_by_what_the_clip_leaves() {
    let mut m = Machine::new("nudge clipped");
    let lit = |m: &mut Machine, at: i32, clip: bool| -> Vec<Vec<u32>> {
        (0..5)
            .map(|k| {
                let from = two_colour_section(m, 24, 5, 1);
                m.call("SetPixel", &[from, k, 0, 0xFF_FFFF]);
                let to = two_colour_section(m, 1, 16, 1);
                // BLACKNESS, as the probe's targets start.
                m.call("PatBlt", &[to, 0, 0, 16, 1, 0x0000_0042]);
                m.call("SetStretchBltMode", &[to, 3]);
                if clip {
                    let r = m.call("CreateRectRgn", &[0, 0, 3, 16]);
                    m.call("SelectClipRgn", &[to, r]);
                    m.call("DeleteObject", &[r]);
                }
                m.call(
                    "StretchBlt",
                    &[to, at as u32, 0, 5, 1, from, 0, 0, 5, 1, SRCCOPY],
                );
                // Outside the clip GetPixel fails: not lit, as the probe
                // counts it.
                (0..16)
                    .filter(|&x| {
                        let c = m.call("GetPixel", &[to, x, 0]);
                        c != 0xFFFF_FFFF && c & 0xFF_FFFF != 0
                    })
                    .collect()
            })
            .collect()
    };
    let none: Vec<Vec<u32>> = vec![vec![]; 5];
    assert_eq!(
        lit(&mut m, 1, true),
        [vec![], vec![1], vec![], vec![], vec![]]
    );
    assert_eq!(lit(&mut m, 2, true), none);
    assert_eq!(lit(&mut m, 13, false), none);
    assert_eq!(
        lit(&mut m, -2, false),
        [vec![], vec![], vec![0], vec![1], vec![2]]
    );
}

/// A StretchBlt from a source of no height into a target of some draws
/// nothing and succeeds, from a DIB section or a monochrome bitmap
/// ("rule11 8-bit section on white 0,16 from 0,0,8,0: 1
/// 11111111111111111111111111111111", "rule11 mono on white 0,16 from
/// 0,0,8,0: 1" in results-kept-win98se-86box.txt).
#[test]
fn a_source_of_no_height_draws_nothing_and_succeeds() {
    let mut m = Machine::new("no height");
    for section in [true, false] {
        let from = if section {
            two_colour_section(&mut m, 8, 4, 1)
        } else {
            mono_bitmap(&mut m, 4, 1)
        };
        m.call("PatBlt", &[from, 0, 0, 4, 1, 0x00FF_0062]);
        let to = mono_bitmap(&mut m, 32, 1);
        m.call("PatBlt", &[to, 0, 0, 32, 1, 0x00FF_0062]);
        let r = m.call("StretchBlt", &[to, 0, 0, 16, 1, from, 0, 0, 8, 0, SRCCOPY]);
        let got = (r, row_bits(&mut m, to, 32));
        assert_eq!(got, (1, vec![1; 32]), "section {section}");
    }
}

/// Within one monochrome bitmap, a copy at its size onto pixels of its
/// own after it leaves the bitmap as it was, and succeeds; one onto
/// pixels before it copies ("rule within mono StretchBlt 2,5 from 0,5:
/// 1,1011000000000000", "rule2 within mono 0,0,5,1 from 2,0,5,1: 1,
/// 11000000" in results-kept-win98se-86box.txt).
#[test]
fn a_copy_within_a_monochrome_bitmap_onto_pixels_after_it_does_nothing() {
    let mut m = Machine::new("within");
    let row = |m: &mut Machine, dx: u32, sx: u32| -> (u32, Vec<u32>) {
        let dc = m.call("CreateCompatibleDC", &[0]);
        let bm = m.call("CreateBitmap", &[16, 1, 1, 1, 0]);
        m.call("SelectObject", &[dc, bm]);
        m.call("PatBlt", &[dc, 0, 0, 16, 1, 0x0000_0042]);
        for x in [0, 2, 3] {
            m.call("SetPixel", &[dc, x, 0, 0xFF_FFFF]);
        }
        let r = m.call("StretchBlt", &[dc, dx, 0, 5, 1, dc, sx, 0, 5, 1, SRCCOPY]);
        let bits = (0..8)
            .map(|x| u32::from(m.call("GetPixel", &[dc, x, 0]) & 0xFF_FFFF != 0))
            .collect();
        (r, bits)
    };
    assert_eq!(row(&mut m, 2, 0), (1, vec![1, 0, 1, 1, 0, 0, 0, 0]));
    assert_eq!(row(&mut m, 0, 2), (1, vec![1, 1, 0, 0, 0, 0, 0, 0]));
    assert_eq!(row(&mut m, 5, 0), (1, vec![1, 0, 1, 1, 0, 1, 0, 1]));
}

/// A memory DC holding a DIB section of `bits` bits (two colours, black
/// and white), `w` by `h`, all black.
fn two_colour_section(m: &mut Machine, bits: u32, w: u32, h: u32) -> u32 {
    let info = m.words(
        0x300,
        &[40, w, h, bits << 16 | 1, 0, 0, 0, 0, 2, 0, 0, 0xFF_FFFF],
    );
    let dc = m.call("CreateCompatibleDC", &[0]);
    let bm = m.call("CreateDIBSection", &[dc, info, 0, m.at + 0x380, 0, 0]);
    m.call("SelectObject", &[dc, bm]);
    m.call("PatBlt", &[dc, 0, 0, w, h, 0x0000_0042]);
    dc
}

/// A memory DC holding a monochrome bitmap of GDI's, `w` by `h`, all
/// black.
fn mono_bitmap(m: &mut Machine, w: u32, h: u32) -> u32 {
    let dc = m.call("CreateCompatibleDC", &[0]);
    let bm = m.call("CreateBitmap", &[w, h, 1, 1, 0]);
    m.call("SelectObject", &[dc, bm]);
    m.call("PatBlt", &[dc, 0, 0, w, h, 0x0000_0042]);
    dc
}

/// Row 0 of `dc`'s first `n` pixels, 1 where white.
fn row_bits(m: &mut Machine, dc: u32, n: u32) -> Vec<u32> {
    (0..n)
        .map(|x| u32::from(m.call("GetPixel", &[dc, x, 0]) & 0xFF_FFFF != 0))
        .collect()
}

/// A stretch from a DIB section past its edges draws its whole target,
/// the pixels past them black, and so does a copy at its size mirrored
/// both ways; one at its size not mirrored is cut to the section's
/// pixels ("rule7 8-bit width 4 pattern 5 on white 0,16 from 0,8: 1
/// 11001100000000001111111111111111", "rule8 8-bit section StretchBlt
/// 7,-8 from 7,-8: 1 10100000111111111111111111111111", "rule8 8-bit
/// section BitBlt 0,8 from 0,8: 1 10101111111111111111111111111111" in
/// results-kept-win98se-86box.txt).
#[test]
fn a_stretch_from_a_dib_section_past_its_edge_shows_black_there() {
    let mut m = Machine::new("past");
    let copy = |m: &mut Machine, dx: u32, dw: i32, sx: u32, sw: i32, bitblt: bool| {
        let from = two_colour_section(m, 8, 4, 2);
        m.call("SetPixel", &[from, 0, 0, 0xFF_FFFF]);
        m.call("SetPixel", &[from, 2, 0, 0xFF_FFFF]);
        let to = mono_bitmap(m, 16, 1);
        m.call("SetStretchBltMode", &[to, 3]);
        m.call("PatBlt", &[to, 0, 0, 16, 1, 0x00FF_0062]);
        let r = if bitblt {
            m.call("BitBlt", &[to, dx, 0, dw as u32, 1, from, sx, 0, SRCCOPY])
        } else {
            m.call(
                "StretchBlt",
                &[to, dx, 0, dw as u32, 1, from, sx, 0, sw as u32, 1, SRCCOPY],
            )
        };
        (r, row_bits(m, to, 16))
    };
    assert_eq!(
        copy(&mut m, 0, 16, 0, 8, false),
        (1, vec![1, 1, 0, 0, 1, 1, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0])
    );
    assert_eq!(
        copy(&mut m, 7, -8, 7, -8, false),
        (1, vec![1, 0, 1, 0, 0, 0, 0, 0, 1, 1, 1, 1, 1, 1, 1, 1])
    );
    assert_eq!(
        copy(&mut m, 0, 8, 0, 8, true),
        (1, vec![1, 0, 1, 0, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1])
    );
}

/// From a bitmap of GDI's a stretch whose source reaches past its pixels
/// fails and draws nothing; a copy at its size is cut to them ("rule5
/// past mono 0,0,16,1 from 0,0,8,1: 0 0000000000000000", "rule5 past mono
/// 0,0,8,1 from -2,0,8,1: 1 0011110000000000" in
/// results-kept-win98se-86box.txt).
#[test]
fn a_stretch_from_a_bitmap_of_gdis_past_its_edge_fails() {
    let mut m = Machine::new("past gdi");
    let copy = |m: &mut Machine, dw: u32, sx: i32| {
        let from = mono_bitmap(m, 4, 1);
        m.call("PatBlt", &[from, 0, 0, 4, 1, 0x00FF_0062]);
        let to = mono_bitmap(m, 16, 1);
        let r = m.call(
            "StretchBlt",
            &[to, 0, 0, dw, 1, from, sx as u32, 0, 8, 1, SRCCOPY],
        );
        (r, row_bits(m, to, 16))
    };
    assert_eq!(copy(&mut m, 16, 0), (0, vec![0; 16]));
    assert_eq!(
        copy(&mut m, 8, -2),
        (1, vec![0, 0, 1, 1, 1, 1, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0])
    );
}

/// From a bitmap of GDI's, a copy whose source runs back past the
/// bitmap's edge succeeds and draws black there, where one that runs
/// forward fails. In results-new-win98se-86box.txt: "rule13 mono to mono
/// SRCCOPY across 0,8 from 7,-8: 1 00000101111111111111111111111111",
/// "across 0,16 from 7,-8: 1 00000000001100111111111111111111".
#[test]
fn a_copy_from_a_bitmap_of_gdis_running_back_past_its_edge_draws_black() {
    let mut m = Machine::new("past back");
    let copy = |m: &mut Machine, dw: u32| {
        let from = mono_bitmap(m, 4, 4);
        m.call("SetPixel", &[from, 0, 0, 0xFF_FFFF]);
        m.call("SetPixel", &[from, 2, 0, 0xFF_FFFF]);
        let to = mono_bitmap(m, 32, 1);
        m.call("PatBlt", &[to, 0, 0, 32, 1, 0x00FF_0062]);
        let back = -8i32 as u32;
        let r = m.call(
            "StretchBlt",
            &[to, 0, 0, dw, 1, from, 7, 0, back, 1, SRCCOPY],
        );
        (r, row_bits(m, to, 16))
    };
    let white = |n: usize| std::iter::repeat_n(1, n);
    let at_size: Vec<_> = [0, 0, 0, 0, 0, 1, 0, 1]
        .into_iter()
        .chain(white(8))
        .collect();
    assert_eq!(copy(&mut m, 8), (1, at_size));
    let stretched: Vec<_> = [0; 10].into_iter().chain([1, 1, 0, 0, 1, 1]).collect();
    assert_eq!(copy(&mut m, 16), (1, stretched));
}

/// BitBlt and StretchBlt keep 16 bits of each coordinate and size, as
/// Windows 98 SE does on both cards: every "edge wrap" line of
/// results-edge-win98se-86box.txt and results-edge-trio64-win98se-86box.txt
/// and every "wrap2" copy of results-wrap2-win98se-86box.txt and
/// results-wrap2-trio64-win98se-86box.txt, from a black monochrome 4 by 4
/// bitmap into a white 16 by 16 one, replayed.
#[test]
fn blits_keep_16_bits_of_each_coordinate_as_windows_98_does() {
    let logs = [
        include_str!("../../../fixtures/probe-enh-metafile/results-edge-win98se-86box.txt"),
        include_str!("../../../fixtures/probe-enh-metafile/results-edge-trio64-win98se-86box.txt"),
        include_str!("../../../fixtures/probe-enh-metafile/results-wrap2-win98se-86box.txt"),
        include_str!("../../../fixtures/probe-enh-metafile/results-wrap2-trio64-win98se-86box.txt"),
    ];
    let mut m = Machine::new("wrap");
    let from = mono_bitmap(&mut m, 4, 4);
    let to = mono_bitmap(&mut m, 16, 16);
    // WRAP2.EXE's copies: x, y, width, height, the source's x, y, width
    // and height, with a width of 0 for BitBlt.
    let wrap2: [(&str, [u32; 8]); 12] = [
        ("BitBlt y 65538", [0, 65538, 1, 4, 0, 0, 0, 0]),
        ("BitBlt y 0x7FFFFFFE", [0, 0x7FFF_FFFE, 1, 4, 0, 0, 0, 0]),
        ("BitBlt source y 65534", [0, 2, 1, 4, 0, 65534, 0, 0]),
        ("BitBlt width 65539", [0, 0, 65539, 1, 0, 0, 0, 0]),
        ("BitBlt height 65539", [0, 0, 1, 65539, 0, 0, 0, 0]),
        ("StretchBlt y 65538", [0, 65538, 1, 8, 0, 0, 1, 4]),
        ("StretchBlt width 65544", [0, 0, 65544, 1, 0, 0, 4, 1]),
        ("StretchBlt height 65544", [0, 0, 1, 65544, 0, 0, 1, 4]),
        ("StretchBlt source x 65536", [2, 0, 8, 1, 65536, 0, 4, 1]),
        ("StretchBlt source y 65536", [0, 2, 1, 8, 0, 65536, 1, 4]),
        (
            "StretchBlt source width 65538",
            [0, 0, 8, 1, 0, 0, 65538, 1],
        ),
        (
            "StretchBlt source height 65538",
            [0, 0, 1, 8, 0, 0, 1, 65538],
        ),
    ];
    let mut lines = 0;
    for line in logs.iter().flat_map(|l| l.lines()) {
        let Some((what, got)) = line.split_once(": ") else {
            continue;
        };
        let args = if let Some(rest) = what.strip_prefix("edge wrap ") {
            let (how, at) = rest.rsplit_once(" at ").unwrap();
            let x = at.parse::<i32>().unwrap() as u32;
            match how {
                "BitBlt" => [x, 0, 4, 1, 0, 0, 0, 0],
                "StretchBlt 4 to 4" => [x, 0, 4, 1, 0, 0, 4, 1],
                "BitBlt from source x" => [2, 0, 4, 1, x, 0, 0, 0],
                "StretchBlt 4 to 8" => [x, 0, 8, 1, 0, 0, 4, 1],
                _ => panic!("{line}"),
            }
        } else if let Some(how) = what.strip_prefix("wrap2 ") {
            if how.starts_with("page from ") {
                continue;
            }
            wrap2.iter().find(|w| w.0 == how).expect(line).1
        } else {
            continue;
        };
        // "1 err 0 row 0011111111111111"
        let words: Vec<&str> = got.split(' ').collect();
        let (answer, column, bits) = (words[0], words[3] == "column", words[4]);
        m.call("PatBlt", &[to, 0, 0, 16, 16, 0x00FF_0062]);
        let [x, y, w, h, xs, ys, ws, hs] = args;
        let r = if ws == 0 {
            m.call("BitBlt", &[to, x, y, w, h, from, xs, ys, SRCCOPY])
        } else {
            let r = [to, x, y, w, h, from, xs, ys, ws, hs, SRCCOPY];
            m.call("StretchBlt", &r)
        };
        let drawn: String = (0..16)
            .map(|i| {
                let (px, py) = if column { (0, i) } else { (i, 0) };
                let white = m.call("GetPixel", &[to, px, py]) & 0xFF_FFFF != 0;
                if white { '1' } else { '0' }
            })
            .collect();
        let want = (answer.to_string(), bits);
        assert_eq!((r.to_string(), drawn.as_str()), want, "{line}");
        lines += 1;
    }
    assert_eq!(lines, 2 * 28 + 2 * 12);
}

/// From a DIB section into a bitmap of the screen's format or a window,
/// BitBlt and StretchBlt give back rows, mirrored 1; into a section 1. In
/// results-new-win98se-86box.txt: "rule32 24-bit section to
/// screen-format: 4x3 5 ... 4x-3 1 -4x3 1 ...; BitBlt all 9, at 2,3 5,
/// from 0,7 2 rows 2, past 6", "rule32 8-bit section to a window: ...
/// BitBlt all 9, at 2,3 9", "rule32 24-bit section to 1-bit section: 4x3
/// 1".
#[test]
fn a_blit_from_a_dib_section_to_the_screens_format_gives_back_rows() {
    let mut m = Machine::new("rows");
    let from = two_colour_section(&mut m, 24, 7, 9);
    let to = m.call("CreateCompatibleDC", &[0]);
    let screen = crate::win32::user32::paint::get_dc(&mut m.cpu, &[0]).unwrap();
    let bitmap = m.call("CreateCompatibleBitmap", &[screen, 16, 16]);
    m.call("SelectObject", &[to, bitmap]);
    let stretch = |m: &mut Machine, to: u32, w: i32, h: i32| {
        let (x, y) = (if w < 0 { 4 } else { 0 }, if h < 0 { 3 } else { 0 });
        let r = [to, x, y, w as u32, h as u32, from, 1, 2, 4, 5, SRCCOPY];
        m.call("StretchBlt", &r)
    };
    let blit = |m: &mut Machine, to: u32, x: u32, y: u32, w: u32, h: u32, sx: u32, sy: u32| {
        m.call("BitBlt", &[to, x, y, w, h, from, sx, sy, SRCCOPY])
    };
    assert_eq!(stretch(&mut m, to, 4, 3), 5);
    assert_eq!(stretch(&mut m, to, 8, 9), 5);
    assert_eq!(stretch(&mut m, to, 4, -3), 1);
    assert_eq!(stretch(&mut m, to, -4, 3), 1);
    assert_eq!(blit(&mut m, to, 0, 0, 7, 9, 0, 0), 9);
    assert_eq!(blit(&mut m, to, 2, 3, 4, 5, 1, 2), 5);
    assert_eq!(blit(&mut m, to, 0, 0, 4, 2, 0, 7), 2);
    assert_eq!(blit(&mut m, to, 0, 0, 4, 6, 0, 6), 6);
    assert_eq!(blit(&mut m, screen, 2, 3, 4, 5, 1, 2), 9);
    assert_eq!(stretch(&mut m, screen, 4, 3), 5);
    let section = two_colour_section(&mut m, 1, 16, 16);
    assert_eq!(stretch(&mut m, section, 4, 3), 1);
    assert_eq!(blit(&mut m, section, 0, 0, 7, 9, 0, 0), 1);
}

/// Between two bitmaps of GDI's or two DIB sections, a stretch within one
/// pixel of its source gives back the source's width one row taller, 1
/// one taller and wider, else its rows; not mirrored, nor between the
/// two kinds. In results-new-win98se-86box.txt: "rule34 mono to mono
/// from 4x5: 4x6 4 4x4 5 5x5 5 3x5 5 5x6 1 3x4 5 5x4 5 3x6 4 4x7 1 6x5
/// 1", "8-bit section to 8-bit section from 4x5: 4x6 4", "8-bit section
/// to mono from 4x5: 4x6 1", "mono to mono from 4x5 target mirrored
/// across: 4x6 1". A display DC as the source counts as a bitmap of
/// GDI's ("srcrows a display DC to mono: 4x6 4 4x4 5", "a display DC to
/// 8-bit section: 4x6 1" in results-srcrows-win98se-86box.txt).
#[test]
fn a_stretch_by_one_pixel_gives_back_the_sources_rows_or_width() {
    let mut m = Machine::new("by one");
    // Into a target mirrored across where `back`.
    let answer = |m: &mut Machine, from: u32, to: u32, back: bool| -> Vec<u32> {
        // 0 a monochrome bitmap, 1 a display DC, else a section of that
        // many bits.
        let make = |m: &mut Machine, kind: u32| {
            if kind == 0 {
                mono_bitmap(m, 12, 12)
            } else if kind == 1 {
                display_dc(m)
            } else {
                two_colour_section(m, kind, 12, 12)
            }
        };
        let sizes = [
            (4, 6),
            (4, 4),
            (5, 5),
            (3, 5),
            (5, 6),
            (3, 4),
            (5, 4),
            (3, 6),
            (4, 7),
            (6, 5),
        ];
        sizes
            .iter()
            .map(|&(dw, dh)| {
                let (s, t) = (make(m, from), make(m, to));
                let (x, dw) = if back { (dw, -dw) } else { (0, dw) };
                let r = [t, x as u32, 0, dw as u32, dh as u32, s, 1, 1, 4, 5, SRCCOPY];
                m.call("StretchBlt", &r)
            })
            .collect()
    };
    let one = vec![4, 5, 5, 5, 1, 5, 5, 4, 1, 1];
    assert_eq!(answer(&mut m, 0, 0, false), one, "mono to mono");
    assert_eq!(answer(&mut m, 8, 8, false), one, "8-bit sections");
    assert_eq!(
        answer(&mut m, 8, 0, false),
        vec![1; 10],
        "a section to mono"
    );
    assert_eq!(answer(&mut m, 0, 0, true), vec![1; 10], "mirrored");
    assert_eq!(answer(&mut m, 1, 0, false), one, "a display DC to mono");
    assert_eq!(
        answer(&mut m, 1, 8, false),
        vec![1; 10],
        "a display DC to a section"
    );
}

/// Into the printer's page BitBlt and StretchBlt give back what the
/// Canon Bubble-Jet BJC-4000's do, which the HP LaserJet's do too: from a
/// bitmap of GDI's as between two such bitmaps, but 0 at its size, by
/// BitBlt and one pixel larger both ways; from a DIB section its rows as
/// into a bitmap once StartPage started a page, 1 before, mirrored 1 with
/// the Canon's error 2306 on a page and off one ("prncol no document from
/// 8-bit section: ... -4x6 from 4x5 1/2306", "prncol on a page from
/// 8-bit section: ... -4x6 from 4x5 1/2306" in
/// results-prncol-win98se-86box.txt, where the LaserJet leaves 87 and
/// none); from a display DC 0, with error 87. Into the printer's
/// information context they fail. In results-prnrows-win98se-86box.txt:
/// "prnrows mono StretchBlt 4x6: 4", "5x6: 0", "4x5: 0", "8x9: 1",
/// "-4x6: 1", "BitBlt 7x9: 0", "8-bit section StretchBlt 4x6: 5",
/// "BitBlt 7x9: 9"; in results-srcrows-win98se-86box.txt "srcrows 8-bit
/// section to the printer: 4x6 1"; in results-edge-win98se-86box.txt
/// "edge printer from 8-bit section before StartPage rop CC0020: 4x6
/// 1/0", "from mono before StartPage rop CC0020: 4x6 4/0 4x4 5/0 5x6
/// 0/0", "from a display DC rop CC0020: 4x6 0/87", "from mono into the
/// IC rop CC0020: 4x6 0/0 4x4 0/0", "from 8-bit section into the IC rop
/// CC0020: 4x6 0/0"; in results-more-win98se-86box.txt the other sizes
/// before StartPage ("more printer before StartPage from mono: ... 5x5
/// from 4x5 5/0 5x6 from 4x5 0/0 3x6 from 4x5 4/0 ... -4x6 from 4x5 1/0
/// ...; BitBlt 7x9 0/0", "from 8-bit section: 4x6 from 4x5 1/0 ...")
/// and outside a job ("more printer no document from 8-bit section").
#[test]
fn blits_into_the_printer_give_back_what_the_canon_does() {
    let mut m = Machine::new("printer answers");
    let printer = laserjet(&mut m);
    let answers = |m: &mut Machine, from: u32| -> Vec<u32> {
        let sizes = [
            (4, 6),
            (4, 4),
            (5, 5),
            (5, 6),
            (3, 6),
            (4, 5),
            (8, 9),
            (-4, 6),
        ];
        let mut got: Vec<u32> = sizes
            .iter()
            .map(|&(w, h)| {
                let x = if w < 0 { 104 } else { 100 };
                let r = [
                    printer, x, 100, w as u32, h as u32, from, 1, 1, 4, 5, SRCCOPY,
                ];
                m.call("StretchBlt", &r)
            })
            .collect();
        got.push(m.call("BitBlt", &[printer, 100, 100, 7, 9, from, 0, 0, SRCCOPY]));
        got
    };
    let mono = mono_bitmap(&mut m, 12, 12);
    let section = two_colour_section(&mut m, 8, 12, 12);
    assert_eq!(
        answers(&mut m, section),
        vec![1; 9],
        "a section outside a job"
    );
    // A section mirrored, outside a job and on a page.
    let mirrored = |m: &mut Machine| {
        let r = [printer, 104, 100, -4i32 as u32, 6, section, 1, 1, 4, 5, SRCCOPY];
        m.result("StretchBlt", &r)
    };
    assert_eq!(mirrored(&mut m), (1, 2306), "a section mirrored outside a job");
    let doc = m.words(0xB80, &[20, 0, 0, 0, 0]);
    assert!(m.call("StartDocA", &[printer, doc]) as i32 > 0);
    let gdis = vec![4, 5, 5, 0, 4, 0, 1, 1, 0];
    assert_eq!(answers(&mut m, mono), gdis, "mono before StartPage");
    assert_eq!(
        answers(&mut m, section),
        vec![1; 9],
        "a section before StartPage"
    );
    assert_eq!(m.call("StartPage", &[printer]), 1);
    assert_eq!(answers(&mut m, mono), gdis, "mono");
    let rows = vec![5, 5, 5, 5, 5, 5, 5, 1, 9];
    assert_eq!(answers(&mut m, section), rows, "a section");
    assert_eq!(mirrored(&mut m), (1, 2306), "a section mirrored on a page");
    let display = display_dc(&mut m);
    crate::win32::set_last_error(&mut m.cpu, 0);
    assert_eq!(answers(&mut m, display), vec![0; 9], "a display DC");
    assert_eq!(crate::win32::last_error(&mut m.cpu), 87);
    m.call("AbortDoc", &[printer]);
    m.call("DeleteDC", &[printer]);
    let name = laserjet_name(&mut m);
    let ic = m.call("CreateICA", &[0, name, 0, 0]);
    assert_ne!(ic, 0);
    for from in [mono, section] {
        let r = [ic, 100, 100, 4, 6, from, 1, 1, 4, 5, SRCCOPY];
        assert_eq!(m.call("StretchBlt", &r), 0, "into the IC");
        let r = [ic, 100, 100, 4, 5, from, 1, 1, SRCCOPY];
        assert_eq!(m.call("BitBlt", &r), 0, "into the IC");
    }
}

/// `MORE.EXE`'s answers, replayed: into the HP LaserJet with no document,
/// before StartPage, after Windows 3.0's Escape(STARTDOC), between pages,
/// after EndDoc, on a page in MM_LOENGLISH (y up) and into its
/// information context, each case in a new printer DC; blits under a
/// mapping that flips or scales one DC; the same-way negative sizes'
/// answers; and PatBlt past 16 bits. Every line of
/// results-more-win98se-86box.txt and
/// results-more-trio64-win98se-86box.txt, a display DC standing for a
/// window and the screen. Left out: the blits the LaserJet's driver
/// faulted in ("fault"), PatBlt into the information context while a
/// window's DC was held, which gave back 0 for no reason the logs settle
/// (README, "MORE.EXE"), and the printer's states from a DIB section,
/// where the emulator follows the Canon Bubble-Jet BJC-4000's error
/// (`prncol_blits_give_back_what_the_canon_does`). Into the printer under
/// a mapping a mirrored section leaves the Canon's error 2306 where the
/// LaserJet left 87, as on the Canon's y-up page ("prncol on a y-up page
/// from 8-bit section: 4x6 from 4x5 1/2306").
#[test]
fn more_blits_give_back_what_windows_98_does() {
    let logs = [
        include_str!("../../../fixtures/probe-enh-metafile/results-more-win98se-86box.txt"),
        include_str!("../../../fixtures/probe-enh-metafile/results-more-trio64-win98se-86box.txt"),
    ];
    let mut m = Machine::new("more");
    let display = display_dc(&mut m);
    // The emulator's printer at the HP LaserJet's 300 dots an inch, for
    // MM_LOENGLISH's scale.
    let p = laserjet(&mut m);
    assert_eq!(super::print::dpi(&m.cpu), 300);
    m.call("DeleteDC", &[p]);
    let make = |m: &mut Machine, name: &str, size: u32| match name {
        "mono" => mono_bitmap(m, size, size),
        "screen-format" => {
            let dc = m.call("CreateCompatibleDC", &[0]);
            let bitmap = m.call("CreateCompatibleBitmap", &[display, size, size]);
            m.call("SelectObject", &[dc, bitmap]);
            dc
        }
        "8-bit section" => two_colour_section(m, 8, size, size),
        // MORE.EXE's 24-bit sections are 12 by 12, targets too.
        "24-bit section" => two_colour_section(m, 24, 12, 12),
        "a window" | "the screen" | "a display DC" => display_dc(m),
        _ => panic!("{name}"),
    };
    let size = |v: &str| {
        let (w, h) = v.split_once('x').unwrap();
        [w.parse::<i32>().unwrap(), h.parse::<i32>().unwrap()]
    };
    // The cases of a line: the target's and the source's sizes (the
    // source's 0 for BitBlt, both 0 for PatBlt) and "answer/error".
    let cases = |text: &str| -> Vec<([i32; 2], [i32; 2], String)> {
        let mut out = Vec::new();
        for (i, part) in text.split("; ").enumerate() {
            let words: Vec<&str> = part.split_whitespace().collect();
            if i == 0 {
                for c in words.chunks(4) {
                    out.push((size(c[0]), size(c[2]), c[3].to_string()));
                }
            } else if words[0] == "BitBlt" {
                out.push((size(words[1]), [0, 0], words[2].to_string()));
            } else {
                out.push(([0, 0], [0, 0], words[1].to_string()));
            }
        }
        out
    };
    let mut lines = 0;
    for line in logs.iter().flat_map(|l| l.lines()) {
        if let Some(rest) = line.strip_prefix("more printer ") {
            let (head, text) = rest.split_once(": ").unwrap();
            let (state, from) = head.split_once(" from ").unwrap();
            if from == "8-bit section" {
                lines += 1;
                continue;
            }
            for (k, (d, s, want)) in cases(text).into_iter().enumerate() {
                if want == "fault" || (state == "the IC" && from == "a window" && k == 14) {
                    continue;
                }
                let p = if state == "the IC" {
                    let name = laserjet_name(&mut m);
                    m.call("CreateICA", &[0, name, 0, 0])
                } else {
                    laserjet(&mut m)
                };
                let source = make(&mut m, from, 12);
                let doc = m.words(0xB80, &[20, 0, 0, 0, 0]);
                if !matches!(state, "no document" | "the IC" | "Escape STARTDOC") {
                    assert!(m.call("StartDocA", &[p, doc]) as i32 > 0);
                }
                if matches!(state, "after EndPage" | "y-up page") {
                    m.call("StartPage", &[p]);
                }
                match state {
                    "after EndPage" => _ = m.call("EndPage", &[p]),
                    "after EndDoc" => _ = m.call("EndDoc", &[p]),
                    // MM_LOENGLISH.
                    "y-up page" => _ = m.call("SetMapMode", &[p, 4]),
                    // STARTDOC, with the document's name.
                    "Escape STARTDOC" => {
                        let name = m.words(0xBC0, &[u32::from_le_bytes(*b"more"), 0]);
                        m.call("Escape", &[p, 10, 4, name, 0]);
                    }
                    _ => {}
                }
                let y = if state == "y-up page" { -100i32 } else { 100 };
                crate::win32::set_last_error(&mut m.cpu, 0);
                let r = if s != [0, 0] {
                    let r = [p, 100, y as u32, d[0] as u32, d[1] as u32, source, 5, 1];
                    let r = [&r[..], &[s[0] as u32, s[1] as u32, SRCCOPY]].concat();
                    m.call("StretchBlt", &r)
                } else if d != [0, 0] {
                    let at = if d == [4, 5] { 1 } else { 0 };
                    let (w, h) = (d[0] as u32, d[1] as u32);
                    m.call("BitBlt", &[p, 100, 100, w, h, source, at, at, SRCCOPY])
                } else {
                    m.call("PatBlt", &[p, 100, 100, 4, 5, 0x0000_0042])
                };
                let err = crate::win32::last_error(&mut m.cpu);
                assert_eq!(format!("{r}/{err}"), want, "{line}: case {k}");
                m.call("AbortDoc", &[p]);
                m.call("DeleteDC", &[p]);
            }
        } else if let Some(rest) = line.strip_prefix("more mapped ") {
            let (head, text) = rest.split_once(": ").unwrap();
            let (from, rest) = head.split_once(" to ").unwrap();
            let how = ["target y flipped", "target x flipped", "target scaled 2"]
                .into_iter()
                .chain(["source y flipped"])
                .position(|h| rest.ends_with(h))
                .unwrap();
            let to = rest.split(" target ").next().unwrap();
            let to = to.split(" source ").next().unwrap();
            for (k, (d, s, want)) in cases(text).into_iter().enumerate() {
                let source = make(&mut m, from, 12);
                let target = if to == "the printer" {
                    let p = laserjet(&mut m);
                    let doc = m.words(0xB80, &[20, 0, 0, 0, 0]);
                    assert!(m.call("StartDocA", &[p, doc]) as i32 > 0);
                    m.call("StartPage", &[p]);
                    p
                } else {
                    make(&mut m, to, 16)
                };
                let mapped = if how == 3 { source } else { target };
                // MM_ANISOTROPIC, one window unit to one or two device
                // units, turned round as `how` says.
                let (ex, ey) = [(1, -1), (-1, 1), (2, 2), (1, -1)][how];
                let (ox, oy) = [(0, 15), (15, 0), (0, 0), (0, 11)][how];
                m.call("SetMapMode", &[mapped, 8]);
                m.call("SetWindowExtEx", &[mapped, 1, 1, 0]);
                m.call("SetViewportExtEx", &[mapped, ex as u32, ey as u32, 0]);
                m.call("SetViewportOrgEx", &[mapped, ox, oy, 0]);
                crate::win32::set_last_error(&mut m.cpu, 0);
                let r = if s != [0, 0] {
                    let x = if s[0] < 0 { 5 } else { 1 };
                    let r = [target, 0, 0, d[0] as u32, d[1] as u32, source, x, 1];
                    let r = [&r[..], &[s[0] as u32, s[1] as u32, SRCCOPY]].concat();
                    m.call("StretchBlt", &r)
                } else {
                    m.call("BitBlt", &[target, 0, 0, 4, 5, source, 1, 1, SRCCOPY])
                };
                let err = crate::win32::last_error(&mut m.cpu);
                let want = if to == "the printer" && want == "1/87" && from.contains("section") {
                    "1/2306".to_string()
                } else {
                    want
                };
                assert_eq!(format!("{r}/{err}"), want, "{line}: case {k}");
                if to == "the printer" {
                    m.call("AbortDoc", &[target]);
                }
            }
        } else if let Some(rest) = line.strip_prefix("more negative ") {
            // "4x6 from 4x5 4 9A68069B not 4": the answers of SRCCOPY and
            // NOTSRCCOPY. These sums can't tell what drew, as the target
            // is black and the source's one white pixel is off the
            // negative cases' columns: PASS.EXE's "negative" lines settle
            // the pixels (`pass_exes_lines_replay_as_on_windows_98`).
            let (head, text) = rest.split_once(": ").unwrap();
            let (from, to) = head.split_once(" to ").unwrap();
            let words: Vec<&str> = text.split_whitespace().collect();
            for c in words.chunks(7) {
                let (d, s) = (size(c[0]), size(c[2]));
                for (rop, want) in [(SRCCOPY, c[3]), (0x0033_0008, c[6])] {
                    let source = make(&mut m, from, 12);
                    let target = make(&mut m, to, 16);
                    let at = |v: i32, far: u32| if v < 0 { far } else { 0 };
                    let r = [target, at(d[0], 8), at(d[1], 8), d[0] as u32, d[1] as u32];
                    let from_at = [source, at(s[0], 5).max(1), at(s[1], 6).max(1)];
                    let r = [&r[..], &from_at, &[s[0] as u32, s[1] as u32, rop]].concat();
                    assert_eq!(m.call("StretchBlt", &r).to_string(), want, "{line}");
                }
            }
        } else if let Some(rest) = line.strip_prefix("more PatBlt ") {
            // "at 65534: 1 row 0011111111111111", "width 65539: 1 row ...".
            let (what, got) = rest.split_once(": ").unwrap();
            let (x, w) = match what.split_once(' ').unwrap() {
                ("at", x) => (x.parse::<i32>().unwrap() as u32, 4),
                ("width", w) => (0, w.parse::<u32>().unwrap()),
                _ => panic!("{line}"),
            };
            let t = mono_bitmap(&mut m, 16, 16);
            m.call("PatBlt", &[t, 0, 0, 16, 16, 0x00FF_0062]);
            let r = m.call("PatBlt", &[t, x, 0, w, 1, 0x0000_0042]);
            let row = row_bits(&mut m, t, 16);
            let row: String = row.iter().map(|b| b.to_string()).collect();
            assert_eq!(format!("{r} row {row}"), got, "{line}");
        } else {
            continue;
        }
        lines += 1;
    }
    assert_eq!(lines, 2 * 54);
}

/// `PRNCOL.EXE`'s answers, replayed: BitBlt and StretchBlt into the Canon
/// Bubble-Jet BJC-4000, the colour printer the emulator's 24-bit printer
/// follows, with no document, before StartPage, on a page, between pages,
/// after EndDoc, after Escape(STARTDOC), on a page in MM_LOENGLISH (y up)
/// and into its information context, each case in a new printer DC, from
/// a monochrome bitmap, one of the screen's format, an 8-bit section and
/// a display DC standing for a window and the screen. Every line of
/// results-prncol-win98se-86box.txt and
/// results-prncol-trio64-win98se-86box.txt, but the blits the Canon's
/// driver faulted in ("fault"); the printed files' sizes and sums aren't
/// compared.
#[test]
fn prncol_blits_give_back_what_the_canon_does() {
    let logs = [
        include_str!("../../../fixtures/probe-enh-metafile/results-prncol-win98se-86box.txt"),
        include_str!(
            "../../../fixtures/probe-enh-metafile/results-prncol-trio64-win98se-86box.txt"
        ),
    ];
    let mut m = Machine::new("prncol");
    let display = display_dc(&mut m);
    let make = |m: &mut Machine, name: &str| match name {
        "mono" => mono_bitmap(m, 12, 12),
        "screen-format" => {
            let dc = m.call("CreateCompatibleDC", &[0]);
            let bitmap = m.call("CreateCompatibleBitmap", &[display, 12, 12]);
            m.call("SelectObject", &[dc, bitmap]);
            dc
        }
        "8-bit section" => two_colour_section(m, 8, 12, 12),
        "a window" | "the screen" | "a display DC" => display_dc(m),
        _ => panic!("{name}"),
    };
    let size = |v: &str| {
        let (w, h) = v.split_once('x').unwrap();
        [w.parse::<i32>().unwrap(), h.parse::<i32>().unwrap()]
    };
    let mut lines = 0;
    for line in logs.iter().flat_map(|l| l.lines()) {
        let Some(rest) = line.strip_prefix("prncol ") else {
            continue;
        };
        let (head, text) = rest.split_once(": ").unwrap();
        let (state, from) = head.split_once(" from ").unwrap();
        let page = matches!(state, "on a page" | "on a y-up page");
        // On a page the line starts with the blank page's file, and each
        // answer is followed by its file's size and sum.
        let text = if page {
            text.split_once("; ").unwrap().1
        } else {
            text
        };
        let per = if page { 2 } else { 0 };
        // The cases: the target's and the source's sizes (the source's 0
        // for BitBlt) and "answer/error".
        let mut cases = Vec::new();
        for (i, part) in text.split("; ").enumerate() {
            let words: Vec<&str> = part.split_whitespace().collect();
            if i == 0 {
                for c in words.chunks(4 + per) {
                    cases.push((size(c[0]), size(c[2]), c[3]));
                }
            } else {
                cases.push((size(words[1]), [0, 0], words[2]));
            }
        }
        assert_eq!(cases.len(), 19, "{line}");
        for (k, (d, s, want)) in cases.into_iter().enumerate() {
            if want == "fault" {
                continue;
            }
            let p = if state == "the IC" {
                let name = laserjet_name(&mut m);
                m.call("CreateICA", &[0, name, 0, 0])
            } else {
                laserjet(&mut m)
            };
            let source = make(&mut m, from);
            let doc = m.words(0xB80, &[20, 0, 0, 0, 0]);
            let documented = [
                "before StartPage",
                "on a page",
                "after EndPage",
                "after EndDoc",
                "on a y-up page",
            ];
            if documented.contains(&state) {
                assert!(m.call("StartDocA", &[p, doc]) as i32 > 0);
            }
            if documented[1..].contains(&state) {
                m.call("StartPage", &[p]);
            }
            match state {
                "after EndPage" => _ = m.call("EndPage", &[p]),
                "after EndDoc" => {
                    m.call("EndPage", &[p]);
                    m.call("EndDoc", &[p]);
                }
                // MM_LOENGLISH.
                "on a y-up page" => _ = m.call("SetMapMode", &[p, 4]),
                // STARTDOC, with the document's name.
                "Escape STARTDOC" => {
                    let name = m.words(0xBC0, &[u32::from_le_bytes(*b"prnc"), 0x6C6F]);
                    m.call("Escape", &[p, 10, 6, name, 0]);
                }
                _ => {}
            }
            let y = if state == "on a y-up page" { -100i32 } else { 100 } as u32;
            crate::win32::set_last_error(&mut m.cpu, 0);
            let r = if s != [0, 0] {
                let r = [p, 100, y, d[0] as u32, d[1] as u32, source, 5, 1];
                let r = [&r[..], &[s[0] as u32, s[1] as u32, SRCCOPY]].concat();
                m.call("StretchBlt", &r)
            } else {
                let at = if d == [4, 5] { 1 } else { 0 };
                let (w, h) = (d[0] as u32, d[1] as u32);
                m.call("BitBlt", &[p, 100, y, w, h, source, at, at, SRCCOPY])
            };
            let err = crate::win32::last_error(&mut m.cpu);
            assert_eq!(format!("{r}/{err}"), want, "{line}: case {k}");
            m.call("AbortDoc", &[p]);
            m.call("DeleteDC", &[p]);
        }
        lines += 1;
    }
    assert_eq!(lines, 2 * 48);
}

/// Galapagos' paused window: StretchBlt of a 320 by 200 bitmap of the
/// screen's format to 634 by 436 in COLORONCOLOR, through SRCCOPY and
/// MERGECOPY with a white brush. Each target column (row) shows the source
/// column (row) that GALA.EXE read back on Windows 98 SE, on the S3 ViRGE
/// and the S3 Trio64 ("gala bitmap SRCCOPY columns: 1 0 0 1 1 2 2 3 3 ..."
/// in results-gala-win98se-86box.txt). A wrong pick shifts a column.
#[test]
fn gala_stretch_picks_what_windows_98_does() {
    let logs = [
        include_str!("../../../fixtures/probe-enh-metafile/results-gala-win98se-86box.txt"),
        include_str!("../../../fixtures/probe-enh-metafile/results-gala-trio64-win98se-86box.txt"),
    ];
    let mut m = Machine::new("gala");
    let display = display_dc(&mut m);
    let level = |v: u32| (v & 7) * 32 + 16;
    let colour = |v: u32| level(v) | (level(v >> 3) << 8) | (level(v >> 6) << 16);
    let code = |c: u32| (c & 0xFF) >> 5 | (c >> 8 & 0xFF) >> 5 << 3 | (c >> 16 & 0xFF) >> 5 << 6;
    let bitmap = |m: &mut Machine, w: u32, h: u32| {
        let dc = m.call("CreateCompatibleDC", &[display]);
        let b = m.call("CreateCompatibleBitmap", &[display, w, h]);
        m.call("SelectObject", &[dc, b]);
        dc
    };
    let mut lines = 0;
    for line in logs.iter().flat_map(|l| l.lines()) {
        let Some(rest) = line.strip_prefix("gala bitmap ") else {
            continue;
        };
        let (head, text) = rest.split_once(": ").unwrap();
        let rows = head.ends_with("rows");
        let rop = if head.starts_with("MERGECOPY") {
            0x00C0_00CA
        } else {
            0x00CC_0020
        };
        let s = bitmap(&mut m, 320, 200);
        for i in 0..if rows { 200 } else { 320 } {
            let brush = m.call("CreateSolidBrush", &[colour(i)]);
            let old = m.call("SelectObject", &[s, brush]);
            let r = if rows {
                [s, 0, i, 320, 1]
            } else {
                [s, i, 0, 1, 200]
            };
            m.call("PatBlt", &[r[0], r[1], r[2], r[3], r[4], 0x00F0_0021]);
            m.call("SelectObject", &[s, old]);
            m.call("DeleteObject", &[brush]);
        }
        let d = bitmap(&mut m, 634, 436);
        m.call("PatBlt", &[d, 0, 0, 634, 436, 0x0000_0042]);
        m.call("SetStretchBltMode", &[d, 3]);
        let white = m.call("GetStockObject", &[0]);
        m.call("SelectObject", &[d, white]);
        let r = m.call("StretchBlt", &[d, 0, 0, 634, 436, s, 0, 0, 320, 200, rop]);
        let mut got = r.to_string();
        for i in 0..if rows { 436 } else { 634 } {
            let (x, y) = if rows { (0, i) } else { (i, 0) };
            got += &format!(" {}", code(m.call("GetPixel", &[d, x, y])));
        }
        assert_eq!(got, text, "{line}");
        lines += 1;
    }
    assert_eq!(lines, 8);
}

/// The emulator's own callers keep all 32 bits: OLE's `IPicture::Render`
/// (`render_masked`) copies from a DC whose units are a picture's
/// HIMETRIC ones, past 32767 for a picture 1239 pixels or more across,
/// through `draw::stretch_blt`. Only GDI32's BitBlt and StretchBlt keep
/// 16 bits, as Windows 98 SE does for a program's values.
#[test]
fn the_emulators_own_stretches_keep_32_bits() {
    let mut m = Machine::new("own stretches");
    let (w, himetric) = (1300, 34396);
    let from = mono_bitmap(&mut m, w, 1);
    m.call("PatBlt", &[from, 0, 0, w, 1, 0x00FF_0062]);
    // As `render_masked` maps it, through the emulator's own calls.
    m.call("SetMapMode", &[from, 8]);
    dc::set_window_ext_ex(&mut m.cpu, &[from, himetric, 1, 0]);
    dc::set_viewport_ext_ex(&mut m.cpu, &[from, w, 1, 0]);
    let to = mono_bitmap(&mut m, 13, 1);
    let args = [to, 0, 0, 13, 1, from, 0, 0, himetric, 1, SRCCOPY];
    assert_eq!(draw::stretch_blt(&mut m.cpu, &args), Some(1));
    assert_eq!(row_bits(&mut m, to, 13), vec![1; 13]);
    // A program's StretchBlt keeps 16 bits: the width turns negative,
    // and the copy mirrored reads from past the bitmap's edge, black.
    m.call("PatBlt", &[to, 0, 0, 13, 1, 0x0000_0042]);
    m.call("StretchBlt", &args);
    assert_eq!(row_bits(&mut m, to, 13), vec![0; 13]);
}

/// Mirrored or not, from each kind into each and into the printer's page,
/// BitBlt and StretchBlt give back what Windows 98 SE does on both cards,
/// and into the page leave error 87 where it does: every line of
/// results-mirr-win98se-86box.txt, results-mirr-trio64-win98se-86box.txt,
/// results-prnwin-win98se-86box.txt and
/// results-prnwin-trio64-win98se-86box.txt replayed, a new display DC
/// standing for each window and the screen. Between DCs that aren't the
/// printer's Windows leaves 87 after some blits that succeed too, as
/// after "a window to a window: ... -8x9 from -4x5 1/87", which the
/// emulator doesn't (#4669): those lines are checked for their answers.
/// Into the printer a DIB section mirrored, or with both sizes negative,
/// leaves the Canon Bubble-Jet BJC-4000's error 2306 where the LaserJet
/// of these logs left 87 ("prncol on a page from 8-bit section: ... -4x6
/// from 4x5 1/2306" in results-prncol-win98se-86box.txt).
#[test]
fn blits_mirrored_or_not_give_back_what_windows_98_does() {
    let logs = [
        include_str!("../../../fixtures/probe-enh-metafile/results-mirr-win98se-86box.txt"),
        include_str!("../../../fixtures/probe-enh-metafile/results-mirr-trio64-win98se-86box.txt"),
        include_str!("../../../fixtures/probe-enh-metafile/results-prnwin-win98se-86box.txt"),
        include_str!(
            "../../../fixtures/probe-enh-metafile/results-prnwin-trio64-win98se-86box.txt"
        ),
    ];
    let mut m = Machine::new("mirrored");
    let printer = laserjet(&mut m);
    let doc = m.words(0xB80, &[20, 0, 0, 0, 0]);
    assert!(m.call("StartDocA", &[printer, doc]) as i32 > 0);
    assert_eq!(m.call("StartPage", &[printer]), 1);
    let display = display_dc(&mut m);
    let make = |m: &mut Machine, name: &str, size: u32| match name {
        "mono" => mono_bitmap(m, size, size),
        "screen-format" => {
            let dc = m.call("CreateCompatibleDC", &[0]);
            let bitmap = m.call("CreateCompatibleBitmap", &[display, size, size]);
            m.call("SelectObject", &[dc, bitmap]);
            dc
        }
        "8-bit section" => two_colour_section(m, 8, size, size),
        "a window" | "the screen" | "a display DC" => display_dc(m),
        "the printer" => printer,
        _ => panic!("{name}"),
    };
    let size = |v: &str| {
        let (w, h) = v.split_once('x').unwrap();
        [w.parse::<i32>().unwrap(), h.parse::<i32>().unwrap()]
    };
    let mut lines = 0;
    for line in logs.iter().flat_map(|l| l.lines()) {
        let (from, to, cases, place) = if let Some(rest) = line.strip_prefix("mirr ") {
            let (pair, cases) = rest.split_once(": ").unwrap();
            let (from, to) = pair.split_once(" to ").unwrap();
            (from, to, cases, false)
        } else if let Some(rest) = line.strip_prefix("prnwin from ") {
            let (from, cases) = rest.split_once(": ").unwrap();
            (from, "the printer", cases, true)
        } else {
            continue;
        };
        let (s, t) = (make(&mut m, from, 12), make(&mut m, to, 16));
        let mut parts = cases.split("; ");
        let words: Vec<&str> = parts.next().unwrap().split(' ').collect();
        for case in words.chunks(4) {
            let ([w, h], [ws, hs]) = (size(case[0]), size(case[2]));
            let (x, y) = match place {
                true => (100, 100),
                false => (if w < 0 { 8 } else { 0 }, if h < 0 { 8 } else { 0 }),
            };
            let (xs, ys) = match place {
                true => (5, 1),
                false => (if ws < 0 { 5 } else { 1 }, if hs < 0 { 6 } else { 1 }),
            };
            let args = [x, y, w, h].map(|v| v as u32);
            let source = [xs, ys, ws, hs].map(|v| v as u32);
            let r = [t, args[0], args[1], args[2], args[3], s];
            let r = [&r[..], &source, &[SRCCOPY]].concat();
            let got = m.result("StretchBlt", &r);
            check(line, case[3], got, from, to);
        }
        for blt in parts {
            // "BitBlt -4x5 1/0"
            let words: Vec<&str> = blt.split(' ').collect();
            let [w, h] = size(words[1]);
            let (x, y) = match place {
                true => (100, 100),
                false => (if w < 0 { 8 } else { 0 }, if h < 0 { 8 } else { 0 }),
            };
            let args = [t, x, y, w as u32, h as u32, s, 1, 1, SRCCOPY];
            let got = m.result("BitBlt", &args);
            check(line, words[2], got, from, to);
        }
        lines += 1;
    }
    assert_eq!(lines, 2 * 12 + 2 * 5);
    m.call("AbortDoc", &[printer]);

    /// The answer "r/e" the log gives against what the emulator did: the
    /// error too into the printer, the Canon's from a section.
    fn check(line: &str, want: &str, (r, err): (u32, u32), from: &str, to: &str) {
        let (answer, error) = want.split_once('/').unwrap();
        assert_eq!(r.to_string(), answer, "{want} in {line}");
        if to == "the printer" {
            let error = match error {
                "87" if from.contains("section") => "2306",
                e => e,
            };
            assert_eq!(err.to_string(), error, "{want} in {line}");
        }
    }
}

/// The printer as the emulator names it, as CreateDCA makes its DC.
fn laserjet(m: &mut Machine) -> u32 {
    let name = laserjet_name(m);
    let dir = crate::test_dir::path("gdi-printer-answers");
    let settings = crate::printer::PrinterSettings {
        output: crate::printer::PrinterOutput::Png,
        docpath: dir.clone(),
        ..Default::default()
    };
    m.cpu.bus.configure_printer(&settings, &dir);
    let printer = m.call("CreateDCA", &[0, name, 0, 0]);
    assert_ne!(printer, 0);
    printer
}

/// The printer's name in the scratch memory: its address.
fn laserjet_name(m: &mut Machine) -> u32 {
    let mut name = b"rust-dos Printer".to_vec();
    name.resize(20, 0);
    let words: Vec<u32> = name
        .chunks(4)
        .map(|c| u32::from_le_bytes(c.try_into().unwrap()))
        .collect();
    m.words(0xB40, &words)
}

/// A blit from the printer draws from a source of one value, which is no
/// larger than the destination's size on the device, whatever source size
/// is given: a page's size in MM_HIMETRIC, the largest values or the
/// most negative, which made a source of gigabytes or overflowed. A
/// program's have 16 bits (`coord`); the emulator's own callers' 32.
#[test]
fn blits_from_the_printer_take_any_source_size() {
    let mut m = Machine::new("printer source size");
    set_depth(&mut m, 16);
    let printer = laserjet(&mut m);
    let name = laserjet_name(&mut m);
    let other = m.call("CreateDCA", &[0, name, 0, 0]);
    let to = m.call("CreateCompatibleDC", &[0]);
    let bitmap = m.call("CreateBitmap", &[64, 64, 1, 16, 0]);
    m.call("SelectObject", &[to, bitmap]);
    let (max, min) = (i32::MAX as u32, i32::MIN as u32);
    let (page_w, page_h) = (21_590u32, -27_940i32 as u32);
    // Into a bitmap, 1-bit zeros: its DC's text color, black. The page's
    // height is positive here: a blit mirrored down fails into a bitmap.
    for (ws, hs) in [(0x7FFF, 0x7FFF), (page_w, page_h.wrapping_neg())] {
        m.call("PatBlt", &[to, 0, 0, 8, 8, 0x00FF_0062]);
        let args = [to, 0, 0, 8, 8, printer, 0, 0, ws, hs, SRCCOPY];
        assert_eq!(m.call("StretchBlt", &args), 1, "{ws:X} by {hs:X}");
        assert_eq!(m.call("GetPixel", &[to, 1, 1]), 0, "{ws:X} by {hs:X}");
    }
    // Into the printer's own DC, white paper; into its other DC, black.
    m.call("SetMapMode", &[printer, 3]);
    let page = [printer, 0, 0, page_w, page_h, printer, 0, 0, page_w, page_h];
    m.call("PatBlt", &[printer, 0, 0, page_w, page_h, 0x0000_0042]);
    assert_eq!(m.call("StretchBlt", &[page.as_slice(), &[SRCCOPY]].concat()), 1);
    m.call("SetMapMode", &[printer, 1]);
    assert_eq!(m.call("GetPixel", &[printer, 100, 100]), 0xFF_FFFF);
    let args = [to, 0, 0, 8, 8, printer, 0, 0, max, max, SRCCOPY];
    assert_eq!(draw::stretch_blt(&mut m.cpu, &args), Some(1));
    for (ws, hs) in [(max, max), (min, min), (min, max)] {
        m.call("PatBlt", &[printer, 0, 0, 40, 40, 0x00FF_0062]);
        let args = [printer, 0, 0, 40, 40, other, 0, 0, ws, hs, SRCCOPY];
        let blit = draw::stretch_blt(&mut m.cpu, &args);
        assert_eq!(blit, Some(1), "{ws:X} by {hs:X}");
        assert_eq!(m.call("GetPixel", &[printer, 10, 10]), 0, "{ws:X} by {hs:X}");
        m.call("PatBlt", &[printer, 0, 0, 40, 40, 0x0000_0042]);
        let args = [printer, 0, 0, 40, 40, printer, 0, 0, ws, hs, SRCCOPY];
        let blit = draw::stretch_blt(&mut m.cpu, &args);
        assert_eq!(blit, Some(1), "{ws:X} by {hs:X}");
        let paper = m.call("GetPixel", &[printer, 10, 10]);
        assert_eq!(paper, 0xFF_FFFF, "{ws:X} by {hs:X}");
    }
    m.call("DeleteDC", &[other]);
    m.call("DeleteDC", &[printer]);
}

/// Copies at their size mirrored both ways light the pixels Windows 98 SE
/// lights, between DIB sections of every two depths and between
/// monochrome bitmaps and ones of the screen's format, on every desktop
/// of both cards: each "mono gen rule22" line of
/// results-new-win98se-86box.txt and results-new-trio64-win98se-86box.txt
/// replayed as `turn_round_depth` in emfprb.c makes it.
#[test]
fn copies_mirrored_both_ways_light_what_windows_98_does() {
    let logs = [
        include_str!("../../../fixtures/probe-enh-metafile/results-new-win98se-86box.txt"),
        include_str!("../../../fixtures/probe-enh-metafile/results-new-trio64-win98se-86box.txt"),
    ];
    // `gen_bitmap`'s kinds, black, in a new memory DC.
    let make = |m: &mut Machine, kind: &str, w: u32, h: u32| {
        let dc = m.call("CreateCompatibleDC", &[0]);
        let bitmap = match kind {
            "mono" => m.call("CreateBitmap", &[w, h, 1, 1, 0]),
            "screen-format" => {
                let display = display_dc(m);
                let bitmap = m.call("CreateCompatibleBitmap", &[display, w, h]);
                m.call("DeleteDC", &[display]);
                bitmap
            }
            bits => {
                let bits: u32 = bits.parse().unwrap();
                let used = if bits <= 8 { 2 } else { 0 };
                let info = [40, w, h, bits << 16 | 1, 0, 0, 0, 0, used, 0, 0, 0xFF_FFFF];
                let info = m.words(0x300, &info);
                m.call("CreateDIBSection", &[dc, info, 0, m.at + 0x380, 0, 0])
            }
        };
        m.call("SelectObject", &[dc, bitmap]);
        m.call("PatBlt", &[dc, 0, 0, w, h, 0x0000_0042]);
        dc
    };
    let mut machine = (0, Machine::new("turned round 0"), 0);
    let mut lines = 0;
    // Each card on a machine of its own: the ViRGE has 24 bits, the
    // Trio64 32.
    for (card, line) in logs
        .iter()
        .enumerate()
        .flat_map(|(card, l)| l.lines().map(move |line| (card, line)))
    {
        let Some(rest) = line.strip_prefix("mono gen rule22 ") else {
            continue;
        };
        // "16 bits sections 1 to 24 bits 5 to 5 both back: 10 20 30 40 -"
        // or "16 bits mono to screen-format 5 to 5 both back: ...".
        let (label, want) = rest.split_once(": ").unwrap();
        let (bits, pair) = label.split_once(" bits ").unwrap();
        let pair = pair.trim_end_matches(" 5 to 5 both back");
        let pair = pair
            .trim_start_matches("sections ")
            .trim_end_matches(" bits");
        let (from, to) = pair.split_once(" to ").unwrap();
        let bits: u32 = bits.parse().unwrap();
        if card != machine.0 {
            machine = (card, Machine::new(&format!("turned round {card}")), 0);
        }
        let (_, m, desktop) = &mut machine;
        let m = &mut *m;
        if bits != *desktop && bits == 24 {
            // The ViRGE's True Color is 24 bits.
            *m.cpu.bus.vga.adapter = crate::video::adapter::Adapter::S3Virge;
            m.cpu.bus.win32.desktop_depth = crate::config::DesktopDepth::TrueColor24;
            crate::win32::user32::paint::ensure_desktop(&mut m.cpu);
        } else if bits != *desktop {
            set_depth(m, bits);
        }
        *desktop = bits;
        let mut got = Vec::new();
        for kx in 0..5 {
            let (s, t) = (make(m, from, 5, 1), make(m, to, 16, 16));
            m.call("SetPixel", &[s, kx, 0, 0xFF_FFFF]);
            let back = -5i32 as u32;
            let r = [t, 5, 0, back, 1, s, 4, 0, back, 1, SRCCOPY];
            m.call("StretchBlt", &r);
            let mut lit = String::new();
            for y in 0..16 {
                for x in 0..16 {
                    let c = m.call("GetPixel", &[t, x, y]);
                    if c != u32::MAX && c & 0xFF_FFFF != 0 {
                        lit += &format!("{x:X}{y:X}");
                    }
                }
            }
            got.push(if lit.is_empty() { "-".to_string() } else { lit });
            m.call("DeleteDC", &[s]);
            m.call("DeleteDC", &[t]);
        }
        assert_eq!(got.join(" "), want, "{line}");
        lines += 1;
    }
    assert_eq!(lines, 240);
}

/// A 5 to 4 shrink leaves out the last pixel between two monochrome
/// bitmaps of GDI's or two DIB sections, and the second between one of
/// each; from 24 bits into a monochrome bitmap of GDI's it doesn't shift
/// as into a 1-bit section. In results-kept-win98se-86box.txt: "rule9
/// mono to 24-bit section 5 to 4 at 1: 10 - 20 30 40", "rule9 1-bit
/// section to mono 5 to 4 at 1: 10 - 20 30 40", "rule9 1-bit section to
/// 1-bit section 5 to 4 at 1: 10 20 30 40 -", "rule9 24-bit section to
/// mono 5 to 4 at 1: 10 - 20 30 40".
#[test]
fn a_shrink_by_one_leaves_out_the_second_pixel_between_kinds() {
    let mut m = Machine::new("kinds");
    // 0 a monochrome bitmap of GDI's, else a section of that many bits.
    let make = |m: &mut Machine, kind: u32, w: u32| {
        if kind == 0 {
            mono_bitmap(m, w, 1)
        } else {
            two_colour_section(m, kind, w, 1)
        }
    };
    let lit = |m: &mut Machine, from: u32, to: u32| -> Vec<Vec<u32>> {
        (0..5)
            .map(|k| {
                let s = make(m, from, 5);
                let t = make(m, to, 16);
                m.call("SetPixel", &[s, k, 0, 0xFF_FFFF]);
                // COLORONCOLOR, as the probe's lines.
                m.call("SetStretchBltMode", &[t, 3]);
                m.call("StretchBlt", &[t, 1, 0, 4, 1, s, 0, 0, 5, 1, SRCCOPY]);
                (0..16)
                    .filter(|&x| m.call("GetPixel", &[t, x, 0]) & 0xFF_FFFF != 0)
                    .collect()
            })
            .collect()
    };
    let second = [vec![1], vec![], vec![2], vec![3], vec![4]];
    let last = [vec![1], vec![2], vec![3], vec![4], vec![]];
    assert_eq!(lit(&mut m, 0, 24), second, "mono to a 24-bit section");
    assert_eq!(lit(&mut m, 1, 0), second, "a 1-bit section to mono");
    assert_eq!(lit(&mut m, 24, 0), second, "a 24-bit section to mono");
    assert_eq!(lit(&mut m, 1, 1), last, "between 1-bit sections");
    assert_eq!(lit(&mut m, 0, 0), last, "between monochrome bitmaps");
}

/// A memory DC holding a bottom-up 24-bit section, `side` square, white.
fn pass_section(m: &mut Machine, side: u32) -> u32 {
    let info = m.words(0x500, &[40, side, side, 24 << 16 | 1, 0, 0, 0, 0, 0, 0]);
    let dc = m.call("CreateCompatibleDC", &[0]);
    let bm = m.call("CreateDIBSection", &[dc, info, 0, m.at + 0x580, 0, 0]);
    m.call("SelectObject", &[dc, bm]);
    m.call("PatBlt", &[dc, 0, 0, side, side, 0x00FF_0062]);
    dc
}

/// A pixel as PASS.EXE writes it: white `.`, black `k`, red `r`, blue
/// `b`, another colour `?`.
fn pass_letter(m: &mut Machine, dc: u32, x: u32, y: u32) -> char {
    match m.call("GetPixel", &[dc, x, y]) & 0xFF_FFFF {
        0xFF_FFFF => '.',
        0 => 'k',
        0xFF => 'r',
        0xFF_0000 => 'b',
        _ => '?',
    }
}

/// PASS.EXE's lines replayed (results-pass-win98se-86box.txt): the
/// extents and scale of each mapping mode on a display and a memory DC;
/// whether a failing StretchDIBits call or STRETCHDIBITS record uses up
/// a memory DC's first stretch, with SetLastError(0xDEADBEEF) before
/// each call; the pixels blits of negative sizes read and draw; what
/// ExtCreatePen gives back for brushes and style arrays; what an
/// EXTCREATEPEN record draws; and what CreatePen's styles draw. The
/// printers' lines are `print_tests`'.
#[test]
fn pass_exes_lines_replay_as_on_windows_98() {
    let log = include_str!("../../../fixtures/probe-enh-metafile/results-pass-win98se-86box.txt");
    let mut m = Machine::new("pass");
    let dead = |m: &mut Machine| crate::win32::set_last_error(&mut m.cpu, 0xDEAD_BEEF);
    let err = |m: &mut Machine| crate::win32::last_error(&mut m.cpu);
    // The 4 by 2 DIB of 24 bits, or 8 bits RLE8 without a size, and
    // its bits.
    let dib = |m: &mut Machine, size: u32, rle: bool| {
        let mut w = vec![size, 4, 2, 24 << 16 | 1, 0, 0, 0, 0, 0, 0];
        if rle {
            (w[3], w[4], w[8]) = (8 << 16 | 1, 1, 256);
        }
        w.extend((0..256).map(|i| i * 0x01_0101));
        m.words(0x1800, &w)
    };
    let bits = m.words(0x1C00, &[0; 16]);
    let stretch = |m: &mut Machine, to: u32, at: [i32; 3], info: u32, bits: u32| {
        dead(m);
        let [x, y, h] = at.map(|v| v as u32);
        let r = [to, x, y, 5, h, 0, 0, 4, 2, bits, info, 0, SRCCOPY];
        (m.call("StretchDIBits", &r) as i32, err(m))
    };
    let mut lines = 0;
    for line in log.lines() {
        let (head, want) = line.split_once(": ").unwrap_or((line, ""));
        let got = if let Some(rest) = head
            .strip_prefix("map the screen ")
            .or_else(|| head.strip_prefix("map a memory DC "))
        {
            if rest == "caps" {
                continue;
            }
            let (name, after) = match rest.strip_suffix(" after lometric") {
                Some(name) => (name, true),
                None => (rest, false),
            };
            let modes = [
                "lometric",
                "himetric",
                "loenglish",
                "hienglish",
                "twips",
                "isotropic",
                "anisotropic",
            ];
            let mode = 2 + modes.iter().position(|&n| n == name).unwrap() as u32;
            let dc = if head.starts_with("map the screen") {
                display_dc(&mut m)
            } else {
                m.call("CreateCompatibleDC", &[0])
            };
            m.call("SetMapMode", &[dc, 1]);
            if after {
                m.call("SetMapMode", &[dc, 2]);
            }
            let r = m.call("SetMapMode", &[dc, mode]);
            let at = m.words(0x400, &[0, 0, 0, 0, 1000, 1000]);
            m.call("GetWindowExtEx", &[dc, at]);
            m.call("GetViewportExtEx", &[dc, at + 8]);
            m.call("LPtoDP", &[dc, at + 16, 1]);
            let v: Vec<i32> = (0..6)
                .map(|i| m.cpu.bus.guest_read_32(at + 4 * i) as i32)
                .collect();
            format!(
                "set {r} window {},{} viewport {},{} 1000,1000 to {},{}",
                v[0], v[1], v[2], v[3], v[4], v[5]
            )
        } else if let Some(how) = head.strip_prefix("first after ") {
            let to = pass_section(&mut m, 100);
            let good = dib(&mut m, 40, false);
            let first = if let Some(size) = how.strip_prefix("a STRETCHDIBITS record of biSize ") {
                let size: u32 = size.parse().unwrap();
                let mut record = vec![10, 10, 14, 11, 10, 10, 0, 0, 4, 2, 80, 40, 120, 24, 0];
                record.extend([SRCCOPY, 5, 2, size, 4, 2, 24 << 16 | 1, 0]);
                record.extend([0; 11]);
                let h = m.load(&metafile(&[(81, &record)]));
                let rect = m.words(0x200, &[0, 0, 100, 100]);
                dead(&mut m);
                let r = m.call("PlayEnhMetaFile", &[to, h, rect]);
                format!("made 1 played {r} err {:08X}", err(&mut m))
            } else {
                let (at, info, bits) = match how {
                    "nothing" => ([0; 3], 0, 0),
                    "a bad header" => ([10, 10, 2], dib(&mut m, 0, false), bits),
                    "off the surface" => ([5000, 5000, 2], good, bits),
                    "at x 70000" => ([70000, 10, 2], good, bits),
                    "at y 32767, 4 high" => ([10, 32767, 4], good, bits),
                    "RLE8 without a size" => ([10, 10, 2], dib(&mut m, 40, true), bits),
                    "no bits" => ([10, 10, 2], good, 0),
                    "a 5 by 2 stretch" => ([10, 10, 2], good, bits),
                    _ => panic!("{line}"),
                };
                let (r, e) = if info == 0 {
                    (0, 0)
                } else {
                    stretch(&mut m, to, at, info, bits)
                };
                format!("{r} err {e:08X}")
            };
            let good = dib(&mut m, 40, false);
            let (r1, e1) = stretch(&mut m, to, [10, 10, 2], good, bits);
            let (r2, e2) = stretch(&mut m, to, [10, 10, 2], good, bits);
            format!("{first}, then 5 by 2 {r1} err {e1:08X}, again {r2} err {e2:08X}")
        } else if let Some(rest) = head.strip_prefix("negative ") {
            // "unique 4x6 from 4x5" or "mono to 24-bit section -4x6 from
            // -4x5 on black NOTSRCCOPY".
            let size = |s: &str| -> Vec<i32> { s.split('x').map(|v| v.parse().unwrap()).collect() };
            let words: Vec<&str> = rest.split(' ').collect();
            let (unique, from, to, d, s, white, rop) = if words[0] == "unique" {
                (
                    true,
                    true,
                    true,
                    size(words[1]),
                    size(words[3]),
                    true,
                    SRCCOPY,
                )
            } else {
                // The first word of a size, such as "4x6" or "-4x6".
                let k = words
                    .iter()
                    .position(|w| w.contains('x') && !w.starts_with(char::is_alphabetic))
                    .unwrap();
                let kinds = words[..k].join(" ");
                let (from, to) = kinds.split_once(" to ").unwrap();
                let w = &words[k..];
                let rop = if w[5] == "SRCCOPY" {
                    SRCCOPY
                } else {
                    NOTSRCCOPY
                };
                (
                    false,
                    from != "mono",
                    to != "mono",
                    size(w[0]),
                    size(w[2]),
                    w[4] == "white",
                    rop,
                )
            };
            let make = |m: &mut Machine, section: bool, side: u32| {
                if section {
                    pass_section(m, side)
                } else {
                    mono_bitmap(m, side, side)
                }
            };
            let sdc = make(&mut m, from, 12);
            let tdc = make(&mut m, to, 16);
            if unique {
                for y in 0..12 {
                    for x in 0..12 {
                        let c = (16 * x + 1) | (16 * y + 1) << 8 | 0x80 << 16;
                        m.call("SetPixel", &[sdc, x, y, c]);
                    }
                }
            } else {
                m.call("PatBlt", &[sdc, 0, 0, 12, 12, 0x0000_0042]);
                m.call("PatBlt", &[sdc, 2, 0, 1, 12, 0x00FF_0062]);
                m.call("PatBlt", &[sdc, 0, 3, 12, 1, 0x00FF_0062]);
            }
            let fill = if white { 0x00FF_0062 } else { 0x0000_0042 };
            m.call("PatBlt", &[tdc, 0, 0, 16, 16, fill]);
            let at = |v: i32, far: u32| if v < 0 { far } else { 0 };
            let r = [tdc, at(d[0], 8), at(d[1], 8), d[0] as u32, d[1] as u32];
            let from_at = [sdc, at(s[0], 5).max(1), at(s[1], 6).max(1)];
            let r = [&r[..], &from_at, &[s[0] as u32, s[1] as u32, rop]].concat();
            let mut out = m.call("StretchBlt", &r).to_string();
            for y in 0..10 {
                out.push(' ');
                for x in 0..10 {
                    let c = m.call("GetPixel", &[tdc, x, y]) & 0xFF_FFFF;
                    if !unique {
                        out.push(match c {
                            0xFF_FFFF => '1',
                            0 => '0',
                            _ => '?',
                        });
                    } else if c == 0xFF_FFFF {
                        out.push_str("..");
                    } else if c >> 16 == 0x80 && c & 0x0F0F == 0x0101 {
                        out.push_str(&format!("{:X}{:X}", (c & 0xFF) >> 4, (c >> 12) & 0xF));
                    } else {
                        out.push_str("??");
                    }
                }
            }
            out
        } else if let Some(name) = head.strip_prefix("extpen ") {
            const GEOMETRIC: u32 = 0x1_0000;
            let (style, width, brush, count) = match name {
                "geometric solid" => (GEOMETRIC, 3, 0, 0),
                "geometric userstyle with dashes" => (GEOMETRIC | 7, 3, 0, 2),
                "geometric userstyle, 2 dashes, no array" => (GEOMETRIC | 7, 3, 0, 2),
                "cosmetic userstyle, 2 dashes, no array" => (7, 1, 0, 2),
                "geometric solid, 2 dashes, no array" => (GEOMETRIC, 3, 0, 2),
                "cosmetic solid, 2 dashes, no array" => (0, 1, 0, 2),
                "geometric width -3" => (GEOMETRIC, -3i32 as u32, 0, 0),
                "geometric style 9" => (GEOMETRIC | 9, 3, 0, 0),
                "cosmetic alternate" => (8, 1, 0, 0),
                "geometric hatched" => (GEOMETRIC, 3, 2, 0),
                "cosmetic hatched" => (0, 1, 2, 0),
                "geometric null hatched" => (GEOMETRIC | 5, 3, 2, 0),
                "geometric hollow" => (GEOMETRIC, 3, 1, 0),
                "cosmetic hollow" => (0, 1, 1, 0),
                "geometric pattern" => (GEOMETRIC, 3, 3, 0),
                "cosmetic pattern" => (0, 1, 3, 0),
                "geometric dibpattern" => (GEOMETRIC, 3, 5, 0),
                "cosmetic dibpattern" => (0, 1, 5, 0),
                "geometric dibpatternpt" => (GEOMETRIC, 3, 6, 0),
                "cosmetic dibpatternpt" => (0, 1, 6, 0),
                _ => panic!("{line}"),
            };
            // The dashes, where the probe gave them, 3 and 2.
            let dashes = if name.ends_with("with dashes") {
                m.words(0x480, &[3, 2])
            } else {
                0
            };
            let lb = m.words(0x400, &[brush, 0x56_3412, 0]);
            dead(&mut m);
            let pen = m.call("ExtCreatePen", &[style, width, lb, count, dashes]);
            let e = err(&mut m);
            if pen == 0 {
                format!("no pen, err {e:08X}")
            } else {
                let at = m.words(0x440, &[0xAAAA_AAAA; 4]);
                m.call("GetObjectA", &[pen, 16, at]);
                let v: Vec<u32> = (0..4)
                    .map(|i| m.cpu.bus.guest_read_32(at + 4 * i))
                    .collect();
                let kind = m.call("GetObjectType", &[pen]);
                format!(
                    "pen, err {e:08X} type {kind} LOGPEN style {:08X} width {},{} color {:08X}",
                    v[0], v[1] as i32, v[2] as i32, v[3]
                )
            }
        } else if let Some(name) = head.strip_prefix("EXTCREATEPEN record ") {
            let (style, width) = match name {
                "none (the red pen alone)" => (None, 0),
                "geometric solid 5" => (Some(0x1_0000), 5),
                "geometric null 5" => (Some(0x1_0005), 5),
                "cosmetic null" => (Some(5), 1),
                "geometric dash 1" => (Some(0x1_0001), 1),
                "cosmetic dash" => (Some(1), 1),
                "cosmetic solid" => (Some(0), 1),
                _ => panic!("{line}"),
            };
            let to = pass_section(&mut m, 100);
            let ext;
            let mut records: Vec<(u32, &[u32])> =
                vec![(38, &[1, 0, 1, 0, 0xFF][..]), (37, &[1][..])];
            if let Some(style) = style {
                ext = [2, 0, 0, 0, 0, style, width, 0, 0xFF_0000, 0, 0, 0];
                records.extend([(95, &ext[..]), (37, &[2][..])]);
            }
            records.extend([(27, &[10, 50][..]), (54, &[90, 50][..])]);
            let h = m.load(&metafile(&records));
            let rect = m.words(0x200, &[0, 0, 100, 100]);
            dead(&mut m);
            let r = m.call("PlayEnhMetaFile", &[to, h, rect]);
            let e = err(&mut m);
            let column: String = (40..61).map(|y| pass_letter(&mut m, to, 50, y)).collect();
            let rows: Vec<String> = (48..53)
                .map(|y| (0..100).map(|x| pass_letter(&mut m, to, x, y)).collect())
                .collect();
            format!(
                "made 1 played {r} err {e:08X}; column 50 from y 40 {column}; rows 48 to 52 {}",
                rows.join(" ")
            )
        } else if let Some(rest) = head.strip_prefix("CreatePen style ") {
            // PS_DOT 1 wide, a control, dots 4 pixels long on 98 SE and 3
            // in the emulator (#4812).
            if rest == "2 width 1" {
                continue;
            }
            let (style, width) = rest.split_once(" width ").unwrap();
            let (style, width): (u32, u32) = (style.parse().unwrap(), width.parse().unwrap());
            let dc = pass_section(&mut m, 48);
            let pen = m.call("CreatePen", &[style, width, 0xFF]);
            m.call("SelectObject", &[dc, pen]);
            m.call("MoveToEx", &[dc, 2, 4, 0]);
            m.call("LineTo", &[dc, 42, 4]);
            let rows: Vec<String> = (3..6)
                .map(|y| (0..48).map(|x| pass_letter(&mut m, dc, x, y)).collect())
                .collect();
            format!("pen {} rows 3 to 5 {}", u32::from(pen != 0), rows.join(" "))
        } else {
            continue;
        };
        assert_eq!(got, want, "{line}");
        lines += 1;
    }
    assert_eq!(lines, 18 + 10 + 102 + 20 + 7 + 15);
}
