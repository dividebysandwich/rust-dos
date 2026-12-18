//! SecuROM: Sony DADC's disc protection, from 1998. SecuROM 1 to 4.7
//! marks the disc in its subchannel and checks where the drive says its
//! head is after seeks. SecuROM 4.8 and later also time reads to find
//! where sectors lie on the disc, which only data position measurement
//! (DPM) keeps (`crate::cdrom::dpm`).
//!
//! No version has been shown to need the subchannel file in rust-dos.
//! SecuROM 1 in The War of the Worlds passes from a BIN and CUE without
//! one, where rust-dos reports each sector's position as the disc's
//! layout has it, and the versions after it haven't been tried without
//! one. So the note only says that some versions check the subchannel.
//! SecuROM checks the DPM data from 4.8 on, as Alcohol 120%'s "SecuROM
//! NEW (4.8x and higher)" preset has it: The War of the Worlds' SecuROM 1
//! runs without the DPM data, and Grom's 4.84 needs it. So a version
//! from 4.8 on, or one the marks leave open, is told when the image
//! lacks the DPM data, and one below it isn't.
//!
//! The marks that tell a SecuROM disc and its version are those
//! BinaryObjectScanner (MIT) looks for, in its `Protection/SecuROM.cs` and
//! the reader of the "AddD" header in SabreTools.Serialization's
//! `SabreTools.Serialization.Readers/SecuROMAddD.cs`.

use super::pe::{self, Program};
use super::{Found, Kind, Pvd, has_file, is_pure_data};

/// Which checks a SecuROM version makes that an image has to keep.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Era {
    /// Before 4.8: none known. SecuROM 1 passes without the subchannel
    /// file; the versions after it haven't been tried without one.
    Early,
    /// 4.8 and later: the DPM data.
    Dpm,
    /// The marks don't tell which.
    Unknown,
}

/// The era of SecuROM `version`, as the marks name it: a single version
/// ("4.85.07", "7"), a range whose end decides ("3.x-4.6x"), or a lower
/// bound ("4.8x+").
pub fn era(version: &str) -> Era {
    if version.is_empty() || version.starts_with("4.7x-4.8x") {
        return Era::Unknown;
    }
    if version.starts_with("(very old") {
        return Era::Early;
    }
    let last = version.rsplit('-').next().unwrap_or(version);
    let mut parts = last.split('.');
    let Some(major) = parts.next().and_then(|m| m.parse::<u32>().ok()) else {
        return Era::Unknown;
    };
    // The minor version's first digit: "85" and "8x" are 4.8.
    let tenth = parts.next().and_then(|m| m.chars().next()?.to_digit(10));
    match (major, tenth) {
        (0..=3, _) => Era::Early,
        (4, Some(8..)) => Era::Dpm,
        (4, Some(_)) => Era::Early,
        (4, None) => Era::Unknown,
        _ => Era::Dpm,
    }
}

