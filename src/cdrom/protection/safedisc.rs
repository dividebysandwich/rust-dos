//! SafeDisc: Macrovision's (C-Dilla's) disc protection of 1998 to 2005.
//! The emulator needs nothing of its own to run it: the protection checks
//! the disc through the drive, and an image that keeps the disc as it is
//! passes as the disc does. This module only recognizes the disc, so that
//! opening an image can say when the image can't pass the check, which the
//! protection then reports as a missing disc ("Cannot locate the CD-ROM",
//! "Please insert the original CD").
//!
//! A SafeDisc disc keeps the protection's files in its root directory:
//! 00000001.TMP on every version, and CLCD32.DLL, CLOKSPL.EXE and
//! DPLAYERX.DLL on the early ones.
//!
//! Mastering also writes a record into the primary volume descriptor:
//! binary data from the descriptor's byte 1139 on, the second half of its
//! application use field (bytes 883 to 1394), up to 256 bytes of it, the
//! rest zeros. SafeDisc 1's loader (Jane's F/A-18 Simulator's F18.EXE)
//! reads sector 16 through ASPI and refuses a disc without the record.
//! Every rip of a SafeDisc disc we have keeps it: 32 images of more than
//! 20 discs from 1998 to 2004, Redump's BINs and ISOs read from the disc.
//! An image that a burning tool builds from the disc's files gets a
//! descriptor of its own, with nothing there, or spaces, or the tool's
//! name at the start of the field ("ImgBurn v2.5.8.0"), and so does a copy
//! burned from it: no drive or emulator can make such an image pass.
//!
//! SafeDisc also reads the first track's pregap, before sector 0, where the
//! mastering of its later discs put data. On IGI 2: Covert Strike's first
//! disc (SafeDisc 2.80.010), 24 sectors from LBA -72 to -3 have their last
//! data byte set and valid EDCs. The protection reads LBA -73 to -3 with
//! READ CD MSF, one sector at a time, and with zeros there its loader
//! fails: the game crashes at start or asks for its disc (#4223). Disc
//! images leave that pregap out. redumper reads it and writes it as `<name>
//! (Track 0).bin`, which rust-dos reads beside a CUE sheet of the same name
//! (`CdImage`).
//!
//! What is known of the versions' discs
//! (`tests/devices/data/cd-pregap-rips.md`): those of 2.80.010, 2.90.040
//! (Devastation) and 4.50.000 (The Sims: Complete Collection) have data
//! there, and those of 1.40.004 (Nox) and 1.50.020 (Sanity: Aiken's
//! Artifact) are empty. No disc of a version between those has been read
//! (#5782), so the line at 2.80 is drawn by how games run from images
//! without the pregap: with 2.80.010, 2.90.040 and 3.20.024 (The Sims 2)
//! they end with a page fault when those sectors read as zeros, and start
//! when they fail, while Black & White (2.10.030) starts with zeros and
//! faults when they fail (#3323). A version between those of Black & White
//! and IGI 2 is taken for an earlier one (`Mark`, `win32::cd_pregap`).

use super::Pregap;
use crate::cdrom::DATA_SECTOR;

/// The text that SafeDisc's loader has before its version, in the program
/// file it protects (`Protection/Macrovision.cs`).
const SIGNATURE: &[u8; 18] = b"BoG_ *90.0&!!  Yy>";
/// Where the version is, from the signature's start: three numbers of 32
/// bits. SafeDisc 1's loader has them at the first place, SafeDisc 2's at
/// the second, with zeros before them.
const VERSION_AT: [usize; 2] = [20, 32];
/// The sections SafeDisc 2 and later add to the program
/// (`Protection/Macrovision.SafeDisc.cs`).
const SECTIONS: [&str; 2] = ["stxt774", "stxt371"];
/// The first version whose discs are taken to hold data in the first
/// track's pregap (see the module comment).
const PREGAP_DATA: (u32, u32, u32) = (2, 80, 0);

