//! The disks of a booted system's state files. Its memory holds what it
//! read of its disks, so a state of it is only whole with the disks as they
//! were. Each disk the system has goes beside the state file, and loading
//! the state puts it back, unless the disk's journal still reaches back to
//! the state (the same run, `DiskImage::revert_to`):
//!
//! - A disk whose changes go to a delta file over an image left as it is
//!   (`diskdelta`: a hard disk image's by default, beside it, or in the
//!   `-overlay` folder) keeps only its changes: a copy of the delta file,
//!   `slot1.C.rdelta` for `slot1.state` (`slot1.2.rdelta` for the disk
//!   mounted as 2). Its header names the image they are over, with the
//!   image's size, modification time and a hash of its start and end, and
//!   a load puts the changes back only over that image, under a delta file
//!   again.
//! - Any other disk (`-inplace`, a floppy, or one held in memory) is
//!   copied whole: `slot1.C.img`. On a filesystem that shares data between
//!   files (btrfs, XFS), a copy takes no time and no room.

use crate::cpu::Cpu;
use crate::disk::{DRIVE_SLOTS, drive_key, drive_name};
use crate::diskimage::SavedDisk;
use std::path::{Path, PathBuf};

/// What follows the name of a disk's file while its state file isn't
/// written yet (`Staged`).
pub const STAGED: &str = ".new";

/// Where the copy of the whole disk in `drive` goes for the state file
/// `state`.
pub fn copy_path(state: &Path, drive: u8) -> PathBuf {
    copy_path_of(state, &drive_key(drive))
}

/// `copy_path` of the drive with the key `key` (`C`, or `2` for a disk
/// mounted by number).
pub fn copy_path_of(state: &Path, key: &str) -> PathBuf {
    state.with_extension(format!("{}.img", key))
}

/// Where the changes of the disk in `drive` go for the state file `state`,
/// if they go to a delta file.
pub fn changes_path(state: &Path, drive: u8) -> PathBuf {
    changes_path_of(state, &drive_key(drive))
}

/// `changes_path` of the drive with the key `key`.
pub fn changes_path_of(state: &Path, key: &str) -> PathBuf {
    state.with_extension(format!("{}.rdelta", key))
}

/// What the state file `state` keeps of the disk in `drive`, if anything.
pub fn saved(state: &Path, drive: u8) -> Option<SavedDisk> {
    saved_of(state, &drive_key(drive))
}

/// `saved` of the drive with the key `key`. A save deletes both kinds
/// before its own go in place (`Staged::put`), but an older Rust-DOS
/// deletes only the whole copy before it writes one: where both are there,
/// the changes are of an earlier save, and the copy is the state's.
pub fn saved_of(state: &Path, key: &str) -> Option<SavedDisk> {
    let copy = copy_path_of(state, key);
    if copy.is_file() {
        return Some(SavedDisk::Whole(copy));
    }
    let changes = changes_path_of(state, key);
    changes.is_file().then_some(SavedDisk::Changes(changes))
}

/// Whether the disk in `drive` keeps a journal: a booted system's, which
/// its states keep.
pub fn journaling(cpu: &Cpu, drive: u8) -> bool {
    cpu.bus.disk.bios_image(drive).is_some_and(|disk| disk.journaling())
}

/// The drives whose disks keep journals: a booted system's.
fn journaled(cpu: &Cpu) -> Vec<u8> {
    (0..DRIVE_SLOTS).filter(|&d| journaling(cpu, d)).collect()
}

/// A booted system's disks, written for a state file that isn't there yet:
/// each is beside it, with `.new` after its name (`slot1.C.rdelta.new`),
/// and the state file there now and its disks are as they were. `put`
/// puts the new ones in place. Dropped without it, they are deleted.
#[must_use]
#[derive(Debug)]
pub struct Staged {
    state: PathBuf,
    /// Where the disks go, less those `put` has put there.
    disks: Vec<PathBuf>,
}

impl Staged {
    /// Put the disks in the place of those kept beside the state file
    /// there. If there are any of either, the state file is deleted first:
    /// the new one is renamed into place after this (`slots::write_file`),
    /// so a save stopped in between leaves no state file beside disks that
    /// aren't its own.
    pub fn put(mut self) -> Result<(), String> {
        let old: Vec<PathBuf> = files(&self.state).filter(|p| p.is_file()).collect();
        if self.disks.is_empty() && old.is_empty() {
            return Ok(());
        }
        for path in std::iter::once(&self.state).chain(&old) {
            remove(path)?;
        }
        while let Some(disk) = self.disks.last() {
            std::fs::rename(staged_path(disk), disk)
                .map_err(|e| format!("{}: {}", disk.display(), e))?;
            self.disks.pop();
        }
        Ok(())
    }
}

impl Drop for Staged {
    fn drop(&mut self) {
        for disk in &self.disks {
            let _ = std::fs::remove_file(staged_path(disk));
        }
    }
}

