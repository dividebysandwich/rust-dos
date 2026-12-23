//! SetWinMetaFileBits' enhanced metafiles, against Windows 98 SE's from
//! fixtures/probe-metafile-record/results-win98se-86box.txt.

use super::emf_tests::Machine;

const PATCOPY: u32 = 0x00F0_0021;
const F1: u32 = 0x3F80_0000;
const NONE: u32 = u32::MAX;

/// A Windows metafile of `records` (function, parameters), its header
/// with the object count and the longest record.
fn metafile(records: &[(u16, &[u16])], objects: u16) -> Vec<u8> {
    let mut body = Vec::new();
    for (function, params) in records.iter().chain([&(0u16, &[][..])]) {
        body.extend((3 + params.len() as u32).to_le_bytes());
        body.extend(function.to_le_bytes());
        body.extend(params.iter().flat_map(|w| w.to_le_bytes()));
    }
    let longest = records
        .iter()
        .map(|r| 3 + r.1.len() as u32)
        .max()
        .unwrap_or(3);
    let mut data = vec![1, 0, 9, 0, 0, 3];
    data.extend((9 + body.len() as u32 / 2).to_le_bytes());
    data.extend(objects.to_le_bytes());
    data.extend(longest.to_le_bytes());
    data.extend([0, 0]);
    data.extend(body);
    data
}

/// SetWinMetaFileBits of `data` with the METAFILEPICT `picture`: the
/// enhanced metafile's doublewords.
fn converted(m: &mut Machine, data: &[u8], picture: Option<[i32; 3]>) -> Vec<u32> {
    let at = m.words(0x1000, &[]);
    m.cpu.bus.guest_write_bytes(at, data);
    let picture = picture.map_or(0, |p| m.words(0xF00, &p.map(|v| v as u32)));
    let made = m.call("SetWinMetaFileBits", &[data.len() as u32, at, 0, picture]);
    assert_ne!(made, 0);
    let size = m.call("GetEnhMetaFileBits", &[made, 0, 0]);
    let at = m.words(0x4000, &[]);
    m.call("GetEnhMetaFileBits", &[made, size, at]);
    let words = (0..size / 4).map(|i| m.cpu.bus.guest_read_32(at + 4 * i));
    words.collect()
}

/// The records after the header, by their type and what follows the size.
fn records(emf: &[u32]) -> Vec<(u32, Vec<u32>)> {
    let (mut at, mut out) = (22, Vec::new());
    while at < emf.len() {
        let end = at + emf[at + 1] as usize / 4;
        out.push((emf[at], emf[at + 2..end].to_vec()));
        at = end;
    }
    out
}

/// The probe's picture: a dotted pen's rectangle in a window of 100 by
/// 50. The pen's last word is what 98 SE's memory held.
fn picture() -> Vec<u8> {
    metafile(
        &[
            (0x0103, &[8]),
            (0x020B, &[0, 0]),
            (0x020C, &[50, 100]),
            (0x02FA, &[2, 1, 0, 0x0203, 1, 0x22]),
            (0x012D, &[0]),
            (0x041B, &[40, 90, 10, 10]),
        ],
        1,
    )
}

/// "8, 2540 x 1270": every record, and the comment's checksum, which
/// makes the whole metafile's doublewords add up to 0.
#[test]
fn a_picture_of_any_aspect_keeps_the_metafile_in_a_comment() {
    let mut m = Machine::new("convert-picture");
    let emf = converted(&mut m, &picture(), Some([8, 2540, 1270]));
    assert_eq!(emf[2..10], [10, 10, 85, 37, 0, 0, 2540, 1270]);
    assert_eq!(emf[12..15], [428, 15, 2]);
    assert_eq!(emf[17..22], [0, 640, 480, 169, 127]);
    let records = records(&emf);
    let comment = [0x74, 0x4349_4447, 0x8000_0001, 0x300, 0x6D88_48E7, 0, 0x5C];
    assert_eq!(records[0].0, 70);
    assert_eq!(records[0].1[..7], comment);
    let rest: Vec<(u32, &[u32])> = records[1..].iter().map(|r| (r.0, &r.1[..])).collect();
    let expected: [(u32, &[u32]); 13] = [
        (17, &[8]),
        (11, &[96, 48]),
        (9, &[96, 48]),
        (17, &[8]),
        (10, &[0, 0]),
        (9, &[100, 50]),
        (38, &[1, 2, 1, 0, 0x01_0203]),
        (37, &[1]),
        (43, &[10, 10, 89, 39]),
        (75, &[0, 5]),
        (37, &[0x8000_0007]),
        (40, &[1]),
        (14, &[0, 16, 20]),
    ];
    assert_eq!(rest, expected);
}

