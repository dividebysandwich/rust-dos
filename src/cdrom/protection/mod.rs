//! Disc copy protections: recognizing the protection a disc carries, and
//! its version, when an image of it is opened, so that the log can say
//! what the image lacks for the protection's check to pass, and how to
//! make one that keeps it. The emulator needs nothing of its own to run a
//! protection: it checks the image as it would check the disc in a real
//! drive. What a program reads depends on nothing here but the version of
//! its SafeDisc, which tells whether a pregap that the image lacks held
//! data (`safedisc::Mark`).
//!
//! The marks come from what the disc carries: files on it, its primary
//! volume descriptor, and the sections, overlay and version text of the
//! program its AUTORUN.INF starts and those in its root and one folder
//! down. Most follow BinaryObjectScanner by Matt Nadareski (MIT,
//! https://github.com/SabreTools/BinaryObjectScanner), whose notice is in
//! THIRD-PARTY-NOTICES; each module names the file its rules come from.
//! They are the public marks that identify a protection, and nothing of
//! what its checks test.
//!
//! A protection rust-dos hasn't been shown to pass (`others`, and
//! ProtectDiSC) is always noted, with what the image lacks if it lacks
//! anything. For the rest, a note says only what an image lacks, and an
//! image with everything a protection's row in `docs/copy-protection.md`
//! asks for gets no note, though it can still fail: whether a dump kept
//! the sectors a drive couldn't read, for one, takes a read of every
//! sector to tell.

pub mod copylok;
mod others;
pub mod pe;
mod protectcd;
pub mod safedisc;
mod securom;

use super::DATA_SECTOR;
use pe::Program;

/// A protection whose marks a disc carries.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    SafeDisc,
    CopyLok,
    SecuRom,
    /// VOB ProtectCD before version 6.
    ProtectCd,
    /// ProtectDiSC, as ProtectCD is called from version 6.
    ProtectDisc,
    LaserLok,
    StarForce,
    Tages,
    CdCops,
    DiscGuard,
    CdLock,
    SafeLock,
    RingProtech,
    CdProtector,
}

impl Kind {
    pub fn name(self) -> &'static str {
        match self {
            Kind::SafeDisc => "SafeDisc",
            Kind::CopyLok => "CopyLok",
            Kind::SecuRom => "SecuROM",
            Kind::ProtectCd => "VOB ProtectCD",
            Kind::ProtectDisc => "ProtectDiSC",
            Kind::LaserLok => "LaserLok",
            Kind::StarForce => "StarForce",
            Kind::Tages => "TAGES",
            Kind::CdCops => "CD-Cops",
            Kind::DiscGuard => "DiscGuard",
            Kind::CdLock => "CD-Lock",
            Kind::SafeLock => "SafeLock",
            Kind::RingProtech => "Ring PROTECH",
            Kind::CdProtector => "CD-Protector",
        }
    }
}

/// A protection found on a disc: its version, as far as the marks tell
/// it, and where the marks were.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Found {
    pub kind: Kind,
    /// Empty where the marks don't name one.
    pub version: String,
    pub how: String,
}

impl Found {
    fn new(kind: Kind, version: &str, how: String) -> Self {
        Found {
            kind,
            version: version.to_string(),
            how,
        }
    }
}

/// A primary volume descriptor, with the fields the marks are in.
pub struct Pvd(pub [u8; DATA_SECTOR]);

impl Pvd {
    fn volume_space_size(&self) -> u32 {
        u32::from_le_bytes(self.0[80..84].try_into().unwrap())
    }

    fn data_preparer(&self) -> &[u8] {
        &self.0[446..574]
    }

    fn copyright_file(&self) -> &[u8] {
        &self.0[702..739]
    }

    /// Bytes 883 to 1394.
    fn application_use(&self) -> &[u8] {
        &self.0[883..1395]
    }

    /// The 653 bytes after the application use field.
    fn reserved(&self) -> &[u8] {
        &self.0[1395..]
    }