/// Write the disks of the booted system for a new state file at `state`,
/// as they are now, when its state was just taken. Returns them, for
/// `slots::write_file` to put in place, and what the log should say of
/// them: the disks copied whole for `-inplace` that are big enough for
/// the copy to matter.
pub fn stage(cpu: &Cpu, state: &Path) -> Result<(Staged, Vec<String>), String> {
    if let Some(dir) = state.parent() {
        std::fs::create_dir_all(dir).map_err(|e| format!("{}: {}", dir.display(), e))?;
    }
    // What a save that was cut short left.
    for path in files(state) {
        remove(&staged_path(&path))?;
    }
    let mut staged = Staged {
        state: state.to_path_buf(),
        disks: Vec::new(),
    };
    let mut notes = Vec::new();
    for drive in journaled(cpu) {
        let disk = cpu.bus.disk.bios_image(drive).expect("a journaled drive has a disk");
        let (whole, changes) = (copy_path(state, drive), changes_path(state, drive));
        let saved = disk.save(&staged_path(&whole), &staged_path(&changes))?;
        staged.disks.push(match &saved {
            SavedDisk::Whole(_) => whole,
            SavedDisk::Changes(_) => changes,
        });
        let mb = (disk.sectors() * crate::diskimage::SECTOR_SIZE as u64) >> 20;
        // Only -inplace is undone by mounting without it: a disk made in
        // memory (a shared folder's, mostly holes), a read-only one and
        // one with no room for a delta file beside it are copied whole too.
        let in_place = cpu
            .bus
            .disk
            .drive_info(drive)
            .and_then(|info| info.mount)
            .is_some_and(|spec| spec.opts.in_place);
        if matches!(saved, SavedDisk::Whole(_)) && in_place && mb >= 64 {
            notes.push(format!(
                "drive {}'s disk is written in place, so the state has a copy of all of it \
                 ({} MB): mounted without -inplace, it would keep only the disk's changes",
                drive_name(drive),
                mb
            ));
        }
    }
    Ok((staged, notes))
}

/// `stage` the disks and `put` them in place at once, for a state whose
/// file isn't written with `slots::write_file`.
pub fn save_copies(cpu: &Cpu, state: &Path) -> Result<Vec<String>, String> {
    let (staged, notes) = stage(cpu, state)?;
    staged.put()?;
    Ok(notes)
}

/// Offer the drives the disks kept beside the state file `state`, for
/// loading it: once it has mounted them as it had them (`withdraw` after).
pub fn offer_copies(cpu: &mut Cpu, state: &Path) {
    cpu.bus.disk.copies_from = Some(state.to_path_buf());
}

/// Take back the disks offered that a load didn't use.
pub fn withdraw(cpu: &mut Cpu) {
    cpu.bus.disk.copies_from = None;
    for drive in 0..DRIVE_SLOTS {
        if let Some(disk) = cpu.bus.disk.bios_image(drive) {
            disk.offer_replacement(None);
        }
    }
}

/// Every file a state file at `state` can keep a disk in.
fn files(state: &Path) -> impl Iterator<Item = PathBuf> {
    (0..DRIVE_SLOTS).flat_map(move |d| [copy_path(state, d), changes_path(state, d)])
}

/// Where the disk that goes to `path` is until its state file is written
/// (`Staged`).
fn staged_path(path: &Path) -> PathBuf {
    crate::diskdelta::with_suffix(path, STAGED)
}

/// Delete the file at `path`, if it is there.
fn remove(path: &Path) -> Result<(), String> {
    match std::fs::remove_file(path) {
        Err(e) if e.kind() != std::io::ErrorKind::NotFound => {
            Err(format!("{}: {}", path.display(), e))
        }
        _ => Ok(()),
    }
}

/// Delete the state file `state`, then the disks kept beside it: stopped
/// or failing part way, it leaves no state file without its disks.
pub fn delete_state(state: &Path) -> Result<(), String> {
    std::fs::remove_file(state).map_err(|e| format!("{}: {}", state.display(), e))?;
    delete_copies(state);
    Ok(())
}

