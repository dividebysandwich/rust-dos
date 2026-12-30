//! What is mounted where: drive queries, boot CDs, shared disks and the current drive.

use super::*;

impl DiskController {
    pub(super) fn drive(&self, drive: u8) -> Option<&Drive> {
        self.drives.get(drive as usize).and_then(|d| d.as_ref())
    }

    /// The drive that boots when Rust-DOS starts (`MountOptions::boot`),
    /// if one does.
    pub fn boot_drive(&self) -> Option<u8> {
        (0..DRIVE_SLOTS).find(|&d| self.drive(d).and_then(|d| d.mount.as_ref()).is_some_and(|spec| spec.opts.boot))
    }

    /// Make `drive` the one that boots when Rust-DOS starts, or none.
    pub fn set_boot_drive(&mut self, drive: Option<u8>) {
        for (d, slot) in self.drives.iter_mut().enumerate() {
            if let Some(spec) = slot.as_mut().and_then(|d| d.mount.as_mut()) {
                spec.opts.boot = drive == Some(d as u8);
            }
        }
    }

    /// Have `drive` boot when Rust-DOS starts, in place of any other, or
    /// not.
    pub fn set_boots(&mut self, drive: u8, boots: bool) {
        if boots {
            self.set_boot_drive(Some(drive));
        } else if let Some(spec) = self.drives.get_mut(drive as usize).and_then(|d| d.as_mut()?.mount.as_mut()) {
            spec.opts.boot = false;
        }
    }

    pub fn is_mounted(&self, drive: u8) -> bool {
        self.drive(drive).is_some()
    }

    pub fn drive_kind(&self, drive: u8) -> Option<DriveKind> {
        self.drive(drive).map(|d| d.kind)
    }

    /// The kind of `drive` as the built-in Windows shows it to its
    /// programs, or None for a drive they don't see: one that isn't
    /// there, and rust-dos's own drives held in memory (Z: and the
    /// built-in Ultrasound software), which a real PC running Windows 98
    /// doesn't have. Lists of drives and the calls that take a drive's
    /// root leave them out. Their files stay reachable by path.
    pub fn windows_drive_kind(&self, drive: u8) -> Option<DriveKind> {
        self.drive_kind(drive).filter(|&kind| kind != DriveKind::Virtual)
    }

    pub fn is_writable(&self, drive: u8) -> bool {
        self.drive(drive).is_some_and(|d| d.writable())
    }

    pub fn volume_label(&self, drive: u8) -> Option<String> {
        self.drive(drive).map(|d| d.shown_label().to_string())
    }

    /// The label the built-in Windows gives for `drive`
    /// (GetVolumeInformationA): for a CD image the disc's own, as Windows
    /// 98's CDFS gives it (`IsoVolume::win32_label`), where DOS cuts it
    /// to 11 characters and upper-cases it (`normalize_label`), and DOS's
    /// otherwise. Command & Conquer: Renegade's setup looks for its disc
    /// by the label "Renegade Game". A label the mount or SetVolumeLabelA
    /// gave stays as DOS has it. The label is kept from when the disc
    /// went in, as CD checks may ask for it in a loop.
    pub fn win32_volume_label(&self, drive: u8) -> Option<String> {
        let d = self.drive(drive)?;
        let disc = match &d.storage {
            Storage::Tree {
                win32_label: Some(label),
                ..
            } if d.set_label.is_none() => Some(label.as_str()),
            _ => None,
        };
        Some(disc.unwrap_or_else(|| d.shown_label()).to_string())
    }

    /// Give `drive` the label `label`, "" for none, until another disk
    /// goes in or the drive is mounted again. A disk image's root
    /// directory doesn't get it.
    pub fn set_volume_label(&mut self, drive: u8, label: &str) {
        if let Some(d) = self.drives.get_mut(drive as usize).and_then(|d| d.as_mut()) {
            d.set_label = Some(label.to_string());
        }
    }

    /// The labels `set_volume_label` gave the lettered drives, for a
    /// state.
    pub(crate) fn set_labels(&self) -> Vec<(u8, String)> {
        (0..LASTDRIVE)
            .filter_map(|d| Some((d, self.drive(d)?.set_label.clone()?)))
            .collect()
    }