/// The SecuROM version the primary volume descriptor's mark names
/// (`SecuROM.cs`, `CheckDiskImage`).
pub fn from_pvd(pvd: &Pvd) -> Option<&'static str> {
    if !pvd.noteworthy_reserved() {
        return None;
    }
    let app = pvd.application_use();
    if pvd.noteworthy_application_use() && (u32_at(app, 0) == 0 || !zero(&app[4..512])) {
        return None;
    }
    let r = pvd.reserved();
    let hundred = u32_at(r, 489);
    let data_one = &r[493..573];
    let uint_one = u32_at(r, 585);
    let uint_two = u32_at(r, 589);
    let uint_three = u32_at(r, 597);
    let uint_four = u32_at(r, 613);
    let one = u32_at(r, 617);
    let data_two = &r[625..637];
    let low = &r[637..641];
    let data_three = &r[641..653];
    let zeros = [
        &r[..489],
        &r[573..585],
        &r[593..597],
        &r[601..613],
        &r[621..625],
    ];
    if !zeros.iter().all(|z| zero(z)) {
        return None;
    }
    // The early versions.
    if zero(data_one)
        && zero(data_two)
        && hundred == 0
        && one == 0
        && [uint_one, uint_two, uint_three, uint_four] == [0; 4]
        && zero(&low[..3])
    {
        if is_pure_data(data_three) {
            return match low[3] {
                0 => Some("3.x-4.6x"),
                1..0x20 => Some("4.7x-4.8x"),
                _ => None,
            };
        }
        if zero(&data_three[..4]) && is_pure_data(&data_three[4..]) {
            return Some("2.x-3.x");
        }
    }
    match hundred {
        0 if zero(data_one) => {}
        100 if is_pure_data(data_one) => {}
        _ => return None,
    }
    if uint_one < 0xFFFF || uint_two > 0xFFFF || uint_three < 0xFFFF || uint_four < 0xFFFF {
        return None;
    }
    if one != 1 || low.iter().any(|&b| b > 0x20) {
        return None;
    }
    if !is_pure_data(data_two) || !is_pure_data(data_three) {
        return None;
    }
    Some("4.8x+")
}

/// The files that mark a SecuROM disc, with the version each names
/// (`SecuROM.cs`, `CheckDirectoryPath`). BinaryObjectScanner names no
/// version for any of them but SecuROM 7's. The CMS DLLs are the loader
/// of SecuROM's first versions, those whose programs carry the .cms_t and
/// .cms_d sections, which `SecuROM.cs` names 1-3 (`from_program`), so
/// they get that version here. The SINTF files leave the era open: the
/// note then says the DPM data is needed if the version is 4.8 or later.
const FILES: [(&str, &str); 11] = [
    ("CMS16.DLL", "1-3"),
    ("CMS_95.DLL", "1-3"),
    ("CMS_NT.DLL", "1-3"),
    ("CMS32_95.DLL", "1-3"),
    ("CMS32_NT.DLL", "1-3"),
    ("SINTF32.DLL", ""),
    ("SINTF16.DLL", ""),
    ("SINTFNT.DLL", ""),
    ("securom_v7_01.bak", "7.01"),
    ("securom_v7_01.dat", "7.01"),
    ("securom_v7_01.tmp", "7.01"),
];

/// The SecuROM marks among the disc's `files`.
pub fn from_files(files: &[String]) -> Option<Found> {
    let (name, version) = FILES.iter().find(|(name, _)| has_file(files, name))?;
    Some(Found::new(
        Kind::SecuRom,
        version,
        format!("{} on the disc", name),
    ))
}

/// The magic that starts SecuROM 4's header after the last section.
const ADDD: &[u8; 4] = b"AddD";

/// The SecuROM version a program's marks name (`SecuROM.cs`,
/// `CheckExecutable`, its parts that read section names, the overlay and
/// version 5's mark).
pub fn from_program(program: &Program) -> Option<Found> {
    let found = |version: &str, how: &str| {
        Some(Found::new(
            Kind::SecuRom,
            version,
            format!("{} of {}", how, program.path),
        ))
    };
    if program.section(".dsstext").is_some() {
        return found("8.03.03+", "the .dsstext section");
    }
    if program.section(".securom").is_some() {
        return found("7", "the .securom section");
    }
    if program.section(".sll").is_some() {
        return found("8", "the .sll section");
    }
    if let Some(version) = addd_version(program) {
        return found(&version, "the AddD header");
    }
    // Version 5's mark, in a section after the fourth.
    for (i, s) in program.sections.iter().enumerate().skip(4) {
        if s.name == ".idata" || s.name == ".rsrc" {
            continue;
        }
        let Some(data) = program.data(i) else {
            continue;
        };
        if let Some(at) = pe::find(&data, &[0xCA, 0xDD, 0xDD, 0xAC, 0x03]) {
            let version = v5_version(&data, at).unwrap_or_default();
            return found(&version, &format!("the {} section", s.name));
        }
    }
    // BinaryObjectScanner looks for ".cmd_d", which may be a slip for
    // ".cms_d": both are looked for.
    for name in [".cms_t", ".cms_d", ".cmd_d"] {
        if program.section(name).is_some() {
            return found("1-3", &format!("the {} section", name));
        }
    }
    None
}