/// Delete the disks kept beside the state file `state`, and any that a
/// save that was cut short left for it.
pub fn delete_copies(state: &Path) {
    for path in files(state) {
        let _ = std::fs::remove_file(staged_path(&path));
        let _ = std::fs::remove_file(path);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::diskimage::DiskImage;
    use crate::savestate::slots::write_file;

    /// A state an older Rust-DOS saved over one of this one's has its
    /// whole copy beside the changes of the earlier save: the copy is the
    /// state's.
    #[test]
    fn a_whole_copy_wins_over_changes_left_from_an_earlier_save() {
        let dir = crate::test_dir::path("saved_disks");
        std::fs::create_dir_all(&dir).unwrap();
        let state = dir.join("slot1.state");
        delete_copies(&state);
        assert_eq!(saved(&state, 2), None);
        let changes = changes_path(&state, 2);
        std::fs::write(&changes, b"changes").unwrap();
        assert_eq!(saved(&state, 2), Some(SavedDisk::Changes(changes)));
        let copy = copy_path(&state, 2);
        std::fs::write(&copy, b"copy").unwrap();
        assert_eq!(saved(&state, 2), Some(SavedDisk::Whole(copy)));
        delete_copies(&state);
        assert_eq!(saved(&state, 2), None);
    }

    /// A machine whose disk in C: keeps a journal, as a booted system's
    /// does, and where a test's state goes.
    fn machine(name: &str) -> (Box<Cpu>, PathBuf) {
        let dir = crate::test_dir::path(name);
        std::fs::create_dir_all(&dir).unwrap();
        let mut cpu = Cpu::new(dir.clone());
        let disk = DiskImage::blank_hard_disk("c.img", 8 << 20, None).unwrap();
        cpu.bus
            .mount_disk_image(2, disk, Default::default())
            .unwrap();
        cpu.bus.disk.bios_image(2).unwrap().keep_journal(true);
        (cpu, dir.join("slot1.state"))
    }

    /// Write an old state at `state`, with C:'s changes beside it, which
    /// are at the path returned.
    fn old_state(state: &Path) -> PathBuf {
        let changes = changes_path(state, 2);
        std::fs::write(state, b"old state").unwrap();
        std::fs::write(&changes, b"old changes").unwrap();
        changes
    }

    #[test]
    fn a_save_replaces_the_state_and_its_disks() {
        let (cpu, state) = machine("staged_disks_put");
        let changes = old_state(&state);
        let (staged, _) = stage(&cpu, &state).unwrap();
        let copy = copy_path(&state, 2);
        assert!(staged_path(&copy).is_file());
        assert_eq!(std::fs::read(&state).unwrap(), b"old state");
        assert_eq!(saved(&state, 2), Some(SavedDisk::Changes(changes.clone())));
        write_file(&state, b"new state", staged).unwrap();
        assert_eq!(std::fs::read(&state).unwrap(), b"new state");
        assert_eq!(saved(&state, 2), Some(SavedDisk::Whole(copy.clone())));
        assert!(!changes.exists(), "the old state's changes are gone");
        assert!(!staged_path(&copy).exists());
    }

    /// A save that can't write its files leaves the old state whole with
    /// its disks.
    #[test]
    fn a_save_that_fails_keeps_the_old_state_and_its_disks() {
        let (cpu, state) = machine("staged_disks_failed");
        let changes = old_state(&state);
        let (staged, _) = stage(&cpu, &state).unwrap();
        // The state can't be written: a folder has its place.
        std::fs::create_dir_all(state.with_extension("partial")).unwrap();
        assert!(write_file(&state, b"new state", staged).is_err());
        assert_eq!(std::fs::read(&state).unwrap(), b"old state");
        assert_eq!(std::fs::read(&changes).unwrap(), b"old changes");
        assert_eq!(saved(&state, 2), Some(SavedDisk::Changes(changes)));
        assert!(!staged_path(&copy_path(&state, 2)).exists());
    }

    /// The old state file is deleted before its disks, so there is none
    /// beside the new ones until the new one is in place. One that can't
    /// be deleted keeps its disks.
    #[test]
    fn the_old_state_file_goes_before_its_disks() {
        let (cpu, state) = machine("staged_disks_order");
        let changes = old_state(&state);
        save_copies(&cpu, &state).unwrap();
        assert!(!state.exists());
        let copy = copy_path(&state, 2);
        assert!(copy.is_file() && !changes.exists());
        // A folder can't be deleted as a file.
        std::fs::create_dir_all(&state).unwrap();
        std::fs::write(&changes, b"old changes").unwrap();
        assert!(save_copies(&cpu, &state).is_err());
        assert!(copy.is_file() && changes.is_file());
        assert!(!staged_path(&copy).exists());
        assert!(delete_state(&state).is_err());
        assert!(copy.is_file() && changes.is_file());
    }

    /// A state without disks, of a machine with none to write, stays until
    /// the new one is renamed over it.
    #[test]
    fn a_state_without_disks_stays_until_it_is_replaced() {
        let dir = crate::test_dir::path("staged_disks_none");
        std::fs::create_dir_all(&dir).unwrap();
        let cpu = Cpu::new(dir.clone());
        let state = dir.join("slot1.state");
        std::fs::write(&state, b"old state").unwrap();
        // A disk that a save that was cut short left.
        let left = staged_path(&copy_path(&state, 2));
        std::fs::write(&left, b"cut short").unwrap();
        save_copies(&cpu, &state).unwrap();
        assert_eq!(std::fs::read(&state).unwrap(), b"old state");
        assert!(!left.exists());
    }
}
