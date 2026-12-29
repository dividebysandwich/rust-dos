//! The overlays of a debug server's save state. A folder drive under an
//! overlay (`-overlay DIR`) shows its folder with the changes in DIR, and
//! a state records DIR by its path: a load would need that folder as it
//! was at the save, and would write in it. So a save through the debug
//! server copies each such overlay folder beside the state file,
//! `a.C.overlay` for `a.state`, and records the copy's files (paths, sizes
//! and SHA-256) in the state's header (`Medium::overlay_files`). A load
//! checks the copy against the record and puts it in the folder the load
//! names (`overlays`), or in a new folder of its own run's, and mounts the
//! drive with that overlay. The folder recorded at the save is never
//! touched again.
//!
//! The window's slots don't carry their overlays: a game's slot is loaded
//! into the game's own overlay folder, which keeps the player's saves.
//! The exception is an overlay that a load put in a new folder of the
//! run's, which goes when the emulator ends: a slot saved over it carries
//! it, as a debug server's state does.

use crate::cpu::Cpu;
use crate::disk::{DRIVE_SLOTS, drive_key};
use crate::host_guard::HostGuard;
use crate::savestate::media::{self, FileEntry, Medium};
use std::io;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;
use web_time::{SystemTime, UNIX_EPOCH};

/// A copy this size or larger gets a note in the log.
const LARGE: u64 = 64 << 20;

/// Where the copy of the overlay of the drive with the key `key` (`C`)
/// goes for the state file `state`.
pub fn side_path(state: &Path, key: &str) -> PathBuf {
    state.with_extension(format!("{}.overlay", key))
}

/// Delete the copies of overlays beside the state file `state`.
pub fn delete(state: &Path) {
    for drive in 0..DRIVE_SLOTS {
        let _ = std::fs::remove_dir_all(side_path(state, &drive_key(drive)));
    }
}

/// The overlay folder of the drive `info`, if a save copies it: a
/// writable folder drive's (an archive's overlay isn't one), and with
/// `all` false only one in a new folder of the run's (`fresh_root`).
fn copied(info: &crate::disk::DriveInfo, all: bool) -> Option<&Path> {
    let (Some(root), Some(upper)) = (&info.root, &info.overlay) else {
        return None;
    };
    if info.read_only || info.image.is_some() || !root.is_dir() {
        return None;
    }
    (all || inside(upper, &fresh_root())).then_some(upper.as_path())
}

/// Refuse a save to the state file `state` whose copies of overlays
/// (`side_path`) would hold a drive's overlay folder or delta file, which
/// the save's `delete` would take away, or that `save` would copy into
/// the overlay folder it copies (`all` as `save` has it). Called before
/// anything is deleted or written.
pub fn check(cpu: &Cpu, state: &Path, all: bool) -> Result<(), String> {
    for info in cpu.bus.disk.all_drives() {
        let Some(upper) = &info.overlay else {
            continue;
        };
        let name = format!("drive {}:", drive_key(info.drive));
        for drive in 0..DRIVE_SLOTS {
            let side = side_path(state, &drive_key(drive));
            if inside(upper, &side) {
                return Err(format!(
                    "{}'s overlay ({}) is where the state keeps a copy of an overlay ({}): save the state elsewhere",
                    name,
                    upper.display(),
                    side.display()
                ));
            }
        }
        if copied(&info, all).is_some()
            && inside(&side_path(state, &drive_key(info.drive)), upper)
        {
            return Err(format!(
                "{} is in {}'s overlay folder ({}): save the state outside it",
                state.display(),
                name,
                upper.display()
            ));
        }
    }
    Ok(())
}

