//! Mounting and unmounting drives, and swapping the images in them.

use super::*;
use crate::diskio::CdPregap;
use crate::beside::Opening;
use crate::diskdelta::Others;
use crate::host_guard::{HostGuard, OUTSIDE};

/// How the player picked the image for a drive (`insert_image`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Picked {
    /// From those that rust-dos found beside the one in the drive.
    Offered,
    /// By its own name: in the file browser, or dropped on the window.
    Named,
}

/// The images that a drive changes between (`DiskController::discs`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Discs {
    /// As people know them, which outlasts the mount of an archive.
    pub images: Vec<PathBuf>,
    /// Which one is in.
    pub at: usize,
    /// The kind of the drive that had them.
    kind: DriveKind,
    /// The files that were opened with them (beside.rs).
    beside: Vec<PathBuf>,
}

impl Discs {
    /// The one that is in.
    pub fn current(&self) -> &Path {
        &self.images[self.at]
    }
}

impl DiskController {
    // ========================================================================
    // MOUNTS
    // ========================================================================

    /// Host directory currently backing drive C:.
    pub fn root_path(&self) -> &Path {
        self.drives[DRIVE_C as usize]
            .as_ref()
            .and_then(Drive::host_root)
            .unwrap_or(Path::new(""))
    }

    /// Mount a host directory, or a disk or CD image, as `drive`. A list of
    /// images (the path and `opts.more_images`) puts the first in, and
    /// Ctrl+F4 the next (`swap_image`). Unless `replace` is set, the drive
    /// must not already be mounted. Replacing closes the files open on it,
    /// except those on a CD image (`close_drive_files`). On A: and B: the
    /// drive is a floppy whatever `opts.kind` says. A numbered drive
    /// (`numbered_drive`) takes floppy or hard disk images whatever is on
    /// them.
    pub fn mount(
        &mut self,
        drive: u8,
        path: &Path,
        opts: MountOptions,
        replace: bool,
    ) -> Result<PathBuf, String> {
        // A batch file's command has one around this that is the machine's.
        let opening = Opening::as_around();
        // What it couldn't open says more than what came of that.
        let why = |e| opening.refused().unwrap_or(e);
        self.mount_there(drive, path, opts, replace).map_err(why)
    }

    /// Whether a batch file, a program or a state from elsewhere mounted
    /// `drive`, and not the player.
    pub fn is_by_guest(&self, drive: u8) -> bool {
        self.drive(drive).is_some_and(|d| d.by_guest)
    }

    /// Say that `drive` is whose it was under another letter (REMOUNT).
    pub(crate) fn set_by_guest(&mut self, drive: u8, by_guest: bool) {
        if let Some(d) = self.drives[drive as usize].as_mut() {
            d.by_guest = by_guest;
        }
    }

    /// `drive` or its images are others now. Whatever changes them ends
    /// here: the machine is given what is there now, and no more what was
    /// (`HostGuard`).
    fn drive_changed(&mut self, drive: u8) {
        match self.drives[drive as usize].as_ref() {
            Some(d @ Drive { mount: Some(spec), read_only, images, beside, .. }) => {
                let mut opts = spec.opts.clone();
                // A CD is only read, and so is an archive without a folder
                // for its changes.
                opts.read_only |= d.kind == DriveKind::CdRom;
                opts.read_only |= *read_only && !images.is_empty() && d.overlay.is_some();
                // The mount doesn't name those that joined its own.
                let joined = images.iter().filter(|image| !d.own_images().contains(image));
                opts.more_images.extend(joined.cloned());
                self.guard.mounted(drive, &spec.path, &opts, beside);
                // Another image that can't be written protects no other.
                if let Some(image) = images.get(d.image).filter(|_| *read_only) {
                    self.guard.write_protected(drive, image);
                }
            }
            _ => self.guard.unmounted(drive),
        }
        // A link can lead to what the machine has now, or had.
        self.host_dirs.forget();
    }

