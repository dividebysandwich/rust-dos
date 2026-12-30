//! The wrappers that releases for today's Windows put beside a game: DLLs
//! with the names of Windows' own, which play CD audio from files or draw
//! DirectDraw or Glide on another interface. They are made for Windows
//! versions with parts that Windows 98 doesn't have. The built-in Windows
//! has the interfaces themselves, so a wrapper it knows (`LIST`) isn't
//! loaded: the game gets the built-in DLL of that name, or none where the
//! machine has none (Glide without a 3dfx card). A DLL that isn't in the
//! list, by its bytes, loads as any other.
//!
//! A wrapper that plays a music CD's tracks from files stands in for the
//! disc, so the files become that disc (`cdrom::tracks`), in a drive of
//! its own, when a program beside the wrapper starts and the machine has
//! no CD drive yet.
//!
//! `bypass_wrappers=false` turns all of this off.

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

/// ogg-winmm, a WINMM.DLL.
const fn music(size: u64, sha256: &'static str) -> Wrapper {
    Wrapper {
        music: true,
        ..wrapper("WINMM.DLL", size, sha256, "ogg-winmm")
    }
}

const NGLIDE: &str = "nGlide";
const DDRAW: &str = "a DirectDraw wrapper";

/// The wrappers in GOG's releases, each hashed from the release's file.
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
        "GLIDE.DLL",
        1_527_808,
        "57fd08de7adb9268027d79a3c28c49aa29970c752cab4d50e31425e4d9d089f0",
        NGLIDE,
    ),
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
        "GLIDE.DLL",
        1_536_000,
        "3e1bcd94fc30311bebd21b916ed38d30e540a06dfd658cc8dfcdbe510a8587a4",
        NGLIDE,
    ),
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
        "GLIDE.DLL",
        1_310_720,
        "b16deb967cfc8ed02eb2ce02e15103471ff997815a5d3732fd006de5b37289c2",
        NGLIDE,
    ),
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

/// The entry of the host folder `dir` called `name`, in any case.
fn entry(dir: &Path, name: &str) -> Option<PathBuf> {
    let entries = hostfs::read_dir(dir).ok()?;
    let entry = entries
        .into_iter()
        .find(|e| e.name.to_string_lossy().eq_ignore_ascii_case(name))?;
    Some(entry.path)
}

/// Whether a file of the host folder `dir` is a wrapper for a music CD,
/// under whatever name.
fn plays_music(bus: &Bus, dir: &Path) -> bool {
    let Ok(entries) = hostfs::read_dir(dir) else {
        return false;
    };
    entries.iter().filter(|e| !e.is_dir).any(|e| {
        let dll = e.name.to_string_lossy().to_ascii_lowercase();
        dll.ends_with(".dll")
            && hostfs::metadata(&e.path).is_ok_and(|m| {
                let read = || hostfs::read(&e.path).ok();
                find(bus.wrappers, |w| w.music, m.len, read).is_some()
            })
    })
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

/// Log that the file at `path` isn't loaded.
pub(crate) fn left_out(bus: &mut Bus, path: &str, wrapper: &Wrapper) {
    bus.log_string(&format!(
        "[wrapper] {} is {}, which the built-in Windows doesn't need: programs get its own {} \
         (bypass_wrappers)",
        path, wrapper.what, wrapper.name
    ));
}

/// Put the tracks in the `Music` folder of the DOS folder `dir` in a CD
/// drive, where a wrapper would play them.
fn music_cd(bus: &mut Bus, dir: &str) {
    // The folder on the host; `C:` alone is the current folder there.
    let folder = if dir.ends_with(':') {
        format!("{dir}\\")
    } else {
        dir.to_string()
    };
    let Some((on, folder)) = bus.disk.locate(&folder) else {
        return;
    };
    let Some(music) = entry(&folder, MUSIC) else {
        return;
    };
    let unpacked = || {
        let products = entry(&folder, SUPPORT).and_then(|dir| hostfs::read_dir(&dir).ok());
        products.into_iter().flatten().any(|product| {
            entry(&product.path, SUPPORT_ADD).is_some_and(|add| plays_music(bus, &add))
        })
    };
    if !plays_music(bus, &folder) && !unpacked() {
        return;
    }
    if crate::cdrom::tracks::find(&music).is_none() {
        return;
    }
    let music = bus.disk.shown_path(on, music);
    // The disc of the last program goes; the player's drives stay.
    let ours = bus.music_cd.take().filter(|(drive, path)| {
        let mounted = bus.disk.drive_info(*drive).and_then(|info| info.mount);
        mounted.is_some_and(|spec| spec.path == *path)
    });
    if ours.as_ref().is_some_and(|(_, path)| *path == music) {
        bus.music_cd = ours;
        return;
    }
    let ours = ours.map(|(drive, _)| drive);
    let drives = bus.disk.drives_of_kind(DriveKind::CdRom);
    if let Some(&drive) = drives.iter().find(|&&drive| Some(drive) != ours) {
        bus.log_string(&format!(
            "[wrapper] The music in {} isn't put in a drive: the CD drive {} stays the only one",
            crate::mount::display_host_path(&music),
            crate::disk::drive_name(drive)
        ));
        return;
    }
    let free = || (DRIVE_D..LASTDRIVE).find(|&drive| bus.disk.is_free(drive));
    let Some(drive) = ours.or_else(free) else {
        return;
    };
    let opts = MountOptions {
        kind: DriveKind::CdRom,
        ..Default::default()
    };
    let line = match bus.mount_drive(drive, &music, opts, ours.is_some()) {
        Ok(_) => {
            bus.music_cd = Some((drive, music.clone()));
            format!(
                "[wrapper] The game's music, {}, is an audio CD in drive {}",
                crate::mount::display_host_path(&music),
                crate::disk::drive_name(drive)
            )
        }
        Err(e) => format!(
            "[wrapper] The music in {} can't be put in a drive: {}",
            crate::mount::display_host_path(&music),
            e
        ),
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