/// Copy the overlay folder of each writable folder drive beside the state
/// file `state`, and record the copy's files in the drive's entry of
/// `media`. With `all` false (a slot's save), only the overlays in new
/// folders of the run's are copied. `check` comes first. Returns what the
/// log should say: the copies big enough to matter.
pub fn save(
    cpu: &Cpu,
    state: &Path,
    media: &mut [Medium],
    all: bool,
) -> Result<Vec<String>, String> {
    let mut notes = Vec::new();
    for info in cpu.bus.disk.all_drives() {
        let Some(upper) = copied(&info, all) else {
            continue;
        };
        let key = drive_key(info.drive);
        let Some(medium) = media.iter_mut().find(|m| m.drive == key) else {
            continue;
        };
        let side = side_path(state, &key);
        let name = format!("drive {}:", key);
        let failed = |e: io::Error| {
            format!(
                "{}'s overlay can't be copied to {}: {}",
                name,
                side.display(),
                e
            )
        };
        let bytes = if upper.is_dir() {
            copy_tree(upper, &side).map_err(failed)?
        } else {
            std::fs::create_dir_all(&side).map_err(failed)?;
            0
        };
        medium.overlay_files = Some(record_of(&side));
        if bytes >= LARGE {
            notes.push(format!(
                "{}'s overlay is copied beside the state ({} MB), so the state stands alone",
                name,
                bytes >> 20
            ));
        }
    }
    Ok(notes)
}

/// Whether `path` is the folder `dir` or in it, as far as either can be
/// resolved.
fn inside(path: &Path, dir: &Path) -> bool {
    let resolve = |p: &Path| {
        // What isn't there yet resolves through its nearest folder that is.
        let mut tail = Vec::new();
        let mut at = p.to_path_buf();
        loop {
            if let Ok(found) = std::fs::canonicalize(&at) {
                return tail
                    .into_iter()
                    .rev()
                    .fold(found, |p: PathBuf, n| p.join(n));
            }
            match (at.file_name().map(|n| n.to_os_string()), at.parent()) {
                (Some(name), Some(parent)) => {
                    tail.push(name);
                    at = parent.to_path_buf();
                }
                _ => return std::path::absolute(p).unwrap_or_else(|_| p.to_path_buf()),
            }
        }
    };
    let (path, dir) = (resolve(path), resolve(dir));
    if cfg!(windows) {
        let lower = |p: &Path| PathBuf::from(p.to_string_lossy().to_lowercase());
        lower(&path).starts_with(lower(&dir))
    } else {
        path.starts_with(dir)
    }
}

/// Copy the folder `from` into `to`, made if it isn't there, with each
/// file's modification time and read-only attribute. A link to a folder
/// becomes an empty folder, as `record_of` and a `check_files` record
/// list one without going into it, so a link back up can't loop. A link to
/// a file is left out: what it leads to is no change of the drive's.
/// Returns the bytes copied.
fn copy_tree(from: &Path, to: &Path) -> io::Result<u64> {
    std::fs::create_dir_all(to)?;
    let mut bytes = 0;
    for entry in std::fs::read_dir(from)? {
        let entry = entry?;
        let (source, target) = (entry.path(), to.join(entry.file_name()));
        if entry.file_type()?.is_dir() {
            bytes += copy_tree(&source, &target)?;
        } else if source.is_dir() {
            std::fs::create_dir_all(&target)?;
        } else if !entry.file_type()?.is_symlink() {
            bytes += copy_file(&source, &target)?;
        }
    }
    Ok(bytes)
}

fn copy_file(source: &Path, target: &Path) -> io::Result<u64> {
    let meta = std::fs::metadata(source)?;
    // With the permissions, so a read-only file stays one.
    let bytes = std::fs::copy(source, target)?;
    if let Ok(modified) = meta.modified() {
        let permissions = meta.permissions();
        if permissions.readonly() {
            // Writable for as long as its time is set.
            let mut writable = permissions.clone();
            #[allow(clippy::permissions_set_readonly_false)]
            writable.set_readonly(false);
            std::fs::set_permissions(target, writable)?;
        }
        std::fs::OpenOptions::new()
            .write(true)
            .open(target)?
            .set_modified(modified)?;
        if permissions.readonly() {
            std::fs::set_permissions(target, permissions)?;
        }
    }
    Ok(bytes)
}

