//! The drives' and open files' part of a save state. The drives are saved
//! as they were mounted, with their current directories and the disk in
//! them; open files by their paths, access modes and positions, so a
//! loaded state opens them again. What the files and disk images hold is
//! the host's and isn't saved: a file changed since the state was saved
//! reads as it is now, and one gone leaves its handle closed.
//!
//! The disks mounted by number come after the rest, and only when there
//! are any, so states of machines without them load as they did.

use super::{
    CharDevice, DRIVE_C, DRIVE_SLOTS, DiskController, Drive, LASTDRIVE, MountOptions, OpenData,
    OpenFile, Overlaid, drive_name,
};
use super::{DriveKind, FileData, FileId, Storage};
use crate::beside::Opening;
use crate::diskimage::{DiskImage, SavedDisk};
use crate::mount::{MountSpec, display_host_path, mount_spec_value, parse_mount_spec, tokenize};
use crate::savestate::owners::Owners;
use crate::savestate::{Reader, Result, State, StateError, Writer};
use std::cell::Cell;
use std::path::{Path, PathBuf};
use std::rc::Rc;

crate::state_enum!(CharDevice {
    CharDevice::Nul, CharDevice::Con, CharDevice::Emm, CharDevice::Com1, CharDevice::Com2, CharDevice::Com3,
    CharDevice::Com4, CharDevice::Prn, CharDevice::Pipe,
});

/// An open file as saved: its entry in the file table and how many
/// handles refer to it. The handles themselves are in the processes'
/// PSPs, in memory.
#[derive(Default)]
struct SavedFile {
    sft: u16,
    refs: u16,
    fcb: bool,
    drive: u8,
    owner: u16,
    key: u64,
    path: String,
    mode: u8,
    device: Option<CharDevice>,
    position: u64,
}

crate::state_fields!(SavedFile { sft, refs, fcb, drive, owner, key, path, mode, device, position });

/// Files open on CD images, which hold their discs (`files_on_discs`).
#[derive(Default)]
pub(crate) struct FilesOnDiscs(Vec<(FileId, FileData)>);

/// The disc of an open file on a CD image that isn't the one in the file's
/// drive (`DiskController::close_drive_files`).
#[derive(Clone, Default)]
pub(crate) struct SavedDisc {
    sft: u16,
    /// The file's full path in DOS names (`FileId::Disc`).
    name: String,
    /// The image among those of the drive, if it is one of them, and its
    /// host path, or its path in an archive.
    index: Option<u32>,
    image: String,
}

crate::state_fields!(SavedDisc { sft, name, index, image });

/// A drive that discs joined (`DiskController::saved_joined`).
#[derive(Clone, Default)]
pub(crate) struct JoinedDiscs {
    drive: u8,
    /// The drive's mount as it was asked for.
    mount: String,
    /// Its images, and whether it was mounted from them.
    images: Vec<(PathBuf, bool)>,
    /// The files that were opened with them (beside.rs).
    beside: Vec<PathBuf>,
}

crate::state_fields!(JoinedDiscs { drive, mount, images, beside });

/// What a state keeps of a disk image that a booted system writes to: its
/// path as people know it, the file on the host that gets what is written
/// (the image, its delta file, or its copy in an overlay folder; empty for
/// a disk that can't be written), and for a floppy the hash of what it held
/// when it was mounted (`DiskImage::as_mounted`).
#[derive(Clone, Default)]
pub(crate) struct SavedImage {
    drive: u8,
    image: PathBuf,
    written: PathBuf,
    hash: Option<Vec<u8>>,
}

crate::state_fields!(SavedImage { drive, image, written, hash });

/// A drive as a state has it.
struct SavedDrive {
    /// As it was asked for.
    mount: Option<String>,
    /// The mount of the image in it alone, for one that joined its own.
    joiner: Option<String>,
    dir: String,
    image: usize,
    changed: bool,
}

impl SavedDrive {
    /// `drive` as the state has it, None for one that it hasn't. `joined`
    /// has the drives that discs joined.
    fn read(drive: u8, joined: &[JoinedDiscs], r: &mut Reader) -> Result<Option<Self>> {
        let mut present = false;
        present.load(r)?;
        if !present {
            return Ok(None);
        }
        let mut saved = SavedDrive {
            mount: None,
            joiner: None,
            dir: String::new(),
            image: 0,
            changed: false,
        };
        saved.mount.load(r)?;
        saved.dir.load(r)?;
        saved.image.load(r)?;
        saved.changed.load(r)?;
        // A disc that joined the drive's is in: the drive is mounted as it
        // was asked for, and then the disc goes in (`put_discs`).
        if let Some(joined) = joined.iter().find(|joined| joined.drive == drive)
            && saved.mount.as_ref().is_some_and(|mount| *mount != joined.mount)
        {
            saved.joiner = saved.mount.replace(joined.mount.clone());
            saved.image = 0;
        }
        Ok(Some(saved))
    }

    /// Its mount as `drive`, if a path in it may be in a drive's own view.
    fn view_spec(&self, drive: u8) -> Option<MountSpec> {
        let text = self.mount.as_ref()?;
        // `tokenize` takes quotes out of a word.
        if !text.replace('"', "").contains("layer") {
            return None;
        }
        let cwd = std::env::current_dir().unwrap_or_else(|_| "/".into());
        parse_mount_spec(drive, &tokenize(text).ok()?, &cwd, None).ok()
    }
}

/// What a load replaced (`DiskController::replaced`): a drive, or the disk
/// in one that changes between images. A load keeps few of them, and for
/// its own time only.
#[allow(clippy::large_enum_variant)]
pub(super) enum Replaced {
    Drive(u8, Option<Drive>),
    Disk {
        drive: u8,
        storage: Storage,
        image: usize,
        label: String,
        read_only: bool,
        beside: Vec<PathBuf>,
    },
    /// The images that a drive changes between.
    Images {
        drive: u8,
        images: Vec<PathBuf>,
        own: Option<Vec<PathBuf>>,
        image: usize,
        beside: Vec<PathBuf>,
    },
    /// A drive that had no disk made of its folder, and has one now.
    Shared(u8),
    /// How the free space of the drive on a folder was found.
    Tree(PathBuf, super::host_dir::Tree),
    /// What the machine was given before the load.
    Rights(crate::host_guard::Rights),
}

