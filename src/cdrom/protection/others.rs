//! Disc protections that rust-dos hasn't been shown to pass: LaserLok,
//! StarForce, TAGES, CD-Cops and others whose marks a disc carries. Each
//! rule here follows BinaryObjectScanner (MIT), in the file of its
//! `Protection` folder named beside it.

use super::pe::{self, Program};
use super::{Found, Kind, Pvd, has_file};

/// The files that mark a disc, each alone. `LaserLok.cs`, `Tages.cs`,
/// `CDDVDCops.cs`, `DiscGuard.cs` (its `CheckFilePath`), `CDLock.cs`,
/// `SafeLock.cs`, `RingPROTECH.cs` and `CDProtector.cs`.
const FILES: &[(Kind, &str)] = &[
    (Kind::LaserLok, "NOMOUSE.SP"),
    (Kind::LaserLok, "NOMOUSE.COM"),
    (Kind::LaserLok, "l16dll.dll"),
    (Kind::LaserLok, "laserlok.in"),
    (Kind::LaserLok, "laserlok.o10"),
    (Kind::LaserLok, "laserlok.o11"),
    (Kind::LaserLok, "laserlok.o12"),
    (Kind::LaserLok, "laserlok.out"),
    (Kind::Tages, "ithsgt.sys"),
    (Kind::Tages, "lilsgt.sys"),
    (Kind::Tages, "atksgt.sys"),
    (Kind::Tages, "lirsgt.sys"),
    (Kind::Tages, "GameModule.elb"),
    (Kind::Tages, "InstallModule.elb"),
    (Kind::Tages, "GAME.KWN"),
    (Kind::CdCops, "CDCOPS.DLL"),
    (Kind::CdCops, "cdcode.key"),
    (Kind::DiscGuard, "IOSLINK.VXD"),
    (Kind::DiscGuard, "IOSLINK.SYS"),
    (Kind::CdLock, "CONFIG.AFP"),
    (Kind::SafeLock, "SafeLock.DAT"),
    (Kind::SafeLock, "SafeLock.001"),
    (Kind::SafeLock, "SafeLock.002"),
    (Kind::SafeLock, "SafeLock.128"),
    (Kind::SafeLock, "SafeLock.256"),
    (Kind::RingProtech, "protect.pro"),
    (Kind::CdProtector, "_cdp16.dat"),
    (Kind::CdProtector, "_cdp16.dll"),
    (Kind::CdProtector, "_cdp32.dat"),
    (Kind::CdProtector, "_cdp32.dll"),
];

/// The sets of files that mark a disc only together. `StarForce.cs`,
/// `Tages.cs` and `DiscGuard.cs` (their `CheckDirectoryPath`).
const FILE_SETS: &[(Kind, &[&str])] = &[
    (
        Kind::StarForce,
        &["protect.x86", "protect.dll", "protect.exe"],
    ),
    (
        Kind::Tages,
        &[
            "Sys\\Devx.sys",
            "Sys\\VtPr.sys",
            "Wave.aif",
            "Wave.alf",
            "Wave.apt",
            "Wave.axt",
        ],
    ),
    (
        Kind::Tages,
        &[
            "9x\\Tamlx.alf",
            "9x\\Tamlx.apt",
            "NT\\enodpl.sys",
            "NT\\litdpl.sys",
        ],
    ),
    (
        Kind::Tages,
        &["enodpl.sys", "ENODPL.VXD", "tandpl.sys", "TANDPL.VXD"],
    ),
    (
        Kind::Tages,
        &[
            "9x\\hwpsgt.vxd",
            "9x\\lemsgt.vxd",
            "NT\\hwpsgt.sys",
            "NT\\lemsgt.sys",
        ],
    ),
    (Kind::DiscGuard, &["TTR1.DLL", "TTR2.DLL"]),
    (Kind::DiscGuard, &["T111.DLL", "T222.DLL"]),
];