    /// Whether the application use field holds something an authoring
    /// tool doesn't write there (`FileType/ISO9660.cs`,
    /// `NoteworthyApplicationUse`).
    fn noteworthy_application_use(&self) -> bool {
        let app = self.application_use();
        if app.iter().all(|&b| b == 0) {
            return false;
        }
        let text_at = |at: usize| {
            let text = &app[at..];
            &text[..text.iter().position(|&b| b == 0).unwrap_or(text.len())]
        };
        let first = text_at(0);
        if !first.is_empty()
            && (first.starts_with(b"ImgBurn")
                || first.starts_with(b"ULTRAISO")
                || first.starts_with(b"Rimage")
                || first.iter().all(|&b| b == b' '))
        {
            return false;
        }
        text_at(1) != b"FS" && text_at(141) != b"CD-XA001"
    }

    /// Whether the reserved bytes hold anything (`FileType/ISO9660.cs`,
    /// `NoteworthyReserved653Bytes`).
    fn noteworthy_reserved(&self) -> bool {
        self.reserved().iter().any(|&b| b != 0)
    }
}

/// Whether `bytes` look like binary data: no run of three zeros, and no
/// text of more than 7 letters, digits and punctuation in any run of 7 or
/// more printable characters (`FileType/ISO9660.cs`, `IsPureData`).
fn is_pure_data(bytes: &[u8]) -> bool {
    if bytes.windows(3).any(|w| w == [0, 0, 0]) {
        return false;
    }
    pe::strings(bytes, 7).iter().all(|run| {
        let letters = run
            .bytes()
            .filter(|b| {
                b.is_ascii_alphanumeric() || (b' '..=b'\'').contains(b) || b",.".contains(b)
            })
            .count();
        letters <= 7
    })
}

/// Whether `files`, the disc's paths ("SETUP.EXE", "SYS\\DEVX.SYS"; a
/// directory ends with "\\"), have a file `name` or one whose path ends
/// with it after a "\\", in any case.
fn has_file(files: &[String], name: &str) -> bool {
    files.iter().any(|f| {
        !f.ends_with('\\')
            && f.len() >= name.len()
            && f.is_char_boundary(f.len() - name.len())
            && f[f.len() - name.len()..].eq_ignore_ascii_case(name)
            && (f.len() == name.len() || f.as_bytes()[f.len() - name.len() - 1] == b'\\')
    })
}

/// What an image keeps of the disc.
pub struct Image {
    /// The image as the log names it.
    pub shown: String,
    /// It keeps whole 2352-byte sectors of the data track.
    pub raw: bool,
    pub tracks: usize,
    /// It keeps the subchannel, itself or in a file beside it.
    pub subchannel: bool,
    /// It keeps DPM data.
    pub dpm: bool,
    /// What it keeps of the first track's pregap before sector 0.
    pub pregap: Pregap,
    /// It is a CHD file.
    pub chd: bool,
}

/// What an image keeps of the first track's pregap before sector 0, which
/// SafeDisc 2.80 and later read (`safedisc`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Pregap {
    /// Sectors of it, in the image or in a Track 0 file beside its CUE
    /// sheet.
    Kept,
    /// None, and rust-dos reads them from a file of this name beside the
    /// image's CUE sheet: `<stem> (Track 0).bin`.
    Beside(String),
    /// Not all, and the record beside the CUE sheet
    /// (`super::pregap_record`) says that the disc has data there. The data
    /// would be in the file of this name.
    Lost(String),
    /// None, and nothing beside the image adds them: rust-dos reads a
    /// Track 0 file only beside a CUE sheet, and a CHD file keeps none.
    Lacking,
}

/// What the disc carries.
pub struct Disc<'a> {
    pub pvd: Pvd,
    /// Its paths, as `has_file` takes them.
    pub files: Vec<String>,
    /// The programs whose marks are looked for.
    pub programs: Vec<Program<'a>>,
}

/// The protections `disc` carries, one entry for each, in the order of
/// `Kind`, and the notes they have for `image`.
pub fn notes(image: &Image, disc: &Disc) -> Vec<String> {
    notes_with_cue(image, disc, None)
}

/// At mount time the CUE path lets a note name companion files.
pub(super) fn notes_with_cue(
    image: &Image,
    disc: &Disc,
    cue: Option<&std::path::Path>,
) -> Vec<String> {
    found(disc)
        .iter()
        .flat_map(|f| note(image, disc, f, cue))
        .collect()
}