/// Set in `SavedFile::refs` for a file a create call left to empty on its
/// first use, which hasn't come: older states load with it clear.
const EMPTY_ON_USE: u16 = 0x8000;
/// The same for a device in raw mode (`OpenFile::raw`).
const RAW: u16 = 0x4000;

impl DiskController {
    pub(crate) fn save_state(&self, w: &mut Writer) {
        // Whether EMMXXXX0 is there comes with the configuration.
        // The copy of the file table in memory is saved with the memory.
        let DiskController {
            open_files,
            sft_dirty: _,
            position_dirty: _,
            // In a section of their own, after this one (bus/state.rs).
            locks: _,
            drives,
            current_drive,
            emm_device: _,
            reverts: _,
            copies_from: _,
            folders_from_state: _,
            overlays_from_state: _,
            // In a section of their own, before this one (bus/state.rs).
            images_from_state: _,
            other_images: _,
            replaced: _,
            shared_from_state: _,
            // In a section of their own, before this one (bus/state.rs).
            host_aliases: _,
            aliases_from_state: _,
            discs_from_state: _,
            joined_from_state: _,
            held_discs: _,
            // Told as the drive was mounted.
            notes: _,
            // Told after the call that couldn't list a folder.
            listing_notes: _,
            // The session's: the drives that are mounted from a state give
            // theirs.
            guard: _,
            foreign_state: _,
            // In a section of their own (savestate/owners.rs).
            owners_from_state: _,
            // Made again from the drives as they are mounted.
            media: _,
            // Read again from the host folders. A state loaded in another
            // run judges a folder of many files anew (`Tree`).
            host_dirs: _,
            // The built-in Windows's, which shows them as configured.
            system_files: _,
            // Set only while a call runs (`long_name_call`).
            long_call: _,
            folds_dots: _,
            // Set only while a call runs (`win32_open_call`).
            win32_open: _,
            // Comes with the configuration (`cd_pregap`), and a drive's own
            // `-pregap` with its mount.
            cd_pregap: _,
        } = self;
        current_drive.save(w);
        for index in 0..LASTDRIVE {
            save_drive(index, &drives[index as usize], w);
        }
        self.save_checkpoints(0..LASTDRIVE, w);
        let mut entries: Vec<u16> = open_files.keys().copied().collect();
        entries.sort_unstable();
        entries.len().save(w);
        for sft in entries {
            let open = &open_files[&sft];
            let OpenFile {
                data,
                drive,
                owner,
                path,
                mode,
                refs,
                fcb,
                empty_on_use,
                raw,
                ..
            } = open;
            let (device, position) = match data {
                OpenData::Host(file, _) => (None, file.position().unwrap_or(0)),
                OpenData::Memory(_, pos) | OpenData::Image(_, _, pos) | OpenData::Fat { pos, .. } => (None, pos.get()),
                OpenData::Device(device) => (Some(*device), 0),
            };
            let raw = if *raw { RAW } else { 0 };
            let saved = SavedFile {
                sft,
                refs: *refs | if *empty_on_use { EMPTY_ON_USE } else { 0 } | raw,
                fcb: *fcb,
                drive: *drive,
                owner: *owner,
                key: open.key(),
                path: path.clone(),
                mode: *mode,
                device,
                position,
            };
            saved.save(w);
        }
        if drives[LASTDRIVE as usize..].iter().any(Option::is_some) {
            for index in LASTDRIVE..DRIVE_SLOTS {
                save_drive(index, &drives[index as usize], w);
            }
            self.save_checkpoints(LASTDRIVE..DRIVE_SLOTS, w);
        }
    }

    /// The aliases of host folders a save state keeps, in a section of
    /// their own (`HostAliases::saved`).
    pub(crate) fn saved_aliases(&self) -> Vec<super::SavedFolder> {
        // A folder that can't be listed has no names to keep aliases of.
        self.host_aliases.saved(&self.host_roots(), |dir| self.host_names(dir).unwrap_or_default())
    }

    /// The discs of the open files whose disc isn't in their drive, which a
    /// save state keeps in a section of their own.
    pub(crate) fn saved_discs(&self) -> Vec<SavedDisc> {
        let mut discs: Vec<SavedDisc> = self
            .open_files
            .iter()
            .filter_map(|(&sft, open)| {
                let FileId::Disc(image, name) = &open.id else {
                    return None;
                };
                if !self.disc_out(sft) {
                    return None;
                }
                // By its path where discs joined the drive's: as the state
                // is loaded, it has only what `mount_of` gives.
                let drive = self.drive(open.drive).filter(|d| d.own.is_none());
                let index = drive.and_then(|d| {
                    d.images.iter().position(|i| d.shown(i.clone()) == *image)
                });
                Some(SavedDisc {
                    sft,
                    name: name.clone(),
                    index: index.map(|i| i as u32),
                    image: image.to_string_lossy().into_owned(),
                })
            })
            .collect();
        discs.sort_unstable_by_key(|disc| disc.sft);
        discs
    }

    /// The drives whose images others joined (`set_images`), which a save
    /// state keeps in a section of their own: each drive's mount as it was
    /// asked for, and its images with whether it was mounted from them.
    /// It comes before the drives, which are mounted as it says and then
    /// get their discs (`put_discs`): a disk image goes back into its own
    /// file that way, and not into the one the drive was mounted from.
    pub(crate) fn saved_joined(&self) -> Vec<JoinedDiscs> {
        (0..DRIVE_SLOTS)
            .filter_map(|drive| {
                let d = self.drive(drive)?;
                let own = d.own.as_ref()?;
                let images =
                    d.images.iter().map(|i| (d.shown(i.clone()), own.contains(i))).collect();
                let (mount, beside) = (state_value(d.mount.as_ref()?), d.beside.clone());
                Some(JoinedDiscs { drive, mount, images, beside })
            })
            .collect()
    }