    /// Give the lettered drives the labels a state's `set_labels` has,
    /// and the others back the ones they were mounted with.
    pub(crate) fn restore_set_labels(&mut self, labels: &[(u8, String)]) {
        for (d, slot) in self.drives[..LASTDRIVE as usize].iter_mut().enumerate() {
            if let Some(drive) = slot.as_mut() {
                let set = labels.iter().find(|(l, _)| *l as usize == d);
                drive.set_label = set.map(|(_, label)| label.clone());
            }
        }
    }

    /// For a drive that holds a CD image, the tree whose names Windows
    /// 98's CDFS shows for the disc (`Drive::cd_long_names`).
    pub fn cd_long_names(&self, drive: u8) -> Option<LongNames> {
        self.drive(drive)?.cd_long_names()
    }

    /// The CD image a drive shows.
    pub fn cd_image(&self, drive: u8) -> Option<Rc<CdImage>> {
        self.drive(drive)?.image().cloned()
    }

    /// The disc a booted system's CD-ROM drive reads for `drive`: its CD
    /// image, or the disc made from the host folder mounted as a CD.
    pub fn boot_cd_image(&self, drive: u8) -> Option<Rc<CdImage>> {
        let d = self.drive(drive)?;
        d.image().or(d.boot_cd.as_ref()).cloned()
    }

    /// Whether `drive` is a host folder mounted as a CD, which a booted
    /// system reads as a disc made from it.
    pub fn is_folder_cd(&self, drive: u8) -> bool {
        self.drive(drive).is_some_and(|d| d.kind == DriveKind::CdRom && d.host_root().is_some())
    }

    /// Make the discs of the host folders mounted as CDs that have none,
    /// for a booted system. Returns what the log should say.
    pub fn prepare_boot_cds(&mut self) -> Vec<String> {
        (0..LASTDRIVE)
            .filter(|&d| self.is_folder_cd(d) && self.drive(d).is_some_and(|d| d.boot_cd.is_none()))
            .collect::<Vec<_>>()
            .into_iter()
            .flat_map(|d| match self.make_boot_cd(d) {
                Ok(lines) => lines,
                Err(e) => vec![e],
            })
            .collect()
    }

    /// Make the disc of the host folder mounted as CD drive `drive` again,
    /// with what the folder holds now, as a new disc in the drive. Returns
    /// what the log should say.
    pub fn make_boot_cd(&mut self, drive: u8) -> Result<Vec<String>, String> {
        let letter = drive_letter(drive);
        let Some(d) = self.drives.get_mut(drive as usize).and_then(Option::as_mut) else {
            return Err(format!("Drive {}: is not mounted", letter));
        };
        let Some(root) = d.host_root().filter(|_| d.kind == DriveKind::CdRom).map(Path::to_path_buf) else {
            return Err(format!("Drive {}: is not a folder mounted as a CD", letter));
        };
        // The label the mount asks for, or the folder's name.
        let label = d.mount.as_ref().and_then(|m| m.opts.label.clone()).unwrap_or_else(|| {
            root.file_name().map_or_else(|| d.label.clone(), |n| n.to_string_lossy().into_owned())
        });
        let disc = crate::cdrom::folder::build(&root, &label, &self.guard)
            .map_err(|e| format!("Drive {}: can't be made a CD: {}", letter, e))?;
        let mut lines = vec![format!(
            "Drive {}: is a CD made from {} ({} MB)",
            letter,
            root.display(),
            (disc.sectors as u64 * crate::cdrom::DATA_SECTOR as u64).div_ceil(1 << 20)
        )];
        lines.extend(disc.skipped.iter().map(|s| format!("Drive {}: left off the CD: {}", letter, s)));
        d.boot_cd = Some(Rc::new(CdImage::from_folder(disc, &root)?));
        d.media_changed = true;
        Ok(lines)
    }

    /// Whether `drive` is a host directory a booted system gets as a hard
    /// disk: D: to Y: unless its mount says `-noshare`, C: with `-share`.
    pub fn is_shareable(&self, drive: u8) -> bool {
        let Some(d) = self.drive(drive).filter(|d| d.kind == DriveKind::HardDisk && d.host_root().is_some()) else {
            return false;
        };
        let share = d.mount.as_ref().and_then(|m| m.opts.share);
        share.unwrap_or((DRIVE_C + 1..DRIVE_Z).contains(&drive))
    }

    /// Whether `drive` has a disk made of its host directory for a booted
    /// system.
    pub fn is_shared(&self, drive: u8) -> bool {
        self.drive(drive).is_some_and(|d| d.shared.is_some())
    }