/// The marks among the disc's `files`, one for each protection.
pub fn from_files(files: &[String]) -> Vec<Found> {
    let mut found: Vec<Found> = Vec::new();
    let mut add = |kind: Kind, how: String| {
        if !found.iter().any(|f| f.kind == kind) {
            found.push(Found::new(kind, "", how));
        }
    };
    // `LaserLok.cs`: a LASERLOK directory.
    if files.iter().any(|f| {
        f.split('\\')
            .rev()
            .skip(1)
            .any(|dir| dir.eq_ignore_ascii_case("LASERLOK"))
            || f.eq_ignore_ascii_case("LASERLOK\\")
    }) {
        add(
            Kind::LaserLok,
            "a LASERLOK directory on the disc".to_string(),
        );
    }
    for (kind, name) in FILES {
        if has_file(files, name) {
            add(*kind, format!("{} on the disc", name));
        }
    }
    for (kind, set) in FILE_SETS {
        if set.iter().all(|name| has_file(files, name)) {
            add(*kind, format!("{} on the disc", set.join(", ")));
        }
    }
    // `CDDVDCops.cs`: files whose names end so, in capitals.
    if let Some(f) = files
        .iter()
        .find(|f| f.ends_with(".W_X") || f.ends_with(".QZ_"))
    {
        add(Kind::CdCops, format!("{} on the disc", f));
    }
    found
}

/// The marks in the primary volume descriptor. `LaserLok.cs`,
/// `StarForce.cs` and `Tages.cs` (their `CheckDiskImage`).
pub fn from_pvd(pvd: &Pvd) -> Vec<Found> {
    let how = || "its primary volume descriptor".to_string();
    let mut found = Vec::new();
    let app = pvd.application_use();
    let reserved = pvd.reserved();
    // LaserLok: text at the first byte of the reserved bytes that isn't 0.
    if !pvd.noteworthy_application_use() && pvd.noteworthy_reserved() {
        let first = reserved.iter().position(|&b| b != 0).unwrap_or(0);
        let text = &reserved[first..];
        if text.starts_with(b"MLSLaserlock") || text.starts_with(b"LaserlockECL") {
            found.push(Found::new(Kind::LaserLok, "", how()));
        }
    }
    // StarForce Keyless: a key of capitals and digits as the data
    // preparer, in one of four shapes.
    let preparer = String::from_utf8_lossy(pvd.data_preparer());
    let preparer = preparer.split('\0').next().unwrap_or("").trim();
    let groups: Vec<usize> = preparer.split('-').map(str::len).collect();
    let keyless = !preparer.is_empty()
        && preparer
            .bytes()
            .all(|b| b == b'-' || b.is_ascii_digit() || b.is_ascii_uppercase())
        && (matches!(
            groups[..],
            [24 | 25] | [28] | [5, 5, 5, 5, 5] | [4, 6, 6, 6, 6]
        ) || preparer == "FYFYILOVEYOU");
    if keyless {
        found.push(Found::new(Kind::StarForce, "Keyless", how()));
    } else if !pvd.noteworthy_application_use() && pvd.noteworthy_reserved() {
        // StarForce: a number a little below the volume's size, then
        // zeros.
        let value = u32::from_le_bytes(reserved[..4].try_into().unwrap());
        let size = pvd.volume_space_size();
        if value <= size && value + 500 >= size && reserved[4..].iter().all(|&b| b == 0) {
            found.push(Found::new(Kind::StarForce, "", how()));
        }
    }
    // TAGES: binary data in the whole application use field or its last
    // 128 bytes, and nothing in the reserved bytes; the early version a
    // dword from 70000000h and zeros.
    if pvd.noteworthy_application_use() && !pvd.noteworthy_reserved() {
        let tages = super::is_pure_data(app)
            || (app[..384].iter().all(|&b| b == 0) && super::is_pure_data(&app[384..]));
        let early = app[4..].iter().all(|&b| b == 0)
            && u32::from_le_bytes(app[..4].try_into().unwrap()) & 0x7000_0000 == 0x7000_0000;
        if tages {
            found.push(Found::new(Kind::Tages, "", how()));
        } else if early {
            found.push(Found::new(Kind::Tages, "early", how()));
        }
    }
    found
}

/// The marks in a program: section names (`StarForce.cs` and
/// `CDDVDCops.cs`) and CD-Cops' version text (`CDDVDCops.cs`).
pub fn from_program(program: &Program) -> Vec<Found> {
    let how = |what: &str| format!("{} of {}", what, program.path);
    let mut found = Vec::new();
    if program.section(".brick").is_some() {
        found.push(Found::new(
            Kind::StarForce,
            "3-5",
            how("the .brick section"),
        ));
    } else if program.has_section_starting(".sforce") {
        found.push(Found::new(
            Kind::StarForce,
            "3-5",
            how("the .sforce section"),
        ));
    }
    if program.section(".grand").is_some() {
        found.push(Found::new(Kind::CdCops, "", how("the .grand section")));
    } else if let Some(i) = program.section(".data").or_else(|| program.section("DATA")) {
        let text = program
            .data(i)
            .map(|d| pe::strings(&d, 4))
            .unwrap_or_default();
        if let Some(text) = text
            .iter()
            .find(|s| s.contains(" ver. ") && s.contains("CD-Cops, "))
        {
            found.push(Found::new(
                Kind::CdCops,
                &cops_version(text),
                how("its version text"),
            ));
        }
    }
    found
}

