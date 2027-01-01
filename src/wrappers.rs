//! The wrappers that releases for today's Windows put beside a game: DLLs
//! with the names of Windows' own, which play CD audio from files or draw
//! DirectDraw or Glide on another interface. The built-in Windows has its
//! own WINMM.DLL and DDRAW.DLL, and GLIDE2X.DLL and GLIDE3X.DLL with a
//! 3dfx card, so a wrapper it knows (`LIST`) isn't loaded: the game gets
//! the built-in DLL of that name, or none where the machine has none. A
//! DLL that isn't in the list, by its bytes, loads as any other. That is
//! this feature's choice, unlike Windows: a listed file isn't loaded by a
//! path that names it, nor, where Windows has no DLL of that name (Glide),
//! from the program's folder.
//!
//! A wrapper that plays a music CD's tracks from files stands in for the
//! disc, so the files become a disc (`cdrom::tracks`), in a drive of its
//! own, when a program beside the wrapper starts and the player has
//! mounted no CD. It can differ from the game's own disc in a track that
//! has no file. The disc is the game's: it goes when the prompt starts a
//! program from another folder, and the configuration doesn't keep it.
//!
//! `bypass_wrappers=false` turns all of this off.

use crate::beside::Opening;
use crate::bus::Bus;
use crate::disk::{DRIVE_D, DriveKind, LASTDRIVE, MountOptions};
use crate::hostfs;
use sha2::{Digest, Sha256};
use std::path::{Path, PathBuf};

/// A wrapper's file.
#[derive(Clone, Copy, Debug)]
pub struct Wrapper {
    /// The name it has beside a game, which is that of the DLL it stands
    /// in for.
    pub name: &'static str,
    pub size: u64,
    /// The file's SHA-256, in lower case.
    pub sha256: &'static str,
    /// What it is, for the log.
    pub what: &'static str,
    /// It plays the tracks of a music CD from `Music\TrackNN.ogg`.
    pub music: bool,
}

const fn wrapper(
    name: &'static str,
    size: u64,
    sha256: &'static str,
    what: &'static str,
) -> Wrapper {
    Wrapper {
        name,
        size,
        sha256,
        what,
        music: false,
    }
}

/// A WINMM.DLL that plays a music CD's tracks from files.
const fn music_dll(size: u64, sha256: &'static str, what: &'static str) -> Wrapper {
    Wrapper {
        music: true,
        ..wrapper("WINMM.DLL", size, sha256, what)
    }
}

/// ogg-winmm, a WINMM.DLL.
const fn music(size: u64, sha256: &'static str) -> Wrapper {
    music_dll(size, sha256, "ogg-winmm")
}

const NGLIDE: &str = "nGlide";
const DDRAW: &str = "a DirectDraw wrapper";