    /// Give `drive`, mounted as a state has it, the discs that had joined
    /// its own there (`saved_joined`), and put in the one the state has in:
    /// `goes_in`, or its own image `image`. This machine's own images stand
    /// for the state's where a copy of the state's goes into them
    /// (`load_drive`).
    fn put_discs(
        &mut self,
        drive: u8,
        joined: Option<&JoinedDiscs>,
        goes_in: Option<PathBuf>,
        image: usize,
    ) -> std::result::Result<(), String> {
        let Some(d) = self.drive(drive).filter(|d| !d.images.is_empty()) else {
            return Ok(());
        };
        if joined.is_none() && d.own.is_none() {
            let at = goes_in.and_then(|image| d.images.iter().position(|i| *i == image));
            let at = at.unwrap_or(image);
            if at < d.images.len() {
                self.select_image(drive, at)?;
            }
            return Ok(());
        }
        let now = d.images[d.image].clone();
        let own = d.own_images().to_vec();
        let goes_in = goes_in.unwrap_or_else(|| own.get(image).unwrap_or(&own[0]).clone());
        let own_images = own.clone();
        let mut rest = own.into_iter();
        let mut discs = Vec::new();
        for (disc, own) in joined.map_or(&[][..], |joined| &joined.images) {
            if *own {
                discs.extend(rest.next());
            } else {
                discs.extend(self.path_here(disc));
            }
        }
        discs.extend(rest);
        if !discs.contains(&goes_in) {
            discs.push(goes_in.clone());
        }
        // A state from elsewhere can name any file of the host. It is
        // refused if it has one in that the machine wasn't given, and loses
        // the others.
        if self.foreign_state {
            let stays = |disc: &PathBuf| {
                own_images.contains(disc) || self.is_given_for(drive, disc).is_ok()
            };
            if !stays(&goes_in) {
                self.is_given_for(drive, &goes_in).map_err(super::mount::advised)?;
            }
            discs.retain(stays);
        }
        let beside = joined.filter(|_| !self.foreign_state).map_or(&[][..], |j| &j.beside);
        // With the one in now, until it is out.
        let with_now: Vec<PathBuf> =
            discs.iter().cloned().chain((!discs.contains(&now)).then_some(now)).collect();
        self.set_images_with(drive, &with_now, beside)?;
        let (images, _) = self.images(drive).unwrap_or_default();
        let Some(at) = images.iter().position(|i| *i == goes_in) else {
            return Err(format!("{} can't go in the drive", display_host_path(&goes_in)));
        };
        self.select_image(drive, at)?;
        self.set_images(drive, &discs)
    }

    /// The open files on CD images and what they read. A load takes the
    /// discs of its files from here, and `savestate::load` hands them back
    /// in `held_discs` to the load that goes back to the machine from
    /// before.
    pub(crate) fn files_on_discs(&self) -> FilesOnDiscs {
        let of_file = |open: &OpenFile| {
            let data = match &open.data {
                OpenData::Image(image, extent, _) => FileData::Image(image.clone(), *extent),
                OpenData::Memory(data, _) => FileData::Memory(data.clone()),
                _ => return None,
            };
            matches!(open.id, FileId::Disc(..)).then(|| (open.id.clone(), data))
        };
        FilesOnDiscs(self.open_files.values().filter_map(of_file).collect())
    }

    /// Open `file` of a state again on its disc, which isn't in the drive.
    /// `before` has the files that the machine had open on CD images: one
    /// of them that is the same file gives its disc. A libretro frontend
    /// may load a state every frame, and an image held in memory has no
    /// path to read it from. `read` keeps the discs read so far, for the
    /// other files on them.
    fn reopen_on_disc(
        &mut self,
        file: &SavedFile,
        disc: &SavedDisc,
        before: &FilesOnDiscs,
        read: &mut Vec<(PathBuf, Storage)>,
    ) -> Option<OpenFile> {
        let of_drive = disc.index.and_then(|i| {
            let drive = self.drive(file.drive)?;
            Some(drive.shown(drive.images.get(i as usize)?.clone()))
        });
        let path = match of_drive {
            Some(path) => path,
            None => self.path_here(Path::new(&disc.image)).ok()?,
        };
        let id = FileId::Disc(path.clone(), disc.name.clone());
        let data = match before.0.iter().find(|(kept, _)| *kept == id) {
            Some((_, data)) => data.clone(),
            None => {
                if !read.iter().any(|(p, _)| *p == path) {
                    let mount = self.drive(file.drive).and_then(|d| d.mount.as_ref());
                    let opts = mount.map(|m| m.opts.clone()).unwrap_or_default();
                    // The state names the image, as it does a drive's.
                    if self.foreign_state {
                        self.guard.check_mount(file.drive, &path, opts.clone()).ok()?;
                    }
                    let storage = Self::cd_out_of_drive(&path, &opts, self.cd_pregap).ok()?;
                    read.push((path.clone(), storage));
                }
                let storage = &read.iter().find(|(p, _)| *p == path)?.1;
                let Storage::Tree { files, image, .. } = storage else {
                    return None;
                };
                FileData::of(files.file(disc.name.get(3..)?)?, image.as_ref())?
            }
        };
        let data = match data {
            FileData::Image(image, extent) => {
                OpenData::Image(image, extent, Rc::new(Cell::new(0)))
            }
            FileData::Memory(data) => OpenData::Memory(data, Rc::new(Cell::new(0))),
            _ => return None,
        };
        Some(self.opened(data, file.drive, file.owner, id, &file.path, file.mode))
    }

    /// The host drives, by number, and their roots.
    fn host_roots(&self) -> Vec<(u8, PathBuf)> {
        (0..DRIVE_SLOTS)
            .filter_map(|drive| Some((drive, self.drive(drive)?.host_root()?.to_path_buf())))
            .collect()
    }

    /// The disks of `drives` that keep journals as they are now: a
    /// checkpoint each.
    fn save_checkpoints(&self, drives: std::ops::Range<u8>, w: &mut Writer) {
        for drive in drives {
            self.bios_image(drive).and_then(|disk| disk.checkpoint()).save(w);
        }
    }