/// What a program file says of the SafeDisc that protects it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mark {
    Version(u32, u32, u32),
    /// SafeDisc's two sections without the signature. One program is known
    /// to be so, Need for Speed Underground 2's of 2004, and it starts as
    /// those of the later versions do. Every other program looked at that
    /// has the sections, of versions from 2.05.030 to 4.50.000, has the
    /// signature too.
    NoVersion,
}

impl Mark {
    /// The mark in `file`, a whole program file.
    pub fn of(file: &[u8]) -> Option<Mark> {
        let headers = rust_dos_pe::Headers::parse(file).ok()?;
        let number = |at: usize| {
            Some(u32::from_le_bytes(
                file.get(at..at + 4)?.try_into().unwrap(),
            ))
        };
        for at in memchr::memmem::find_iter(file, SIGNATURE) {
            for from in VERSION_AT.map(|skip| at + skip) {
                let read = (number(from), number(from + 4), number(from + 8));
                if let (Some(major @ 1..=9), Some(minor @ 0..=99), Some(build @ 0..=999)) = read {
                    return Some(Mark::Version(major, minor, build));
                }
            }
        }
        let marked = |name: &&str| headers.sections.iter().any(|s| s.name == *name);
        SECTIONS.iter().all(marked).then_some(Mark::NoVersion)
    }

    /// Whether the discs of this version are taken to hold data in the
    /// first track's pregap.
    pub fn has_pregap_data(self) -> bool {
        match self {
            Mark::Version(major, minor, build) => (major, minor, build) >= PREGAP_DATA,
            Mark::NoVersion => true,
        }
    }
}

impl std::fmt::Display for Mark {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        match self {
            Mark::Version(major, minor, build) => {
                write!(f, "SafeDisc {major}.{minor:02}.{build:03}")
            }
            Mark::NoVersion => f.write_str("a SafeDisc without a version, taken for a later one"),
        }
    }
}

/// Where the record starts in the primary volume descriptor.
const RECORD: usize = 1139;
/// Where the application use field ends, and the reserved bytes start.
const RESERVED: usize = 1395;

/// The files in its root directory that mark a SafeDisc disc.
pub const MARKER_FILES: [&str; 2] = ["00000001.TMP", "CLCD32.DLL"];

/// Whether `pvd`, the disc's primary volume descriptor, has the record
/// SafeDisc's mastering writes: bytes from 1139 on that aren't all zeros,
/// spaces or other printable ASCII text, which is what an authoring tool
/// writes there.
pub fn has_record(pvd: &[u8; DATA_SECTOR]) -> bool {
    pvd[RECORD..RESERVED]
        .iter()
        .any(|&b| b != 0 && !(0x20..0x7F).contains(&b))
}