/// The wrappers in GOG's releases and others', each hashed from the
/// release's file.
pub const LIST: &[Wrapper] = &[
    // Chaos Overlords.
    music(
        39_424,
        "cf7c97217c240bf10fd4f636a76e3cf12616c2de20cb946ccf7876a39bb6fb65",
    ),
    // Messiah: the one its setup installs, and the one for Windows 10.
    music(
        51_214,
        "1d28f5949b881530c8209e5a72045df8f4a811b89ae74581b1bea61b10ba72b5",
    ),
    music(
        64_526,
        "983f2c8add9ae236eac9716de0d83f152001d1cd62eeb3d346ad65fb7e357d20",
    ),
    // Quake II.
    music(
        64_526,
        "3dfadd865d95b597469a616c4961dcadc6970d41d411657e4682a2ffdcde1f2e",
    ),
    // A release of Tarmanian Tactics: DxWnd's, which plays the files
    // through the DXWPLAY.DLL beside it.
    music_dll(
        139_776,
        "5fde2d3ed5c6751eea9eb79ac26a8d74a67f8a2395321a9bdbfe0dbbaa5519cb",
        "DxWnd's CD player",
    ),
    // Rage of Mages.
    wrapper(
        "DDRAW.DLL",
        26_624,
        "6be58418778c726be7a63e92faeebc34fd5b0256d5d32d92bbf0ed7c6eb29bc0",
        DDRAW,
    ),
    // Submarine Titans.
    wrapper(
        "DDRAW.DLL",
        1_548_288,
        "1168f7e79083c76d3f61a0997a1c2b1e558d5d459c6e8d620a2bdd7b459c2933",
        DDRAW,
    ),
    // Dark Reign.
    wrapper(
        "DDRAW.DLL",
        1_638_400,
        "55347b815ea2110103085738f2acaa8047cca8a4a9ec59ec31e211b0309da084",
        DDRAW,
    ),
    // Dark Reign 2.
    wrapper(
        "DDRAW.DLL",
        1_638_400,
        "e23c8b8f53448b26c9d366b04eb33f46021bddfc3801250034322c12508d701f",
        DDRAW,
    ),
    // Warhammer 40,000: Chaos Gate.
    wrapper(
        "DDRAW.DLL",
        1_364_480,
        "11cae140e6f85dc7096ab8e9b6cc4232000c71bcf48539e6e587d8a8802bb0dc",
        DDRAW,
    ),
    // Messiah and Quake.
    wrapper(
        "GLIDE2X.DLL",
        1_617_920,
        "7ff40975fee4016e029abb45732cdd06b54c23e8778c77bce50806c11c6e23fa",
        NGLIDE,
    ),
    wrapper(
        "GLIDE3X.DLL",
        1_712_128,
        "db1630a50eb481bc86702a8fcc2e4e5e67f7f4c34f9707ad325424d24acb1381",
        NGLIDE,
    ),
    // Deus Ex.
    wrapper(
        "GLIDE2X.DLL",
        1_630_208,
        "7cbd095872e821b54cd6fa03f76aa22073271567175069c53ebb2e73b0299aab",
        NGLIDE,
    ),
    wrapper(
        "GLIDE3X.DLL",
        1_732_608,
        "dd765740d52367e23965d718b5ebd3d56ec72e2985608b4c4c4e233a8d87fdc6",
        NGLIDE,
    ),
    // Lands of Lore 2.
    wrapper(
        "GLIDE2X.DLL",
        1_335_296,
        "8337e7e10c2e2fe40b793521151c38d80b9c3d284af2209d2309498b4c2fd21d",
        NGLIDE,
    ),
    wrapper(
        "GLIDE3X.DLL",
        1_376_256,
        "cf097f3e86e9e36fa576416f325ba6e4292b79de174c2e6334b66148918f68b3",
        NGLIDE,
    ),
    // Unreal Gold.
    wrapper(
        "GLIDE2X.DLL",
        1_310_720,
        "9b835adce8feed98700be3870778a0e92fad786934a493d00fcf8ff15467dac1",
        NGLIDE,
    ),
];

/// The folder a wrapper reads the tracks from, beside it.
const MUSIC: &str = "Music";

/// Where GOG's downloads keep what their setup puts into the game's
/// folder: `gog-support\<product>\add`. A download that skipped the setup
/// has the wrapper there alone.
const SUPPORT: &str = "gog-support";
const SUPPORT_ADD: &str = "add";

/// The one of `list` that a file of `size` bytes is, whose contents
/// `read` gives if its size fits one that `named` picks.
fn find(
    list: &'static [Wrapper],
    named: impl Fn(&Wrapper) -> bool,
    size: u64,
    read: impl FnOnce() -> Option<Vec<u8>>,
) -> Option<&'static Wrapper> {
    let fits: Vec<&'static Wrapper> = list.iter().filter(|w| w.size == size && named(w)).collect();
    if fits.is_empty() {
        return None;
    }
    let hash = Sha256::digest(read()?);
    let hash: String = hash.iter().map(|b| format!("{b:02x}")).collect();
    fits.into_iter().find(|w| w.sha256 == hash)
}

