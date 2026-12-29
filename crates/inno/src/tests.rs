use super::*;
use flate2::Compression;
use flate2::write::ZlibEncoder;
use std::sync::atomic::{AtomicUsize, Ordering};

static NEXT: AtomicUsize = AtomicUsize::new(0);

struct FixtureFile {
    destination: String,
    before: String,
    after: String,
    data: Vec<u8>,
}

fn string(out: &mut Vec<u8>, text: &str) {
    let utf16: Vec<u16> = text.encode_utf16().collect();
    out.extend_from_slice(&((utf16.len() * 2) as u32).to_le_bytes());
    for unit in utf16 {
        out.extend_from_slice(&unit.to_le_bytes());
    }
}

fn block(raw: &[u8]) -> Vec<u8> {
    let stored = (raw.len() + 4) as u32;
    let mut header = Vec::new();
    header.extend_from_slice(&stored.to_le_bytes());
    header.push(0);
    let mut out = Vec::new();
    out.extend_from_slice(&crc32(&header).to_le_bytes());
    out.extend_from_slice(&header);
    out.extend_from_slice(&crc32(raw).to_le_bytes());
    out.extend_from_slice(raw);
    out
}

fn fixture(version: Version, files: &[FixtureFile]) -> Vec<u8> {
    fixture_with_compression(version, files, 4)
}

fn fixture_with_compression(
    version: Version,
    files: &[FixtureFile],
    compression: u8,
) -> Vec<u8> {
    let row_locations: Vec<_> = (0..files.len()).collect();
    fixture_with_locations(version, files, compression, &row_locations)
}

fn fixture_with_locations(
    version: Version,
    files: &[FixtureFile],
    compression: u8,
    row_locations: &[usize],
) -> Vec<u8> {
    fixture_with_chunk(version, files, compression, row_locations, None)
}

/// With `lzma2`, each file's data is stored as those bytes, an LZMA2
/// chunk that decompresses to it.
fn fixture_with_chunk(
    version: Version,
    files: &[FixtureFile],
    compression: u8,
    row_locations: &[usize],
    lzma2: Option<&[u8]>,
) -> Vec<u8> {
    fixture_with_layout(version, files, compression, row_locations, lzma2, None).0
}

/// The data chunks' place: in the setup program, or in slices beside it.
#[derive(Clone, Copy)]
struct Sliced {
    /// Chunk bytes each slice holds after its 12-byte header.
    room: usize,
    slices_per_disk: u32,
}

/// The setup program, and with `sliced` the slices that hold its data,
/// the first one to go in `NAME-1.bin`.
fn fixture_with_layout(
    version: Version,
    files: &[FixtureFile],
    compression: u8,
    row_locations: &[usize],
    lzma2: Option<&[u8]>,
    sliced: Option<Sliced>,
) -> (Vec<u8>, Vec<Vec<u8>>) {
    assert_eq!(row_locations.len(), files.len());
    let mut main = Vec::new();
    let strings = match version {
        Version::V550 => 31,
        Version::V556 | Version::V557 | Version::V557Upper | Version::V560 => 32,
        Version::V561 | Version::V562 => 34,
    };
    for _ in 0..strings {
        string(&mut main, "");
    }
    for index in 0..16 {
        let count = match index {
            7 | 8 => files.len() as u32,
            _ => 0,
        };
        main.extend_from_slice(&count.to_le_bytes());
    }
    let options_start = main.len();
    let colour_and_alpha = if matches!(version, Version::V550 | Version::V556) {
        12
    } else {
        9
    };
    main.resize(options_start + 93 + colour_and_alpha - 9, 0);
    main[options_start + 20 + colour_and_alpha + 20 + 8 + 8 + 4 + 5] = compression;
    if let Some(layout) = sliced {
        let at = options_start + 20 + colour_and_alpha + 20 + 8 + 8;
        main[at..at + 4].copy_from_slice(&layout.slices_per_disk.to_le_bytes());
    }
    for (index, member) in files.iter().enumerate() {
        for field in 0..10 {
            string(
                &mut main,
                match field {
                    1 => &member.destination,
                    8 => &member.after,
                    9 => &member.before,
                    _ => "",
                },
            );
        }
        main.extend_from_slice(&[0; 20]);
        main.extend_from_slice(&(row_locations[index] as u32).to_le_bytes());
        main.extend_from_slice(&[0; 4 + 8 + 2 + 4 + 1]);
    }
    let mut data = Vec::new();
    let mut payload = Vec::new();
    for member in files {
        let start = payload.len();
        payload.extend_from_slice(BLOCK_MAGIC);
        let stored = lzma2.unwrap_or(&member.data);
        payload.extend_from_slice(stored);
        // In slices, a chunk's offset counts from the start of its first
        // slice, header included.
        let (first, last, offset) = match sliced {
            Some(layout) => (
                start / layout.room,
                (payload.len() - 1) / layout.room,
                SLICE_HEADER as usize + start % layout.room,
            ),
            None => (0, 0, start),
        };
        data.extend_from_slice(&(first as u32).to_le_bytes());
        data.extend_from_slice(&(last as u32).to_le_bytes());
        data.extend_from_slice(&(offset as u32).to_le_bytes());
        data.extend_from_slice(&[0; 8]);
        data.extend_from_slice(&(member.data.len() as u64).to_le_bytes());
        data.extend_from_slice(&(stored.len() as u64).to_le_bytes());
        use sha1::Digest as _;
        data.extend_from_slice(&Sha1::digest(&member.data));
        data.extend_from_slice(&[0; 8 + 4 + 4]);
        let flags: u16 = if lzma2.is_some() { 0x80 } else { 0 };
        data.extend_from_slice(&flags.to_le_bytes());
    }
    let mut installer = vec![0; 100_000];
    let mut slices = Vec::new();
    let data_offset = match sliced {
        Some(layout) => {
            for content in payload.chunks(layout.room) {
                let mut slice = SLICE_MAGIC.to_vec();
                let size = SLICE_HEADER as u32 + content.len() as u32;
                slice.extend_from_slice(&size.to_le_bytes());
                slice.extend_from_slice(content);
                slices.push(slice);
            }
            0
        }
        None => {
            installer[128..128 + payload.len()].copy_from_slice(&payload);
            128usize
        }
    };
    let header_offset = 512usize;
    let version_name = version.profile().as_bytes();
    installer[header_offset..header_offset + version_name.len()].copy_from_slice(version_name);
    let mut at = header_offset + 64;
    for contents in [&main, &data] {
        let encoded = block(contents);
        installer[at..at + encoded.len()].copy_from_slice(&encoded);
        at += encoded.len();
    }
    let mut loader = Vec::new();
    loader.extend_from_slice(MAGIC);
    loader.extend_from_slice(&[0; 6]);
    for field in [
        1,
        0,
        at as u32,
        0,
        0,
        header_offset as u32,
        data_offset as u32,
    ] {
        loader.extend_from_slice(&field.to_le_bytes());
    }
    let checksum = crc32(&loader);
    loader.extend_from_slice(&checksum.to_le_bytes());
    installer[..loader.len()].copy_from_slice(&loader);
    (installer, slices)
}