/// The protections `disc` carries, one for each kind, in the order of
/// `Kind`. Where several marks name one, the version is the first that
/// tells the most (for SecuROM, which checks it makes), and `how` names
/// up to three of the places.
pub fn found(disc: &Disc) -> Vec<Found> {
    let mut all: Vec<Found> = Vec::new();
    if safedisc::MARKER_FILES
        .iter()
        .any(|name| has_file(&disc.files, name))
    {
        let how = safedisc::MARKER_FILES
            .iter()
            .find(|name| has_file(&disc.files, name))
            .map(|name| format!("{} on the disc", name))
            .unwrap_or_default();
        all.push(Found::new(Kind::SafeDisc, "", how));
    }
    if let Some(variant) = copylok::variant(&disc.pvd.0) {
        all.push(Found::new(
            Kind::CopyLok,
            variant.describe(),
            "its primary volume descriptor".into(),
        ));
    }
    for program in &disc.programs {
        all.extend(securom::from_program(program));
        all.extend(protectcd::from_program(program));
        all.extend(others::from_program(program));
    }
    if let Some(version) = securom::from_pvd(&disc.pvd) {
        all.push(Found::new(
            Kind::SecuRom,
            version,
            "its primary volume descriptor".into(),
        ));
    }
    all.extend(securom::from_files(&disc.files));
    all.extend(protectcd::from_pvd(&disc.pvd));
    all.extend(protectcd::from_files(&disc.files));
    all.extend(others::from_pvd(&disc.pvd));
    all.extend(others::from_files(&disc.files));

    let mut kinds: Vec<Kind> = Vec::new();
    for f in &all {
        if !kinds.contains(&f.kind) {
            kinds.push(f.kind);
        }
    }
    kinds.sort_by_key(|k| *k as u8);
    kinds
        .into_iter()
        .map(|kind| {
            let of: Vec<&Found> = all.iter().filter(|f| f.kind == kind).collect();
            let telling = |f: &&&Found| match kind {
                Kind::SecuRom => securom::era(&f.version) != securom::Era::Unknown,
                _ => !f.version.is_empty(),
            };
            let version = of
                .iter()
                .find(telling)
                .or_else(|| of.iter().find(|f| !f.version.is_empty()))
                .map(|f| f.version.clone())
                .unwrap_or_default();
            let mut hows: Vec<&str> = Vec::new();
            for f in &of {
                if !hows.contains(&f.how.as_str()) && hows.len() < 3 {
                    hows.push(&f.how);
                }
            }
            Found {
                kind,
                version,
                how: hows.join(", "),
            }
        })
        .collect()
}