/// The files and folders in the host folder `dir`, as `overlay_files`
/// records them: by their paths from it, sorted, a folder's ending in
/// `/`, a file's with its size and SHA-256. A link to a folder is listed
/// as a folder without going into it.
pub fn record_of(dir: &Path) -> Vec<FileEntry> {
    fn walk(dir: &Path, prefix: &str, out: &mut Vec<FileEntry>) {
        let Ok(entries) = std::fs::read_dir(dir) else {
            return;
        };
        for entry in entries.flatten() {
            let path = format!("{}{}", prefix, entry.file_name().to_string_lossy());
            let source = entry.path();
            if source.is_dir() {
                out.push(FileEntry {
                    path: format!("{}/", path),
                    size: None,
                    sha256: None,
                });
                if entry.file_type().is_ok_and(|t| t.is_dir()) {
                    walk(&source, &format!("{}/", path), out);
                }
            } else {
                let size = std::fs::metadata(&source).ok().map(|m| m.len());
                out.push(FileEntry {
                    path,
                    size,
                    sha256: media::file_hash(&source),
                });
            }
        }
    }
    let mut out = Vec::new();
    walk(dir, "", &mut out);
    out.sort_by(|a, b| a.path.cmp(&b.path));
    out
}

/// Where a load puts a drive's overlay.
#[derive(Debug)]
pub struct Placement {
    pub drive: u8,
    /// The folder the drive's overlay is mounted from after the load.
    pub folder: PathBuf,
    /// The copy beside the state to put in `folder`, if the state carries
    /// one and the folder doesn't hold it yet.
    from: Option<PathBuf>,
    /// Whether the load made `folder` (it wasn't there), and so takes it
    /// away again if the load fails.
    made: bool,
}

/// The number of the drive with the key `key` (`C`, or `2`).
fn drive_of(key: &str) -> Option<u8> {
    (0..DRIVE_SLOTS).find(|&d| drive_key(d) == key)
}

/// Where the overlays of the state file `state` go, from its `media` and
/// the load's `overlays` (by drive number, absolute paths). A drive whose
/// overlay the state carries (`overlay_files`) gets the folder `overlays`
/// names, or a new folder of this run's: its copy beside the state must be
/// as recorded, and a folder named that holds files must hold the same.
/// A drive whose overlay the state doesn't carry (one saved by an older
/// rust-dos, or a slot) is mounted with the folder `overlays` names as it
/// is, and its entry in `media` takes that folder, as `folders` does.
/// Nothing is written: `put` does that once the load goes ahead.
pub fn plan(
    state: &Path,
    media: Option<&mut [Medium]>,
    overlays: &[(u8, PathBuf)],
) -> Result<Vec<Placement>, String> {
    let Some(media) = media else {
        return match overlays.first() {
            Some(_) => {
                Err("the state doesn't record its media, so overlays can't be taken".to_string())
            }
            None => Ok(Vec::new()),
        };
    };
    for (drive, _) in overlays {
        let key = drive_key(*drive);
        let has_overlay = media
            .iter()
            .any(|m| m.drive == key && m.folder.is_some() && m.overlay.is_some());
        if !has_overlay {
            return Err(format!(
                "drive {}: has no overlay folder in the state; overlays takes only those",
                key
            ));
        }
    }
    // Each folder named is a drive's alone, and none holds a copy beside
    // the state or is in one: the drive would write in it.
    let sides: Vec<PathBuf> = media
        .iter()
        .filter(|m| m.overlay_files.is_some())
        .map(|m| side_path(state, &m.drive))
        .collect();
    let overlap = |a: &Path, b: &Path| inside(a, b) || inside(b, a);
    for (i, (drive, folder)) in overlays.iter().enumerate() {
        let name = format!("drive {}:", drive_key(*drive));
        if let Some(side) = sides.iter().find(|side| overlap(folder.as_path(), side.as_path())) {
            return Err(format!(
                "{}'s overlay can't go in {}: it holds the state's copy {}",
                name,
                folder.display(),
                side.display()
            ));
        }
        let shared = overlays[..i]
            .iter()
            .find(|(_, f)| overlap(folder.as_path(), f.as_path()));
        if let Some((other, _)) = shared {
            return Err(format!(
                "{}'s overlay can't go in {}: drive {}:'s goes there",
                name,
                folder.display(),
                drive_key(*other)
            ));
        }
    }
    let mut out = Vec::new();
    for medium in media.iter_mut() {
        let Some(drive) = drive_of(&medium.drive) else {
            continue;
        };
        let named = overlays
            .iter()
            .find(|(d, _)| *d == drive)
            .map(|(_, folder)| folder.clone());
        let name = format!("drive {}:", medium.drive);
        let Some(record) = &medium.overlay_files else {
            if let Some(folder) = named {
                if !folder.is_dir() {
                    return Err(format!(
                        "{} isn't a folder, so {}'s overlay can't be taken from it",
                        folder.display(),
                        name
                    ));
                }
                medium.overlay = Some(media::shown_folder(&folder));
                out.push(Placement {
                    drive,
                    folder,
                    from: None,
                    made: false,
                });
            }
            continue;
        };
        let side = side_path(state, &medium.drive);
        if !side.is_dir() {
            return Err(format!(
                "the state keeps {}'s overlay in {}, which isn't there: copy it with the state",
                name,
                side.display()
            ));
        }
        let copy = record_of(&side);
        if &copy != record {
            let mut error = format!(
                "the state's copy of {}'s overlay ({}) changed since the save",
                name,
                side.display()
            );
            if let Some(first) = media::file_differences(&name, record, &copy).first() {
                error.push_str(&format!(": {}", first));
            }
            return Err(error);
        }
        let Some(folder) = named else {
            let folder = fresh(state, &medium.drive)?;
            out.push(Placement {
                drive,
                folder,
                from: Some(side),
                made: true,
            });
            continue;
        };
        if let Some(below) = &medium.folder
            && (inside(&folder, Path::new(below)) || inside(Path::new(below), &folder))
        {
            return Err(format!(
                "{}'s overlay can't go in {}, the folder below it",
                name,
                folder.display()
            ));
        }
        if folder.exists() && !folder.is_dir() {
            return Err(format!(
                "{} isn't a folder, so {}'s overlay can't go in it",
                folder.display(),
                name
            ));
        }
        let empty = std::fs::read_dir(&folder).map_or(true, |mut entries| entries.next().is_none());
        if !empty {
            let there = record_of(&folder);
            if &there != record {
                let mut error = format!(
                    "{} holds other files than the state's copy of {}'s overlay, so it wasn't written",
                    folder.display(),
                    name
                );
                if let Some(first) = media::file_differences(&name, record, &there).first() {
                    error.push_str(&format!(": {}", first));
                }
                return Err(error);
            }
        }
        let made = !folder.exists();
        out.push(Placement {
            drive,
            folder,
            from: empty.then_some(side),
            made,
        });
    }
    Ok(out)
}