/// Write the setup program and its slices under one fresh name.
fn on_disk_with_slices(installer: &[u8], slices: &[Vec<u8>]) -> PathBuf {
    let path = on_disk(installer);
    for (index, slice) in slices.iter().enumerate() {
        fs::write(slice_path(&path, index + 1), slice).unwrap();
    }
    path
}

fn slice_path(installer: &Path, number: usize) -> PathBuf {
    let stem = installer.file_stem().unwrap().to_string_lossy();
    installer.with_file_name(format!("{stem}-{number}.bin"))
}

fn remove_with_slices(installer: &Path, count: usize) {
    fs::remove_file(installer).unwrap();
    for number in 1..=count {
        let _ = fs::remove_file(slice_path(installer, number));
    }
}

fn on_disk(bytes: &[u8]) -> PathBuf {
    let name = format!(
        "rust-dos-inno-{}-{}.exe",
        std::process::id(),
        NEXT.fetch_add(1, Ordering::Relaxed),
    );
    let path = std::env::temp_dir().join(name);
    fs::write(&path, bytes).unwrap();
    path
}

#[test]
fn lists_and_reads_selected_5_5_and_5_6_unicode_layouts() {
    for version in [
        Version::V550,
        Version::V556,
        Version::V557,
        Version::V557Upper,
        Version::V560,
        Version::V561,
        Version::V562,
    ] {
        let bytes = fixture(
            version,
            &[
                FixtureFile {
                    destination: "{app}\\GAME\\HELLO.TXT".into(),
                    before: String::new(),
                    after: String::new(),
                    data: b"hello from a fixture".to_vec(),
                },
                FixtureFile {
                    destination: "{sys}\\DVA.386".into(),
                    before: String::new(),
                    after: String::new(),
                    data: b"system file fixture".to_vec(),
                },
            ],
        );
        let path = on_disk(&bytes);
        assert!(Installer::has_loader_marker(&path).unwrap());
        let installer = Installer::open_path(&path).unwrap();
        assert_eq!(installer.profile(), version.profile());
        assert_eq!(installer.members()[0].path, "app/GAME/HELLO.TXT");
        assert_eq!(installer.members()[1].path, "sys/DVA.386");
        let mut output = Vec::new();
        assert_eq!(
            installer.copy_entry(0, &mut output).unwrap(),
            output.len() as u64
        );
        assert_eq!(output, b"hello from a fixture");
        fs::remove_file(path).unwrap();
    }
}

// `LZMA_TEXT` 20 times, compressed by liblzma (Python's lzma module), so
// that the decoder isn't checked against an encoder of its own crate: as
// LZMA1 with an end marker behind the properties and dictionary size, as
// the header blocks have it, and as LZMA2 behind its dictionary property,
// as the data chunks do.
const LZMA_TEXT: &[u8] = b"An installer's text, ";
const LZMA1: [u8; 41] = [
    0x5D, 0x00, 0x00, 0x01, 0x00, 0x00, 0x20, 0x9B, 0x80, 0x06, 0x93, 0xAE, 0xAB, 0xF1, 0x92, 0xC0,
    0x82, 0x53, 0xE4, 0x1F, 0x02, 0xF8, 0xC5, 0xF1, 0xCD, 0x0F, 0x2C, 0x0D, 0xB9, 0x3B, 0x31, 0x2A,
    0xE0, 0x09, 0x6C, 0xFF, 0xFF, 0xFE, 0x29, 0x30, 0x00,
];
const LZMA2: [u8; 39] = [
    0x08, 0xE0, 0x01, 0xA3, 0x00, 0x1E, 0x5D, 0x00, 0x20, 0x9B, 0x80, 0x06, 0x93, 0xAE, 0xAB, 0xF1,
    0x92, 0xC0, 0x82, 0x53, 0xE4, 0x1F, 0x02, 0xF8, 0xC5, 0xF1, 0xCD, 0x0F, 0x2C, 0x0D, 0xB9, 0x3B,
    0x31, 0x2A, 0xDC, 0x20, 0x00, 0x00, 0x00,
];