    /// Mount the drives as the state has them, where they differ, and open
    /// its files again. Returns the files that couldn't be opened.
    pub(crate) fn load_state(&mut self, r: &mut Reader) -> Result<Vec<String>> {
        // What a state from elsewhere names is opened as for a batch file.
        let guard = self.guard.clone();
        let _opening = match self.foreign_state {
            true => Opening::of_given(&guard),
            false => Opening::as_around(),
        };
        // Nor is what it names looked for on another computer.
        let _off = self.foreign_state.then(|| guard.off_other_shares());
        self.host_dirs.forget();
        self.other_images.clear();
        // Taken by this load alone: a failed load's roll back to the
        // machine from before mounts its drives where they were.
        let folders = std::mem::take(&mut self.folders_from_state);
        let overlays = std::mem::take(&mut self.overlays_from_state);
        let joined = std::mem::take(&mut self.joined_from_state);
        let mut current = 0u8;
        current.load(r)?;
        let mut drives = Vec::new();
        for drive in 0..LASTDRIVE {
            let saved = SavedDrive::read(drive, &joined, r)?;
            let by_guest = saved.as_ref().and_then(|saved| self.owner_of(drive, saved));
            drives.push((by_guest.is_some_and(|(_, by_guest)| by_guest), drive, saved));
        }
        // The player's first: a batch file mounted the others from what it
        // had with them.
        drives.sort_by_key(|&(by_guest, drive, _)| (by_guest, drive));
        let mut drives = std::collections::VecDeque::from(drives);
        let (mut given, mut waiting) = (false, 0);
        while let Some((by_guest, drive, saved)) = drives.pop_front() {
            // One in the view of a drive that is still to come goes after it.
            let waits = saved.as_ref().is_some_and(|saved| self.waits_for_view(drive, saved));
            if waits && waiting < drives.len() {
                drives.push_back((by_guest, drive, saved));
                waiting += 1;
                continue;
            }
            waiting = 0;
            if by_guest && !std::mem::replace(&mut given, true) && self.owners_are_ours() {
                self.restore_unmounted();
            }
            self.load_drive(drive, saved, &folders, &overlays, &joined)?;
        }
        // Its files are opened with the rights it leaves.
        self.restore_unmounted();
        self.current_drive = if self.is_mounted(current) { current } else { DRIVE_C };
        self.restore_shared().map_err(StateError::Mismatch)?;
        // The aliases the state's host folders kept, before its files
        // are opened again by their names.
        let aliases = self.aliases_from_state.take().unwrap_or_default();
        self.host_aliases.load(&aliases, &self.host_roots());
        self.reverts.clear();
        self.load_checkpoints(0..LASTDRIVE, r)?;

        // The machine's own files on CD images stay for `reopen_on_disc`.
        let mut before = std::mem::take(&mut self.held_discs);
        before.0.extend(self.files_on_discs().0);
        self.open_files.clear();
        // The state's, if it has any, come in a later section.
        self.locks.clear();
        let mut files = Vec::new();
        for _ in 0..r.count()? {
            let mut file = SavedFile::default();
            file.load(r)?;
            files.push(file);
        }

        // Each open again, in its entry.
        let discs = self.discs_from_state.take().unwrap_or_default();
        let mut read = Vec::new();
        let mut lost = Vec::new();
        let mut empty_on_use = Vec::new();
        for file in files {
            let disc = discs.iter().find(|disc| disc.sft == file.sft);
            let reopened = match (file.device, disc) {
                (None, Some(disc)) => self.reopen_on_disc(&file, disc, &before, &mut read),
                (Some(device), _) => {
                    let data = OpenData::Device(device);
                    let (drive, owner) = (file.drive, file.owner);
                    Some(self.opened(data, drive, owner, FileId::Device, &file.path, file.mode))
                }
                // Opened in any free entry, then moved to its own: as a
                // Win32 open, so that a file past DOS's FILES= still finds
                // one once the table's entries are open again.
                (None, None) => {
                    let (path, mode, owner) = (&file.path, file.mode, file.owner);
                    self.win32_open_call(|disk| disk.open_or_create(path, mode, owner, false))
                        .ok()
                        .and_then(|at| self.open_files.remove(&at))
                }
            };
            let Some(mut open) = reopened else {
                lost.push(file.path.clone());
                continue;
            };
            open.drive = file.drive;
            open.owner = file.owner;
            open.path = file.path;
            open.mode = file.mode;
            open.refs = file.refs & !(EMPTY_ON_USE | RAW);
            open.raw = file.refs & RAW != 0;
            if file.refs & EMPTY_ON_USE != 0 {
                empty_on_use.push(file.sft);
            }
            open.fcb = file.fcb;
            self.open_files.insert(file.sft, open);
            let _ = self.seek_file(file.sft, file.position as i64, 0);
        }
        // Once every file is open again: reopening or seeking one would
        // empty another entry of the same file.
        for sft in empty_on_use {
            if let Some(open) = self.open_files.get_mut(&sft) {
                open.empty_on_use = true;
            }
        }
        self.sft_dirty = u128::MAX;

        // The disks mounted by number, if it has any.
        for drive in LASTDRIVE..DRIVE_SLOTS {
            if r.is_empty() {
                if self.is_mounted(drive) {
                    self.unmount(drive).map_err(StateError::Mismatch)?;
                }
            } else {
                let saved = SavedDrive::read(drive, &joined, r)?;
                self.load_drive(drive, saved, &[], &[], &joined)?;
            }
        }
        self.restore_unmounted();
        if !r.is_empty() {
            self.load_checkpoints(LASTDRIVE..DRIVE_SLOTS, r)?;
        }
        Ok(lost)
    }

    /// Whether `drive` is, in a state, in a view that no drive here has.
    fn waits_for_view(&self, drive: u8, saved: &SavedDrive) -> bool {
        let Some(spec) = saved.view_spec(drive) else {
            return false;
        };
        let opts = &spec.opts;
        let mut paths = std::iter::once(&spec.path).chain(&opts.more_images).chain(&opts.overlay);
        paths.any(|path| self.path_here(path).is_err())
    }

    /// Whether this session made the state that is loaded.
    fn owners_are_ours(&self) -> bool {
        self.owners_from_state.as_ref().is_some_and(|owners| owners.ours)
    }

    /// For a drive that was mounted as `saved` has it, whether this session
    /// did, and whether a batch file did.
    fn owner_of(&self, drive: u8, saved: &SavedDrive) -> Option<(bool, bool)> {
        let owners = self.owners_from_state.as_ref()?;
        let text = saved.mount.as_ref()?;
        let same = |(d, mount, _): &&(u8, String, bool)| *d == drive && mount == text;
        let (.., by_guest) = owners.mounts.iter().find(same)?;
        Some((owners.ours, *by_guest))
    }

    /// What the machine can mount besides its drives is what it could in
    /// the state, if this session made it.
    fn restore_unmounted(&mut self) {
        let owners = self.owners_from_state.as_ref().filter(|owners| owners.ours);
        self.guard.restore_unmounted(owners.map(|owners| &owners.roots[..]));
        self.host_dirs.forget();
    }