/// The notes for protection `found` on an image that lacks something its
/// check reads, each a line of the log.
fn note(image: &Image, disc: &Disc, found: &Found, cue: Option<&std::path::Path>) -> Vec<String> {
    let shown = &image.shown;
    let named = if found.version.is_empty() {
        found.kind.name().to_string()
    } else {
        format!("{} {}", found.kind.name(), found.version)
    };
    match found.kind {
        Kind::SafeDisc => {
            let record = safedisc::has_record(&disc.pvd.0);
            safedisc::note(shown, image.raw, record, &image.pregap)
                .into_iter()
                .collect()
        }
        Kind::CopyLok => copylok::variant(&disc.pvd.0)
            .map(|v| copylok::note(shown, image.raw, v))
            .into_iter()
            .collect(),
        // No game has been shown to need the subchannel, so its note says
        // only that some versions check it (see `securom`'s comment).
        Kind::SecuRom => {
            let mut said = Vec::new();
            if !image.subchannel {
                said.push(format!(
                    "{} is a {} disc ({}), and the image has no subchannel data. Some \
                     SecuROM versions check the subchannel; if the game asks for its disc, {}",
                    shown,
                    named,
                    found.how,
                    if image.chd {
                        "mount the BIN and CUE the CHD file was made from, with the .sub \
                         or .subcode file that disc-archiver or redumper wrote beside the \
                         CUE sheet, as rust-dos reads no subchannel from a CHD file"
                    } else {
                        "rip it again keeping the .sub or .subcode file that disc-archiver \
                         or redumper writes beside the CUE sheet or the .mds"
                    }
                ));
            }
            let dpm = match securom::era(&found.version) {
                securom::Era::Early => None,
                securom::Era::Dpm => {
                    Some("the DPM data, which SecuROM 4.8 and later time reads against")
                }
                securom::Era::Unknown => Some(
                    "the DPM data, which SecuROM checks if it is 4.8 or later, and the \
                     marks don't tell whether it is",
                ),
            };
            if let Some(lacks) = dpm.filter(|_| !image.dpm) {
                let beside = |ext| cue.and_then(|p| super::image::cue_companion(p, ext));
                let keep = "Keep the original .sub or .subcode file beside the .mds, if present";
                let advice = if let Some(file) = beside("mds") {
                    format!(
                        "Try mounting {file} instead of the CUE sheet. The .mds may contain \
                         the DPM data. {keep}"
                    )
                } else if let Some(file) = beside("dpm.json") {
                    format!(
                        "rust-dos found {file} beside the CUE sheet but cannot read DPM data \
                         from it directly. Use disc-archiver to convert the existing rip with \
                         those measurements to MDS and mount the .mds. {keep}"
                    )
                } else {
                    "To keep it, dump the disc with disc-archiver on Windows, which measures \
                     the DPM data by itself on a SecuROM 4.8 disc and writes it into its .mds, \
                     and mount the .mds"
                        .to_string()
                };
                said.push(format!(
                    "{} is a {} disc ({}), and the image lacks {}. {}",
                    shown, named, found.how, lacks, advice
                ));
            }
            said
        }
        Kind::ProtectCd => {
            let mut lacks = Vec::new();
            if image.tracks < 2 {
                lacks.push(
                    "the tracks after the first: ProtectCD reads the disc's last data track, \
                     after its audio tracks",
                );
            }
            if !image.subchannel {
                lacks.push("the subchannel, which the check has needed in rust-dos");
            }
            if lacks.is_empty() {
                return Vec::new();
            }
            vec![format!(
                "{} is a {} disc ({}), and the image lacks {}. A dump of every track, as \
                 disc-archiver's or redumper's BIN and CUE, with the .sub or .subcode file \
                 beside the CUE sheet, keeps them",
                shown,
                named,
                found.how,
                lacks.join(", and ")
            )]
        }
        _ => {
            let mut lacks = Vec::new();
            if !image.raw {
                lacks.push("whole 2352-byte sectors");
            }
            if !image.subchannel {
                lacks.push("the subchannel");
            }
            if !image.dpm {
                lacks.push("DPM data");
            }
            let lacking = if lacks.is_empty() {
                String::new()
            } else {
                format!(", and the image lacks {}", lacks.join(", "))
            };
            vec![format!(
                "{} carries the marks of {} ({}). rust-dos hasn't been shown to pass its \
                 check{}. Make the most complete image: dump the disc with disc-archiver on \
                 Windows with --dpm always, and mount its .mds with the .sub beside it",
                shown, named, found.how, lacking
            )]
        }
    }
}

/// A primary volume descriptor with nothing in its application use field
/// and reserved bytes, and a volume of 1000 sectors.
#[cfg(test)]
pub(crate) fn test_pvd() -> [u8; DATA_SECTOR] {
    let mut pvd = [0u8; DATA_SECTOR];
    pvd[0] = 1;
    pvd[1..6].copy_from_slice(b"CD001");
    pvd[6] = 1;
    pvd[80..84].copy_from_slice(&1000u32.to_le_bytes());
    pvd[84..88].copy_from_slice(&1000u32.to_be_bytes());
    pvd
}

/// A primary volume descriptor with an early SecuROM mark, for the
/// image's tests.
#[cfg(test)]
pub(crate) fn test_early_securom_pvd() -> [u8; DATA_SECTOR] {
    securom::early_pvd(0)
}

/// A primary volume descriptor with SecuROM 4.8's mark, for the image's
/// tests.
#[cfg(test)]
pub(crate) fn test_late_securom_pvd() -> [u8; DATA_SECTOR] {
    securom::late_pvd()
}

#[cfg(test)]
mod tests {
    use super::*;
    use pe::{in_memory, test_program};