#[test]
fn decompresses_an_lzma1_header_block() {
    assert_eq!(lzma1(&LZMA1).unwrap(), LZMA_TEXT.repeat(20));
    // What follows the end marker is an error, as is a block cut short.
    let longer: Vec<u8> = LZMA1.iter().copied().chain([0]).collect();
    assert!(lzma1(&longer).is_err());
    assert!(lzma1(&LZMA1[..LZMA1.len() - 6]).is_err());
}

#[test]
fn reads_a_file_from_an_lzma2_chunk() {
    let text = LZMA_TEXT.repeat(20);
    let file = FixtureFile {
        destination: "{app}\\GAME\\README.TXT".into(),
        before: String::new(),
        after: String::new(),
        data: text.clone(),
    };
    let bytes = fixture_with_chunk(Version::V562, &[file], 4, &[0], Some(&LZMA2));
    let path = on_disk(&bytes);
    let installer = Installer::open_path(&path).unwrap();
    let mut output = Vec::new();
    installer.copy_entry(0, &mut output).unwrap();
    assert_eq!(output, text);
    fs::remove_file(path).unwrap();
}

#[test]
fn reconstructs_gog_parts_and_checks_final_md5() {
    let original = b"one two three four five";
    let md5_hex: String = Md5::digest(original)
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect();
    let mut members = Vec::new();
    for (index, part) in [b"one two ".as_slice(), b"three four five"]
        .iter()
        .enumerate()
    {
        let mut encoder = ZlibEncoder::new(Vec::new(), Compression::default());
        encoder.write_all(part).unwrap();
        let compressed = encoder.finish().unwrap();
        members.push(FixtureFile {
            destination: format!("{{tmp}}\\part{index}"),
            before: if index == 0 {
                format!("before_install('{md5_hex}', 'GAME/BIG.DAT', 2)")
            } else {
                String::new()
            },
            after: format!("after_install('', {}, {})", compressed.len(), part.len()),
            data: compressed,
        });
    }
    let path = on_disk(&fixture(Version::V562, &members));
    let installer = Installer::open_path(&path).unwrap();
    assert_eq!(installer.members().len(), 1);
    assert_eq!(installer.members()[0].parts, 2);
    assert_eq!(installer.members()[0].path, "app/GAME/BIG.DAT");
    let mut output = Vec::new();
    installer.copy_entry(0, &mut output).unwrap();
    assert_eq!(output, original);
    fs::remove_file(path).unwrap();
}

#[test]
fn refuses_unicode_checksum_without_panicking() {
    // The UTF-8 bytes total 32, but the first two-byte pair splits `é`.
    let checksum = format!("aé{}", "0".repeat(29));
    assert_eq!(checksum.len(), 32);
    assert!(hex_md5(&checksum).is_err());

    let path = on_disk(&fixture(
        Version::V562,
        &[FixtureFile {
            destination: "{tmp}/part".into(),
            before: format!("before_install('{checksum}', 'GAME/BIG.DAT', 1)"),
            after: "after_install('', 3, 3)".into(),
            data: b"abc".to_vec(),
        }],
    ));
    assert!(Installer::open_path(&path).is_err());
    fs::remove_file(path).unwrap();
}

#[test]
fn refuses_trailing_gog_zlib_bytes_and_unknown_file_script() {
    let original = b"a short GOG payload";
    let md5_hex: String = Md5::digest(original)
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect();
    let mut encoder = ZlibEncoder::new(Vec::new(), Compression::default());
    encoder.write_all(original).unwrap();
    let mut compressed = encoder.finish().unwrap();
    compressed.extend_from_slice(b"junk");
    let path = on_disk(&fixture(
        Version::V562,
        &[FixtureFile {
            destination: "{tmp}/part".into(),
            before: format!("before_install('{md5_hex}', 'GAME/BIG.DAT', 1)"),
            after: format!(
                "after_install('', {}, {})",
                compressed.len(),
                original.len()
            ),
            data: compressed,
        }],
    ));
    let installer = Installer::open_path(&path).unwrap();
    assert!(installer.copy_entry(0, &mut Vec::new()).is_err());
    fs::remove_file(path).unwrap();

    let path = on_disk(&fixture(
        Version::V562,
        &[FixtureFile {
            destination: "{app}/GAME/FILE.DAT".into(),
            before: "unknown_script()".into(),
            after: String::new(),
            data: b"unprocessed".to_vec(),
        }],
    ));
    assert!(Installer::open_path(&path).is_err());
    fs::remove_file(path).unwrap();
}

#[test]
fn refuses_bad_crc_and_unknown_version() {
    let base = fixture(
        Version::V562,
        &[FixtureFile {
            destination: "{app}/GAME/HELLO.TXT".into(),
            before: String::new(),
            after: String::new(),
            data: b"hello".to_vec(),
        }],
    );
    let mut damaged = base.clone();
    damaged[512 + 64 + 9 + 4] ^= 1;
    let path = on_disk(&damaged);
    assert!(Installer::open_path(&path).is_err());
    fs::remove_file(path).unwrap();

    let mut unknown = base;
    unknown[512 + 24] = b'9';
    let path = on_disk(&unknown);
    assert!(matches!(
        Installer::open_path(&path),
        Err(Error::Unsupported(_))
    ));
    fs::remove_file(path).unwrap();
}

#[test]
fn refuses_other_data_compression_before_extraction() {
    let file = FixtureFile {
        destination: "{app}/HELLO.TXT".into(),
        before: String::new(),
        after: String::new(),
        data: b"hello".to_vec(),
    };
    for method in [0, 1, 2, 3, 5] {
        let path = on_disk(&fixture_with_compression(
            Version::V562,
            &[FixtureFile {
                destination: file.destination.clone(),
                before: file.before.clone(),
                after: file.after.clone(),
                data: file.data.clone(),
            }],
            method,
        ));
        assert!(Installer::open_path(&path)
            .err()
            .unwrap()
            .to_string()
            .contains("unsupported Inno data compression"));
        fs::remove_file(path).unwrap();
    }
}