/// The wrapper that the file at the DOS path `path` is, if it is a known
/// one and the setting lets it be left out.
pub fn at(bus: &Bus, path: &str) -> Option<&'static Wrapper> {
    let name = path.rsplit(['\\', '/', ':']).next()?;
    let named = |w: &Wrapper| w.name.eq_ignore_ascii_case(name);
    if !bus.bypass_wrappers || !bus.wrappers.iter().any(named) {
        return None;
    }
    let file = bus.disk.file_data(path)?;
    let size = file.size().ok()?;
    find(bus.wrappers, named, size, || {
        Some(file.read().ok()?.to_vec())
    })
}

/// Whether a file of the DOS folder `dir` is a wrapper for a music CD,
/// under whatever name.
fn plays_music(bus: &Bus, dir: &str) -> bool {
    let names = bus.disk.long_names(&format!("{dir}\\"));
    let mut names = names.iter().flat_map(|names| names.iter());
    names.any(|(long, short)| {
        if !long.to_ascii_lowercase().ends_with(".dll") {
            return false;
        }
        let Some(file) = bus.disk.file_data(&format!("{dir}\\{short}")) else {
            return false;
        };
        let read = || Some(file.read().ok()?.to_vec());
        file.size()
            .is_ok_and(|size| find(bus.wrappers, |w| w.music, size, read).is_some())
    })
}

/// The folder `Music` of the DOS folder `dir`: where it is read, and the
/// path that a mount names it by. The drive finds it, so a link that leads
/// out of what the machine was given isn't followed. None where the drive
/// isn't a host folder or an archive.
fn music_folder(bus: &Bus, dir: &str) -> Option<(PathBuf, PathBuf)> {
    let (drive, music) = bus.disk.locate(&format!("{dir}\\{MUSIC}"))?;
    if !hostfs::is_dir(&music) {
        return None;
    }
    let shown = bus.disk.shown_path(drive, music.clone());
    // What only an overlay's folder of changes has goes by the drive's own
    // view of it.
    let below = hostfs::is_dir(&shown) || crate::archive::split(&shown).is_some();
    let named = if below { &shown } else { &music };
    // As a state names it, which the mount is compared with after a load
    // (`Bus::music_drive`).
    let named = hostfs::without_verbatim(named);
    Some((music, named))
}

/// The Win32 program at the DOS path `program` starts: log the wrappers
/// beside it, and give it its music CD.
pub(crate) fn program_starts(bus: &mut Bus, program: &str) {
    if !bus.bypass_wrappers {
        return;
    }
    let Some((dir, _)) = program.rsplit_once(['\\', '/']) else {
        return;
    };
    let mut names: Vec<&str> = bus.wrappers.iter().map(|w| w.name).collect();
    names.sort_unstable();
    names.dedup();
    for name in names {
        let path = format!("{dir}\\{name}");
        if let Some(wrapper) = at(bus, &path) {
            left_out(bus, &path, wrapper);
        }
    }
    music_cd(bus, dir);
}

/// Log that the file at `path` isn't loaded, and whether the built-in
/// Windows has a DLL of its name on this machine to give in its place.
pub(crate) fn left_out(bus: &mut Bus, path: &str, wrapper: &Wrapper) {
    let name = wrapper.name;
    let own = match crate::win32::loader::builtin_for(bus, name) {
        Some(_) => format!("its own {name}"),
        None => format!("no {name} on this machine"),
    };
    bus.log_string(&format!(
        "[wrapper] {path} is {} and isn't loaded: the built-in Windows has {own} \
         (bypass_wrappers)",
        wrapper.what
    ));
}

/// The prompt starts the program at the DOS path `program`: the music CD
/// of the game before it goes, unless this one is in that game's folder.
/// The built-in Windows opens the first CD drive for a game's CD audio, and
/// would find the other game's. While a Windows program runs, the disc can
/// be that program's.
pub(crate) fn last_disc_goes(bus: &mut Bus, program: &str) {
    if bus.music_drive().is_none() || bus.win32.active() {
        return;
    }
    let path = bus.disk.qualify_path(program);
    let dir = path.as_deref().and_then(|p| p.rsplit_once('\\'));
    let music = dir.and_then(|(dir, _)| music_folder(bus, dir));
    let stays = bus.bypass_wrappers && music.is_some_and(|(_, named)| is_in(bus, &named));
    if !stays {
        disc_goes(bus);
    }
}