    /// Put what a state says of the drives' owners into `owners`.
    pub(crate) fn save_owners(&self, owners: &mut Owners) {
        owners.roots = self.guard.unmounted_roots();
        for (drive, d) in (0..).zip(&self.drives) {
            let Some(d) = d else { continue };
            if let Some(mount) = &d.mount {
                owners.mounts.push((drive, state_value(mount), d.by_guest));
            }
            owners.views.extend(d.overlay.as_ref().map(view_of));
        }
    }

    /// `path` of the state as this machine has it: one in a drive's own
    /// view, whose number is another drive's in another run, in the view
    /// here of the same folders. The error is what people know it by.
    fn path_here(&self, path: &Path) -> std::result::Result<PathBuf, String> {
        if !crate::hostfs::is_layer(path) {
            return Ok(path.to_path_buf());
        }
        let inner = crate::hostfs::layer_path(path);
        let owners = self.owners_from_state.as_ref();
        let Some(owners) = owners else {
            // A state from before they were told: this rust-dos's own files
            // go on as they did.
            return match self.foreign_state {
                true => Err(inner),
                false => Ok(path.to_path_buf()),
            };
        };
        let theirs = owners.views.iter().find(|(root, ..)| path.starts_with(root));
        let Some((_, lower, upper)) = theirs else { return Err(inner) };
        let here = self.drives.iter().flatten().filter_map(|d| d.overlay.as_ref()).find(|o| {
            let (_, its_lower, its_upper) = view_of(o);
            (its_lower, its_upper) == (lower.clone(), upper.clone())
        });
        let shown = Path::new(lower).join(&inner);
        here.map(|o| o.layer.root().join(&inner)).ok_or_else(|| display_host_path(&shown))
    }

    /// The image `joiner` of the state, which joined those of `drive`, as
    /// this machine has it. None for one that isn't there. The host isn't
    /// asked about the one in the drive, which stays once its file is gone
    /// too (a load that fails goes back to it), nor about one that a state
    /// from elsewhere names outside of what the machine was given: it can
    /// be on another computer, and `put_discs` refuses it.
    fn joiner_here(&self, drive: u8, joiner: &Path) -> Option<PathBuf> {
        let now = self.drive(drive).and_then(|d| d.images.get(d.image));
        let shown = display_host_path(joiner);
        if let Some(now) = now.filter(|now| display_host_path(now) == shown) {
            return Some(now.clone());
        }
        if self.foreign_state && self.guard.access(joiner).is_none() {
            return Some(joiner.to_path_buf());
        }
        crate::hostfs::canonicalize(joiner).ok()
    }