#[test]
fn reports_colliding_output_paths() {
    let files = ["{app}/DATA.BIN", "{app}/data.bin"].map(|destination| FixtureFile {
        destination: destination.into(),
        before: String::new(),
        after: String::new(),
        data: if destination.ends_with("data.bin") {
            b"different".to_vec()
        } else {
            b"same".to_vec()
        },
    });
    let path = on_disk(&fixture(Version::V562, &files));
    assert!(Installer::open_path(&path)
        .err()
        .unwrap()
        .to_string()
        .contains("colliding Inno output paths"));
    fs::remove_file(path).unwrap();
}

#[test]
fn canonicalizes_shared_directory_spelling_without_losing_files() {
    let entries = [
        (
            "{app}/DATA/Sub/First.bin",
            "app/DATA/Sub/First.bin",
            "first payload",
        ),
        (
            "{app}/data/sub/SECOND.bin",
            "app/DATA/Sub/SECOND.bin",
            "second payload",
        ),
        (
            "{app}/Data/SUB/third.bin",
            "app/DATA/Sub/third.bin",
            "third payload",
        ),
    ];
    let files = entries.map(|(destination, _, payload)| FixtureFile {
        destination: destination.into(),
        before: String::new(),
        after: String::new(),
        data: payload.as_bytes().to_vec(),
    });
    let path = on_disk(&fixture(Version::V562, &files));
    let installer = Installer::open_path(&path).unwrap();
    assert_eq!(installer.members().len(), entries.len());
    for (index, (_, expected_path, payload)) in entries.iter().enumerate() {
        assert_eq!(installer.members()[index].path, *expected_path);
        let mut output = Vec::new();
        assert_eq!(
            installer.copy_entry(index, &mut output).unwrap(),
            payload.len() as u64
        );
        assert_eq!(output, payload.as_bytes());
    }
    fs::remove_file(path).unwrap();
}

#[test]
fn canonicalizes_unicode_directories_without_expanding_characters() {
    let entries = [
        ("{app}/ΑΣ/a.bin", "app/ΑΣ/a.bin"),
        ("{app}/ασ/b.bin", "app/ΑΣ/b.bin"),
        ("{app}/ας/c.bin", "app/ΑΣ/c.bin"),
        ("{app}/Straße/a.bin", "app/Straße/a.bin"),
        ("{app}/STRASSE/a.bin", "app/STRASSE/a.bin"),
    ];
    let files = entries.map(|(destination, _)| FixtureFile {
        destination: destination.into(),
        before: String::new(),
        after: String::new(),
        data: destination.as_bytes().to_vec(),
    });
    let path = on_disk(&fixture(Version::V562, &files));
    let installer = Installer::open_path(&path).unwrap();
    assert_eq!(installer.members().len(), entries.len());
    for (index, (destination, expected_path)) in entries.iter().enumerate() {
        assert_eq!(installer.members()[index].path, *expected_path);
        let mut output = Vec::new();
        installer.copy_entry(index, &mut output).unwrap();
        assert_eq!(output, destination.as_bytes());
    }
    fs::remove_file(path).unwrap();
}

#[test]
fn rejects_unicode_file_and_directory_collisions() {
    for (destinations, message) in [
        (["{app}/ΑΣ", "{app}/ασ"], "colliding Inno output paths"),
        (
            ["{app}/ΑΣ", "{app}/ασ/a.bin"],
            "Inno file and directory paths collide",
        ),
    ] {
        for reversed in [false, true] {
            let mut files = destinations.map(|destination| FixtureFile {
                destination: destination.into(),
                before: String::new(),
                after: String::new(),
                data: destination.as_bytes().to_vec(),
            });
            if reversed {
                files.reverse();
            }
            let path = on_disk(&fixture(Version::V562, &files));
            let error = Installer::open_path(&path).err().unwrap();
            assert_eq!(error.to_string(), message);
            fs::remove_file(path).unwrap();
        }
    }
}

#[test]
fn deduplicates_unicode_rows_and_repeated_temporary_variants() {
    let duplicate = b"matching authored payload";
    for temporary in [false, true] {
        let root = if temporary { "tmp" } else { "app" };
        let first = if temporary {
            b"first authored payload".as_slice()
        } else {
            duplicate.as_slice()
        };
        let files: Vec<_> = ["ΑΣ.txt", "ασ.txt", "ας.txt", "ΑΣ.txt"]
            .into_iter()
            .zip([first, duplicate, duplicate, duplicate])
            .map(|(name, payload)| FixtureFile {
                destination: format!("{{{root}}}/{name}"),
                before: String::new(),
                after: String::new(),
                data: payload.to_vec(),
            })
            .collect();
        let path = on_disk(&fixture_with_locations(
            Version::V562,
            &files,
            4,
            &[0, 1, 1, 3],
        ));
        let installer = Installer::open_path(&path).unwrap();
        let expected = if temporary {
            vec![
                ("tmp/ΑΣ.txt", first),
                ("tmp/ασ.txt.inno-variant-1", duplicate.as_slice()),
            ]
        } else {
            vec![("app/ΑΣ.txt", duplicate.as_slice())]
        };
        assert_eq!(installer.members().len(), expected.len());
        for (index, (expected_path, payload)) in expected.into_iter().enumerate() {
            assert_eq!(installer.members()[index].path, expected_path);
            let mut output = Vec::new();
            installer.copy_entry(index, &mut output).unwrap();
            assert_eq!(output, payload);
        }
        fs::remove_file(path).unwrap();
    }
}