    /// The drives with disks made of their host directories, in
    /// drive-letter order.
    pub fn shared_drives(&self) -> Vec<u8> {
        (0..LASTDRIVE).filter(|&d| self.is_shared(d)).collect()
    }

    /// Make the disks of the host directories shared with a booted system
    /// that have none yet (a restart keeps what the system wrote). Returns
    /// what the log should say.
    pub fn prepare_shared_disks(&mut self) -> Vec<String> {
        let mut lines = Vec::new();
        for drive in 0..LASTDRIVE {
            if !self.is_shareable(drive) || self.is_shared(drive) {
                continue;
            }
            let d = self.drives[drive as usize].as_mut().expect("a shareable drive");
            let root = d.host_root().expect("a host directory").to_path_buf();
            let shown = d.shown_root().expect("a host directory").to_path_buf();
            match crate::shared_disk::SharedDisk::build_named(&root, &shown, self.guard.clone()) {
                Ok((shared, skipped)) => {
                    lines.push(format!("Drive {}: is a hard disk made from {}", drive_letter(drive), shown.display()));
                    lines.extend(skipped.into_iter().map(|s| format!("Drive {}: left off the disk: {}", drive_letter(drive), s)));
                    d.shared = Some(shared);
                }
                Err(e) => lines.push(format!("Drive {}: can't be shared: {}", drive_letter(drive), e)),
            }
        }
        lines
    }

    /// Copy what a booted system changed on the shared disk of `drive`, or
    /// of every drive, into the host directories. `last` is the copy at
    /// its shutdown, which deletes files too. Returns a line for each.
    pub fn sync_shared(&mut self, drive: Option<u8>, last: bool) -> Vec<String> {
        let mut lines = Vec::new();
        for d in 0..LASTDRIVE {
            if drive.is_some_and(|only| only != d) {
                continue;
            }
            let Some(drive) = self.drives[d as usize].as_mut().filter(|d| d.shared.is_some()) else { continue };
            if drive.read_only {
                lines.push(format!("Drive {}: is read-only: what the system wrote stays on its disk", drive_letter(d)));
                continue;
            }
            // Under an overlay, the changes go to its folder.
            let target = drive.overlay.as_ref().and_then(|o| o.upper.clone());
            let shared = drive.shared.as_mut().expect("a shared disk");
            let report = shared.sync(last);
            let target = target.unwrap_or_else(|| shared.root.clone());
            lines.push(format!("Drive {}: {} copied to {}: {}", drive_letter(d), if last { "was" } else { "is" }, target.display(), report.summary()));
            lines.extend(report.conflicts.iter().map(|c| format!("Drive {}: {} changed on both sides", drive_letter(d), c)));
            lines.extend(report.errors.iter().map(|e| format!("Drive {}: {}", drive_letter(d), e)));
        }
        self.host_dirs.forget();
        lines
    }

    /// The drives with disks made of shared host directories and their
    /// manifests, as a state keeps them.
    pub(crate) fn shared_manifests(&self) -> Vec<(u8, String)> {
        self.shared_drives()
            .into_iter()
            .filter_map(|d| Some((d, self.drive(d)?.shared.as_ref()?.manifest.to_text())))
            .collect()
    }

    /// The disks of shared host directories a state being loaded has: an
    /// empty one for each drive that has none, which the state's
    /// checkpoint fills from the copy beside the state file, and the
    /// state's manifest.
    pub(crate) fn restore_shared(&mut self) -> Result<(), String> {
        let Some(list) = self.shared_from_state.take() else { return Ok(()) };
        for (drive, text) in list {
            let manifest = crate::shared_disk::Manifest::from_text(&text).ok_or("a broken manifest")?;
            let d = self.drives.get_mut(drive as usize).and_then(Option::as_mut);
            let Some(d) = d.filter(|d| d.kind == DriveKind::HardDisk && d.host_root().is_some()) else {
                return Err(format!("drive {} isn't a host directory, which the system had as a disk", drive_name(drive)));
            };
            if d.shared.is_none() {
                let root = d.host_root().expect("a host directory").to_path_buf();
                d.shared = Some(crate::shared_disk::SharedDisk::empty(&root, self.guard.clone())?);
                // For a load that fails.
                if let Some(replaced) = &mut self.replaced {
                    replaced.push(super::state::Replaced::Shared(drive));
                }
            }
            d.shared.as_mut().expect("a shared disk").manifest = manifest;
        }
        Ok(())
    }