    /// Mount `drive` as the state has it, where it differs, with the disk
    /// of its list in it that the state has. A folder drive that `folders`
    /// names is mounted from the host folder it gives, and one that
    /// `overlays` names with that overlay folder.
    fn load_drive(
        &mut self,
        drive: u8,
        saved: Option<SavedDrive>,
        folders: &[(u8, PathBuf)],
        overlays: &[(u8, PathBuf)],
        joined: &[JoinedDiscs],
    ) -> Result<()> {
        let name = drive_name(drive);
        // Whether this session mounted it so, and for whom.
        let said = saved.as_ref().and_then(|saved| self.owner_of(drive, saved));
        let view_spec = saved.as_ref().and_then(|saved| saved.view_spec(drive));
        let Some(SavedDrive { mut mount, joiner, dir, image, changed }) = saved else {
            // Drives the machine has of itself (Z:, the Ultrasound's)
            // stay; mounted ones go.
            if drive != DRIVE_C && self.drive(drive).is_some_and(|d| d.mount.is_some()) {
                self.unmount(drive).map_err(StateError::Mismatch)?;
            }
            return Ok(());
        };
        if drive == DRIVE_C && mount.as_deref() == Some("") {
            self.empty_drive_c();
            mount = None;
        }
        // Relative paths are the emulator's working directory's, as they
        // were when the drive was mounted.
        let cwd = std::env::current_dir().unwrap_or_else(|_| "/".into());
        let spec_of = |text: &str| {
            let tokens = tokenize(text).map_err(StateError::Invalid)?;
            parse_mount_spec(drive, &tokens, &cwd, None).map_err(StateError::Invalid)
        };
        let joined = joined.iter().find(|joined| joined.drive == drive);
        let joiner = joiner.map(|text| spec_of(&text)).transpose()?.map(|spec| spec.path);
        let mut no_view = None;
        if let Some(mut spec) = view_spec {
            let mut views = false;
            let MountOptions { more_images, overlay, .. } = &mut spec.opts;
            for path in std::iter::once(&mut spec.path).chain(more_images).chain(overlay) {
                views |= crate::hostfs::is_layer(path);
                match self.path_here(path) {
                    Ok(here) => *path = here,
                    Err(shown) => no_view = no_view.or(Some(shown)),
                }
            }
            if views && no_view.is_none() {
                mount = Some(state_value(&spec));
            }
        }
        // A folder drive the load takes from another folder is mounted from it.
        if let (Some(text), Some((_, folder))) = (&mount, folders.iter().find(|(d, _)| *d == drive)) {
            let spec = MountSpec { path: folder.clone(), ..spec_of(text)? };
            mount = Some(state_value(&spec));
        }
        // An overlay the load puts elsewhere (savestate/overlays.rs). The
        // drive is mounted again even with the same mount: the load may
        // have filled the folder, and an overlay reads which files are
        // deleted (`.rust-dos-deleted`) only as it is made.
        let new_overlay = overlays.iter().find(|(d, _)| *d == drive);
        if let (Some(text), Some((_, overlay))) = (&mount, new_overlay) {
            let mut spec = spec_of(text)?;
            spec.opts.overlay = Some(overlay.clone());
            mount = Some(state_value(&spec));
        }
        // A booted system's disk image comes back from what the state file
        // keeps of it beside it, into the image this machine has in the
        // drive, if that is the image the state names or a copy of it
        // (`check_image`). The image the state names may be one this
        // machine doesn't mount (the original that the saving run's disk
        // was a copy of), and taking it would write the copy over it.
        // Changes over an image
        // left as it is need that image under a delta file: with no image
        // in the drive here (a folder, even one a booted system shares as
        // a disk, or nothing), the drive is mounted as the state has it,
        // which writes only the delta file. (A folder's disk is made from
        // the folder the state names, or the one `folders` gives. An image
        // that `folders` names, a scratch disk, is mounted as it says.)
        let saved = self
            .copies_from
            .as_ref()
            .and_then(|state| crate::savestate::disks::saved(state, drive));
        let changes = matches!(saved, Some(SavedDisk::Changes(_)));
        let no_image_here = self.drive(drive).is_none_or(|d| d.mounted_disk().is_none());
        let into_mounted = match (&mount, &saved) {
            (Some(text), Some(_)) if !folders.iter().any(|(d, _)| *d == drive) => {
                !crate::hostfs::is_dir(&spec_of(text)?.path) && !(changes && no_image_here)
            }
            _ => false,
        };
        if let Some(shown) = no_view.filter(|_| !into_mounted) {
            return Err(StateError::Media(format!(
                "drive {name} is {shown} in the state, and this machine hasn't the drive that it \
                 is on: start the game, or mount that drive, and load again"
            )));
        }
        let now = self.drive(drive).and_then(|d| d.mount.as_ref()).map(state_value);
        if let Some(text) = mount
            .as_ref()
            .filter(|&text| !into_mounted && (new_overlay.is_some() || now.as_ref() != Some(text)))
        {
            let mut spec = spec_of(text)?;
            spec.opts.boot = self.boot_drive() == Some(drive);
            // A mount that fails with an image or folder of the state gone
            // from the host (and not inside an archive that is there), or a
            // CUE sheet's track file gone, says it may have moved since the
            // save.
            let more_images = spec.opts.more_images.clone();
            let players = matches!(said, Some((true, false)));
            if self.foreign_state && !players {
                let checked = self.guard.check_mount(drive, &spec.path, spec.opts);
                spec.opts = checked.map_err(|e| {
                    StateError::Media(format!(
                        "drive {name}: {e}. If you know this state, mount it in the settings \
                         window (Drives) and load again"
                    ))
                })?;
            }
            // What a batch file mounted opens no more than it could then.
            let guard = self.guard.clone();
            let _opening = match said {
                Some((true, false)) => Opening::as_player(),
                Some((_, true)) => Opening::of_given(&guard),
                _ => Opening::as_around(),
            };
            self.mount(drive, &spec.path, spec.opts, true).map_err(|e| {
                let missing = |p: &PathBuf| {
                    crate::hostfs::metadata(p)
                        .is_err_and(|err| err.kind() == std::io::ErrorKind::NotFound)
                        && crate::archive::split(p).is_none()
                };
                let gone = std::iter::once(&spec.path).chain(&more_images).any(missing)
                    || crate::cdrom::image::lacks_a_track_file(&spec.path);
                let hint = if gone {
                    " (moved or deleted since the state was saved?)"
                } else {
                    ""
                };
                StateError::Media(format!("drive {} can't be mounted: {}{}", name, e, hint))
            })?;
        }
        let no_image = || match &saved {
            Some(SavedDisk::Changes(path)) => StateError::Media(format!(
                "drive {} has no disk image here for the state's changes of its disk ({}) to go \
                 over: mount the image they were made over{} as {} (without -inplace) and load \
                 again",
                name,
                path.display(),
                crate::diskdelta::base_named_in(path)
                    .map(|p| format!(" ({})", p.display()))
                    .unwrap_or_default(),
                name
            )),
            _ => StateError::Media(format!(
                "drive {} has no disk image here for the state's copy of its disk to go into: \
                 mount the image the state was saved with as {} and load again",
                name, name
            )),
        };
        let images = match self.drive(drive) {
            Some(d) => d.images.len(),
            None if into_mounted => return Err(no_image()),
            None => return Err(StateError::Mismatch(format!("it has a drive {} and this machine hasn't", name))),
        };
        // The image that the state has in, which this machine may have at
        // another place of its list, or which joined the drive's.
        let search = saved.is_some() && (into_mounted || mount.is_none());
        let kept = self.images_from_state.iter().find(|kept| kept.drive == drive).cloned();
        let of_mount = match &mount {
            Some(text) if search && kept.is_none() && joiner.is_none() => Some(spec_of(text)?),
            _ => None,
        };
        let is_named = |disk: &Self, at: usize, image_too: bool| match (&kept, &of_mount) {
            (Some(kept), _) => disk.image_files(drive, at).is_some_and(|(image, written)| {
                let same_image = same_file(&image, &kept.image);
                (same_file(&written, &kept.written) && (!image_too || same_image))
                    || (same_image && same_place(&written, &kept.written))
            }),
            // A state from before the section: its mount says where the
            // writes went, and a whole copy that it wasn't to a delta file.
            (None, Some(theirs)) => {
                let whole = matches!(saved, Some(SavedDisk::Whole(_)));
                let over = disk.bios_image(drive).is_some_and(|disk| disk.delta_path().is_some());
                let ours = disk.drive(drive).map(|d| d.mount_of(at));
                whole != over
                    && !theirs.opts.read_only
                    && ours.is_some_and(|(ours, at)| {
                        ours.is_some_and(|ours| same_mounted(&ours, at, theirs, image))
                    })
            }
            (None, None) => false,
        };
        // The image too, and the state's place first: two of one name may
        // share a delta file.
        let places = || std::iter::once(image).filter(|&at| at < images).chain(0..images);
        let found = |image_too: bool| {
            places().find(|&at| is_named(self, at, image_too)).filter(|_| search)
        };
        let here = found(true).or_else(|| found(false));
        let here = here.and_then(|at| Some(self.drive(drive)?.images[at].clone()));
        let goes_in = match (here, &joiner) {
            (None, Some(joiner)) => Some(self.joiner_here(drive, joiner).ok_or_else(|| {
                StateError::Media(format!(
                    "drive {} can't have {} back: it isn't there (moved or deleted since the \
                     state was saved?)",
                    name,
                    display_host_path(joiner)
                ))
            })?),
            (here, _) => here,
        };
        self.put_discs(drive, joined, goes_in, image).map_err(|e| {
            StateError::Media(format!("drive {} can't have its disc back: {}", name, e))
        })?;
        let now = self.drive(drive).map_or(0, |d| d.image);
        if search && !is_named(self, now, false) {
            let of_state = kept.map(|kept| match kept.written.as_os_str().is_empty() {
                true => kept.image,
                false => kept.written,
            });
            let of_mount = of_mount.and_then(|spec| image_of(&spec, image));
            self.other_images.push((drive, of_state.or(of_mount).or(joiner)));
        }
        // The saved disk goes into the disk now in the drive once the state
        // is in (`revert_disks`), if the journal doesn't reach back to the
        // state: `load_checkpoints` checks then that it can.
        if saved.is_some() && (into_mounted || changes) && self.bios_image(drive).is_none() {
            return Err(no_image());
        }
        let d = self.drives[drive as usize].as_mut().expect("the drive is there");
        d.current_dir = dir;
        d.media_changed = changed;
        Ok(())
    }