    fn image(raw: bool, tracks: usize, subchannel: bool, dpm: bool) -> Image {
        Image {
            shown: "disc.cue".into(),
            raw,
            tracks,
            subchannel,
            dpm,
            pregap: Pregap::Kept,
            chd: false,
        }
    }

    fn disc(pvd: [u8; DATA_SECTOR], files: &[&str]) -> Disc<'static> {
        Disc {
            pvd: Pvd(pvd),
            files: files.iter().map(|s| s.to_string()).collect(),
            programs: Vec::new(),
        }
    }

    fn joined(image: &Image, disc: &Disc) -> String {
        notes(image, disc).join("\n")
    }

    #[test]
    fn pure_data() {
        assert!(is_pure_data(&securom::pure(64, 1)));
        assert!(!is_pure_data(&[1, 0, 0, 0, 2]));
        assert!(!is_pure_data(b"\x81MASTERED WITH SOME TOOL\x81"));
    }

    #[test]
    fn files_by_name_and_path() {
        let files: Vec<String> = ["SYS\\", "SYS\\DEVX.SYS", "SETUP.EXE"]
            .map(String::from)
            .to_vec();
        assert!(has_file(&files, "Sys\\Devx.sys"));
        assert!(has_file(&files, "devx.sys"));
        assert!(!has_file(&files, "X.SYS"));
        assert!(!has_file(&files, "SYS"));
    }

    #[test]
    fn a_plain_disc_has_no_note() {
        let plain = disc(
            test_pvd(),
            &["SETUP.EXE", "README.TXT", "DATA\\", "DATA\\LEVEL1.DAT"],
        );
        assert!(found(&plain).is_empty());
        assert_eq!(joined(&image(false, 1, false, false), &plain), "");
    }

    #[test]
    fn securom_early_without_subchannel() {
        let exe = test_program(&[(".text", b"x"), (".cms_t", b"x")], b"");
        let d = Disc {
            programs: vec![in_memory("WOW.EXE", exe)],
            ..disc(test_pvd(), &["CMS32_95.DLL", "CMS16.DLL"])
        };
        let note = joined(&image(true, 5, false, false), &d);
        assert!(
            note.contains("SecuROM 1-3") && note.contains("has no subchannel data"),
            "{}",
            note
        );
        // No claim that this version checks it, and none about DPM below
        // 4.8.
        assert!(
            note.contains("Some SecuROM versions") && note.contains("rip it again"),
            "{}",
            note
        );
        assert!(!note.contains("lacks") && !note.contains("DPM"), "{}", note);
        // With the subchannel, nothing.
        assert_eq!(joined(&image(true, 5, true, false), &d), "");
        // The CMS DLLs alone, as The War of the Worlds' disc has them, are
        // the same versions.
        let d = disc(test_pvd(), &["CMS16.DLL", "CMS32_95.DLL"]);
        assert_eq!(found(&d)[0].version, "1-3");
        assert_eq!(joined(&image(true, 5, true, false), &d), "");
        // SINTF files leave the era open.
        let d = disc(test_pvd(), &["SINTF32.DLL"]);
        assert!(joined(&image(true, 1, true, false), &d).contains("if it is 4.8"));
        let d = disc(securom::early_pvd(0), &["SETUP.EXE"]);
        assert_eq!(joined(&image(true, 1, true, false), &d), "");
    }

    #[test]
    fn securom_without_subchannel_in_a_chd() {
        let d = disc(securom::early_pvd(0), &["SETUP.EXE"]);
        let mut chd = image(true, 1, false, false);
        chd.chd = true;
        let note = joined(&chd, &d);
        assert!(
            note.contains("SecuROM 3.x-4.6x") && note.contains("from a CHD file"),
            "{}",
            note
        );
    }

    #[test]
    fn securom_late_without_dpm() {
        let d = disc(securom::late_pvd(), &["SETUP.EXE"]);
        let note = joined(&image(true, 1, true, false), &d);
        assert!(
            note.contains("SecuROM 4.8x+") && note.contains("lacks the DPM data,"),
            "{}",
            note
        );
        assert!(
            note.contains("measures the DPM data by itself") && !note.contains("subchannel"),
            "{}",
            note
        );
        // Without either, both notes, each a line of its own.
        let both = notes(&image(true, 1, false, false), &d);
        assert_eq!(both.len(), 2, "{:?}", both);
        assert!(both[0].contains("has no subchannel data"), "{:?}", both);
        assert!(both[1].contains("lacks the DPM data"), "{:?}", both);
        assert!(both.iter().all(|n| !n.contains('\n')), "{:?}", both);
        // An .mds with the DPM data and no subchannel gets only the
        // subchannel's line; with both, nothing.
        let note = joined(&image(true, 1, false, true), &d);
        assert!(
            note.contains("has no subchannel data") && !note.contains("DPM"),
            "{}",
            note
        );
        assert_eq!(joined(&image(true, 1, true, true), &d), "");
    }

    #[test]
    fn securom_of_either_era() {
        let d = disc(securom::early_pvd(3), &[]);
        let note = joined(&image(true, 1, true, false), &d);
        assert!(
            note.contains("4.7x-4.8x") && note.contains("if it is 4.8 or later"),
            "{}",
            note
        );
        assert_eq!(joined(&image(true, 1, true, true), &d), "");
    }

    #[test]
    fn protectcd_in_an_iso_or_a_single_track() {
        let d = disc(test_pvd(), &["VOB-PCD.KEY", "SETUP.EXE"]);
        let note = joined(&image(false, 1, false, false), &d);
        assert!(
            note.contains("VOB ProtectCD") && note.contains("tracks after the first"),
            "{}",
            note
        );
        assert!(note.contains("the subchannel"), "{}", note);
        let note = joined(&image(true, 1, true, false), &d);
        assert!(
            note.contains("tracks after the first") && !note.contains("subchannel,"),
            "{}",
            note
        );
        assert_eq!(joined(&image(true, 3, true, false), &d), "");
    }

    #[test]
    fn protections_rust_dos_has_not_run() {
        let d = disc(test_pvd(), &["PROTECT.X86", "PROTECT.DLL", "PROTECT.EXE"]);
        let note = joined(&image(false, 1, false, false), &d);
        assert!(
            note.contains("StarForce") && note.contains("hasn't been shown to pass"),
            "{}",
            note
        );
        assert!(
            note.contains("--dpm always") && note.contains("whole 2352-byte sectors"),
            "{}",
            note
        );
        // The most complete image is still told the protection is one
        // rust-dos hasn't passed, and lacks nothing.
        let note = joined(&image(true, 1, true, true), &d);
        assert!(
            note.contains("hasn't been shown") && !note.contains("lacks"),
            "{}",
            note
        );
        for files in [
            &["LASERLOK\\", "LASERLOK\\LASERLOK.IN"][..],
            &["GAME.KWN"],
            &["CDCOPS.DLL"],
        ] {
            let note = joined(&image(true, 1, true, true), &disc(test_pvd(), files));
            assert!(note.contains("hasn't been shown"), "{:?}: {}", files, note);
        }
    }

    #[test]
    fn safedisc_and_copylok_marks_are_not_others() {
        let d = disc(safedisc::mastered_pvd(), &["00000001.TMP"]);
        let kinds: Vec<Kind> = found(&d).iter().map(|f| f.kind).collect();
        assert_eq!(kinds, [Kind::SafeDisc]);
        let d = disc(copylok::marked_pvd(&copylok::early_mark()), &[]);
        let kinds: Vec<Kind> = found(&d).iter().map(|f| f.kind).collect();
        assert_eq!(kinds, [Kind::CopyLok]);
    }

    #[test]
    fn safedisc_and_copylok_notes() {
        let d = disc(safedisc::pvd_with(b"ImgBurn v2.5.8.0"), &["00000001.TMP"]);
        let note = joined(&image(true, 1, false, false), &d);
        assert!(
            note.contains("SafeDisc") && note.contains("built from"),
            "{}",
            note
        );
        let d = disc(copylok::marked_pvd(&copylok::early_mark()), &[]);
        let note = joined(&image(false, 1, false, false), &d);
        assert!(
            note.contains("CopyLok") && note.contains("2352-byte"),
            "{}",
            note
        );
    }
}