    /// At a booted system's shutdown (`last`): copy what it changed on the
    /// shared disks into the host directories, and let go of the disks.
    /// Otherwise, as it goes away without one (a state of the built-in DOS
    /// loaded over it), without deleting. Returns what the log should say.
    pub fn finish_shared_disks(&mut self, last: bool) -> Vec<String> {
        let lines = self.sync_shared(None, last);
        for d in self.drives.iter_mut().flatten() {
            d.shared = None;
        }
        lines
    }

    /// Let go of the discs made from host folders: the built-in DOS reads
    /// the folders themselves.
    pub fn drop_boot_cds(&mut self) {
        for d in self.drives.iter_mut().flatten() {
            d.boot_cd = None;
        }
    }

    /// The file system of a drive mounted from a disk image.
    pub fn fat_volume(&self, drive: u8) -> Option<Rc<FatVolume>> {
        self.drive(drive)?.fat().cloned()
    }

    /// The disk image of a drive mounted from one, as the BIOS reads it.
    pub fn bios_image(&self, drive: u8) -> Option<Rc<DiskImage>> {
        self.drive(drive)?.disk().cloned()
    }

    /// The host folder the drive's files are read from: the folder itself,
    /// or under an overlay the overlay's root (`layerN:/`), which shows
    /// the files below with the changes made to them. None for a drive
    /// that isn't a host folder.
    pub fn host_root(&self, drive: u8) -> Option<PathBuf> {
        self.drive(drive)?.host_root().map(Path::to_path_buf)
    }

    /// The IDE slot `drive` was mounted for (`-ide`), if any.
    pub fn ide_slot(&self, drive: u8) -> Option<crate::ide::IdeSlot> {
        self.drive(drive)?.mount.as_ref()?.opts.ide
    }

    /// Keep journals of the writes to the disk images in the drives, or
    /// stop: a booted system's states and rewind take its disks back with
    /// its memory (`DiskImage::revert_to`).
    pub fn keep_journals(&self, on: bool) {
        for drive in 0..DRIVE_SLOTS {
            if let Some(disk) = self.bios_image(drive) {
                disk.keep_journal(on);
            }
        }
    }

    /// Take the disks back to the checkpoints of the state just loaded.
    pub(crate) fn revert_disks(&mut self) -> Vec<String> {
        let mut failed = Vec::new();
        for (drive, id) in std::mem::take(&mut self.reverts) {
            let reverted = self.bios_image(drive).ok_or_else(|| "it's gone".to_string()).and_then(|disk| disk.revert_to(id));
            if let Err(e) = reverted {
                // `C:` or `2`: one colon after either.
                let name = drive_name(drive);
                failed.push(format!("drive {}: {}", name.trim_end_matches(':'), e));
            }
        }
        failed
    }

    /// Whether another disk went in `drive` since the last time this was
    /// asked (INT 13h AH=16h's disk change line).
    pub fn take_media_changed(&mut self, drive: u8) -> bool {
        self.drives
            .get_mut(drive as usize)
            .and_then(Option::as_mut)
            .is_some_and(|d| std::mem::take(&mut d.media_changed))
    }

    /// The host path `path` on `drive` as people know it, and as a mount
    /// can name it: under an overlay, in the folder or archive below.
    pub(crate) fn shown_path(&self, drive: u8, path: PathBuf) -> PathBuf {
        match self.drive(drive) {
            Some(d) => d.shown(path),
            None => path,
        }
    }

    pub fn drive_info(&self, drive: u8) -> Option<DriveInfo> {
        self.drive(drive).map(|d| DriveInfo {
            drive,
            kind: d.kind,
            // A disc made of a folder's track files is that folder.
            root: d.shown_root().map(Path::to_path_buf).or_else(|| {
                let image = d.image().filter(|image| image.is_track_files())?;
                Some(d.shown(image.path().to_path_buf()))
            }),
            overlay: d
                .disk()
                .and_then(|disk| disk.delta_path().map(Path::to_path_buf))
                .or_else(|| d.overlay.as_ref().and_then(|o| o.upper.clone())),
            image: d
                .image()
                .filter(|image| !image.is_track_files())
                .map(|image| image.path().to_path_buf())
                .or_else(|| d.mounted_disk().map(|disk| disk.path().to_path_buf()))
                .map(|path| d.shown(path)),
            images: d.images.iter().map(|path| d.shown(path.clone())).collect(),
            image_index: d.image,
            label: d.shown_label().to_string(),
            read_only: !d.writable(),
            current_dir: d.current_dir.to_ascii_uppercase(),
            mount: d.mount.clone(),
        })
    }