    /// The images that a booted system writes to, by which their copies
    /// and changes beside a state file are known, which a save state keeps
    /// in a section of their own.
    pub(crate) fn saved_images(&self) -> Vec<SavedImage> {
        (0..DRIVE_SLOTS)
            .filter_map(|drive| {
                let disk = self.bios_image(drive)?;
                if !disk.journaling() || disk.in_memory() {
                    return None;
                }
                let (image, mut written) = self.image_files(drive, self.drive(drive)?.image)?;
                if !disk.writable() {
                    written = PathBuf::new();
                }
                Some(SavedImage { drive, image, written, hash: disk.as_mounted() })
            })
            .collect()
    }

    /// The path of image `at` of `drive` as people know it, and the file on
    /// the host that gets what is written to it. An image on a drive with
    /// an overlay (`BOOT GAME.IMG` on such a C:) has a path of this run's
    /// only: it is known by that in the folder or archive below, and
    /// written to its copy in the overlay folder. The state being loaded
    /// may have replaced that drive already.
    fn image_files(&self, drive: u8, at: usize) -> Option<(PathBuf, PathBuf)> {
        let d = self.drive(drive)?;
        let image = d.images.get(at)?;
        let opts = d.options_of(at);
        let replaced = self.replaced.iter().flatten().filter_map(|r| match r {
            Replaced::Drive(_, old) => old.as_ref(),
            _ => None,
        });
        let mut drives =
            std::iter::once(d).chain(self.drives.iter().flatten()).chain(replaced);
        let below = drives.find_map(|d| {
            let overlaid = d.overlay.as_ref()?;
            let shown = overlaid.shown(image)?;
            let inner = crate::hostfs::layer_path(image);
            Some((shown, overlaid.upper.as_ref().map(|upper| upper.join(inner))))
        });
        let delta = match at == d.image {
            true => d.disk().and_then(|disk| disk.delta_path().map(Path::to_path_buf)),
            false => self.delta_out_of_drive(drive, image, &opts).or_else(|| {
                let beside =
                    d.kind == DriveKind::HardDisk && !opts.in_place && below.is_none();
                beside.then(|| crate::diskdelta::beside(image))
            }),
        };
        let (shown, copy) = below.unwrap_or_else(|| (image.clone(), None));
        let written = delta.or(copy).unwrap_or_else(|| shown.clone());
        Some((shown, written))
    }

    /// The delta file that `image` of `drive`, which isn't in, would get.
    fn delta_out_of_drive(&self, drive: u8, image: &Path, opts: &MountOptions) -> Option<PathBuf> {
        let others = self.others(drive, &self.drive(drive)?.images, |_, _| true);
        // It can be looked into, as the drive changes to it.
        let _opening = self.opening_beside(drive, image);
        Self::delta_for(image, opts, &others)
    }

    /// Whether what the state has beside it of the disk in `drive` may go
    /// into the disk that is there now: into the file that the saving run
    /// wrote, or one where nothing is lost by it (`DiskImage::is_copy_of`).
    fn check_image(&self, drive: u8, disk: &DiskImage, saved: &SavedDisk) -> Result<()> {
        let name = drive_name(drive);
        let name = name.trim_end_matches(':');
        let kept = self.images_from_state.iter().find(|kept| kept.drive == drive);
        if disk.in_memory() && kept.is_none() {
            return Ok(());
        }
        if let Some((_, named)) = self.other_images.iter().find(|(d, _)| *d == drive) {
            // By what it is, once the state's own file isn't there any more:
            // while it is, this is another one, maybe the clean copy of it.
            let gone = kept.filter(|kept| !crate::hostfs::exists(&kept.written));
            let mounted = gone.and_then(|kept| kept.hash.as_deref());
            // A write-protected disk's state is of no file.
            let moved = gone.is_some_and(|kept| !kept.written.as_os_str().is_empty())
                && disk.is_delta_of(saved);
            if !moved && !disk.is_copy_of(saved, mounted) {
                let here = self.drive(drive).and_then(|d| self.image_files(drive, d.image));
                let here = here.map_or_else(|| disk.path().to_path_buf(), |(_, written)| written);
                let shown = |path: &Path| match crate::hostfs::is_layer(path) {
                    true => crate::hostfs::layer_path(path),
                    false => display_host_path(path),
                };
                let named = named.as_deref().map_or("a disk without a file".to_string(), shown);
                return Err(StateError::Media(format!(
                    "drive {} writes to {}, and the state is of {}: nothing was written. To \
                     load it, mount the state's image in the same way as then, or with -overlay \
                     and a new folder",
                    name,
                    shown(&here),
                    named
                )));
            }
        }
        if !disk.writable() && !disk.is_as_saved(saved) {
            return Err(StateError::Media(format!(
                "drive {} has {}, which can't be written, and the state has it with other \
                 contents: mount it so that it can be written and load again",
                name,
                display_host_path(disk.path())
            )));
        }
        Ok(())
    }

    /// Keep the drives that a load replaces, for `put_drives_back`.
    pub(crate) fn keep_replaced(&mut self) {
        self.replaced = Some(vec![Replaced::Rights(self.guard.rights())]);
    }

    /// Let go of the drives that a load replaced.
    pub(crate) fn drop_replaced(&mut self) {
        self.replaced = None;
        self.keep_trees();
        self.owners_from_state = None;
    }