    fn mount_there(
        &mut self,
        drive: u8,
        path: &Path,
        opts: MountOptions,
        replace: bool,
    ) -> Result<PathBuf, String> {
        if drive >= DRIVE_SLOTS {
            return Err("Invalid drive letter".to_string());
        }
        let name = drive_name(drive);
        if drive == DRIVE_Z || opts.kind == DriveKind::Virtual {
            return Err(format!("Drive {} is reserved", name));
        }
        if !self.is_free(drive) && !replace {
            return Err(format!("Drive {} is already mounted", name));
        }
        // A: and B: are floppies whatever the type asked for, but a CD
        // can't be one.
        let floppy_drive = drive < FLOPPY_DRIVES;
        if floppy_drive && opts.kind == DriveKind::CdRom {
            return Err(format!("Drive {} is a floppy drive and can't be a CD-ROM", name));
        }
        let spec = MountSpec { drive, path: path.to_path_buf(), opts: opts.clone() };
        // An archive: its files, or the disk or CD image in it (or the one
        // the path names in it), through an overlay; the changes go to
        // `-overlay`'s folder.
        let mut overlaid = None;
        let archive_path;
        let mut path = path;
        // A path into an archive (`game.zip/CD/GAME.CUE`): what is there.
        let inside = if hostfs::exists(path) { None } else { crate::archive::split(path) };
        let whole = hostfs::is_file(path) && crate::archive::is_archive_name(path);
        let mut more_images = opts.more_images.clone();
        if (whole && more_images.is_empty()) || inside.is_some() {
            let whole_archive = inside.is_none();
            let (archive, inner) = inside.unwrap_or_else(|| (path.to_path_buf(), String::new()));
            let canonical = hostfs::canonicalize(&archive).map_err(|e| e.to_string())?;
            let variant = opts.variant.as_deref().filter(|_| whole_archive);
            let stack = crate::archive::open_variant(&canonical, variant)?;
            self.notes.extend(stack.notes.take());
            let image = if inner.is_empty() { archive_image(&stack.files()) } else { Some(inner) };
            let upper = opts.overlay.clone().filter(|_| !opts.read_only && (image.is_some() || opts.kind != DriveKind::CdRom));
            // A list of images in it: all of them in it.
            for image in &mut more_images {
                match crate::archive::split(image) {
                    Some((other, inner)) if hostfs::canonicalize(&other).ok().as_ref() == Some(&canonical) => {
                        *image = PathBuf::from(inner);
                    }
                    _ => return Err(format!("{} isn't in {} with the first image", image.display(), canonical.display())),
                }
            }
            let o = Self::overlaid(Box::new(stack), canonical, upper, &self.guard)?;
            for image in &mut more_images {
                *image = o.layer.root().join(&*image);
            }
            // C: can't be a CD-ROM drive, so a CD image there is a file among
            // the archive's: a package's, whose [drives] put it in D:. Asked
            // for as a CD, it stays the image, which `open_image` refuses.
            let as_files = whole_archive && drive == DRIVE_C && opts.kind != DriveKind::CdRom;
            let image = image
                .map(|image| o.layer.root().join(image))
                .filter(|image| !as_files || !Self::is_cd(image, &opts));
            archive_path = match image {
                Some(image) => image,
                None => o.layer.root().to_path_buf(),
            };
            path = &archive_path;
            overlaid = Some(o);
        }
        if let Some(e) = not_there(path, overlaid.as_ref()) {
            return Err(e);
        }
        if hostfs::is_file(path) {
            let mut images = Vec::new();
            for image in std::iter::once(path).chain(more_images.iter().map(PathBuf::as_path)) {
                if let Some(e) = not_there(image, overlaid.as_ref()) {
                    return Err(e);
                }
                if !hostfs::is_file(image) {
                    return Err(format!("{} is not a disk or CD image", image.display()));
                }
                let canonical = hostfs::canonicalize(image).map_err(|e| e.to_string())?;
                // The machine writes to its disks' sectors.
                if crate::own_files::protects(&canonical) {
                    return Err(format!("{} is one of rust-dos's own files", image.display()));
                }
                // Two drives on one image would each think they know
                // what's on it.
                let elsewhere = (0..DRIVE_SLOTS).find(|&d| {
                    d != drive && self.drive(d).is_some_and(|other| other.holds(&canonical))
                });
                if let Some(other) = elsewhere {
                    return Err(format!("{} is already mounted as {}", image.display(), drive_name(other)));
                }
                images.push(canonical);
            }
            // The files open on what is in the drive now are closed.
            let stays = |sft, open: &OpenFile| !Self::goes_with_drive(sft, open, drive);
            let others = self.others(drive, &images, stays);
            let (kind, storage, volume_label, writable) =
                Self::open_image(drive, &images[0], &opts, &others, self.cd_pregap)?;
            self.close_drive_files(drive);
            self.take_from_others(drive, &images);
            let shown = overlaid.as_ref().and_then(|o| o.shown(&images[0])).unwrap_or_else(|| images[0].clone());
            let new = Drive {
                kind,
                storage,
                current_dir: String::new(),
                label: Self::label_for(&opts, &volume_label),
                set_label: None,
                read_only: opts.read_only || !writable,
                mount: Some(spec),
                images,
                image: 0,
                media_changed: true,
                own: None,
                boot_cd: None,
                shared: None,
                overlay: overlaid,
                beside: Opening::opened_now(),
                by_guest: Opening::is_of_given(),
            };
            self.set_drive(drive, Some(new));
            return Ok(shown);
        }
        if !opts.more_images.is_empty() {
            return Err("Only disk and CD images can be mounted as a list".to_string());
        }
        if drive_number(drive).is_some() {
            return Err(format!("{} is not a disk image", path.display()));
        }
        let kind = if floppy_drive { DriveKind::Floppy } else { opts.kind };
        // In an archive, the folder of it the path names.
        let in_archive = overlaid.as_ref().map(|_| path.to_path_buf());
        let canonical = match &overlaid {
            Some(o) => o.lower.clone(),
            None => hostfs::canonicalize(path).map_err(|e| e.to_string())?,
        };
        if overlaid.is_none()
            && let Some(upper) = opts.overlay.as_ref().filter(|_| kind != DriveKind::CdRom && !opts.read_only)
        {
            let lower = Box::new(crate::overlay::Folder::new(
                canonical.clone(),
                self.guard.clone(),
            ));
            let upper = Some(upper.clone());
            overlaid = Some(Self::overlaid(lower, canonical.clone(), upper, &self.guard)?);
        }
        let root = in_archive.unwrap_or_else(|| overlaid.as_ref().map_or_else(|| canonical.clone(), |o| o.layer.root().to_path_buf()));
        // An archive without the folder for its changes can't be written.
        let unwritable = overlaid.as_ref().is_some_and(|o| o.upper.is_none());

        // A folder of a disc's audio tracks is that disc.
        let mut storage = Storage::Host(root.clone());
        let mut default_label = DEFAULT_LABEL.to_string();
        if kind == DriveKind::CdRom
            && let Some(tracks) = crate::cdrom::tracks::find(&root)
        {
            let disc = CdImage::from_track_files(&root, &tracks)
                .and_then(|image| Self::cd_storage(image, &opts, self.cd_pregap));
            match disc {
                Ok((_, disc, label, _)) => (storage, default_label) = (disc, label),
                Err(e) => self.notes.push(format!(
                    "{}: a disc of files, not of audio tracks: {}",
                    crate::mount::display_host_path(path),
                    e
                )),
            }
        }

        self.close_drive_files(drive);
        // Another drive on the same folder (SUBST D: C:\, a game's folder
        // that is its CD too) goes on with the free space it has.
        let shared = (0..DRIVE_SLOTS)
            .filter(|&d| d != drive)
            .any(|d| self.drive(d).and_then(Drive::host_root) == Some(root.as_path()));
        if !shared
            && let Some(tree) = self.host_dirs.mounted(&root)
            && let Some(replaced) = &mut self.replaced
        {
            replaced.push(super::state::Replaced::Tree(root.clone(), tree));
        }
        let new = Drive {
            kind,
            storage,
            current_dir: String::new(),
            label: Self::label_for(&opts, &default_label),
            set_label: None,
            read_only: opts.read_only || kind == DriveKind::CdRom || unwritable,
            mount: Some(spec),
            images: Vec::new(),
            image: 0,
            media_changed: floppy_drive,
            own: None,
            boot_cd: None,
            shared: None,
            overlay: overlaid,
            beside: Opening::opened_now(),
            by_guest: Opening::is_of_given(),
        };
        self.set_drive(drive, Some(new));
        Ok(canonical)
    }

    /// The overlay of `lower` (`display` to show, the directory or archive)
    /// with the changes in `upper`, as a layer. Layers are the thread's
    /// own (`hostfs`), so theirs needn't be Send.
    #[allow(clippy::arc_with_non_send_sync)]
    fn overlaid(
        lower: Box<dyn crate::overlay::Lower>,
        display: PathBuf,
        upper: Option<PathBuf>,
        guard: &HostGuard,
    ) -> Result<Overlaid, String> {
        let overlay = crate::overlay::Overlay::guarded(lower, upper.clone(), guard.clone())
            .map_err(|e| format!("{}: {}", upper.as_deref().unwrap_or(Path::new("")).display(), e))?;
        Ok(Overlaid { layer: hostfs::add_layer(std::sync::Arc::new(overlay)), lower: display, upper })
    }

    /// Whether the mount gives the drive its label (`label_for`).
    fn names_label(opts: &MountOptions) -> bool {
        opts.label.as_deref().is_some_and(|l| !normalize_label(l).is_empty())
    }

    /// The label of a drive: the one the mount asks for, or else `default`.
    fn label_for(opts: &MountOptions, default: &str) -> String {
        opts.label
            .as_deref()
            .map(normalize_label)
            .filter(|l| !l.is_empty())
            .unwrap_or_else(|| normalize_label(default))
    }

    /// Open the disk or CD image at `path` for `drive`: the drive's type,
    /// its storage, the volume label and whether the image can be written.
    /// A CD reads its first pregap as `opts` say, else as `cd_pregap` does.
    fn open_image(
        drive: u8,
        path: &Path,
        opts: &MountOptions,
        others: &Others,
        cd_pregap: CdPregap,
    ) -> Result<(DriveKind, Storage, String, bool), String> {
        if let Some(number) = drive_number(drive) {
            return Self::raw_storage(number, path, opts, others);
        }
        let found = diskimage::detect(path, opts.kind)?;
        if found == ImageKind::Cd {
            Self::check_cd_drive(drive)?;
            return Self::cd_storage(CdImage::open(path)?, opts, cd_pregap);
        }
        // A: and B: take a hard disk image without a partition table as a
        // floppy of its size.
        let floppy = found == ImageKind::Floppy || drive < FLOPPY_DRIVES;
        let name = path.display().to_string();
        Self::fat_storage(drive, found, &name, || Self::open_disk(path, floppy, opts, others))
    }