#[test]
fn refuses_unsafe_paths_and_cross_block_call_filter() {
    for name in [
        "../up",
        "/absolute",
        "C:/drive",
        "{other}/file",
        "a//b",
        "app/NUL.txt",
        "app/COM1",
        "app/COM¹.txt",
        "app/LPT².dat",
        "app/NUL .txt",
        "app/COM1 .dat",
        "app/trailing.",
        "app/evil|name",
    ] {
        assert!(safe_path(name).is_err(), "{name}");
    }
    let mut data = vec![0x90; 0xfffe];
    data.extend_from_slice(&[0xe8, 0, 0, 0, 0]);
    let expected = data.clone();
    let mut actual = Vec::new();
    ChunkReader::new(IoCursor::new(data), true)
        .read_to_end(&mut actual)
        .unwrap();
    assert_eq!(actual, expected);
}

#[test]
fn streams_call_filter_across_short_reads() {
    struct ShortReads<'a> {
        remaining: &'a [u8],
        max: usize,
    }

    impl Read for ShortReads<'_> {
        fn read(&mut self, out: &mut [u8]) -> io::Result<usize> {
            let size = out.len().min(self.max).min(self.remaining.len());
            out[..size].copy_from_slice(&self.remaining[..size]);
            self.remaining = &self.remaining[size..];
            Ok(size)
        }
    }

    let mut input = vec![0x90; 64];
    input[10..15].copy_from_slice(&[0xe8, 20, 0, 0, 0]);
    input[30..35].copy_from_slice(&[0xe9, 0, 0, 0, 0]);
    let mut expected = input.clone();
    expected[10..15].copy_from_slice(&[0xe8, 5, 0, 0, 0]);
    expected[30..35].copy_from_slice(&[0xe9, 0xdd, 0xff, 0xff, 0xff]);
    for max in [1, 2, 3, 7] {
        let mut reader = ChunkReader::new(
            ShortReads {
                remaining: &input,
                max,
            },
            true,
        );
        let mut actual = Vec::new();
        reader.read_to_end(&mut actual).unwrap();
        let (size, digest) = reader.finish();
        assert_eq!(actual, expected);
        assert_eq!(size, expected.len() as u64);
        assert_eq!(digest.as_slice(), Sha1::digest(&expected).as_slice());
    }
}

#[test]
fn accepts_streamed_chunks_but_refuses_oversized_files_and_path_collisions() {
    let mut table = vec![0u8; 74];
    table[20..28].copy_from_slice(&667_316_496u64.to_le_bytes());
    table[28..36].copy_from_slice(&547_289_290u64.to_le_bytes());
    let rows = data_table(&table, 1).unwrap();
    let [row] = rows.as_slice() else {
        panic!("expected one streamed chunk");
    };
    assert_eq!(row.size, 667_316_496);
    assert_eq!(row.chunk_size, 547_289_290);
    table[20..28].copy_from_slice(&(MAX_OUTPUT + 1).to_le_bytes());
    assert!(matches!(
        data_table(&table, 1),
        Err(Error::Invalid(message)) if message.contains("size limit")
    ));

    let location = Location {
        first_slice: 0,
        last_slice: 0,
        offset: 0,
        size: 1,
        chunk_size: 1,
        sha1: [0; 20],
        flags: 0,
    };
    let files = ["{app}/A", "{app}/A/B"]
        .iter()
        .enumerate()
        .map(|(index, name)| FileRecord {
            source: String::new(),
            destination: (*name).into(),
            before: String::new(),
            after: String::new(),
            location: index,
            kind: 0,
        })
        .collect::<Vec<_>>();
    assert!(inventory(&files, &[location.clone(), location.clone()]).is_err());

    let files = ["{app}/VALID.TXT", "{other}/OTHER.TXT"]
        .iter()
        .enumerate()
        .map(|(index, name)| FileRecord {
            source: String::new(),
            destination: (*name).into(),
            before: String::new(),
            after: String::new(),
            location: index,
            kind: 0,
        })
        .collect::<Vec<_>>();
    assert!(inventory(&files, &[location.clone(), location]).is_err());
}

#[test]
fn deduplicates_exact_rows_and_tracks_matching_alternate_locations() {
    let location = Location {
        first_slice: 0,
        last_slice: 0,
        offset: 0,
        size: 355,
        chunk_size: 200,
        sha1: [0; 20],
        flags: 0,
    };
    let mut files = ["{app}/DATA/SDI.INI", "{app}/data/sdi.ini"]
        .into_iter()
        .map(|destination| FileRecord {
            source: String::new(),
            destination: destination.into(),
            before: String::new(),
            after: String::new(),
            location: 0,
            kind: 0,
        })
        .collect::<Vec<_>>();
    let members = inventory(&files, std::slice::from_ref(&location)).unwrap();
    assert_eq!(members.len(), 1);
    assert_eq!(members[0].path, "app/DATA/SDI.INI");

    files[1].location = 1;
    let members = inventory(&files, &[location.clone(), location.clone()]).unwrap();
    assert_eq!(members.len(), 1);
    assert_eq!(members[0].equivalent_locations, [1]);

    let mut different = location;
    different.sha1[0] = 1;
    assert!(inventory(&files, &[Location { sha1: [0; 20], ..different.clone() }, different])
        .is_err());
}

