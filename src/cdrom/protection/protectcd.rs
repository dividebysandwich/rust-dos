//! ProtectCD: VOB's disc protection, called ProtectDiSC from version 6.
//! VOB ProtectCD reads sectors of the disc's last data track, which comes
//! after its audio tracks, and the addresses the Q subchannel gives there
//! (`docs/copy-protection.md`). rust-dos has passed the check of a
//! ProtectCD 5 disc; ProtectDiSC 6 and later check the disc in other ways
//! that it hasn't been shown to pass.
//!
//! The marks are those BinaryObjectScanner (MIT) looks for, in its
//! `Protection/ProtectDISC.cs`.

use super::pe::{self, Program};
use super::{Found, Kind, Pvd, has_file};

/// ProtectDiSC 6 and later's mark in the primary volume descriptor: a
/// serial "0000-XXXX-XXXX-XXXX" of digits and capitals at the start of
/// the copyright file identifier (`CheckDiskImage`).
pub fn from_pvd(pvd: &Pvd) -> Option<Found> {
    let id = pvd.copyright_file();
    let id = id.get(..19)?;
    let groups: Vec<&[u8]> = id.split(|&b| b == b'-').collect();
    let serial = groups.len() == 4
        && groups[0] == b"0000"
        && groups[1..].iter().all(|g| {
            g.len() == 4
                && g.iter()
                    .all(|b| b.is_ascii_digit() || b.is_ascii_uppercase())
        });
    serial.then(|| {
        Found::new(
            Kind::ProtectDisc,
            "6 or later",
            "the serial in its primary volume descriptor".to_string(),
        )
    })
}

/// The file that marks a ProtectCD disc (`CheckDirectoryPath`).
pub fn from_files(files: &[String]) -> Option<Found> {
    has_file(files, "VOB-PCD.KEY")
        .then(|| Found::new(Kind::ProtectCd, "", "VOB-PCD.KEY on the disc".to_string()))
}

/// "DCP-BOV" and two NULs, which ProtectCD 3 to 6 put in the program.
const DCP_BOV: &[u8] = b"DCP-BOV\0\0";

/// The version a program's marks name (`CheckExecutable`). The marks of
/// ProtectDiSC 6 and later only say that it is one of those versions.
pub fn from_program(program: &Program) -> Option<Found> {
    let n = program.sections.len();
    let on = |kind, version: &str, how: String| {
        Some(Found::new(
            kind,
            version,
            format!("{} of {}", how, program.path),
        ))
    };
    // "ACE-PCD" in the fourth section or after: ProtectDiSC 6 to 8. The
    // resources and relocations, which can be large, are left out.
    for i in 3..n {
        if [".rsrc", ".reloc"].contains(&program.sections[i].name.as_str()) {
            continue;
        }
        if program
            .data(i)
            .is_some_and(|d| pe::find(&d, b"ACE-PCD").is_some())
        {
            let name = &program.sections[i].name;
            return on(
                Kind::ProtectDisc,
                "6 or later",
                format!("the {} section", name),
            );
        }
    }
    let data = program.section(".data").or_else(|| program.section("DATA"));
    if let Some(i) = data
        && let Some(found) = dcp_bov(program, i)
    {
        return Some(found);
    }
    // The version as text, in the section before the last.
    if n > 1 {
        let text = program
            .data(n - 2)
            .map(|d| pe::strings(&d, 4))
            .unwrap_or_default();
        if let Some(text) = text.iter().find(|s| s.contains("VOB ProtectCD")) {
            let name = &program.sections[n - 2].name;
            return on(
                Kind::ProtectCd,
                &old_version(text),
                format!("the {} section", name),
            );
        }
    }
    if n > 0 {
        let last = program.data(n - 1).unwrap_or_default();
        if pe::find(&last, b"H\xFAMETINF").is_some() {
            let name = &program.sections[n - 1].name;
            return on(
                Kind::ProtectDisc,
                "7.6 or later",
                format!("the {} section", name),
            );
        }
        if let Some(found) = dcp_bov(program, n - 1) {
            return Some(found);
        }
    }
    if program.section(".vob.pcd").is_some() {
        return on(Kind::ProtectCd, "", "the .vob.pcd section".to_string());
    }
    None
}

