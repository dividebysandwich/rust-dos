//! The Ultrasound software built into rust-dos: the Gravis General MIDI
//! patch set (`MIDI\*.PAT`) and the files that map it (`ULTRASND.INI`,
//! `MIDI\ULTRAMID.INI`, ...), as the Gravis installer leaves them in
//! `C:\ULTRASND`. With the Ultrasound installed they are on a read-only
//! drive of their own, in `\ULTRASND`, and ULTRADIR points there, so
//! programs find the patches without a Gravis installation.
//!
//! A build without the `gravis-patches` feature has none of them.
//!
//! The files are in `assets/ultrasnd`, and `FILES` lists them. The list is
//! in the source, with paths from this file, because checkouts that share
//! a target directory can also share a list that a build script writes:
//! it can be another checkout's, or an old one.

/// Embeds the files of `assets/ultrasnd/MIDI` and those of
/// `assets/ultrasnd` itself, each with its DOS path.
#[cfg(feature = "gravis-patches")]
macro_rules! embed {
    (MIDI { $($midi:literal,)* } $($top:literal,)*) => {
        &[
            $((
                concat!("MIDI\\", $midi),
                include_bytes!(concat!("../assets/ultrasnd/MIDI/", $midi)),
            ),)*
            $(($top, include_bytes!(concat!("../assets/ultrasnd/", $top))),)*
        ]
    };
}

/// The files, by path in the Ultrasound directory ("MIDI\ACPIANO.PAT"),
/// sorted by it.
#[cfg(feature = "gravis-patches")]
pub static FILES: &[(&str, &[u8])] = embed! {
    MIDI {
        "ACBASS.PAT", "ACCORDN.PAT", "ACGUITAR.PAT", "ACPIANO.PAT",
        "AGOGO.PAT", "AGOGOHI.PAT", "AGOGOLO.PAT", "ALTOSAX.PAT",
        "APPLAUSE.PAT", "ATMOSPHR.PAT", "AURORA.PAT", "BAGPIPES.PAT",
        "BANJO.PAT", "BARISAX.PAT", "BASSLEAD.PAT", "BASSOON.PAT",
        "BELLTREE.PAT", "BLANK.PAT", "BONGOHI.PAT", "BONGOLO.PAT",
        "BOTTLE.PAT", "BOWGLASS.PAT", "BRITEPNO.PAT", "CABASA.PAT",
        "CALLIOPE.PAT", "CARILLON.PAT", "CASTINET.PAT", "CELESTE.PAT",
        "CELLO.PAT", "CHARANG.PAT", "CHIFLEAD.PAT", "CHOIR.PAT",
        "CHURCH.PAT", "CLAPS.PAT", "CLARINET.PAT", "CLAVE.PAT",
        "CLAVINET.PAT", "CLEANGTR.PAT", "CONCRTNA.PAT", "CONGAHI1.PAT",
        "CONGAHI2.PAT", "CONGALO.PAT", "CONTRABA.PAT", "COWBELL.PAT",
        "CRYSTAL.PAT", "CUICA1.PAT", "CUICA2.PAT", "CYMBELL.PAT",
        "CYMCHINA.PAT", "CYMCRSH1.PAT", "CYMCRSH2.PAT", "CYMRIDE1.PAT",
        "CYMRIDE2.PAT", "CYMSPLSH.PAT", "DEFAULT.CFG", "DISTGTR.PAT",
        "DOO.PAT", "ECHOVOX.PAT", "ENGLHORN.PAT", "EPIANO1.PAT",
        "EPIANO2.PAT", "FANTASIA.PAT", "FIDDLE.PAT", "FLUTE.PAT",
        "FNGRBASS.PAT", "FRENCHRN.PAT", "FRESHAIR.PAT", "FRETLESS.PAT",
        "FX-BLOW.PAT", "FX-FRET.PAT", "GHOSTIE.PAT", "GLOCKEN.PAT",
        "GTRHARM.PAT", "GUIRO1.PAT", "GUIRO2.PAT", "HALOPAD.PAT",
        "HARMONCA.PAT", "HARP.PAT", "HELICPTR.PAT", "HIGHQ.PAT",
        "HIHATCL.PAT", "HIHATOP.PAT", "HIHATPD.PAT", "HITBRASS.PAT",
        "HOMEORG.PAT", "HONKY.PAT", "HRPSCHRD.PAT", "JAZZGTR.PAT",
        "JINGLES.PAT", "JUNGLE.PAT", "KALIMBA.PAT", "KICK1.PAT",
        "KICK2.PAT", "KOTO.PAT", "LEAD5TH.PAT", "LOAD1024.MID",
        "LOAD256.MID", "LOAD512.MID", "LOADGM.MID", "MARACAS.PAT",
        "MARCATO.PAT", "MARIMBA.PAT", "METALPAD.PAT", "METBELL.PAT",
        "METCLICK.PAT", "MUSICBOX.PAT", "MUTEGTR.PAT", "MUTETRUM.PAT",
        "NYGUITAR.PAT", "OBOE.PAT", "OCARINA.PAT", "ODGUITAR.PAT",
        "ORCHHIT.PAT", "PERCORG.PAT", "PICCOLO.PAT", "PICKBASS.PAT",
        "PISTOL.PAT", "PIZZCATO.PAT", "POLYSYN.PAT", "RECORDER.PAT",
        "REEDORG.PAT", "REVCYM.PAT", "ROCKORG.PAT", "SANTUR.PAT",
        "SAWWAVE.PAT", "SCRATCH1.PAT", "SCRATCH2.PAT", "SEASHORE.PAT",
        "SHAKAZUL.PAT", "SHAKER.PAT", "SHAMISEN.PAT", "SHANNAI.PAT",
        "SITAR.PAT", "SLAP.PAT", "SLAPBAS1.PAT", "SLAPBAS2.PAT",
        "SLOWSTR.PAT", "SNARE1.PAT", "SNARE2.PAT", "SOUNDTRK.PAT",
        "SPRNOSAX.PAT", "SQRCLICK.PAT", "SQRWAVE.PAT", "STARTRAK.PAT",
        "STEELDRM.PAT", "STICKRIM.PAT", "STICKS.PAT", "SURDO1.PAT",
        "SURDO2.PAT", "SWEEPER.PAT", "SYNBASS1.PAT", "SYNBASS2.PAT",
        "SYNBRAS1.PAT", "SYNBRAS2.PAT", "SYNPIANO.PAT", "SYNSTR1.PAT",
        "SYNSTR2.PAT", "SYNTOM.PAT", "TAIKO.PAT", "TAMBORIN.PAT",
        "TELEPHON.PAT", "TENORSAX.PAT", "TIMBALEH.PAT", "TIMBALEL.PAT",
        "TIMPANI.PAT", "TOMHI1.PAT", "TOMHI2.PAT", "TOMLO1.PAT",
        "TOMLO2.PAT", "TOMMID1.PAT", "TOMMID2.PAT", "TOMS.PAT",
        "TREMSTR.PAT", "TRIANGL1.PAT", "TRIANGL2.PAT", "TROMBONE.PAT",
        "TRUMPET.PAT", "TUBA.PAT", "TUBEBELL.PAT", "ULTRAMID.INI",
        "UNICORN.PAT", "VIBES.PAT", "VIBSLAP.PAT", "VIOLA.PAT",
        "VIOLIN.PAT", "VOICES.PAT", "VOXLEAD.PAT", "WARMPAD.PAT",
        "WHISTLE.PAT", "WHISTLE1.PAT", "WHISTLE2.PAT", "WOODBLK.PAT",
        "WOODBLK1.PAT", "WOODBLK2.PAT", "WOODFLUT.PAT", "XYLOPHON.PAT",
    }
    "ULTRASND.INI",
};