/// What to tell the user about an image of a SafeDisc disc, named `shown`,
/// if the image can't pass the protection's check: `raw` says whether it
/// keeps whole 2352-byte sectors, `record` whether its primary volume
/// descriptor has SafeDisc's record (`has_record`), and `pregap` what it
/// keeps of the first track's pregap before sector 0, which SafeDisc 2.80
/// and later read. An image that has all three gets no note, though it
/// still fails if its dumper rebuilt the sectors the drive couldn't read,
/// or it was made from an ISO: telling those apart from a good rip takes a
/// read of every sector, which opening the image doesn't do.
///
/// redumper writes the pregap's file only when the drive read data there,
/// so a complete rip of a disc with nothing there has none, and the note
/// says so rather than send the user after a file that doesn't exist.
pub fn note(shown: &str, raw: bool, record: bool, pregap: &Pregap) -> Option<String> {
    let rebuilt = "its primary volume descriptor lacks the record SafeDisc's mastering \
                   writes, so the image was built from the disc's files, not read from the \
                   disc, and the protection refuses it as it would on a real PC";
    match (raw, record) {
        (true, true) => {
            let put = match pregap {
                Pregap::Kept => return None,
                Pregap::Lost(name) => {
                    return Some(format!(
                        "{shown} is a SafeDisc disc, and the record beside it says that the \
                         disc has data in the first track's pregap, the sectors before sector \
                         0, which isn't here. SafeDisc 2.80 and later read it. With \
                         cd_pregap=auto those sectors read as errors, with which some games \
                         start. If the game crashes at start or asks for its disc, put the \
                         `(Track 0).bin` of the dump next to the CUE sheet as `{name}`"
                    ));
                }
                Pregap::Beside(name) => format!(
                    "put the `(Track 0).bin` that redumper wrote beside its BIN and CUE \
                     next to the CUE sheet as `{}`",
                    name
                ),
                Pregap::Lacking => "mount redumper's BIN and CUE with the `(Track 0).bin` it \
                                    wrote beside them, as rust-dos reads that file only \
                                    beside a CUE sheet, and a CHD file can't keep it"
                    .to_string(),
            };
            Some(format!(
                "{} is a SafeDisc disc, and the image doesn't keep the first track's \
                 pregap, the sectors before sector 0. SafeDisc 2.80 and later read data \
                 mastered there. With cd_pregap=auto, rust-dos chooses by the version in \
                 the game's program what those sectors read as, on the built-in Windows. If \
                 the game crashes at start or asks for its disc all the same, or runs on a \
                 Windows image, {}. redumper writes that file only when the drive read data \
                 there, and its split writes it again from the .scram file of a rip that \
                 read it; disc-archiver keeps it in its archival folder",
                shown, put
            ))
        }
        (true, false) => Some(format!(
            "{} is a SafeDisc disc, but {}. A rip of the original disc, as redumper's \
             BIN and CUE, keeps the record",
            shown, rebuilt
        )),
        (false, true) => Some(format!(
            "{} is a SafeDisc disc, but the image doesn't keep whole 2352-byte sectors, so \
             it can't hold the sectors a drive fails to read, and the protection's check \
             fails as with a copy on a real PC. A rip of whole sectors, as redumper's BIN \
             and CUE, keeps them",
            shown
        )),
        (false, false) => Some(format!(
            "{} is a SafeDisc disc, but {}. It also doesn't keep whole 2352-byte sectors, \
             so it can't hold the sectors a drive fails to read. A rip of the original \
             disc, as redumper's BIN and CUE, keeps both",
            shown, rebuilt
        )),
    }
}

/// A primary volume descriptor whose application use field holds `field`
/// from its start (byte 883), zeros after it.
#[cfg(test)]
pub(crate) fn pvd_with(field: &[u8]) -> [u8; DATA_SECTOR] {
    let mut pvd = [0u8; DATA_SECTOR];
    pvd[0] = 1;
    pvd[1..6].copy_from_slice(b"CD001");
    pvd[6] = 1;
    pvd[883..883 + field.len()].copy_from_slice(field);
    pvd
}