/// The files `walk` would find on the drive whose overlay the state
/// carries: those of the folder `below` with the copy `side`'s changes.
pub fn shown_files(
    below: &Path,
    side: &Path,
    state: &Path,
    guard: &HostGuard,
) -> Option<Vec<FileEntry>> {
    let overlay = crate::overlay::Overlay::guarded(
        Box::new(crate::overlay::Folder::new(below.to_path_buf(), guard.clone())),
        Some(side.to_path_buf()),
        guard.clone(),
    );
    // A layer is this thread's alone (hostfs.rs), as a drive's is.
    #[allow(clippy::arc_with_non_send_sync)]
    let layer = crate::hostfs::add_layer(std::sync::Arc::new(overlay.ok()?));
    Some(media::files_of(layer.root(), &[below, side], state))
}

/// The copy beside the state `state` of the overlay of `drive`, if the
/// state's `media` record one.
pub fn carried(state: &Path, media: &[Medium], drive: &str) -> Option<PathBuf> {
    media
        .iter()
        .any(|m| m.drive == drive && m.overlay_files.is_some())
        .then(|| side_path(state, drive))
}

/// Put each copy in its folder. On an error, what was put is taken away
/// again.
pub fn put(placements: &[Placement]) -> Result<(), String> {
    for (i, placement) in placements.iter().enumerate() {
        let Some(from) = &placement.from else {
            continue;
        };
        if let Err(e) = copy_tree(from, &placement.folder) {
            undo(&placements[..=i]);
            return Err(format!(
                "the overlay can't be put in {}: {}",
                placement.folder.display(),
                e
            ));
        }
    }
    Ok(())
}

/// Take away what `put` put: the folders it made, and the files it put in
/// folders that were empty.
pub fn undo(placements: &[Placement]) {
    for placement in placements.iter().filter(|p| p.from.is_some()) {
        if placement.made {
            let _ = std::fs::remove_dir_all(&placement.folder);
        } else if let Ok(entries) = std::fs::read_dir(&placement.folder) {
            for entry in entries.flatten() {
                let path = entry.path();
                let _ = if path.is_dir() {
                    std::fs::remove_dir_all(&path)
                } else {
                    std::fs::remove_file(&path)
                };
            }
        }
    }
}