/// The version in CD-Cops' text ("CD-Cops,  ver. 1.72,  #"), between
/// "ver. " and the comma and spaces before "#" (`GetVersionString`).
fn cops_version(text: &str) -> String {
    let Some(start) = text.find("D-Cops,").and_then(|at| {
        let rest = &text[at + 7..];
        let spaces = rest.len() - rest.trim_start().len();
        (spaces > 0 && rest.trim_start().starts_with("ver. ")).then_some(at + 7 + spaces + 5)
    }) else {
        return String::new();
    };
    let rest = &text[start..];
    let Some(hash) = rest.find('#') else {
        return String::new();
    };
    rest[..hash].trim_end().trim_end_matches(',').to_string()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cdrom::protection::pe::{in_memory, test_program};

    fn files(names: &[&str]) -> Vec<String> {
        names.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn marks_in_files() {
        let kinds = |names: &[&str]| -> Vec<Kind> {
            from_files(&files(names))
                .into_iter()
                .map(|f| f.kind)
                .collect()
        };
        assert_eq!(
            kinds(&["LASERLOK\\", "LASERLOK\\LASERLOK.IN"]),
            [Kind::LaserLok]
        );
        assert_eq!(
            kinds(&["PROTECT.X86", "PROTECT.DLL", "PROTECT.EXE"]),
            [Kind::StarForce]
        );
        // One file of a set isn't enough.
        assert_eq!(kinds(&["PROTECT.EXE"]), []);
        assert_eq!(
            kinds(&[
                "DRIVERS\\9X\\HWPSGT.VXD",
                "DRIVERS\\9X\\LEMSGT.VXD",
                "DRIVERS\\NT\\HWPSGT.SYS",
                "DRIVERS\\NT\\LEMSGT.SYS"
            ]),
            [Kind::Tages]
        );
        assert_eq!(kinds(&["GAME\\DATA.W_X"]), [Kind::CdCops]);
        assert_eq!(kinds(&["SETUP.EXE", "README.TXT"]), []);
    }

    #[test]
    fn marks_in_the_volume_descriptor() {
        let kinds =
            |pvd| -> Vec<Kind> { from_pvd(&Pvd(pvd)).into_iter().map(|f| f.kind).collect() };
        let mut pvd = super::super::test_pvd();
        assert_eq!(kinds(pvd), []);
        pvd[446..475].copy_from_slice(b"ABCDE-FGHIJ-KLMNO-PQRST-UVWXY");
        assert_eq!(kinds(pvd), [Kind::StarForce]);

        let mut pvd = super::super::test_pvd();
        let size = u32::from_le_bytes(pvd[80..84].try_into().unwrap());
        pvd[1395..1399].copy_from_slice(&(size - 10).to_le_bytes());
        assert_eq!(kinds(pvd), [Kind::StarForce]);

        let mut pvd = super::super::test_pvd();
        pvd[1395 + 20..1395 + 32].copy_from_slice(b"MLSLaserlock");
        assert_eq!(kinds(pvd), [Kind::LaserLok]);

        let mut pvd = super::super::test_pvd();
        pvd[883 + 384..1395].copy_from_slice(&super::super::securom::pure(128, 9));
        assert_eq!(kinds(pvd), [Kind::Tages]);
    }

    #[test]
    fn marks_in_a_program() {
        let exe = test_program(&[(".text", b"x"), (".brick", b"x")], b"");
        let found = from_program(&in_memory("GAME.EXE", exe));
        assert_eq!(found[0].kind, Kind::StarForce);
        let exe = test_program(
            &[(".text", b"x"), (".data", b"\0CD-Cops,  ver. 1.72,  #\0")],
            b"",
        );
        let found = from_program(&in_memory("GAME.EXE", exe));
        assert_eq!(
            (found[0].kind, found[0].version.as_str()),
            (Kind::CdCops, "1.72")
        );
    }
}