    /// The lettered drives: the ones DOS has.
    pub fn mounted_drives(&self) -> Vec<DriveInfo> {
        (0..LASTDRIVE).filter_map(|d| self.drive_info(d)).collect()
    }

    /// The disks mounted by number, which only the BIOS has.
    pub fn numbered_drives(&self) -> Vec<DriveInfo> {
        (LASTDRIVE..DRIVE_SLOTS).filter_map(|d| self.drive_info(d)).collect()
    }

    /// The lettered drives, then the disks mounted by number.
    pub fn all_drives(&self) -> Vec<DriveInfo> {
        (0..DRIVE_SLOTS).filter_map(|d| self.drive_info(d)).collect()
    }

    /// Floppy drives the BIOS reports: one for A:, two for B: even with A:
    /// empty, as a machine with two drives and one disk.
    pub fn floppy_units(&self) -> u8 {
        (0..FLOPPY_DRIVES)
            .rev()
            .find(|&unit| self.drive_kind(self.floppy_unit(unit)) == Some(DriveKind::Floppy))
            .map_or(0, |unit| unit + 1)
    }

    /// The drive behind the BIOS's floppy unit `unit` (0 or 1): the disk
    /// mounted as that number, or else A: or B:.
    pub fn floppy_unit(&self, unit: u8) -> u8 {
        let numbered = numbered_drive(unit);
        if self.is_mounted(numbered) { numbered } else { unit }
    }

    /// The drives behind the BIOS's hard disk units, 80h up: the disks
    /// mounted as 2 and 3 are 80h and 81h, and the hard disk drives that
    /// `lettered` takes fill the units they leave, in drive-letter order.
    pub fn hard_disk_units(&self, lettered: impl Fn(u8) -> bool) -> Vec<u8> {
        let mut drives = self.drives_of_kind(DriveKind::HardDisk).into_iter().filter(|&d| lettered(d));
        let mut units: Vec<u8> = (FLOPPY_DRIVES..NUMBERED_DRIVES)
            .filter_map(|number| {
                let numbered = numbered_drive(number);
                if self.is_mounted(numbered) { Some(numbered) } else { drives.next() }
            })
            .collect();
        units.extend(drives);
        units
    }

    /// Mounted lettered drives of the given kind, in drive-letter order.
    pub fn drives_of_kind(&self, kind: DriveKind) -> Vec<u8> {
        (0..LASTDRIVE)
            .filter(|&d| self.drive_kind(d) == Some(kind))
            .collect()
    }

    /// The CD-ROM drive a booted system shows, given the one it showed
    /// before (`current`). See `pick_cd`.
    pub fn cd_to_show(&self, current: Option<u8>) -> Option<u8> {
        pick_cd(&self.drives_of_kind(DriveKind::CdRom), current, |d| {
            self.boot_cd_image(d).is_some()
        })
    }

    /// Drive a file handle was opened on (Z: for virtual handles).
    pub fn handle_drive(&self, handle: u16) -> Option<u8> {
        self.open_files.get(&handle).map(|f| f.drive)
    }

    /// What tells an open file apart from others, for telling sequential
    /// disk access from random (the disk noises).
    pub fn handle_key(&self, handle: u16) -> Option<u64> {
        self.open_files.get(&handle).map(OpenFile::key)
    }

    /// Whether the file open at `sft` is on a CD image that isn't the one
    /// in its drive now (`close_drive_files`): its path there names
    /// another file, or none.
    pub fn disc_out(&self, sft: u16) -> bool {
        let Some(open) = self.open_files.get(&sft) else {
            return false;
        };
        let FileId::Disc(disc, _) = &open.id else {
            return false;
        };
        let now = self
            .drive(open.drive)
            .and_then(|d| Some(d.shown(d.image()?.path().to_path_buf())));
        now.as_ref() != Some(disc)
    }

    /// Whether the open file `sft` is on a CD, also one that is out of the
    /// drive. Windows 98 SE doesn't check the sharing of a CD's files: one
    /// that is open for its program alone opens again
    /// (fixtures/probe-cd-change, cdmore.c).
    pub fn on_cd(&self, sft: u16) -> bool {
        self.open_files.get(&sft).is_some_and(|open| {
            matches!(open.id, FileId::Disc(..))
                || self.drive_kind(open.drive) == Some(DriveKind::CdRom)
        })
    }