#[cfg(not(feature = "gravis-patches"))]
pub static FILES: &[(&str, &[u8])] = &[];

/// The directory on the drive that holds them.
pub const DIR: &str = "ULTRASND";

/// Where the Gravis installer puts the software: ULTRADIR without a drive
/// for it.
pub const INSTALLED: &str = "C:\\ULTRASND";

/// Volume label of the drive.
pub const LABEL: &str = "ULTRASND";

/// The file at `path` in the Ultrasound directory.
pub fn file(path: &str) -> Option<&'static [u8]> {
    FILES.iter().find(|(p, _)| p.eq_ignore_ascii_case(path)).map(|&(_, data)| data)
}

#[cfg(all(test, feature = "gravis-patches"))]
mod tests {
    use super::FILES;
    use crate::patch::PatchBank;
    use std::path::Path;

    /// Adds the DOS path of every file under `dir`, whose own is `dos`.
    fn collect(dir: &Path, dos: &str, paths: &mut Vec<String>) {
        for entry in std::fs::read_dir(dir).unwrap() {
            let path = entry.unwrap().path();
            let name = path.file_name().unwrap().to_str().unwrap();
            let name = name.to_ascii_uppercase();
            if path.is_dir() {
                collect(&path, &format!("{dos}{name}\\"), paths);
            } else {
                paths.push(format!("{dos}{name}"));
            }
        }
    }

    /// A listed file that isn't in `assets/ultrasnd` fails the build. This
    /// finds one that is there and not listed, and a name or an order that
    /// is wrong. Cargo sets the variable when it runs the test, so the
    /// directory is that of the checkout being tested.
    #[test]
    fn the_list_has_every_file() {
        let manifest = std::env::var_os("CARGO_MANIFEST_DIR").unwrap();
        let root = Path::new(&manifest).join("assets/ultrasnd");
        let mut paths = Vec::new();
        collect(&root, "", &mut paths);
        paths.sort();
        let listed: Vec<&str> = FILES.iter().map(|&(path, _)| path).collect();
        assert_eq!(listed, paths);
    }

    #[test]
    fn every_patch_the_bank_names_is_there() {
        let mut bank = PatchBank::builtin();
        for program in 0..128 {
            assert!(bank.melodic(program).is_some(), "program {}", program);
        }
        // The General MIDI drum keys.
        for key in 35..=81 {
            assert!(bank.drum(key).is_some(), "drum {}", key);
        }
        assert!(bank.missing.is_empty(), "{:?}", bank.missing);
    }
}