/// A primary volume descriptor with a SafeDisc record like a pressed
/// disc's: 128 bytes of binary data from byte 1139.
#[cfg(test)]
pub(crate) fn mastered_pvd() -> [u8; DATA_SECTOR] {
    let mut field = vec![0u8; RECORD - 883];
    field.extend((0..128u32).map(|i| (i.wrapping_mul(0x9D) ^ 0xA8) as u8));
    pvd_with(&field)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A program of SafeDisc `version`, its numbers `skip` bytes after
    /// the signature, and with SafeDisc 2's sections if `sections`.
    fn protected(version: Option<([u32; 3], usize)>, sections: bool) -> Vec<u8> {
        let mut loader = vec![0u8; 16];
        if let Some((numbers, skip)) = version {
            loader.extend(SIGNATURE);
            loader.resize(16 + skip, 0);
            loader.extend(numbers.iter().flat_map(|n| n.to_le_bytes()));
        }
        loader.resize(128, 0);
        let mut all: Vec<(&str, &[u8])> = vec![(".text", b"x"), (".data", &loader)];
        if sections {
            all.extend([("stxt774", &b"x"[..]), ("stxt371", &b"x"[..])]);
        }
        crate::cdrom::protection::pe::test_program(&all, b"")
    }

    #[test]
    fn a_program_s_version_tells_of_the_pregap() {
        // Versions of games, and whether their discs are taken to hold data.
        let versions = [
            ([1, 50, 20], 20, false, "SafeDisc 1.50.020"),
            ([2, 10, 30], 32, false, "SafeDisc 2.10.030"),
            ([2, 51, 21], 32, false, "SafeDisc 2.51.021"),
            ([2, 80, 10], 32, true, "SafeDisc 2.80.010"),
            ([2, 90, 40], 32, true, "SafeDisc 2.90.040"),
            ([3, 20, 24], 32, true, "SafeDisc 3.20.024"),
        ];
        for (numbers, skip, data, name) in versions {
            let mark = Mark::of(&protected(Some((numbers, skip)), skip == 32)).unwrap();
            assert_eq!(mark, Mark::Version(numbers[0], numbers[1], numbers[2]));
            assert_eq!(
                (mark.has_pregap_data(), mark.to_string().as_str()),
                (data, name)
            );
        }
        // Its two sections without a version are taken for a later one's.
        let mark = Mark::of(&protected(None, true)).unwrap();
        assert!(mark == Mark::NoVersion && mark.has_pregap_data());
        assert_eq!(Mark::of(&protected(None, false)), None);
        // The signature with no version after it, and a file that ends
        // there.
        assert_eq!(Mark::of(&protected(Some(([0; 3], 32)), false)), None);
        let mut cut = protected(None, false);
        cut.extend(SIGNATURE);
        assert_eq!(Mark::of(&cut), None);
        assert_eq!(Mark::of(SIGNATURE), None, "not a program");
    }

    #[test]
    fn a_mastered_disc_has_the_record() {
        assert!(has_record(&mastered_pvd()));
    }

    #[test]
    fn a_rebuilt_image_has_none() {
        // Nothing in the field, an authoring tool's name at its start, and
        // a field of spaces.
        assert!(!has_record(&pvd_with(&[])));
        assert!(!has_record(&pvd_with(b"ImgBurn v2.5.8.0")));
        assert!(!has_record(&pvd_with(&[b' '; RESERVED - 883])));
    }

    #[test]
    fn only_an_image_that_can_pass_has_no_note() {
        assert_eq!(note("d.bin", true, true, &Pregap::Kept), None);
        let rebuilt = note("d.bin", true, false, &Pregap::Kept).unwrap();
        assert!(
            rebuilt.contains("built from the disc's files"),
            "{}",
            rebuilt
        );
        let iso = note("d.iso", false, true, &Pregap::Kept).unwrap();
        assert!(
            iso.contains("2352-byte") && !iso.contains("built from"),
            "{}",
            iso
        );
        let both = note("d.iso", false, false, &Pregap::Kept).unwrap();
        assert!(
            both.contains("built from") && both.contains("2352-byte"),
            "{}",
            both
        );
    }

    /// An image of whole sectors with the record, but without the first
    /// track's pregap, as disc images leave it out: SafeDisc 2.80 reads
    /// data there (IGI 2, #4223), so the note names the Track 0 file
    /// under the name rust-dos reads it by, which redumper's needn't have.
    #[test]
    fn an_image_without_the_pregap_is_noted() {
        let beside = Pregap::Beside("d (Track 0).bin".into());
        let note = note("d.cue", true, true, &beside).unwrap();
        assert!(
            note.contains("pregap") && note.contains("as `d (Track 0).bin`"),
            "{}",
            note
        );
        // redumper writes the file only for a pregap with data in it.
        assert!(note.contains("only when the drive read data"), "{}", note);
    }

    /// Where the record says that the disc has data there, the note says so
    /// and nothing of the program.
    #[test]
    fn an_image_that_lost_the_recorded_data_is_noted() {
        let lost = Pregap::Lost("d (Track 0).bin".into());
        let note = note("d.cue", true, true, &lost).unwrap();
        assert!(note.contains("the record") && note.contains("as `d (Track 0).bin`"), "{note}");
        assert!(!note.contains("version"), "{note}");
    }

    /// A CHD file, or a descriptor beside which rust-dos reads no Track 0
    /// file, is told to mount the BIN and CUE instead.
    #[test]
    fn an_image_that_cannot_take_the_pregap_is_told_to_mount_the_cue() {
        let note = note("d.chd", true, true, &Pregap::Lacking).unwrap();
        assert!(
            note.contains("mount redumper's BIN and CUE") && note.contains("only beside a CUE"),
            "{}",
            note
        );
    }
}