    /// The attributes of the open file `sft`, as Windows tells them by its
    /// handle: a file on a CD keeps its own while its disc is out of the
    /// drive (fixtures/probe-cd-change, cdmore.c).
    pub fn handle_attributes(&self, sft: u16) -> Option<u32> {
        let open = self.open_files.get(&sft)?;
        if self.disc_out(sft) {
            let hidden = matches!(&open.data, OpenData::Image(_, extent, _) if extent.hidden);
            return Some(if hidden { 0x03 } else { 0x01 });
        }
        self.windows_attributes(&open.path).ok()
    }

    /// The attributes of the file or folder at the DOS path `path`, as
    /// Windows tells them (`windows_attributes_on`).
    pub fn windows_attributes(&self, path: &str) -> Result<u32, u8> {
        let attributes = u32::from(self.get_file_attribute(path)?);
        Ok(match self.drive_of(path) {
            Some(drive) => self.windows_attributes_on(drive, attributes),
            None => attributes,
        })
    }

    /// The DOS attributes `attributes` of a file or folder on `drive`, as
    /// Windows tells them. On a CD its files don't have the archive
    /// attribute, and its folders aren't read-only either
    /// (fixtures/probe-cd-change, cdmore.c).
    pub fn windows_attributes_on(&self, drive: u8, attributes: u32) -> u32 {
        if self.drive_kind(drive) != Some(DriveKind::CdRom) {
            attributes
        } else if attributes & 0x10 != 0 {
            attributes & !0x21
        } else {
            attributes & !0x20
        }
    }

    /// Which drive a DOS path is on.
    pub fn drive_of(&self, dos_path: &str) -> Option<u8> {
        self.split_drive(&dos_path.replace('/', "\\")).map(|(drive, _)| drive)
    }

    /// A number that tells the file a DOS path names apart from others,
    /// whatever name the path gives it (`file_id`).
    pub fn file_key(&self, dos_path: &str) -> u64 {
        self.file_id(dos_path).key()
    }

    /// The character device an open handle refers to, if any.
    pub fn handle_device(&self, handle: u16) -> Option<CharDevice> {
        match self.open_files.get(&handle)?.data {
            OpenData::Device(device) => Some(device),
            _ => None,
        }
    }

    /// The size of the file open in the file table entry `sft`, which
    /// `sft_entry` has too: alone, it costs a host file at most one call
    /// of the host's (none while it keeps its length, `HostFile::len`),
    /// where the entry's time takes another and a conversion to local
    /// time. MechCommander asks for the size of a file it writes 9,500
    /// times in 17 ms of a mission's load (#1359). A host file of 4 GB or
    /// more is 4 GB less a byte, the most the entry holds.
    pub fn file_size(&self, sft: u16) -> Option<u32> {
        let open = self.open_files.get(&sft)?;
        let size = match &open.data {
            _ if open.empty_on_use => 0,
            OpenData::Host(file, _) => file.len().unwrap_or(0),
            OpenData::Memory(data, _) => data.len() as u64,
            OpenData::Image(_, extent, _) => extent.size as u64,
            OpenData::Fat { volume, at, .. } => {
                volume.reload(*at).map_or(0, |entry| entry.size as u64)
            }
            OpenData::Device(_) => 0,
        };
        Some(size.min(u32::MAX as u64) as u32)
    }

    /// What DOS keeps in the file table entry `sft` about the file open
    /// there, but its position (`position`).
    pub fn sft_entry(&self, sft: u16) -> Option<SftEntry> {
        let open = self.open_files.get(&sft)?;
        let size = self.file_size(sft)?;
        let (time, date) = self.file_time(sft).unwrap_or((0, 0));
        let leaf = open.path.rsplit(['\\', '/', ':']).next().unwrap_or("");
        // A device keeps its name alone, also when it was opened as "NUL:".
        let device = matches!(open.data, OpenData::Device(_))
            .then(|| device_name(&open.path).unwrap_or_default());
        let (stem, ext) = match &device {
            Some(device) => (device.as_str(), ""),
            None => leaf.rsplit_once('.').unwrap_or((leaf, "")),
        };
        let mut name = [b' '; 11];
        for (slot, b) in name[..8].iter_mut().zip(stem.trim().bytes()) {
            *slot = b.to_ascii_uppercase();
        }
        for (slot, b) in name[8..].iter_mut().zip(ext.bytes()) {
            *slot = b.to_ascii_uppercase();
        }
        Some(SftEntry {
            refs: open.refs,
            mode: open.mode as u16 | if open.fcb { 0x8000 } else { 0 },
            device: self.handle_device(sft),
            drive: open.drive,
            owner: open.owner,
            name,
            size,
            time,
            date,
            raw: open.raw,
        })
    }