#[test]
fn verifies_duplicate_output_from_distinct_locations() {
    let payload = b"same payload";
    let files =
        ["{app}/DATA.BIN", "{app}/data.bin", "{app}/Data.bin"].map(|destination| FixtureFile {
            destination: destination.into(),
            before: String::new(),
            after: String::new(),
            data: payload.to_vec(),
        });
    for count in [2, 3] {
        let image = fixture(Version::V557, &files[..count]);
        let path = on_disk(&image);
        let installer = Installer::open_path(&path).unwrap();
        assert_eq!(installer.members().len(), 1, "{count} copies");
        let mut output = Vec::new();
        installer.copy_entry(0, &mut output).unwrap();
        assert_eq!(output, b"same payload", "{count} copies");

        // Damage one copy at a time, keeping the table intact. Reading
        // just the first or last alternate would miss one of these.
        let offsets: Vec<_> = image
            .windows(payload.len())
            .enumerate()
            .filter_map(|(at, w)| (w == payload).then_some(at))
            .collect();
        assert_eq!(offsets.len(), count);
        for (index, at) in offsets.into_iter().enumerate() {
            let mut damaged = image.clone();
            damaged[at] ^= 1;
            fs::write(&path, damaged).unwrap();
            let result = installer.copy_entry(0, &mut Vec::new());
            assert!(
                matches!(&result, Err(Error::Invalid(s)) if s.contains("SHA1 mismatch")),
                "damaged copy {} of {count}, got {result:?}",
                index + 1
            );
        }
        fs::remove_file(path).unwrap();
    }
}

#[test]
fn retains_distinct_temporary_variants_without_overwriting() {
    let files = ["first language", "second language"].map(|data| FixtureFile {
        destination: "{tmp}/EULA.txt".into(),
        before: String::new(),
        after: String::new(),
        data: data.as_bytes().to_vec(),
    });
    let path = on_disk(&fixture(Version::V557, &files));
    let installer = Installer::open_path(&path).unwrap();
    assert_eq!(installer.members().len(), 2);
    assert_eq!(installer.members()[0].path, "tmp/EULA.txt");
    assert_eq!(installer.members()[1].path, "tmp/EULA.txt.inno-variant-1");
    let mut first = Vec::new();
    let mut second = Vec::new();
    installer.copy_entry(0, &mut first).unwrap();
    installer.copy_entry(1, &mut second).unwrap();
    assert_eq!(first, b"first language");
    assert_eq!(second, b"second language");
    fs::remove_file(path).unwrap();
}

#[test]
fn retains_both_galaxy_and_direct_icons() {
    let galaxy = b"authored galaxy icon";
    let direct = b"authored direct icon";
    let md5_hex: String = Md5::digest(galaxy)
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect();
    let mut encoder = ZlibEncoder::new(Vec::new(), Compression::default());
    encoder.write_all(galaxy).unwrap();
    let compressed = encoder.finish().unwrap();
    for (destination, expected_path) in [
        ("{app}/GOGGAME-1.ICO", "app/GOGGAME-1.inno-variant-1.ICO"),
        ("{app}/GOGGAME-1.ıco", "app/GOGGAME-1.inno-variant-1.ıco"),
    ] {
        let files = [
            FixtureFile {
                destination: "{tmp}/part".into(),
                before: format!("before_install('{md5_hex}', 'goggame-1.ico', 1)"),
                after: format!("after_install('', {}, {})", compressed.len(), galaxy.len()),
                data: compressed.clone(),
            },
            FixtureFile {
                destination: destination.into(),
                before: String::new(),
                after: String::new(),
                data: direct.to_vec(),
            },
        ];
        let path = on_disk(&fixture(Version::V562, &files));
        let installer = Installer::open_path(&path).unwrap();
        assert_eq!(installer.members().len(), 2);
        assert_eq!(installer.members()[0].path, "app/goggame-1.ico");
        assert_eq!(installer.members()[1].path, expected_path);
        let mut first = Vec::new();
        let mut second = Vec::new();
        installer.copy_entry(0, &mut first).unwrap();
        installer.copy_entry(1, &mut second).unwrap();
        assert_eq!(first, galaxy);
        assert_eq!(second, direct);
        fs::remove_file(path).unwrap();
    }
}

#[test]
fn deduplicates_repeated_temporary_and_icon_variants() {
    let first = b"first authored variant";
    let second = b"second authored variant";
    for galaxy in [false, true] {
        let destination = if galaxy {
            "{app}/GOGGAME-1.ICO"
        } else {
            "{tmp}/EULA.txt"
        };
        let mut original = FixtureFile {
            destination: destination.into(),
            before: String::new(),
            after: String::new(),
            data: first.to_vec(),
        };
        if galaxy {
            let md5_hex: String = Md5::digest(first)
                .iter()
                .map(|byte| format!("{byte:02x}"))
                .collect();
            let mut encoder = ZlibEncoder::new(Vec::new(), Compression::default());
            encoder.write_all(first).unwrap();
            original.data = encoder.finish().unwrap();
            original.destination = "{tmp}/part".into();
            original.before = format!("before_install('{md5_hex}', 'goggame-1.ico', 1)");
            original.after = format!(
                "after_install('', {}, {})",
                original.data.len(),
                first.len()
            );
        }
        let mut files = vec![original];
        files.extend((0..3).map(|_| FixtureFile {
            destination: destination.into(),
            before: String::new(),
            after: String::new(),
            data: second.to_vec(),
        }));
        // Repeat the second payload once at the same location, then at
        // another location. Both rows describe the retained variant.
        let path = on_disk(&fixture_with_locations(
            Version::V562,
            &files,
            4,
            &[0, 1, 1, 3],
        ));
        let installer = Installer::open_path(&path).unwrap();
        let expected_paths = if galaxy {
            ["app/goggame-1.ico", "app/GOGGAME-1.inno-variant-1.ICO"]
        } else {
            ["tmp/EULA.txt", "tmp/EULA.txt.inno-variant-1"]
        };
        assert_eq!(installer.members().len(), expected_paths.len());
        for (index, payload) in [first.as_slice(), second.as_slice()]
            .into_iter()
            .enumerate()
        {
            assert_eq!(installer.members()[index].path, expected_paths[index]);
            let mut output = Vec::new();
            assert_eq!(
                installer.copy_entry(index, &mut output).unwrap(),
                payload.len() as u64
            );
            assert_eq!(output, payload);
        }
        // The distinct alias must still be checked when copying the
        // retained variant. Damage its payload after reading the table.
        let mut damaged = fs::read(&path).unwrap();
        let alternate = damaged
            .windows(second.len())
            .rposition(|bytes| bytes == second)
            .unwrap();
        damaged[alternate] ^= 1;
        fs::write(&path, damaged).unwrap();
        assert!(
            installer
                .copy_entry(1, &mut Vec::new())
                .unwrap_err()
                .to_string()
                .contains("Inno data SHA1 mismatch")
        );
        fs::remove_file(path).unwrap();
    }
}