/// "PolyPolygon of closed polygons": the counts and points as they are.
#[test]
fn a_poly_polygon_isnt_closed_again() {
    let mut m = Machine::new("convert-polypolygon");
    let points = [2, 4, 3, 1, 2, 30, 4, 5, 60, 1, 2, 7, 8, 90, 91, 7, 8];
    let emf = converted(&mut m, &metafile(&[(0x0538, &points)], 0), None);
    let records = records(&emf);
    let polygons = records.iter().find(|r| r.0 == 91).unwrap();
    let points = [
        0x2_0001, 0x4_001E, 0x3C_0005, 0x2_0001, 0x8_0007, 0x5B_005A, 0x8_0007,
    ];
    assert_eq!(polygons.1[4..8], [2, 7, 4, 3]);
    assert_eq!(polygons.1[8..], points);
}

/// The bounds and the frame for the other mapping modes and extents of
/// the METAFILEPICT.
#[test]
fn the_picture_gives_the_bounds_and_the_frame() {
    let mut m = Machine::new("convert-frames");
    let device = [64, 96, 575, 383, 1690, 2540, 15184, 10134];
    for (picture_is, bounds_and_frame) in [
        (None, device),
        (Some([8, -4, -2]), device),
        (Some([8, 0, 0]), device),
        (Some([7, 2540, 1270]), [5, 5, 42, 18, 0, 0, 2540, 1270]),
        (
            Some([7, -4, -2]),
            [48, 72, 431, 287, 1268, 1905, 11381, 7594],
        ),
        (Some([1, 100, 50]), [0; 8]),
        (Some([2, 100, 50]), [10, 19, 85, 76, 264, 503, 2245, 2011]),
    ] {
        let emf = converted(&mut m, &picture(), picture_is);
        assert_eq!(emf[2..10], bounds_and_frame, "{picture_is:?}");
    }
}