    /// The access mode of the open file `sft`: 0 to read, 1 to write, 2
    /// for both.
    pub fn access_mode(&self, sft: u16) -> Option<u8> {
        self.open_files.get(&sft).map(|f| f.mode & 3)
    }

    /// Whether the device open at `sft` is in raw (binary) mode.
    pub fn device_raw(&self, sft: u16) -> bool {
        self.open_files.get(&sft).is_some_and(|f| f.raw)
    }

    /// Put the device open at `sft` in raw (binary) or cooked mode, as
    /// IOCTL 4401h does. A file has no such mode.
    pub fn set_device_raw(&mut self, sft: u16, raw: bool) {
        if let Some(open) = self.open_files.get_mut(&sft)
            && matches!(open.data, OpenData::Device(_))
        {
            open.raw = raw;
            self.mark_dirty(sft);
        }
    }

    /// The fully qualified DOS path the open file `sft` was opened by.
    pub fn open_path(&self, sft: u16) -> Option<String> {
        self.open_files.get(&sft).map(|f| f.path.clone())
    }

    /// The sectors of its disc that the last `bytes` read from the open
    /// file `sft` came from, as the first and how many, for the time a CD
    /// drive takes (`Bus::cd_read`). A file on a CD image is where its
    /// extent says. A file in a host folder mounted as a CD is on no disc,
    /// and is put where its path in the folder says (`cd_place`), the same
    /// place each time. Other files are on no disc.
    pub fn cd_sectors(&self, sft: u16, bytes: u32) -> Option<(i64, u32)> {
        let end = self.position(sft)?;
        let start = end.saturating_sub(bytes as u64);
        self.cd_open_sectors(sft, start, (end - start) as u32)
    }

    /// `cd_sectors` for `bytes` of the open file `sft` from its byte
    /// `offset`.
    pub fn cd_open_sectors(&self, sft: u16, offset: u64, bytes: u32) -> Option<(i64, u32)> {
        let file = self.open_files.get(&sft)?;
        let first = match &file.data {
            OpenData::Image(_, extent, _) => extent.lba as i64,
            OpenData::Host(..) => self.cd_place(file.drive, &file.id),
            _ => return None,
        };
        sectors_of(first, offset, offset + bytes as u64)
    }

    /// `cd_sectors` for `bytes` of the file at `dos_path` from its byte
    /// `offset`, read at once (a program's load, a media file's headers).
    pub fn cd_file_sectors(&self, dos_path: &str, offset: u64, bytes: u32) -> Option<(i64, u32)> {
        let first = match self.file_data(dos_path)? {
            FileData::Image(_, extent) => extent.lba as i64,
            FileData::Host(_) => self.cd_place(self.drive_of(dos_path)?, &self.file_id(dos_path)),
            _ => return None,
        };
        sectors_of(first, offset, offset + bytes as u64)
    }

    /// Where a file in a host folder mounted as a CD (drive `drive`) is
    /// put on the disc it would be on (`cd_sectors`): somewhere in the
    /// program area of a full disc of 74 minutes, by a hash of its path
    /// below the drive's root, in the names the host's entries have. The
    /// place depends only on what the folder holds, as a disc's layout
    /// does, and not on where the folder is on the host: a hash of the
    /// whole host path made a run's CD timing differ from one host folder
    /// to another, and so from one test process to another.
    fn cd_place(&self, drive: u8, id: &FileId) -> i64 {
        let below = match id {
            FileId::Host(path) => {
                let root = self.drive(drive).and_then(Drive::host_root);
                let below = root.and_then(|root| path.strip_prefix(root).ok()).unwrap_or(path);
                let names: Vec<_> =
                    below.components().map(|c| c.as_os_str().to_string_lossy()).collect();
                names.join("\\")
            }
            // A name the host's entries don't have: its full DOS path.
            FileId::Named(name) => name.clone(),
            // Never the id of a file in a host folder.
            FileId::Fat(..) | FileId::Disc(..) | FileId::Device => String::new(),
        };
        (fnv1a(below.as_bytes()) % 330_000) as i64
    }