#[test]
fn auxiliary_file_row_does_not_need_a_data_location() {
    // A real 5.6.2 GOG installer has an empty-destination type-1 row with
    // a location index beyond the data table. Only payload rows use it.
    let mut main = Vec::new();
    for _ in 0..34 {
        string(&mut main, "");
    }
    for index in 0..16 {
        main.extend_from_slice(
            &(if index == 7 {
                2u32
            } else if index == 8 {
                1
            } else {
                0
            })
            .to_le_bytes(),
        );
    }
    let options_start = main.len();
    main.extend_from_slice(&[0; 93]);
    main[options_start + 20 + 8 + 1 + 20 + 8 + 8 + 4 + 5] = 4;
    for (destination, location, kind) in [
        ("{app}/A", 0u32, 0u8),
        ("", u32::MAX, 1),
    ] {
        for index in 0..10 {
            string(&mut main, if index == 1 { destination } else { "" });
        }
        main.extend_from_slice(&[0; 20]);
        main.extend_from_slice(&location.to_le_bytes());
        main.extend_from_slice(&[0; 4 + 8 + 2 + 4]);
        main.push(kind);
    }
    let Primary {
        data_count,
        mut files,
        ..
    } = primary(&main, Version::V562, 6).unwrap();
    assert_eq!(data_count, 1);
    let location = Location {
        first_slice: 0,
        last_slice: 0,
        offset: 0,
        size: 1,
        chunk_size: 1,
        sha1: [0; 20],
        flags: 0,
    };
    assert_eq!(
        inventory(&files, std::slice::from_ref(&location)).unwrap()[0].path,
        "app/A"
    );
    files[0].location = 2;
    assert!(inventory(&files, std::slice::from_ref(&location)).is_err());
    files[0].location = 0;
    files[1].destination = "{app}/UNEXPECTED".into();
    assert!(inventory(&files, std::slice::from_ref(&location)).is_err());
    files[1].destination.clear();
    files[1].before = "before_install('unexpected')".into();
    assert!(inventory(&files, std::slice::from_ref(&location)).is_err());
    files[1].before.clear();
    files[1].source = "unexpected".into();
    assert!(inventory(&files, std::slice::from_ref(&location)).is_err());
    files[1].source.clear();
    files[1].kind = 0;
    files[1].location = 0;
    assert!(inventory(&files, std::slice::from_ref(&location))
        .err()
        .unwrap()
        .to_string()
        .contains("empty Inno payload destination"));
    *main.last_mut().unwrap() = 2;
    assert!(primary(&main, Version::V562, 6).is_err());
}

fn from_hex(text: &str) -> Vec<u8> {
    text.as_bytes()
        .as_chunks::<2>()
        .0
        .iter()
        .map(|pair| u8::from_str_radix(std::str::from_utf8(pair).unwrap(), 16).unwrap())
        .collect()
}

#[test]
fn decodes_both_inno_compression_layers_and_refuses_trailing_bytes() {
    // Independently encoded with Python's lzma FORMAT_RAW at a 64 KiB
    // dictionary. The content is authored, with no installer bytes.
    let original = b"Authored Inno compression fixture: one two three. ".repeat(3);
    let mut header = vec![0x5d, 0, 0, 1, 0];
    header.extend(from_hex(concat!(
        "00209d4a869a6f72a1742c39eb592ed7dbd8d7eda638e734db338cd60f69a5",
        "2a652592a11df8b8bdc2a678e8cd198717bad9e3850a61fe3effdfaa0000"
    )));
    assert_eq!(lzma1(&header).unwrap(), original);
    header.push(0xff);
    assert!(lzma1(&header).is_err());

    let mut chunk = vec![8]; // LZMA2 property for a 64 KiB dictionary.
    chunk.extend(from_hex(concat!(
        "e0009500375d00209d4a869a6f72a1742c39eb592ed7dbd8d7eda638e734d",
        "b338cd60f69a52a652592a11df8b8bdc2a678e8cd198717bad9e384cff0000000"
    )));
    let mut source = BLOCK_MAGIC.to_vec();
    source.extend_from_slice(&chunk);
    let path = on_disk(&source);
    use sha1::Digest as _;
    let installer = Installer {
        path: path.clone(),
        source_size: source.len() as u64,
        loader: Loader {
            header: 0,
            data: 0,
            exe: 0,
        },
        version: Version::V562,
        locations: vec![Location {
            first_slice: 0,
            last_slice: 0,
            offset: 0,
            size: original.len() as u64,
            chunk_size: chunk.len() as u64,
            sha1: Sha1::digest(&original).into(),
            flags: 0x80,
        }],
        members: vec![Member {
            path: "app/fixture.bin".into(),
            size: original.len() as u64,
            parts: 1,
            galaxy: false,
            md5: None,
            locations: vec![Part {
                location: 0,
                expanded_size: original.len() as u64,
            }],
            equivalent_locations: Vec::new(),
        }],
        slices: Vec::new(),
    };
    let mut out = Vec::new();
    assert_eq!(installer.copy_entry(0, &mut out).unwrap(), original.len() as u64);
    assert_eq!(out, original);
    fs::remove_file(path).unwrap();
}