/// The folder of this run's overlays put there by loads that named none,
/// which goes when the emulator ends (`remove_fresh`). Its name has the
/// time besides the process ID: each run of the Flatpak numbers its own
/// processes, so two can have the same ID, and they share one temporary
/// folder, so the one that ends would delete the other's overlays.
fn fresh_root() -> PathBuf {
    static NAME: OnceLock<String> = OnceLock::new();
    let name = NAME.get_or_init(|| {
        let time = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |t| t.as_nanos());
        format!("rust-dos-overlays-{}-{:x}", std::process::id(), time)
    });
    crate::hostdirs::temp_dir().join(name)
}

/// A new folder, not there yet, for the overlay of the drive with the key
/// `key` from the state file `state`.
fn fresh(state: &Path, key: &str) -> Result<PathBuf, String> {
    let stem = state
        .file_stem()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_else(|| "state".to_string());
    let root = fresh_root();
    (1..10_000)
        .map(|n| match n {
            1 => root.join(format!("{}.{}", stem, key)),
            n => root.join(format!("{}.{}.{}", stem, key, n)),
        })
        .find(|p| !p.exists())
        .ok_or_else(|| {
            format!(
                "no new folder for drive {}:'s overlay in {}",
                key,
                root.display()
            )
        })
}

/// Delete the overlays loads put in new folders of this run's.
pub fn remove_fresh() {
    let _ = std::fs::remove_dir_all(fresh_root());
}

#[cfg(test)]
mod tests {
    use super::*;