/// The version in SecuROM 4's "AddD" header at the start of the
/// overlay: the magic within its first 20h bytes, a count of 3 entries,
/// the version as text, and four characters of build.
fn addd_version(program: &Program) -> Option<String> {
    let overlay = program.overlay(0x100)?;
    if overlay.len() < 20 {
        return None;
    }
    let at = (0..0x20).find(|&i| overlay.get(i..i + 4) == Some(&ADDD[..]))?;
    // A file that ends just after the magic reads short.
    if overlay.len() < at + 8 || u32_at(&overlay, at + 4) != 3 {
        return None;
    }
    let text = &overlay[at + 8..];
    let end = text.iter().position(|&b| b == 0)?;
    let version = String::from_utf8_lossy(&text[..end]).into_owned();
    let build = text.get(end + 1..end + 5)?;
    if !version.starts_with(|c: char| c.is_ascii_digit()) {
        return Some("(very old, v3 or less)".to_string());
    }
    let build = String::from_utf8_lossy(build);
    Some(format!(
        "{}.{}",
        version,
        build.trim_end_matches(['\0', ' '])
    ))
}

/// Version 5's version, from the bytes after its mark at `at`
/// (`GetV5Version`).
fn v5_version(data: &[u8], at: usize) -> Option<String> {
    let b = data.get(at + 8..at + 20)?;
    let major = b[0] & 0x0F;
    if major == 0 || major > 9 {
        return None;
    }
    let minor = [b[2] ^ 36, b[3] ^ 28];
    let patch = [b[5] ^ 42, b[6] ^ 8];
    let revision = [b[8] ^ 16, b[9] ^ 116, b[10] ^ 34, b[11] ^ 22];
    let digits = |d: &[u8]| d.iter().map(|x| x.to_string()).collect::<String>();
    Some(format!(
        "{}.{}.{}.{}",
        major,
        digits(&minor),
        digits(&patch),
        digits(&revision)
    ))
}

fn u32_at(b: &[u8], at: usize) -> u32 {
    u32::from_le_bytes(b[at..at + 4].try_into().unwrap())
}

fn zero(b: &[u8]) -> bool {
    b.iter().all(|&x| x == 0)
}

/// Bytes that pass `is_pure_data`: no run of three zeros, no text.
#[cfg(test)]
pub(crate) fn pure(len: usize, seed: u8) -> Vec<u8> {
    (0..len)
        .map(|i| (i as u8).wrapping_mul(0x9D).wrapping_add(seed) | 0x80)
        .collect()
}

/// A primary volume descriptor with SecuROM 4.8's mark in its reserved
/// bytes, as `from_pvd` reads it.
#[cfg(test)]
pub(crate) fn late_pvd() -> [u8; crate::cdrom::DATA_SECTOR] {
    let mut pvd = super::test_pvd();
    let r = 1395;
    let put = |pvd: &mut [u8; 2048], at: usize, b: &[u8]| {
        pvd[r + at..r + at + b.len()].copy_from_slice(b)
    };
    put(&mut pvd, 489, &100u32.to_le_bytes());
    put(&mut pvd, 493, &pure(80, 1));
    put(&mut pvd, 585, &0x0001_0000u32.to_le_bytes());
    put(&mut pvd, 589, &0x10u32.to_le_bytes());
    put(&mut pvd, 597, &0x0002_0000u32.to_le_bytes());
    put(&mut pvd, 613, &0x0003_0000u32.to_le_bytes());
    put(&mut pvd, 617, &1u32.to_le_bytes());
    put(&mut pvd, 625, &pure(12, 2));
    put(&mut pvd, 637, &[0x10, 0x11, 0x12, 0x13]);
    put(&mut pvd, 641, &pure(12, 3));
    pvd
}