fn sliced_files() -> Vec<FixtureFile> {
    ["first file, longer than one slice", "second"]
        .iter()
        .enumerate()
        .map(|(index, text)| FixtureFile {
            destination: format!("{{app}}\\FILE{index}.TXT"),
            before: String::new(),
            after: String::new(),
            data: text.as_bytes().to_vec(),
        })
        .collect()
}

const ONE_PER_DISK: Sliced = Sliced {
    room: 16,
    slices_per_disk: 1,
};

#[test]
fn reads_chunks_from_external_slices() {
    let files = sliced_files();
    let (installer, slices) =
        fixture_with_layout(Version::V562, &files, 4, &[0, 1], None, Some(ONE_PER_DISK));
    // The first chunk starts in slice 0 and ends in slice 2, across two
    // slice headers. The second starts in slice 2 after it.
    assert_eq!(slices.len(), 3);
    let path = on_disk_with_slices(&installer, &slices);
    let opened = Installer::open_path(&path).unwrap();
    for (index, file) in files.iter().enumerate() {
        let mut output = Vec::new();
        opened.copy_entry(index, &mut output).unwrap();
        assert_eq!(output, file.data);
    }
    remove_with_slices(&path, slices.len());

    // An LZMA2 chunk decodes across slices too.
    let text = LZMA_TEXT.repeat(20);
    let file = FixtureFile {
        destination: "{app}\\README.TXT".into(),
        before: String::new(),
        after: String::new(),
        data: text.clone(),
    };
    let layout = Sliced {
        room: 10,
        slices_per_disk: 1,
    };
    let (installer, slices) =
        fixture_with_layout(Version::V562, &[file], 4, &[0], Some(&LZMA2), Some(layout));
    assert!(slices.len() > 2);
    let path = on_disk_with_slices(&installer, &slices);
    let mut output = Vec::new();
    Installer::open_path(&path)
        .unwrap()
        .copy_entry(0, &mut output)
        .unwrap();
    assert_eq!(output, text);
    remove_with_slices(&path, slices.len());
}

fn open_error(path: &Path) -> String {
    match Installer::open_path(path) {
        Ok(_) => panic!("{} opened", path.display()),
        Err(error) => error.to_string(),
    }
}

#[test]
fn refuses_missing_damaged_or_changed_slices() {
    let files = sliced_files();
    let (installer, slices) =
        fixture_with_layout(Version::V562, &files, 4, &[0, 1], None, Some(ONE_PER_DISK));

    let path = on_disk_with_slices(&installer, &slices[..2]);
    assert!(open_error(&path).contains("missing installer slice"));
    remove_with_slices(&path, slices.len());

    let mut damaged = slices.clone();
    damaged[1][0] ^= 1;
    let path = on_disk_with_slices(&installer, &damaged);
    assert!(open_error(&path).contains("invalid installer slice signature"));
    remove_with_slices(&path, slices.len());

    let mut short = slices.clone();
    short[2].pop();
    let path = on_disk_with_slices(&installer, &short);
    assert!(open_error(&path).contains("length mismatch"));
    remove_with_slices(&path, slices.len());

    // A slice that changes after the installer is opened isn't read.
    let path = on_disk_with_slices(&installer, &slices);
    let opened = Installer::open_path(&path).unwrap();
    let mut longer = slices[0].clone();
    longer.push(0);
    fs::write(slice_path(&path, 1), longer).unwrap();
    let error = opened.copy_entry(0, &mut Vec::new()).err().unwrap();
    assert!(error.to_string().contains("installer size changed"));
    remove_with_slices(&path, slices.len());

    let layout = Sliced {
        room: 16,
        slices_per_disk: 2,
    };
    let (installer, slices) =
        fixture_with_layout(Version::V562, &files, 4, &[0, 1], None, Some(layout));
    let path = on_disk_with_slices(&installer, &slices);
    assert!(open_error(&path).contains("slices per disk"));
    remove_with_slices(&path, slices.len());
}

#[test]
fn refuses_slice_rows_in_an_embedded_payload() {
    let (mut installer, slices) = fixture_with_layout(
        Version::V562,
        &sliced_files(),
        4,
        &[0, 1],
        None,
        Some(ONE_PER_DISK),
    );
    // Give the loader table a data offset: the payload is then said to be
    // in the setup program, where no row may name a later slice.
    installer[36..40].copy_from_slice(&128u32.to_le_bytes());
    let checksum = crc32(&installer[..40]);
    installer[40..44].copy_from_slice(&checksum.to_le_bytes());
    let path = on_disk_with_slices(&installer, &slices);
    assert!(open_error(&path).contains("embedded Inno payload names a slice"));
    remove_with_slices(&path, slices.len());

    let mut table = vec![0u8; 74];
    table[0..4].copy_from_slice(&2u32.to_le_bytes());
    table[4..8].copy_from_slice(&1u32.to_le_bytes());
    assert!(data_table(&table, 1).is_err());
    table[0..8].copy_from_slice(&[0; 8]);
    table[4..8].copy_from_slice(&(MAX_SLICES as u32).to_le_bytes());
    assert!(data_table(&table, 1).is_err());
}