    fn dir(name: &str) -> PathBuf {
        let dir = crate::test_dir::path(name);
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn medium(below: &Path, upper: &Path, record: Option<Vec<FileEntry>>) -> Medium {
        Medium {
            drive: "C".into(),
            kind: "hdd".into(),
            folder: Some(below.display().to_string()),
            overlay: Some(upper.display().to_string()),
            overlay_files: record,
            ..Default::default()
        }
    }

    /// A state's copy of an overlay, beside it: `a.C.overlay` with a save
    /// game in a folder.
    fn saved(root: &Path) -> (PathBuf, Vec<FileEntry>) {
        let state = root.join("a.state");
        let side = side_path(&state, "C");
        std::fs::create_dir_all(side.join("SAVES")).unwrap();
        std::fs::write(side.join("SAVES").join("GAME1.SAV"), "level 3").unwrap();
        (state, record_of(&side))
    }

    #[test]
    fn the_copy_keeps_the_files_their_times_and_read_only_attributes() {
        let root = dir("overlay_copy");
        let from = root.join("up");
        std::fs::create_dir_all(from.join("SAVES")).unwrap();
        let file = from.join("SAVES").join("GAME1.SAV");
        std::fs::write(&file, "level 3").unwrap();
        let time = std::time::SystemTime::UNIX_EPOCH + std::time::Duration::from_secs(800_000_000);
        std::fs::OpenOptions::new()
            .write(true)
            .open(&file)
            .unwrap()
            .set_modified(time)
            .unwrap();
        let mut read_only = std::fs::metadata(&file).unwrap().permissions();
        read_only.set_readonly(true);
        std::fs::set_permissions(&file, read_only).unwrap();
        let to = root.join("copy");
        assert_eq!(copy_tree(&from, &to).unwrap(), 7);
        let copied = std::fs::metadata(to.join("SAVES").join("GAME1.SAV")).unwrap();
        assert_eq!(
            (copied.modified().unwrap(), copied.permissions().readonly()),
            (time, true)
        );
        assert_eq!(record_of(&from), record_of(&to));
        let paths: Vec<String> = record_of(&to).into_iter().map(|f| f.path).collect();
        assert_eq!(paths, ["SAVES/", "SAVES/GAME1.SAV"]);
        for f in [&file, &to.join("SAVES").join("GAME1.SAV")] {
            let mut writable = std::fs::metadata(f).unwrap().permissions();
            #[allow(clippy::permissions_set_readonly_false)]
            writable.set_readonly(false);
            std::fs::set_permissions(f, writable).unwrap();
        }
    }

    #[test]
    fn a_load_puts_the_copy_in_a_new_or_empty_folder_and_takes_one_that_holds_it() {
        let root = dir("overlay_plan");
        let (state, record) = saved(&root);
        let below = root.join("c");
        std::fs::create_dir_all(&below).unwrap();
        let mut media = vec![medium(&below, &root.join("gone"), Some(record.clone()))];
        // Not there: made.
        let target = root.join("up");
        let placed = plan(&state, Some(&mut media), &[(2, target.clone())]).unwrap();
        put(&placed).unwrap();
        assert_eq!(record_of(&target), record);
        // Holding the same files: taken as it is.
        let placed = plan(&state, Some(&mut media), &[(2, target.clone())]).unwrap();
        assert!(placed[0].from.is_none(), "{:?}", placed);
        // Empty: filled, and emptied again by `undo`.
        let empty = root.join("empty");
        std::fs::create_dir_all(&empty).unwrap();
        let placed = plan(&state, Some(&mut media), &[(2, empty.clone())]).unwrap();
        put(&placed).unwrap();
        assert_eq!(record_of(&empty), record);
        undo(&placed);
        assert!(empty.is_dir() && record_of(&empty).is_empty());
        // Holding other files: refused, and nothing is written.
        std::fs::write(empty.join("X.DAT"), "x").unwrap();
        let refused = plan(&state, Some(&mut media), &[(2, empty.clone())]).unwrap_err();
        assert!(refused.contains("holds other files"), "{}", refused);
        // The folder below, or the copy itself: refused.
        assert!(plan(&state, Some(&mut media), &[(2, below.clone())]).is_err());
        assert!(plan(&state, Some(&mut media), &[(2, side_path(&state, "C"))]).is_err());
        // No folder named: a new one of this run's.
        let placed = plan(&state, Some(&mut media), &[]).unwrap();
        assert!(
            placed[0].folder.starts_with(fresh_root()) && !placed[0].folder.exists(),
            "{:?}",
            placed
        );
    }

    #[test]
    fn two_drives_cannot_have_their_overlays_in_one_folder() {
        let root = dir("overlay_shared");
        let (state, record) = saved(&root);
        let below = root.join("c");
        let mut d = medium(&below, &root.join("old"), None);
        d.drive = "D".into();
        let mut media = vec![medium(&below, &root.join("gone"), Some(record)), d];
        let up = root.join("up");
        std::fs::create_dir_all(&up).unwrap();
        let refused = plan(&state, Some(&mut media), &[(2, up.clone()), (3, up)]).unwrap_err();
        assert!(refused.contains("drive C:'s goes there"), "{}", refused);
    }

    #[test]
    fn a_copy_that_changed_or_is_gone_is_refused() {
        let root = dir("overlay_changed");
        let (state, record) = saved(&root);
        let mut media = vec![medium(&root, &root.join("gone"), Some(record))];
        let side = side_path(&state, "C");
        std::fs::write(side.join("SAVES").join("GAME1.SAV"), "level 4").unwrap();
        let refused = plan(&state, Some(&mut media), &[]).unwrap_err();
        assert!(refused.contains("changed since the save"), "{}", refused);
        std::fs::remove_dir_all(&side).unwrap();
        let refused = plan(&state, Some(&mut media), &[]).unwrap_err();
        assert!(
            refused.contains("a.C.overlay") && refused.contains("isn't there"),
            "{}",
            refused
        );
    }

    #[test]
    fn a_state_without_the_copy_takes_the_folder_named_as_it_is() {
        let root = dir("overlay_old");
        let state = root.join("a.state");
        let mut media = vec![medium(&root.join("c"), &root.join("old"), None)];
        // Nothing named: the folder the state records, as before.
        assert!(plan(&state, Some(&mut media), &[]).unwrap().is_empty());
        let named = root.join("named");
        assert!(
            plan(&state, Some(&mut media), &[(2, named.clone())]).is_err(),
            "not a folder"
        );
        std::fs::create_dir_all(&named).unwrap();
        let placed = plan(&state, Some(&mut media), &[(2, named.clone())]).unwrap();
        assert!(placed[0].from.is_none());
        assert_eq!(media[0].overlay, Some(media::shown_folder(&named)));
        // A drive without an overlay isn't one `overlays` takes.
        media[0].overlay = None;
        assert!(plan(&state, Some(&mut media), &[(2, named)]).is_err());
    }
}