    /// Whether the image at `path` is a floppy's as `drive` has it.
    pub(crate) fn is_floppy_for(drive: u8, path: &Path, opts: &MountOptions) -> bool {
        let _opening = Opening::as_around();
        match diskimage::detect(path, opts.kind) {
            Ok(ImageKind::Floppy) => true,
            Ok(ImageKind::Cd) | Err(_) => false,
            Ok(_) => drive_number(drive).unwrap_or(drive) < FLOPPY_DRIVES,
        }
    }

    /// Whether `path` is the image of a CD.
    pub(crate) fn is_cd(path: &Path, opts: &MountOptions) -> bool {
        let _opening = Opening::as_around();
        hostfs::is_file(path) && matches!(diskimage::detect(path, opts.kind), Ok(ImageKind::Cd))
    }

    /// Whether what `drive` writes goes into the image at `path` itself
    /// (`open_disk`), and not into a delta file.
    pub(crate) fn writes_image(drive: u8, path: &Path, opts: &MountOptions) -> bool {
        if opts.overlay.is_some() || Self::is_cd(path, opts) {
            return false;
        }
        if Self::is_floppy_for(drive, path, opts) {
            return true;
        }
        // Its notes are for the mount itself.
        let notes = crate::diskdelta::take_notes();
        let opts = MountOptions { in_place: false, ..opts.clone() };
        let beside = Self::default_delta(path, &opts);
        let _ = crate::diskdelta::take_notes();
        notes.into_iter().for_each(crate::diskdelta::note);
        beside.is_none()
    }

    /// The floppy or hard disk image at `path`, its changes in a delta
    /// file (`diskdelta`) in the mount's overlay folder if it has one, and
    /// otherwise beside a hard disk image (`default_delta`).
    fn open_disk(
        path: &Path,
        floppy: bool,
        opts: &MountOptions,
        others: &Others,
    ) -> Result<DiskImage, String> {
        if let Some(plain) = Self::plain_delta(path, opts) {
            let delta = crate::diskdelta::place(path, &plain, others);
            let dir = opts.overlay.as_deref().unwrap_or(Path::new(""));
            crate::beside::write(&delta, dir)?;
            if !opts.read_only && !hostfs::exists(&delta) {
                let may = |file: &Path| crate::beside::write(file, dir).is_ok();
                crate::diskdelta::bring_back(path, &plain, &delta, may);
                if delta != plain && !hostfs::exists(&delta) {
                    let shown = crate::mount::display_host_path;
                    crate::diskdelta::note(format!(
                        "{} is of another image with this file name, so what is written to {} \
                         goes to {}",
                        shown(&plain),
                        shown(path),
                        shown(&delta)
                    ));
                }
            }
            return DiskImage::open_delta(path, &delta, floppy, opts.geometry, opts.read_only);
        }
        let beside = match floppy {
            false => Self::default_delta(path, opts),
            true => None,
        };
        match beside {
            Some((delta, read_only)) => {
                crate::beside::write(&delta, path.parent().unwrap_or(Path::new("")))?;
                let disk = DiskImage::open_delta(path, &delta, floppy, opts.geometry, read_only)?;
                let note = match read_only {
                    false => Self::default_delta_note(path, &delta),
                    true => format!(
                        "{}: the drive is read-only, and shows the image with the changes in {} \
                         beside it",
                        crate::mount::display_host_path(path),
                        crate::mount::display_host_path(&delta)
                    ),
                };
                crate::diskdelta::note(note);
                Ok(disk)
            }
            None => {
                let read_only = opts.read_only || !crate::beside::may_write(path);
                DiskImage::open(path, floppy, opts.geometry, read_only)
            }
        }
    }

    /// What to tell of the hard disk image at `path` whose changes go to
    /// its default delta file `delta`: where they go, and how to get them
    /// into the image or write the image itself.
    pub fn default_delta_note(path: &Path, delta: &Path) -> String {
        format!(
            "{}: what is written to it goes to {} beside it, and the image stays as it is. \
             `COMMIT drive` (or rust-dos commit IMAGE) writes the changes into the image; \
             -inplace on the mount writes the image itself",
            crate::mount::display_host_path(path),
            crate::mount::display_host_path(delta)
        )
    }