    /// Put the drives that a failed load replaced back as they were, with
    /// the disks, the folders made disks and the overlays they had: mounted
    /// anew, a booted system's would lack the journals of their writes, and
    /// one whose image is gone since or in another drive couldn't be. The
    /// machine has the rights it had with them, and none from the state.
    pub(crate) fn put_drives_back(&mut self) {
        for replaced in self.replaced.take().unwrap_or_default().into_iter().rev() {
            match replaced {
                Replaced::Drive(drive, old) => self.drives[drive as usize] = old,
                Replaced::Images { drive, images, own, image, beside } => {
                    if let Some(d) = self.drives[drive as usize].as_mut() {
                        (d.images, d.own, d.image, d.beside) = (images, own, image, beside);
                    }
                }
                Replaced::Rights(rights) => {
                    self.guard.put_back(rights);
                    // Listings can show what a link of the state's led to.
                    self.host_dirs.forget();
                }
                Replaced::Tree(root, tree) => self.host_dirs.put_tree_back(root, tree),
                Replaced::Shared(drive) => {
                    if let Some(d) = self.drives[drive as usize].as_mut() {
                        d.shared = None;
                    }
                }
                Replaced::Disk {
                    drive,
                    storage,
                    image,
                    label,
                    read_only,
                    beside,
                } => {
                    if let Some(d) = self.drives[drive as usize].as_mut() {
                        (d.storage, d.image, d.beside) = (storage, image, beside);
                        (d.label, d.read_only) = (label, read_only);
                    }
                }
            }
        }
    }

    /// The checkpoints of the disks of `drives`, which they go back to once
    /// all of the state is in; the journals must still reach back to them,
    /// or the state file keep the disks as they were, in a form that can
    /// go back into the disks in the drives now.
    fn load_checkpoints(&mut self, drives: std::ops::Range<u8>, r: &mut Reader) -> Result<()> {
        for drive in drives {
            let mut checkpoint = None::<u64>;
            checkpoint.load(r)?;
            let Some(id) = checkpoint else { continue };
            let changed = || {
                StateError::Mismatch(format!(
                    "the disk in drive {} changed since, and the state is of the system booted \
                     from it",
                    drive_name(drive)
                ))
            };
            let disk = self.bios_image(drive).ok_or_else(changed)?;
            let saved = self
                .copies_from
                .as_ref()
                .and_then(|state| crate::savestate::disks::saved(state, drive));
            if let Some(saved) = saved.filter(|_| !disk.has_checkpoint(id)) {
                disk.check_saved(&saved).map_err(|e| {
                    // `C:` or `2`: one colon after either.
                    let name = drive_name(drive);
                    StateError::Media(format!("drive {}: {}", name.trim_end_matches(':'), e))
                })?;
                self.check_image(drive, &disk, &saved)?;
                disk.offer_replacement(Some(saved));
            }
            if !disk.has_checkpoint(id) {
                return Err(changed());
            }
            self.reverts.push((drive, id));
        }
        Ok(())
    }
}

/// The path that `spec` gives for image `at` of its list.
fn image_of(spec: &MountSpec, at: usize) -> Option<PathBuf> {
    match at {
        0 => Some(spec.path.clone()),
        _ => spec.opts.more_images.get(at - 1).cloned(),
    }
}

/// Whether image `a` of the mount `ours` and image `b` of `theirs` are one,
/// with the same overlay folder.
fn same_mounted(ours: &MountSpec, a: usize, theirs: &MountSpec, b: usize) -> bool {
    let images = image_of(ours, a).zip(image_of(theirs, b));
    images.is_some_and(|(a, b)| same_file(&a, &b))
        && match (&ours.opts.overlay, &theirs.opts.overlay) {
            (Some(a), Some(b)) => same_file(a, b),
            (None, None) => true,
            _ => false,
        }
}

/// A drive's own view for `Owners::views`: its root, what is below, and
/// where the changes go.
fn view_of(overlaid: &Overlaid) -> (String, String, String) {
    let text = |path: &Path| display_host_path(path);
    let upper = overlaid.upper.as_deref().map(text).unwrap_or_default();
    (overlaid.layer.root().display().to_string(), text(&overlaid.lower), upper)
}

/// Whether two paths are of one file on the host. A file that isn't there
/// (a delta file before the first write) goes by its folder and name, and
/// a path that the host doesn't know, as one in an archive, as it is. One
/// in an overlay of some run (`layer3:/`) is no other's.
fn same_file(a: &Path, b: &Path) -> bool {
    use crate::hostfs::{canonicalize, is_layer};
    let on_host = |path: &Path| {
        let new = || Some(canonicalize(path.parent()?).ok()?.join(path.file_name()?));
        canonicalize(path).ok().or_else(new)
    };
    if is_layer(a) || is_layer(b) {
        return false;
    }
    a == b || on_host(a).zip(on_host(b)).is_some_and(|(a, b)| a == b)
}

/// Whether two delta files are in one folder: an image has another there
/// once one with its file name got the one that was to be its
/// (`diskdelta::place`).
fn same_place(a: &Path, b: &Path) -> bool {
    let is_delta = |path: &Path| path.extension().is_some_and(|ext| ext == "rdelta");
    is_delta(a)
        && is_delta(b)
        && a.parent().zip(b.parent()).is_some_and(|(a, b)| same_file(a, b))
}

/// A drive as a state has it: whether it is there, and how it was mounted
/// and what the rest follows from.
fn save_drive(index: u8, drive: &Option<Drive>, w: &mut Writer) {
    drive.is_some().save(w);
    let Some(drive) = drive else {
        return;
    };
    let Drive {
        kind,
        storage: _,
        current_dir,
        label: _,
        // In a section of its own, after this one (bus/state.rs).
        set_label: _,
        read_only: _,
        // As `mount_of` has them for the image in the drive.
        mount: _,
        images: _,
        image: _,
        // In a section of its own too (`saved_joined`).
        own: _,
        media_changed,
        boot_cd: _,
        shared: _,
        overlay: _,
        // Whose it is: in a section of its own (savestate/owners.rs).
        beside: _,
        by_guest: _,
    } = drive;
    let (mount, image) = drive.mount_of(drive.image);
    // An empty mount string can never name a mount, even an empty path is
    // quoted. Older readers reject it. Keep None for disks in memory and
    // leave old states with that value alone.
    if index == DRIVE_C && *kind == super::DriveKind::Virtual {
        Some(String::new()).save(w);
    } else {
        mount.as_ref().map(state_value).save(w);
    }
    current_dir.save(w);
    image.save(w);
    media_changed.save(w);
}

/// A drive's mount as a state has it. Whether it boots when Rust-DOS
/// starts is the configuration's, not the machine's: a state doesn't mount
/// the drive again over it.
fn state_value(spec: &MountSpec) -> String {
    let opts = MountOptions { boot: false, ..spec.opts.clone() };
    mount_spec_value(&MountSpec { opts, ..spec.clone() }, None)
}