/// Whether the music CD in a drive now is that of the folder `named`
/// (`music_folder`).
fn is_in(bus: &Bus, named: &Path) -> bool {
    let ours = bus.music_cd.as_ref();
    bus.music_drive().is_some() && ours.is_some_and(|(_, path)| path == named)
}

/// Take the music CD out, with its drive.
pub(crate) fn disc_goes(bus: &mut Bus) {
    if let Some(drive) = bus.music_drive()
        && let Err(e) = bus.unmount_drive(drive)
    {
        bus.log_string(&format!("[wrapper] The music CD can't be taken out: {e}"));
    }
    bus.music_cd = None;
}

/// Put the tracks in the `Music` folder of the DOS folder `dir` in a CD
/// drive, where a wrapper would play them.
fn music_cd(bus: &mut Bus, dir: &str) {
    let Some((music, named)) = music_folder(bus, dir) else {
        return;
    };
    let unpacked = || {
        let support = format!("{dir}\\{SUPPORT}");
        let products = bus.disk.long_names(&support);
        let mut products = products.iter().flat_map(|names| names.iter());
        products
            .any(|(_, product)| plays_music(bus, &format!("{support}\\{product}\\{SUPPORT_ADD}")))
    };
    if !plays_music(bus, dir) && !unpacked() {
        return;
    }
    let shown = crate::mount::display_host_path(&named);
    // The player's disc is the one the game has to find, so ours can't be
    // in a drive before it.
    let ours = bus.music_drive();
    let drives = bus.disk.drives_of_kind(DriveKind::CdRom);
    if let Some(&drive) = drives.iter().find(|&&drive| Some(drive) != ours) {
        disc_goes(bus);
        bus.log_string(&format!(
            "[wrapper] The music in {} isn't put in a drive: the CD drive {} stays the only one",
            shown,
            crate::disk::drive_name(drive)
        ));
        return;
    }
    if is_in(bus, &named) {
        return;
    }
    // Another game's.
    disc_goes(bus);
    if crate::cdrom::tracks::find(&music).is_none() {
        bus.log_string(&format!(
            "[wrapper] The music in {shown} isn't put in a drive: the folder has to hold one file \
             for each track, named Track02.ogg and so on, and nothing else"
        ));
        return;
    }
    let Some(drive) = (DRIVE_D..LASTDRIVE).find(|&drive| bus.disk.is_free(drive)) else {
        return;
    };
    let opts = MountOptions {
        kind: DriveKind::CdRom,
        ..Default::default()
    };
    // As a program's mount: only what the machine was given.
    let guard = bus.disk.guard.clone();
    let mounted = {
        let _opening = Opening::of_given(&guard);
        guard
            .check_mount(drive, &named, opts)
            .and_then(|opts| bus.mount_drive(drive, &named, opts, false))
    };
    let line = match mounted {
        Ok(_) if bus.disk.cd_image(drive).is_some() => {
            bus.music_cd = Some((drive, named));
            format!(
                "[wrapper] The game's music, {}, is an audio CD in drive {}",
                shown,
                crate::disk::drive_name(drive)
            )
        }
        // A track didn't open, so the folder went in as a disc of files:
        // the log has why (`mount_there`).
        Ok(_) => {
            let _ = bus.unmount_drive(drive);
            format!("[wrapper] The music in {shown} isn't put in a drive: a track can't be read")
        }
        Err(e) => format!("[wrapper] The music in {shown} can't be put in a drive: {e}"),
    };
    bus.log_string(&line);
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A wrong entry would leave its file loaded without a word.
    #[test]
    fn every_entry_can_be_found() {
        for (i, w) in LIST.iter().enumerate() {
            assert_eq!(w.name, w.name.to_ascii_uppercase());
            assert_eq!(w.sha256.len(), 64, "{}", w.name);
            assert!(
                w.sha256
                    .bytes()
                    .all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
            );
            assert!(LIST[..i].iter().all(|other| other.sha256 != w.sha256));
        }
    }
}