/// "each call converted": the records that one of the metafile's becomes,
/// with a logical unit of 0.48 pixels, and the bounds.
#[test]
fn each_record_is_converted_as_on_windows_98_se() {
    let none = [0, 0, NONE, NONE];
    let shape = [0, 1, 13, 18];
    type Case<'a> = (&'a [(u16, &'a [u16])], [u32; 4], &'a [(u32, &'a [u32])]);
    let region: &[u16] = &[0, 6, 0, 0, 42, 1, 2, 5, 6, 70, 80, 2, 6, 80, 5, 70, 2];
    let cases: &[Case] = &[
        (&[(0x020F, &[2, 1])], none, &[(10, &[1, 2])]),
        (&[(0x0211, &[2, 1])], none, &[(12, &[1, 2])]),
        (&[(0x0410, &[4, 3, 2, 1])], none, &[(32, &[1, 2, 3, 4])]),
        (
            &[(0x001E, &[]), (0x0127, &[0xFFFF])],
            none,
            &[(33, &[]), (34, &[NONE])],
        ),
        (&[(0x0127, &[0xFFFF])], none, &[]),
        (&[(0x0214, &[12, 11])], none, &[]),
        (&[(0x0213, &[14, 13])], [0, 0, 6, 7], &[(54, &[13, 14])]),
        (
            &[(0x041B, &[40, 30, 2, 1])],
            shape,
            &[(43, &[0, 2, 27, 38])],
        ),
        (
            &[(0x061C, &[6, 5, 40, 30, 2, 1])],
            shape,
            &[(44, &[0, 2, 27, 38, 5, 6])],
        ),
        (
            &[(0x0817, &[8, 7, 6, 5, 40, 30, 2, 1])],
            shape,
            &[(45, &[0, 2, 27, 38, 5, 6, 7, 8])],
        ),
        (
            &[(0x0324, &[3, 1, 2, 30, 4, 5, 60])],
            [0, 1, 14, 29],
            &[(86, &[0, 1, 14, 29, 3, 0x2_0001, 0x4_001E, 0x3C_0005])],
        ),
        (
            &[(0x041F, &[0x8899, 0x77, 2, 1])],
            [0, 1, 0, 1],
            &[(15, &[1, 2, 0x77_8899])],
        ),
        (
            &[(0x0548, &[1, 0x0203, 1, 2, 1])],
            none,
            &[(53, &[1, 2, 0x01_0203, 1])],
        ),
        (
            &[(0x06FF, region), (0x012B, &[0])],
            [2, 3, 33, 37],
            &[(
                74,
                &[2, 3, 33, 37, 48, 32, 1, 1, 16, 5, 6, 70, 80, 5, 6, 70, 80],
            )],
        ),
        (
            &[(0x06FF, region), (0x012D, &[0])],
            none,
            &[(75, &[48, 5, 32, 1, 1, 16, 5, 6, 70, 80, 5, 6, 70, 80])],
        ),
        (
            &[(0x0A32, &[0, 0, 0, 2, 3, 4, 50, 60])],
            none,
            &[(
                84,
                &[
                    0,
                    0,
                    NONE,
                    NONE,
                    1,
                    0x414A_CCCD,
                    0x414A_CCCD,
                    0,
                    0,
                    0,
                    76,
                    2,
                    3,
                    4,
                    50,
                    60,
                    76,
                ],
            )],
        ),
    ];
    let mut m = Machine::new("convert-calls");
    for (own, bounds, expected) in cases {
        let mut all: Vec<(u16, &[u16])> = vec![(0x0103, &[8]), (0x020C, &[100, 200])];
        all.extend(*own);
        let emf = converted(&mut m, &metafile(&all, 2), Some([8, 2540, 1270]));
        assert_eq!(emf[2..6], *bounds, "{own:?}");
        // After the comment and the six records of the mapping.
        let records = records(&emf);
        let got: Vec<(u32, &[u32])> = records[6..6 + expected.len()]
            .iter()
            .map(|r| (r.0, &r.1[..]))
            .collect();
        assert_eq!(got, *expected, "{own:?}");
        assert_eq!(records[6 + expected.len()], (75, vec![0, 5]), "{own:?}");
    }
}

/// FillRect's brush is made when it is used, and put away at the end; a
/// palette goes into the end record, from where
/// GetEnhMetaFilePaletteEntries has it.
#[test]
fn objects_are_made_when_used_and_deleted_at_the_end() {
    let mut m = Machine::new("convert-objects");
    let data = metafile(
        &[
            (0x0103, &[8]),
            (0x020C, &[100, 200]),
            (0x00F7, &[0x300, 2, 0x0201, 3, 0x0504, 6]),
            (0x0234, &[0]),
            (0x02FC, &[0, 0x0506, 4, 0]),
            (0x012D, &[1]),
            (0x061D, &[0x21, 0xF0, 56, 47, 4, 3]),
            (0x02FC, &[0, 0xFFFF, 0xFF, 0]),
            (0x012D, &[2]),
        ],
        3,
    );
    let emf = converted(&mut m, &data, Some([8, 2540, 1270]));
    let mut blt = vec![
        1, 2, 23, 28, 3, 4, 47, 56, PATCOPY, 0, 0, F1, 0, 0, F1, 0, 0,
    ];
    blt.resize(25, 0);
    let entries = [0x03_0201, 0x06_0504];
    assert_eq!(
        records(&emf)[6..],
        [
            (49, vec![1, 0x2_0300, entries[0], entries[1]]),
            (48, vec![1]),
            (39, vec![2, 0, 0x04_0506, 0]),
            (37, vec![2]),
            (77, blt),
            (48, vec![0x8000_000F]),
            (75, vec![0, 5]),
            (40, vec![1]),
            (37, vec![0x8000_0000]),
            (40, vec![2]),
            (14, vec![2, 16, entries[0], entries[1], 28]),
        ]
    );
    let at = m.words(0x4000, &emf);
    let handle = m.call("SetEnhMetaFileBits", &[4 * emf.len() as u32, at]);
    assert_eq!(m.call("GetEnhMetaFilePaletteEntries", &[handle, 0, 0]), 2);
    let out = m.words(0x100, &[0, 0]);
    let count = m.call("GetEnhMetaFilePaletteEntries", &[handle, 1, out]);
    let first = m.cpu.bus.guest_read_32(out);
    let second = m.cpu.bus.guest_read_32(out + 4);
    assert_eq!((count, first, second), (1, entries[0], 0));
    let bad = m.result("GetEnhMetaFilePaletteEntries", &[0, 0, 0]);
    assert_eq!(bad, (NONE, 87));
}

#[test]
fn bytes_that_are_no_metafile_are_refused() {
    let mut m = Machine::new("convert-bad");
    let at = m.words(0x1000, &[0; 32]);
    assert_eq!(m.result("SetWinMetaFileBits", &[92, at, 0, 0]), (0, 13));
    m.cpu.bus.guest_write_bytes(at, &picture());
    assert_eq!(m.result("SetWinMetaFileBits", &[10, at, 0, 0]), (0, 13));
}