    /// Where in the open file `sft` the next read or write goes.
    pub fn position(&self, sft: u16) -> Option<u64> {
        match &self.open_files.get(&sft)?.data {
            OpenData::Host(file, _) => file.position().ok(),
            OpenData::Memory(_, pos) | OpenData::Image(_, _, pos) | OpenData::Fat { pos, .. } => Some(pos.get()),
            OpenData::Device(_) => Some(0),
        }
    }

    pub fn set_current_drive(&mut self, drive: u8) -> u8 {
        // Only switch to drives that exist; always report LASTDRIVE.
        if self.is_mounted(drive) {
            self.current_drive = drive;
        }
        LASTDRIVE
    }

    pub fn get_current_drive(&self) -> u8 {
        self.current_drive
    }

    /// Return to the fresh-session working directories after a running
    /// program is closed: every mounted drive at its root, and C: current,
    /// or Z: while C: is empty.
    pub fn reset_current_directories(&mut self) {
        for drive in self.drives.iter_mut().flatten() {
            drive.current_dir.clear();
        }
        self.current_drive = self.start_drive();
    }

    /// The drive that DOS starts on: C:, or Z: while C: is empty.
    pub fn start_drive(&self) -> u8 {
        if self.is_free(DRIVE_C) { DRIVE_Z } else { DRIVE_C }
    }

    /// The current drive and the current directory of each mounted drive,
    /// for `set_current_directories` to put back.
    pub fn current_directories(&self) -> (u8, Vec<(u8, String)>) {
        let dirs = self
            .drives
            .iter()
            .enumerate()
            .filter_map(|(i, d)| Some((i as u8, d.as_ref()?.current_dir.clone())))
            .collect();
        (self.current_drive, dirs)
    }

    /// Put back the current directories `current_directories` gave, on
    /// the drives that are still mounted, and the current drive.
    pub fn set_current_directories(&mut self, (drive, dirs): &(u8, Vec<(u8, String)>)) {
        for (i, dir) in dirs {
            if let Some(Some(d)) = self.drives.get_mut(*i as usize) {
                d.current_dir = dir.clone();
            }
        }
        self.set_current_drive(*drive);
    }
}

/// Which CD-ROM drive a booted system shows, out of `cds` (in drive-letter
/// order), given the one it showed before (`current`). It stays on that
/// drive while the drive has a disc. Otherwise it moves to the first drive
/// with a disc, as the IDE channel does when a disc goes into another CD-ROM
/// drive. With no disc anywhere it keeps `current`, or the first drive when
/// `current` is gone.
fn pick_cd(cds: &[u8], current: Option<u8>, has_disc: impl Fn(u8) -> bool) -> Option<u8> {
    let current = current.filter(|c| cds.contains(c));
    if let Some(c) = current.filter(|&c| has_disc(c)) {
        return Some(c);
    }
    cds.iter()
        .copied()
        .find(|&d| has_disc(d))
        .or(current)
        .or(cds.first().copied())
}

/// The 64-bit FNV-1a hash of `bytes`: the same on every host and in every
/// build, which `DefaultHasher` doesn't promise.
pub(super) fn fnv1a(bytes: &[u8]) -> u64 {
    bytes
        .iter()
        .fold(0xCBF2_9CE4_8422_2325, |hash, &b| (hash ^ b as u64).wrapping_mul(0x0100_0000_01B3))
}

/// The sectors that bytes `start` to `end` of a file whose data starts at
/// sector `first` are in, as the first and how many: none for no bytes.
fn sectors_of(first: i64, start: u64, end: u64) -> Option<(i64, u32)> {
    let size = crate::cdrom::DATA_SECTOR as u64;
    let last = end.checked_sub(1).filter(|&last| last >= start)? / size;
    let from = start / size;
    Some((first + from as i64, (last - from + 1) as u32))
}

#[cfg(test)]
mod tests {
    use super::sectors_of;

    #[test]
    fn a_read_is_on_the_sectors_its_bytes_are_in() {
        // The first 2048 bytes are one sector, 2049 two.
        assert_eq!(sectors_of(100, 0, 2048), Some((100, 1)));
        assert_eq!(sectors_of(100, 0, 2049), Some((100, 2)));
        // A read from the middle of a sector to the middle of the next.
        assert_eq!(sectors_of(100, 3000, 5000), Some((101, 2)));
        // No bytes, no sectors.
        assert_eq!(sectors_of(100, 4096, 4096), None);
    }
}