/// A primary volume descriptor with an early SecuROM mark: pure data in
/// the last 12 reserved bytes, and `low` before them.
#[cfg(test)]
pub(crate) fn early_pvd(low: u8) -> [u8; crate::cdrom::DATA_SECTOR] {
    let mut pvd = super::test_pvd();
    pvd[1395 + 640] = low;
    pvd[1395 + 641..].copy_from_slice(&pure(12, 5));
    pvd
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cdrom::protection::pe::{in_memory, test_program};

    #[test]
    fn versions_from_the_volume_descriptor() {
        let of = |pvd| from_pvd(&Pvd(pvd));
        assert_eq!(of(late_pvd()), Some("4.8x+"));
        assert_eq!(of(early_pvd(0)), Some("3.x-4.6x"));
        assert_eq!(of(early_pvd(5)), Some("4.7x-4.8x"));
        let mut two = early_pvd(0);
        two[1395 + 641..1395 + 645].fill(0);
        assert_eq!(of(two), Some("2.x-3.x"));
        assert_eq!(of(super::super::test_pvd()), None);
        // Text where the data is: an authoring tool's, not SecuROM's.
        let mut text = early_pvd(0);
        text[1395 + 641..].copy_from_slice(b"MASTERED BY ");
        assert_eq!(of(text), None);
    }

    #[test]
    fn eras() {
        assert_eq!(era("3.x-4.6x"), Era::Early);
        assert_eq!(era("2.x-3.x"), Era::Early);
        assert_eq!(era("1-3"), Era::Early);
        assert_eq!(era("4.70.11"), Era::Early);
        assert_eq!(era("4.85.07"), Era::Dpm);
        assert_eq!(era("4.8x+"), Era::Dpm);
        assert_eq!(era("5.03.04.0005"), Era::Dpm);
        assert_eq!(era("7"), Era::Dpm);
        assert_eq!(era("4.7x-4.8x"), Era::Unknown);
        assert_eq!(era(""), Era::Unknown);
        assert_eq!(era("(very old, v3 or less)"), Era::Early);
    }

    #[test]
    fn versions_from_a_program() {
        let mut addd = b"AddD".to_vec();
        addd.extend(3u32.to_le_bytes());
        addd.extend(b"4.85\0");
        addd.extend(b"07\0\0");
        addd.resize(64, 0);
        let program = in_memory("GAME.EXE", test_program(&[(".text", b"x")], &addd));
        let found = from_program(&program).unwrap();
        assert_eq!(found.version, "4.85.07");
        assert_eq!(era(&found.version), Era::Dpm);

        let program = in_memory("GAME.EXE", test_program(&[(".cms_t", b"x")], b""));
        assert_eq!(from_program(&program).unwrap().version, "1-3");
        let program = in_memory("GAME.EXE", test_program(&[(".securom", b"x")], b""));
        assert_eq!(from_program(&program).unwrap().version, "7");
        let plain = in_memory("GAME.EXE", test_program(&[(".text", b"x")], b""));
        assert!(from_program(&plain).is_none());
        // An overlay that ends 2 bytes after the magic.
        let mut cut = vec![0u8; 16];
        cut.extend(b"AddD\x03\0");
        let program = in_memory("GAME.EXE", test_program(&[(".text", b"x")], &cut));
        assert!(from_program(&program).is_none());
    }

    #[test]
    fn files() {
        let files = vec!["CMS32_95.DLL".to_string(), "SETUP.EXE".to_string()];
        assert_eq!(from_files(&files).unwrap().kind, Kind::SecuRom);
        assert!(from_files(&["SETUP.EXE".to_string()]).is_none());
    }
}