/// ProtectCD 3 to 6's mark in section `index`, with the version in the
/// bytes before it (`GetVOBVersion`): 6 and later are ProtectDiSC's.
fn dcp_bov(program: &Program, index: usize) -> Option<Found> {
    let data = program.data(index)?;
    let at = pe::find(&data, DCP_BOV)?;
    let how = format!(
        "the {} section of {}",
        program.sections[index].name, program.path
    );
    let version = (at >= 4).then(|| {
        let major = data[at - 2];
        let minor = data[at - 3] >> 4;
        let patch = data[at - 4] >> 4;
        (major, format!("{}.{}.{}", major, minor, patch))
    });
    Some(match version {
        Some((major, version)) if major >= 6 => Found::new(Kind::ProtectDisc, &version, how),
        Some((_, version)) => Found::new(Kind::ProtectCd, &version, how),
        None => Found::new(Kind::ProtectCd, "", how),
    })
}

/// The version in ProtectCD's text ("----====#### VOB ProtectCD V5.10
/// ####====----"), as `GetOldVersion` reads it.
fn old_version(text: &str) -> String {
    let text = text
        .trim()
        .replace("----====#### ", "")
        .replace(" ####====----", "");
    let parts: Vec<&str> = text.split(' ').collect();
    if parts.len() <= 2 {
        return String::new();
    }
    if text.starts_with("VOB ProtectCD with LEGACY SYSIPHOS Support V") {
        return parts
            .get(6)
            .map(|v| v.trim_start_matches('V').to_string())
            .unwrap_or_default();
    }
    parts[2].trim_start_matches('V').to_string()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cdrom::protection::pe::{in_memory, test_program};

    #[test]
    fn the_serial_in_the_volume_descriptor() {
        let mut pvd = super::super::test_pvd();
        pvd[702..721].copy_from_slice(b"0000-AB12-CD34-EF56");
        assert_eq!(from_pvd(&Pvd(pvd)).unwrap().kind, Kind::ProtectDisc);
        pvd[702..721].copy_from_slice(b"COPYRIGHT.TXT      ");
        assert!(from_pvd(&Pvd(pvd)).is_none());
    }

    #[test]
    fn versions_from_a_program() {
        // ProtectCD 5.1.0: major, then minor and patch in the high
        // nibbles, before the mark.
        let mut data = vec![0x90u8; 16];
        data.extend([0x00, 0x10, 0x05, 0x00]);
        data.extend(DCP_BOV);
        let exe = test_program(&[(".text", b"x"), (".data", &data)], b"");
        let found = from_program(&in_memory("GAME.EXE", exe)).unwrap();
        assert_eq!(
            (found.kind, found.version.as_str()),
            (Kind::ProtectCd, "5.1.0")
        );

        let text = b"\0----====#### VOB ProtectCD V5.10 ####====----\0";
        let exe = test_program(&[(".text", b"x"), ("pcd", text), ("last", b"x")], b"");
        let found = from_program(&in_memory("GAME.EXE", exe)).unwrap();
        assert_eq!(
            (found.kind, found.version.as_str()),
            (Kind::ProtectCd, "5.10")
        );

        let exe = test_program(&[(".text", b"x"), (".vob.pcd", b"x")], b"");
        assert_eq!(
            from_program(&in_memory("GAME.EXE", exe)).unwrap().kind,
            Kind::ProtectCd
        );

        let plain = test_program(&[(".text", b"x"), (".data", b"y")], b"");
        assert!(from_program(&in_memory("GAME.EXE", plain)).is_none());
    }
}