    /// Where the changes of the hard disk image at `path` are when the
    /// mount has no overlay folder: `<image>.rdelta` beside it, the same
    /// for every run and every configuration that mounts the image, as the
    /// image itself would be, and whether the disk is read-only. A delta
    /// file that is there is the disk's changes, so a read-only mount
    /// (`-ro`, or an image that can't be written) shows them too, read
    /// only. With none there, the image is written as it is (None) with
    /// `-inplace`, for a mount that writes nothing, which stays
    /// write-protected, for an image in an archive (read-only without an
    /// overlay folder), and where no file can be made beside the image
    /// (the note says so). `-inplace` over a delta file that is there
    /// leaves it out, and the note says that too.
    pub(crate) fn default_delta(path: &Path, opts: &MountOptions) -> Option<(PathBuf, bool)> {
        if hostfs::is_layer(path) {
            return None;
        }
        let delta = crate::diskdelta::beside(path);
        let there = hostfs::is_file(&delta);
        if opts.in_place {
            if there {
                crate::diskdelta::note(format!(
                    "{}: -inplace leaves out the changes in {} beside it, and once the image \
                     is written they no longer fit it: to keep them, mount it without -inplace \
                     and COMMIT them first",
                    crate::mount::display_host_path(path),
                    crate::mount::display_host_path(&delta)
                ));
            }
            return None;
        }
        let writable = !opts.read_only
            && hostfs::OpenOptions::new()
                .read(true)
                .write(true)
                .open(path)
                .is_ok();
        if there {
            return Some((delta, !writable));
        }
        if !writable {
            return None;
        }
        // hostfs has no `create_new`, and the delta file is a host path.
        let probe = crate::diskdelta::with_suffix(&delta, ".probe");
        match std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&probe)
        {
            Ok(file) => {
                drop(file);
                let _ = hostfs::remove_file(&probe);
                Some((delta, false))
            }
            Err(e) => {
                crate::diskdelta::note(format!(
                    "{}: no delta file can be made beside it ({}), so what is written to it goes \
                     into the image",
                    crate::mount::display_host_path(path),
                    e
                ));
                None
            }
        }
    }

    /// Where the changes of the disk image at `path` go, under the mount's
    /// overlay folder, which images with the same file name (`others`) can
    /// share (`diskdelta::place`).
    pub(super) fn delta_for(path: &Path, opts: &MountOptions, others: &Others) -> Option<PathBuf> {
        Some(crate::diskdelta::place(path, &Self::plain_delta(path, opts)?, others))
    }

    /// What else is in the drives as `drive` has `images`, and written by
    /// the open files that stay so: one on a disk that is out of its drive
    /// goes on writing to it.
    pub(super) fn others(
        &self,
        drive: u8,
        images: &[PathBuf],
        stays: impl Fn(u16, &OpenFile) -> bool,
    ) -> Others {
        let rest = || (0..DRIVE_SLOTS).filter(|&d| d != drive).filter_map(|d| self.drive(d));
        let open = self.open_files.iter().filter(|&(&sft, open)| stays(sft, open));
        let open = open.filter_map(|(_, open)| match &open.data {
            OpenData::Fat { volume, .. } => Some(volume.disk()),
            _ => None,
        });
        let written = |disk: &Rc<DiskImage>| {
            Some((disk.path().to_path_buf(), disk.delta_path()?.to_path_buf()))
        };
        Others {
            images: rest().flat_map(|d| &d.images).chain(images).cloned().collect(),
            written: rest().filter_map(Drive::disk).chain(open).filter_map(written).collect(),
        }
    }

    /// Where an image alone has its changes under the overlay folder:
    /// `<image>.rdelta`, beside where the image would be copied up to. An
    /// image in an archive that was copied up whole before deltas is
    /// written to as it is.
    fn plain_delta(path: &Path, opts: &MountOptions) -> Option<PathBuf> {
        let upper = opts.overlay.as_ref()?;
        let name = match hostfs::is_layer(path) {
            true => hostfs::layer_path(path),
            false => path.file_name()?.to_string_lossy().into_owned(),
        };
        if hostfs::is_layer(path) && hostfs::is_file(upper.join(&name)) {
            return None;
        }
        Some(upper.join(format!("{}.rdelta", name)))
    }

    /// The type, storage, volume label and writability of the disk mounted
    /// as `number`: the image's sectors for the BIOS, a floppy's for 0 and 1
    /// and a hard disk's for 2 and 3, whatever file system they hold, or
    /// none.
    fn raw_storage(
        number: u8,
        path: &Path,
        opts: &MountOptions,
        others: &Others,
    ) -> Result<(DriveKind, Storage, String, bool), String> {
        if diskimage::detect(path, opts.kind) == Ok(ImageKind::Cd) {
            return Err(format!("{} is a CD image, which can't be mounted by number", path.display()));
        }
        let floppy = number < FLOPPY_DRIVES;
        let disk = Self::open_disk(path, floppy, opts, others)?;
        let kind = if floppy { DriveKind::Floppy } else { DriveKind::HardDisk };
        let writable = disk.writable();
        Ok((kind, Storage::Raw(Rc::new(disk)), String::new(), writable))
    }

    /// Whether a CD image can go in `drive`: not in a floppy drive, and not
    /// as C:.
    fn check_cd_drive(drive: u8) -> Result<(), String> {
        if drive < FLOPPY_DRIVES {
            return Err(format!("Drive {}: is a floppy drive and can't be a CD-ROM", drive_letter(drive)));
        }
        if drive == DRIVE_C {
            return Err("Drive C: can't be a CD-ROM".to_string());
        }
        Ok(())
    }

    /// The type, storage, volume label and writability of a CD drive with
    /// `image` in it, which reads its first pregap as `opts` say, else as
    /// `cd_pregap` does.
    fn cd_storage(
        image: CdImage,
        opts: &MountOptions,
        cd_pregap: CdPregap,
    ) -> Result<(DriveKind, Storage, String, bool), String> {
        image.set_pregap(opts.pregap.unwrap_or(cd_pregap));
        // A disc of only audio tracks has no file system. Windows 98's
        // CDFS calls it "Audio CD".
        let (files, volume_label, win32_label, sectors, long_names) = match image.data_track() {
            Some(_) => {
                let volume = crate::cdrom::iso9660::read_volume(&image)?;
                let names = volume.long_names;
                (volume.files, volume.label, volume.win32_label, volume.sectors, names)
            }
            None => (
                MemFs::new(),
                "AUDIO_CD".to_string(),
                "Audio CD".to_string(),
                0,
                LongNames::Primary,
            ),
        };
        // A label the mount names is the one Windows gives too.
        let win32_label = (!Self::names_label(opts)).then_some(win32_label);
        let volume_label = if volume_label.is_empty() { "CDROM".to_string() } else { volume_label };
        // Which subchannel file beside the image it reads, and the disc's
        // copy protection and what the image lacks for its check, for the
        // log.
        for note in image.notes().iter().cloned().chain(image.protection_notes()) {
            crate::diskdelta::note(note);
        }
        let storage = Storage::Tree {
            files,
            image: Some(Rc::new(image)),
            sectors,
            long_names,
            win32_label,
        };
        Ok((DriveKind::CdRom, storage, volume_label, false))
    }

    /// The storage of the CD image at `path`, which is in no drive: an
    /// image in an archive by its path there, as `FileId::Disc` has it.
    /// The archive's layer is needed only while the image is opened.
    pub(super) fn cd_out_of_drive(
        path: &Path,
        opts: &MountOptions,
        cd_pregap: CdPregap,
    ) -> Result<Storage, String> {
        let archive = match crate::archive::split(path) {
            Some((archive, inner)) if !hostfs::exists(path) => {
                let stack = crate::archive::open(&archive)?;
                let guard = HostGuard::default();
                Some((Self::overlaid(Box::new(stack), archive, None, &guard)?, inner))
            }
            _ => None,
        };
        let path = match &archive {
            Some((overlaid, inner)) => overlaid.layer.root().join(inner),
            None => path.to_path_buf(),
        };
        let (_, storage, ..) = Self::cd_storage(CdImage::open(&path)?, opts, cd_pregap)?;
        Ok(storage)
    }

    /// The type, storage, volume label and writability of `drive` with the
    /// floppy or hard disk image `open` opens, which was `found` to be of
    /// that kind and `name` names in messages.
    fn fat_storage(
        drive: u8,
        found: ImageKind,
        name: &str,
        open: impl FnOnce() -> Result<DiskImage, String>,
    ) -> Result<(DriveKind, Storage, String, bool), String> {
        let open = || -> Result<(Rc<DiskImage>, FatVolume), String> {
            let disk = Rc::new(open()?);
            let (start, sectors) = disk.fat_volume()?;
            let volume = FatVolume::open(disk.clone(), start, sectors)?;
            Ok((disk, volume))
        };
        let (disk, volume) = open().map_err(|e| match found {
            ImageKind::HardDisk if drive < FLOPPY_DRIVES => {
                format!("Drive {}: is a floppy drive and can't hold a hard disk image", drive_letter(drive))
            }
            _ => format!("{}: {}", name, e),
        })?;
        let volume_label = volume.label().unwrap_or_default();
        let kind = if disk.is_floppy() { DriveKind::Floppy } else { DriveKind::HardDisk };
        Ok((kind, Storage::Fat(Rc::new(volume)), volume_label, disk.writable()))
    }

    /// Mount a disk or CD image held in memory as `drive`, replacing what is
    /// there, as `mount` mounts an image file named `name`: which kind of
    /// image it is comes from `opts.kind`, the name and the contents (see
    /// `diskimage::detect_memory`).
    pub fn mount_memory_image(
        &mut self,
        drive: u8,
        name: &str,
        data: MemoryImage,
        opts: MountOptions,
    ) -> Result<(), String> {
        Self::check_image_drive(drive, &opts)?;
        let found = diskimage::detect_memory(name, &data, opts.kind)?;
        let (kind, storage, volume_label, writable) = if found == ImageKind::Cd {
            Self::check_cd_drive(drive)?;
            Self::cd_storage(CdImage::from_memory(name, data)?, &opts, self.cd_pregap)?
        } else {
            let floppy = found == ImageKind::Floppy || drive < FLOPPY_DRIVES;
            let open = || DiskImage::from_memory(name, data, floppy, opts.geometry, opts.read_only);
            Self::fat_storage(drive, found, name, open)?
        };
        self.insert_image_drive(drive, kind, storage, &volume_label, writable, &opts);
        Ok(())
    }

    /// Mount the floppy or hard disk image `disk` as `drive`, replacing what
    /// is there: one made in memory (`DiskImage::blank_hard_disk`).
    pub fn mount_disk_image(&mut self, drive: u8, disk: DiskImage, opts: MountOptions) -> Result<(), String> {
        Self::check_image_drive(drive, &opts)?;
        let found = if disk.is_floppy() { ImageKind::Floppy } else { ImageKind::HardDisk };
        let name = disk.path().display().to_string();
        let (kind, storage, volume_label, writable) = Self::fat_storage(drive, found, &name, || Ok(disk))?;
        self.insert_image_drive(drive, kind, storage, &volume_label, writable, &opts);
        Ok(())
    }

    /// Whether an image held in memory can be mounted as `drive`.
    fn check_image_drive(drive: u8, opts: &MountOptions) -> Result<(), String> {
        if drive >= LASTDRIVE {
            return Err("Invalid drive letter".to_string());
        }
        if drive == DRIVE_Z || opts.kind == DriveKind::Virtual {
            return Err(format!("Drive {}: is reserved", drive_letter(drive)));
        }
        Ok(())
    }

    /// Put an image held in memory in `drive`, closing the files open on
    /// what was there (`close_drive_files`).
    fn insert_image_drive(
        &mut self,
        drive: u8,
        kind: DriveKind,
        storage: Storage,
        volume_label: &str,
        writable: bool,
        opts: &MountOptions,
    ) {
        self.close_drive_files(drive);
        let new = Drive {
            kind,
            storage,
            current_dir: String::new(),
            label: Self::label_for(opts, volume_label),
            set_label: None,
            read_only: opts.read_only || !writable,
            mount: None,
            images: Vec::new(),
            image: 0,
            media_changed: true,
            own: None,
            boot_cd: None,
            shared: None,
            overlay: None,
            beside: Vec::new(),
            by_guest: false,
        };
        self.set_drive(drive, Some(new));
    }

    /// Take `cd_pregap`: CD drives mounted from here on without `-pregap`
    /// read the first pregap as it says, and so do the discs in such
    /// drives now. A drive mounted with `-pregap` keeps it, and one put in
    /// from memory keeps what it was mounted with.
    pub fn set_cd_pregap(&mut self, pregap: CdPregap) {
        self.cd_pregap = pregap;
        for d in self.drives.iter().flatten() {
            let Some(spec) = &d.mount else {
                continue;
            };
            if let Some(image) = d.image() {
                image.set_pregap(spec.opts.pregap.unwrap_or(pregap));
            }
        }
    }

    /// Put the next image in a drive mounted from a list of them, as
    /// Ctrl+F4 does. Files open on the drive keep reading the disk they were
    /// opened on, and the current directory stays if the new disk has it.
    /// Returns what changed, or None for a drive with one image or none.
    pub fn swap_image(&mut self, drive: u8) -> Result<Option<String>, String> {
        let Some(d) = self.drive(drive).filter(|d| d.images.len() > 1) else {
            return Ok(None);
        };
        self.select_image(drive, (d.image + 1) % d.images.len())
    }

    /// `swap_image` with `images`, the one in among them, for the drive to
    /// change between from here on.
    pub fn swap_among(&mut self, drive: u8, images: &[PathBuf]) -> Result<Option<String>, String> {
        self.or_as_before(drive, |disk| {
            disk.set_images(drive, images)?;
            disk.swap_image(drive)
        })
    }

    /// Do `change`, which puts another image in `drive`. If it fails, the
    /// drive has the images it had and the machine what it was given: one
    /// that didn't go in isn't the machine's.
    fn or_as_before<T>(
        &mut self,
        drive: u8,
        change: impl FnOnce(&mut Self) -> Result<T, String>,
    ) -> Result<T, String> {
        let before = self
            .images(drive)
            .map(|(images, _)| images.to_vec())
            .unwrap_or_default();
        let rights = self.guard.rights();
        let changed = change(self);
        if changed.is_err() {
            let _ = self.set_images(drive, &before);
            self.guard.put_back(rights);
            self.host_dirs.forget();
        }
        changed
    }

    /// The images of a drive mounted from images, and which one is in.
    pub fn images(&self, drive: u8) -> Option<(&[PathBuf], usize)> {
        self.drive(drive).filter(|d| !d.images.is_empty()).map(|d| (d.images.as_slice(), d.image))
    }

    /// Put image `index` of a drive mounted from images in, as `swap_image`
    /// does the next. Returns what changed, or None if it is in already.
    pub fn select_image(&mut self, drive: u8, index: usize) -> Result<Option<String>, String> {
        let image = self.drive(drive).and_then(|d| Some((d, d.images.get(index)?)));
        let Some((d, image)) = image else {
            return Err(format!("Drive {} has no disk {}", drive_name(drive), index + 1));
        };
        // One of the drive's own is for whom the drive is. One that joined
        // them is for the player, who didn't name it: what it names in
        // turn is another matter.
        let joined = !d.own_images().contains(image);
        let opening = match joined || d.by_guest {
            true => self.opening_beside(drive, image),
            false => Opening::as_around(),
        };
        self.select_opened(drive, index, opening).map_err(|e| if joined { advised(e) } else { e })
    }

    /// For whom an image that rust-dos found for `drive` is opened: with
    /// what lies in its folder and what the machine has, and in a drive
    /// that a batch file mounted with what the machine has alone.
    pub(crate) fn opening_beside(&self, drive: u8, image: &Path) -> Opening {
        match image.parent() {
            Some(folder) if !self.is_by_guest(drive) && !Opening::is_of_given() => {
                Opening::of_given(&self.guard.with_folder(folder))
            }
            _ => Opening::of_given(&self.guard),
        }
    }

    /// Put the image at `path`, which the player picked, in `drive` in
    /// place of the one in it, which stays among the drive's images. That
    /// is the player's yes to the image, also in a drive that a batch file
    /// mounted, and with one they named to the files that it names. Returns
    /// what `select_image` does.
    pub fn insert_image(
        &mut self,
        drive: u8,
        path: &Path,
        picked: Picked,
    ) -> Result<Option<String>, String> {
        if self.images(drive).is_none() {
            return Err("The drive isn't mounted from a disk image".to_string());
        }
        self.or_as_before(drive, |disk| disk.insert_picked(drive, path, picked))
    }

    fn insert_picked(
        &mut self,
        drive: u8,
        path: &Path,
        picked: Picked,
    ) -> Result<Option<String>, String> {
        let d = self.drive(drive).expect("a drive with images");
        // One of the drive's by the name that people know it by, which is
        // all there is of an image in an archive.
        let listed = d.images.iter().position(|image| d.shown(image.clone()) == path);
        let at = match listed {
            Some(at) => at,
            None => {
                let shown = crate::mount::display_host_path(path);
                let image = self.joinable(drive, path).map_err(|e| format!("{}: {}", shown, e))?;
                let mut list = d.images.clone();
                list.push(image.clone());
                self.set_images(drive, &list)?;
                let (images, _) = self.images(drive).unwrap_or_default();
                let at = images.iter().position(|i| *i == image);
                at.ok_or_else(|| format!("{} can't go in the drive", shown))?
            }
        };
        let d = self.drive(drive).expect("a drive with images");
        let image = &d.images[at];
        let opening = match picked {
            Picked::Named => Opening::as_player(),
            Picked::Offered if d.own_images().contains(image) => {
                return self.select_image(drive, at);
            }
            Picked::Offered => match image.parent() {
                Some(folder) => Opening::of_given(&self.guard.with_folder(folder)),
                None => Opening::of_given(&self.guard),
            },
        };
        self.select_opened(drive, at, opening).map_err(advised)
    }

    /// The drive that files on the image at `path` were opened in and that
    /// has another image in now, if any still are and it isn't `drive`.
    pub fn left_open(&self, drive: u8, path: &Path) -> Option<u8> {
        let path = hostfs::canonicalize(path).ok()?;
        self.open_files.values().find_map(|open| match &open.data {
            OpenData::Fat { volume, .. } if volume.disk().path() == path => {
                let holds = self.drive(open.drive).is_some_and(|d| d.holds(&path));
                (open.drive != drive && !holds).then_some(open.drive)
            }
            _ => None,
        })
    }

    /// The disk of the image at `path`, if files that were opened on it
    /// before it left its drive are still open. They go on writing to it,
    /// and a second one over the same image would give out the same free
    /// clusters, and the same blocks of a delta file, for others.
    fn disk_in_use(
        &self,
        drive: u8,
        path: &Path,
    ) -> Option<(DriveKind, Storage, String, bool)> {
        let volume = self.open_files.values().find_map(|open| match &open.data {
            OpenData::Fat { volume, .. } => Some(volume).filter(|v| v.disk().path() == path),
            _ => None,
        })?;
        let disk = volume.disk();
        let kind = if disk.is_floppy() {
            DriveKind::Floppy
        } else {
            DriveKind::HardDisk
        };
        // A drive by number has the disk's sectors alone (`raw_storage`).
        let (storage, label) = match drive_number(drive) {
            Some(_) => (Storage::Raw(disk.clone()), String::new()),
            None => (Storage::Fat(volume.clone()), volume.label().unwrap_or_default()),
        };
        Some((kind, storage, label, disk.writable()))
    }

    /// `select_image`, with the image opened as `opening` says.
    fn select_opened(
        &mut self,
        drive: u8,
        index: usize,
        opening: Opening,
    ) -> Result<Option<String>, String> {
        let name = drive_name(drive);
        let Some(d) = self.drive(drive).filter(|d| index < d.images.len()) else {
            return Err(format!("Drive {} has no disk {}", name, index + 1));
        };
        if d.image == index {
            return Ok(None);
        }
        let path = d.images[index].clone();
        let opts = d.options_of(index);
        let others = self.others(drive, &d.images, |_, _| true);
        let opened = match self.disk_in_use(drive, &path) {
            Some(disk) => Ok(disk),
            None => Self::open_image(drive, &path, &opts, &others, self.cd_pregap),
        };
        let (kind, storage, volume_label, writable) =
            opened.map_err(|e| opening.refused().unwrap_or(e))?;
        let beside = opening.opened();
        let d = self.drives[drive as usize].as_mut().unwrap();
        if kind != d.kind {
            return Err(format!("{} can't go in drive {}, which is a {}", path.display(), name, d.kind.name()));
        }
        let old = std::mem::replace(&mut d.storage, storage);
        let image = std::mem::replace(&mut d.image, index);
        let label = std::mem::replace(&mut d.label, Self::label_for(&opts, &volume_label));
        d.set_label = None;
        let had = d.beside.clone();
        d.beside.retain(|file| !beside.contains(file));
        d.beside.extend(beside);
        let read_only = std::mem::replace(&mut d.read_only, opts.read_only || !writable);
        // For a load that fails, as `set_drive` keeps a drive.
        if let Some(replaced) = &mut self.replaced {
            let disk = super::state::Replaced::Disk {
                drive,
                storage: old,
                image,
                label,
                read_only,
                beside: had,
            };
            replaced.push(disk);
        }
        let d = self.drives[drive as usize].as_mut().unwrap();
        d.media_changed = true;
        let count = d.images.len();
        let current = format!("{}\\{}", name, d.current_dir);
        if drive < LASTDRIVE
            && !self.is_directory(&current)
            && let Some(d) = self.drives[drive as usize].as_mut()
        {
            d.current_dir.clear();
        }
        self.drive_changed(drive);
        let file = path.file_name().map_or_else(|| path.display().to_string(), |n| n.to_string_lossy().into_owned());
        Ok(Some(format!("Drive {} disk {} of {}: {}", name, index + 1, count, file)))
    }

    /// Add `path` to the end of the images of a drive mounted from images,
    /// for `select_image` or Ctrl+F4 to put in later.
    pub fn add_image(&mut self, drive: u8, path: &Path) -> Result<(), String> {
        if !hostfs::is_file(path) {
            return Err(format!("{} is not a disk or CD image", path.display()));
        }
        let canonical = hostfs::canonicalize(path).map_err(|e| e.to_string())?;
        if crate::own_files::protects(&canonical) {
            return Err(format!("{} is one of rust-dos's own files", path.display()));
        }
        let elsewhere = (0..DRIVE_SLOTS).find(|&d| self.drive(d).is_some_and(|other| other.images.contains(&canonical)));
        if let Some(other) = elsewhere {
            return Err(format!("{} is already mounted as {}", path.display(), drive_name(other)));
        }
        let Some(d) = self.drives.get_mut(drive as usize).and_then(Option::as_mut).filter(|d| !d.images.is_empty())
        else {
            return Err(format!("Drive {} isn't mounted from disk images", drive_name(drive)));
        };
        // The mount as saved states have it lists them all.
        if let Some(mount) = d.mount.as_mut() {
            mount.opts.more_images.push(canonical.clone());
        }
        if let Some(own) = &mut d.own {
            own.push(canonical.clone());
        }
        d.images.push(canonical);
        self.drive_changed(drive);
        Ok(())
    }

    /// Whether the player mounted `drive` with a list of images, or added
    /// some to it (`add_image`): `set_images` makes none of a drive.
    pub fn is_list(&self, drive: u8) -> bool {
        self.drive(drive).is_some_and(|d| d.own_images().len() > 1)
    }

    /// The images that `drive` changes between, if it is mounted from any.
    pub fn discs(&self, drive: u8) -> Option<Discs> {
        let d = self.drive(drive).filter(|d| !d.images.is_empty())?;
        let images = d.images.iter().map(|i| d.shown(i.clone())).collect();
        Some(Discs {
            images,
            at: d.image,
            kind: d.kind,
            beside: d.beside.clone(),
        })
    }

    /// `discs`, if others joined those it was mounted from (`set_images`).
    pub fn joined(&self, drive: u8) -> Option<Discs> {
        self.discs(drive).filter(|_| self.drive(drive).is_some_and(|d| d.own.is_some()))
    }

    /// Have `drive` change between its images and `discs`, which it or
    /// another mount of it had: with the files that were opened with those,
    /// which they need again. A drive that is of another kind now can't
    /// take them.
    pub fn keep_discs(&mut self, drive: u8, discs: &Discs) -> Result<(), String> {
        if self.drive_kind(drive) != Some(discs.kind) {
            return Ok(());
        }
        let (now, at) = self.images(drive).unwrap_or_default();
        let now = now.get(at).cloned();
        let mut list: Vec<_> = discs.images.iter().map(|i| self.unshown(drive, i)).collect();
        list.extend(now.filter(|now| !list.contains(now)));
        self.set_images_with(drive, &list, &discs.beside)
    }

    /// The path that `drive` has for an image of `joined`.
    pub fn unshown(&self, drive: u8, image: &Path) -> PathBuf {
        self.drive(drive).map_or_else(|| image.to_path_buf(), |d| d.unshown(image))
    }

    /// The image at `path` as `drive` keeps it, if it can join the drive's
    /// others (`set_images`): a file that is there and in no other drive,
    /// and none of rust-dos's own, since the machine writes to its disks.
    pub fn joinable(&self, drive: u8, path: &Path) -> Result<PathBuf, String> {
        let canonical = hostfs::canonicalize(path).map_err(|e| e.to_string())?;
        if !hostfs::is_file(&canonical) {
            return Err("it is not a disk or CD image".to_string());
        }
        if crate::own_files::protects(&canonical) {
            return Err("it is one of rust-dos's own files".to_string());
        }
        let elsewhere = (0..DRIVE_SLOTS).find(|&d| {
            d != drive && self.drive(d).is_some_and(|other| other.images.contains(&canonical))
        });
        match elsewhere {
            Some(other) => Err(format!("it is in drive {}", drive_name(other))),
            None => Ok(canonical),
        }
    }

    /// Whether the machine itself could mount `image` as `drive` has its
    /// own: no less may be done with it. For an image that nobody picked in
    /// a drive that a batch file mounted, and one that a state from
    /// elsewhere names.
    pub fn is_given_for(&self, drive: u8, image: &Path) -> Result<(), String> {
        let d = self.drive(drive).ok_or("Drive not mounted")?;
        let opts = d.mount.as_ref().map(|mount| mount.opts.clone()).unwrap_or_default();
        let opts = MountOptions { more_images: Vec::new(), ..opts };
        let found = self.guard.check_mount(drive, image, opts.clone())?;
        match d.kind == DriveKind::CdRom || found == opts {
            true => Ok(()),
            false => Err(format!("{} can't be written to", crate::mount::display_host_path(image))),
        }
    }

    /// Whether `image` can join those of `drive` without the player's pick.
    pub fn joins_alone(&self, drive: u8, image: &Path) -> bool {
        self.joinable(drive, image).is_ok()
            && (!self.is_by_guest(drive) || self.is_given_for(drive, image).is_ok())
    }

    /// Take `images`, which `drive` is mounted from now, out of those that
    /// joined another drive's.
    fn take_from_others(&mut self, drive: u8, images: &[PathBuf]) {
        for other in (0..DRIVE_SLOTS).filter(|&d| d != drive) {
            let Some(d) = self.drive(other).filter(|d| d.own.is_some()) else {
                continue;
            };
            let now = &d.images[d.image];
            let stays = |image: &&PathBuf| *image == now || !images.contains(image);
            let left: Vec<PathBuf> = d.images.iter().filter(stays).cloned().collect();
            if left.len() < d.images.len() {
                let _ = self.set_images(other, &left);
            }
        }
    }

    /// Give a drive mounted from an image `images` to change between, the
    /// one in among them: those that are `joinable`, and all of its own.
    /// The drive's mount, which the configuration keeps, stays as it was.
    pub fn set_images(&mut self, drive: u8, images: &[PathBuf]) -> Result<(), String> {
        self.set_images_with(drive, images, &[])
    }

    /// `set_images`, with files that were opened with those images before.
    pub(super) fn set_images_with(
        &mut self,
        drive: u8,
        images: &[PathBuf],
        files: &[PathBuf],
    ) -> Result<(), String> {
        let not_mounted = || format!("Drive {} isn't mounted from disk images", drive_name(drive));
        let (now, at) = self.images(drive).ok_or_else(not_mounted)?;
        let now = now[at].clone();
        let own = self.drive(drive).map(|d| d.own_images().to_vec()).unwrap_or_default();
        let mut list: Vec<PathBuf> = Vec::new();
        for image in images {
            // The one in and the drive's own are kept, also once a file is
            // gone.
            let stays = *image == now || own.contains(image);
            let image = if stays { Ok(image.clone()) } else { self.joinable(drive, image) };
            if let Ok(image) = image
                && !list.contains(&image)
            {
                list.push(image);
            }
        }
        let Some(at) = list.iter().position(|image| *image == now) else {
            return Err(format!("{} is in drive {}", now.display(), drive_name(drive)));
        };
        let d = self.drives[drive as usize].as_mut().ok_or_else(not_mounted)?;
        let own_before = std::mem::replace(&mut d.own, (list != own).then_some(own));
        let images = std::mem::replace(&mut d.images, list);
        let image = std::mem::replace(&mut d.image, at);
        let beside = d.beside.clone();
        d.beside.extend(files.iter().filter(|file| !beside.contains(file)).cloned());
        // For a load that fails, as `set_drive` keeps a drive.
        if let Some(replaced) = &mut self.replaced {
            let own = own_before;
            replaced.push(super::state::Replaced::Images { drive, images, own, image, beside });
        }
        self.drive_changed(drive);
        Ok(())
    }

    /// Take image `index`, which must not be the one in, out of the images
    /// of a drive mounted from images.
    pub fn remove_image(&mut self, drive: u8, index: usize) -> Result<(), String> {
        let name = drive_name(drive);
        let Some(d) = self.drives.get_mut(drive as usize).and_then(Option::as_mut).filter(|d| index < d.images.len())
        else {
            return Err(format!("Drive {} has no disk {}", name, index + 1));
        };
        if d.image == index {
            return Err(format!("Disk {} is in drive {}", index + 1, name));
        }
        let image = d.images.remove(index);
        if d.image > index {
            d.image -= 1;
        }
        // The mount names those that the drive was mounted from.
        let index = match &mut d.own {
            None => Some(index),
            Some(own) => {
                let at = own.iter().position(|i| *i == image).filter(|_| own.len() > 1);
                at.inspect(|&at| drop(own.remove(at)))
            }
        };
        if d.own.as_ref() == Some(&d.images) {
            d.own = None;
        }
        if let (Some(index), Some(mount)) = (index, d.mount.as_mut()) {
            // As they were given: `images` has one in an archive by a path of
            // this run's.
            let more = &mut mount.opts.more_images;
            match index.checked_sub(1) {
                Some(index) => drop(more.remove(index)),
                None => mount.path = more.remove(0),
            }
        }
        self.drive_changed(drive);
        Ok(())
    }

    /// Mount `files` as the read-only drive `drive`, which must not be
    /// mounted yet. C: and Z: are taken.
    pub fn mount_memory(&mut self, drive: u8, files: MemFs, label: &str) -> Result<(), String> {
        if drive >= LASTDRIVE || drive == DRIVE_C || drive == DRIVE_Z {
            return Err(format!("Drive {}: is reserved", drive_letter(drive.min(LASTDRIVE - 1))));
        }
        if self.is_mounted(drive) {
            return Err(format!("Drive {}: is already mounted", drive_letter(drive)));
        }
        self.set_drive(drive, Some(Self::memory_drive(files, label)));
        Ok(())
    }

    /// Leave C: empty and read-only. DOS always has a C: drive.
    pub fn empty_drive_c(&mut self) {
        self.release_drive_files(DRIVE_C);
        self.set_drive(DRIVE_C, Some(Self::memory_drive(MemFs::new(), "")));
    }

    /// Whether nothing is mounted on `drive`: it isn't there, or it is an
    /// empty C: (`empty_drive_c`), which a mount takes the place of.
    pub fn is_free(&self, drive: u8) -> bool {
        let kind = self.drive_kind(drive);
        kind.is_none() || (drive == DRIVE_C && kind == Some(DriveKind::Virtual))
    }

    /// The drives on other letters than `spec`'s that have one of its
    /// images. An image can be on one drive only, so `spec` can't be mounted
    /// until they are gone. One in an archive could be, but the two drives
    /// would keep their changes in two delta files (`diskdelta::place`), so
    /// each would miss what was saved on the other.
    pub fn others_with(&self, spec: &MountSpec) -> Vec<u8> {
        let images = std::iter::once(&spec.path).chain(&spec.opts.more_images);
        let images: Vec<(PathBuf, Option<String>)> = images
            .filter_map(|image| match hostfs::exists(image) {
                true => Some((hostfs::canonicalize(image).ok()?, None)),
                false => {
                    let (archive, inner) = crate::archive::split(image)?;
                    Some((hostfs::canonicalize(&archive).ok()?, Some(inner)))
                }
            })
            .collect();
        let has = |d: &Drive| {
            images.iter().any(|(path, inner)| match inner {
                Some(inner) => d.holds_of_archive(path, inner),
                None if d.overlay.as_ref().is_some_and(|o| o.lower == *path) => {
                    let _opening = Opening::as_around();
                    let variant = spec.opts.variant.as_deref();
                    let stack = crate::archive::open_variant(path, variant).ok();
                    let inner = stack.and_then(|stack| archive_image(&stack.files()));
                    // As C:, the archive is its files, not the CD in it.
                    let as_files = spec.drive == DRIVE_C && d.kind == DriveKind::CdRom;
                    !as_files && inner.is_some_and(|inner| d.holds_of_archive(path, &inner))
                }
                None => d.holds(path),
            })
        };
        (0..DRIVE_SLOTS)
            .filter(|&drive| drive != spec.drive && self.drive(drive).is_some_and(has))
            .collect()
    }

    /// Put `new` in place of what `drive` is. While a state loads, the drive
    /// from before stays whole (`replaced`), for a load that fails.
    fn set_drive(&mut self, drive: u8, new: Option<Drive>) {
        let old = std::mem::replace(&mut self.drives[drive as usize], new);
        if let Some(replaced) = &mut self.replaced {
            replaced.push(super::state::Replaced::Drive(drive, old));
        }
        self.drive_changed(drive);
        self.keep_trees();
    }

    /// What is known of the free space of folders that no drive is on any
    /// more goes, but not while a state loads, which may fail.
    pub(super) fn keep_trees(&self) {
        if self.replaced.is_none() {
            let drives = self.drives.iter().flatten();
            let roots: Vec<&Path> = drives.filter_map(Drive::host_root).collect();
            self.host_dirs.keep_trees(&roots);
        }
    }

    /// Only what is mounted now is the machine's (`HostGuard`).
    pub fn forget_unmounted(&mut self) {
        self.guard.forget_unmounted();
        // Listings from before can show what a link led to.
        self.host_dirs.forget();
    }

    /// Unmount `drive`, closing its open files, except those on a CD image
    /// (`close_drive_files`). C: and Z: cannot be removed.
    /// If it was the current drive, C: becomes current.
    pub fn unmount(&mut self, drive: u8) -> Result<(), String> {
        if drive >= DRIVE_SLOTS || !self.is_mounted(drive) {
            return Err("Drive not mounted".to_string());
        }
        if drive == DRIVE_C || drive == DRIVE_Z {
            return Err(format!(
                "Drive {}: cannot be unmounted",
                drive_letter(drive)
            ));
        }
        self.release_drive_files(drive);
        self.set_drive(drive, None);
        if self.current_drive == drive {
            self.current_drive = DRIVE_C;
        }
        Ok(())
    }

    fn release_drive_files(&mut self, drive: u8) {
        self.close_drive_files(drive);
        if let Some(root) = self.drive(drive).and_then(|d| d.host_root()) {
            self.host_dirs.closed.drop_under(root);
        }
    }

    /// Whether the file `open` at `sft` closes when what is in `drive` goes
    /// (`close_drive_files`).
    pub(super) fn goes_with_drive(sft: u16, open: &OpenFile, drive: u8) -> bool {
        sft >= FIRST_FILE && open.drive == drive && !matches!(open.id, FileId::Disc(..))
    }

    /// Close the files open on `drive`, whose folder or disk goes. Files on
    /// a CD image stay open and keep reading their own disc, whatever is in
    /// the drive, as `swap_image` leaves them. Windows 98 SE keeps them open
    /// too: they read again once their disc is back, bytes they never read
    /// before included, and until then a read shows a full screen that asks
    /// for the disc (fixtures/probe-cd-change). Installers of
    /// several discs count on that: SWAT 3's reads its own SETUP.EXE on disc
    /// 1 after a visit of disc 2.
    fn close_drive_files(&mut self, drive: u8) {
        let goes = |sft: u16, f: &OpenFile| Self::goes_with_drive(sft, f, drive);
        // Closed by DOS, which emptied them at the create.
        self.settle_where(goes);
        let gone: Vec<u16> = self
            .open_files
            .iter()
            .filter(|&(&sft, f)| goes(sft, f))
            .map(|(&sft, _)| sft)
            .collect();
        for sft in gone {
            if let Some(open) = self.open_files.remove(&sft) {
                open.stamp_written();
            }
            self.forget_locks(sft);
            self.mark_dirty(sft);
        }
    }
}

/// `e`, with what the player can do if a disc needs a file outside its
/// folder that the machine hasn't got.
pub(super) fn advised(e: String) -> String {
    match e.ends_with(OUTSIDE) {
        true => format!("{e}. To use the disc, mount it in the settings window under Drives"),
        false => e,
    }
}

/// Why the host can't give `path`, if it can't: it isn't there, or the
/// host's error. The path is named as the user knows it: under the archive
/// it is in, and without Windows' `\?\`.
fn not_there(path: &Path, overlaid: Option<&Overlaid>) -> Option<String> {
    let e = hostfs::metadata(path).err()?;
    let shown = overlaid
        .and_then(|o| o.shown(path))
        .unwrap_or_else(|| path.to_path_buf());
    let shown = crate::mount::display_host_path(&shown);
    Some(if e.kind() == std::io::ErrorKind::NotFound {
        format!("{} isn't there", shown)
    } else {
        format!("{}: {}", shown, e)
    })
}
