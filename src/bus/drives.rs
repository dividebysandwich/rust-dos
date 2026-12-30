//! Mounting drives and images, the drives' activity, and the BIOS's view
//! of the drive set.

use super::*;
use crate::disc_sets;
use crate::disk::{Discs, Picked};

/// What `Bus::next_disc` did or needs.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum NextDisc {
    /// Drives have other disks now, or couldn't take them: a line for each,
    /// with its drive. `Bus::disks_in` has those that got another.
    Changed(Vec<(u8, String)>),
    /// The player has to pick the disc for this drive.
    Choose(u8),
    /// No drive has a disc that could be changed.
    Nothing,
}

impl Bus {
    /// Mount a host directory as a DOS drive and refresh the BIOS view of
    /// the drive set. See `DiskController::mount`.
    pub fn mount_drive(
        &mut self,
        drive: u8,
        path: &std::path::Path,
        opts: MountOptions,
        replace: bool,
    ) -> Result<std::path::PathBuf, String> {
        self.shared_in_use(drive)?;
        // Those go on writing to it, as another drive would.
        for image in std::iter::once(path).chain(opts.more_images.iter().map(|i| i.as_path())) {
            if let Some(other) = self.disk.left_open(drive, image) {
                let image = crate::mount::display_host_path(image);
                let other = crate::disk::drive_name(other);
                return Err(format!("{image} has files open that belong to drive {other}"));
            }
        }
        let boot = opts.boot;
        // A folder mounted on the letter of a booted system's CD-ROM drive
        // goes in as a disc made from it.
        let mut opts = opts;
        if self.boot.is_some() && crate::hostfs::is_dir(path) && self.booted_cd_drive() == Some(drive) {
            opts.kind = DriveKind::CdRom;
        }
        // A game's music CD is no mount of the player's: it makes room for
        // one.
        let replace = replace || self.music_drive() == Some(drive);
        let mounted = self.mount_with(drive, |disk| disk.mount(drive, path, opts, replace));
        self.log_disk_notes();
        let mounted = mounted?;
        // What is in the drive now is no game's, the same folder included.
        // `wrappers` says so of its own mount after it.
        self.music_cd = self.music_cd.take().filter(|&(music, _)| music != drive);
        // One drive boots at startup.
        if boot {
            self.disk.set_boot_drive(Some(drive));
        }
        Ok(mounted)
    }

    /// The drive with the music CD that a game's wrapper brought
    /// (`music_cd`), while that disc is in it. It is the game's and not a
    /// drive of the player's, so the configuration doesn't keep it.
    pub fn music_drive(&self) -> Option<u8> {
        let (drive, path) = self.music_cd.as_ref()?;
        let mount = self.disk.drive_info(*drive)?.mount?;
        (mount.opts.kind == DriveKind::CdRom && mount.path == *path).then_some(*drive)
    }

    /// Log what opening the drives' disks had to tell (where their changes
    /// go, delta files set aside), so that it is told when it happened.
    pub(crate) fn log_disk_notes(&mut self) {
        for note in std::mem::take(&mut self.disk.notes).into_iter().chain(crate::diskdelta::take_notes()) {
            self.log_string(&format!("[DISK] {}", note));
        }
    }

    /// Log the warnings kept since the last call about host folders that
    /// couldn't be listed (`DiskController::take_listing_notes`), each
    /// the first few times: a program may repeat a failing call many
    /// times a second.
    pub fn log_listing_notes(&mut self) {
        for note in self.disk.take_listing_notes() {
            self.log_limited(&note, || note.clone());
        }
        self.notices.extend(self.disk.guard.take_asked());
    }

    /// Mount a disk or CD image held in memory as a DOS drive, replacing
    /// what is there. See `DiskController::mount_memory_image`.
    pub fn mount_memory_image(
        &mut self,
        drive: u8,
        name: &str,
        data: crate::diskimage::MemoryImage,
        opts: MountOptions,
    ) -> Result<(), String> {
        self.mount_with(drive, |disk| disk.mount_memory_image(drive, name, data, opts))
    }

    /// Mount a disk image made in memory as a DOS drive, replacing what is
    /// there. See `DiskController::mount_disk_image`.
    pub fn mount_disk_image(
        &mut self,
        drive: u8,
        image: crate::diskimage::DiskImage,
        opts: MountOptions,
    ) -> Result<(), String> {
        self.mount_with(drive, |disk| disk.mount_disk_image(drive, image, opts))
    }

    /// Mount `drive` with `mount` and refresh the BIOS view of the drive set.
    fn mount_with<T>(
        &mut self,
        drive: u8,
        mount: impl FnOnce(&mut DiskController) -> Result<T, String>,
    ) -> Result<T, String> {
        let result = mount(&mut self.disk);
        if result.is_ok() && self.boot.is_some() {
            for line in self.disk.prepare_boot_cds() {
                self.log_string(&format!("[IDE] {}", line));
            }
            if self.disk.boot_cd_image(drive).is_some() {
                self.ide_cd_follows(drive);
            }
        }
        if result.is_ok() {
            // Another disc: whatever played stops, and MSCDEX and a booted
            // system's CD-ROM drive say so.
            self.cdaudio.stop_drive(drive);
            self.mscdex.disc_changed(drive);
            self.booted_media_changed(drive);
            self.disk_went_in(drive);
        }
        self.sync_drive_bda();
        result
    }

    /// Put the Ultrasound software (`ultrasnd::drive`) on
    /// `drive`, or with None nowhere, in place of where it was.
    pub fn mount_ultrasnd(&mut self, drive: Option<u8>) -> Result<(), String> {
        // Unless a MOUNT has taken its place.
        if let Some(old) = self.ultrasnd_drive.take()
            && self.disk.drive_kind(old) == Some(DriveKind::Virtual)
        {
            let _ = self.disk.unmount(old);
        }
        let result = match drive {
            Some(drive) => {
                let files = crate::ultrasnd::drive(crate::disk::drive_letter(drive));
                self.disk.mount_memory(drive, files, crate::gus::builtin::LABEL).map(|()| {
                    self.ultrasnd_drive = Some(drive);
                })
            }
            None => Ok(()),
        };
        self.sync_drive_bda();
        result
    }

    /// A drive of `class` moved `bytes`: charge the time that takes at the
    /// drive's speed, and make its noise.
    pub fn disk_activity(&mut self, class: crate::diskio::DiskClass, bytes: u32, access: crate::disknoise::Access) {
        self.activity.io_bytes += bytes as u64;
        let pending = self.disk_io.charge(class, bytes);
        self.disk_noise(class, access, pending);
    }

    /// The noise of a drive of `class` that goes on for `ns` from now.
    pub fn disk_noise(&mut self, class: crate::diskio::DiskClass, access: crate::disknoise::Access, ns: u64) {
        if self.disknoise.enabled(class) {
            self.audio_catch_up();
            let frames = crate::timer::mul_div(ns, crate::opl::RATE as u64, 1_000_000_000);
            self.disknoise.io(class, access, frames);
        }
    }

    /// `bytes` were moved on `drive`, if it is a floppy drive or a hard
    /// disk.
    pub fn drive_activity(&mut self, drive: u8, bytes: u32, access: crate::disknoise::Access) {
        self.drives_active |= 1 << drive;
        self.disc_used(drive);
        match self.disk.drive_kind(drive).and_then(crate::diskio::DiskClass::of) {
            Some(class) => self.disk_activity(class, bytes, access),
            None => self.activity.io_bytes += bytes as u64,
        }
    }

    /// Whether reads from `drive` take time: it is a CD-ROM drive, and
    /// what reads it isn't a player's file kept whole (`cd_quiet`).
    pub fn cd_timed(&self, drive: u8) -> bool {
        !self.disk_io.cd_quiet
            && self.disk.drive_kind(drive) == Some(crate::disk::DriveKind::CdRom)
    }

    /// DOS, MSCDEX or the built-in Windows read `sectors` sectors from
    /// sector `lba` of the disc in CD-ROM drive `drive`, at once: with
    /// `cd_speed`, the service charges the time a drive of that speed
    /// takes (`timing::Head::read`), from where the drive's head is after
    /// what the service read before. At `max` it charges the least a read
    /// from the disc takes (`timing::Head::read_at_max`). A drive that
    /// isn't a CD-ROM drive takes none.
    pub fn cd_read(&mut self, drive: u8, lba: i64, sectors: u32) {
        self.disc_used(drive);
        let sectors = sectors.max(1);
        let at_max = self.cd_at_max();
        self.cd_head(drive, |head, model, disc, at| {
            if at_max {
                head.read_at_max(at, lba, sectors)
            } else {
                head.read(model, disc, at, lba, sectors)
            }
        });
    }

    /// MSCDEX moved the head of CD-ROM drive `drive` to sector `lba`:
    /// with `cd_speed`, the service charges the seek's time, as
    /// `cd_read` does a read's. At `max` a seek takes none.
    pub fn cd_seek(&mut self, drive: u8, lba: i64) {
        if self.cd_at_max() {
            return;
        }
        self.cd_head(drive, |head, model, disc, at| head.seek(model, disc, at, lba));
    }

    /// Charge what `work` on the head of CD-ROM drive `drive` takes, in
    /// ms, with `cd_speed` (`cd_read`). The work starts once what the
    /// service charged before is done, and once the drive is done with
    /// what it was given before, another thread's read included: a
    /// drive reads one thing at a time.
    fn cd_head(
        &mut self,
        drive: u8,
        work: impl FnOnce(
            &mut crate::cdrom::timing::Head,
            &crate::cdrom::timing::Drive,
            &crate::cdrom::timing::Geometry,
            f64,
        ) -> f64,
    ) {
        use crate::cdrom::timing::Geometry;
        if !self.cd_timed(drive) {
            return;
        }
        let speed = self.disk_io.settings.cd_speed;
        let image = self.disk.cd_image(drive);
        let disc = Geometry::new(image.as_deref().and_then(|image| image.dpm()));
        let Some(head) = self.mscdex.timing.get_mut(drive as usize) else {
            return;
        };
        let now = self.clock.now_ticks() as f64 / crate::timer::PIT_HZ as f64;
        let at = now + self.disk_io.cd_pending() as f64 / 1e9;
        let busy = head.since;
        let start = at.max(busy);
        let ms = work(head, &speed.drive(), &disc, start) + (start - at) * 1000.0;
        self.disk_io.charge_cd(drive, busy, (ms * 1e6) as u64);
    }

    /// The CD drives' time that the service charged and that nothing
    /// waits for: the program got what it read at once. Each drive it
    /// moved on is done by now, unless it was busy longer before, so the
    /// next read doesn't start after this time (`Head::done_by`).
    pub fn drop_cd_time(&mut self) {
        let heads = self.disk_io.drop_cd_pending();
        if heads.is_empty() {
            return;
        }
        let now = self.clock.now_ticks() as f64 / crate::timer::PIT_HZ as f64;
        for (drive, busy) in heads {
            if let Some(head) = self.mscdex.timing.get_mut(drive as usize) {
                head.done_by(now.max(busy));
            }
        }
    }

    /// Drop all the disk time charged that nothing waits for: the
    /// floppy's and the hard disk's (`DiskIo::clear`), and the CD
    /// drives' (`drop_cd_time`).
    pub fn clear_disk_time(&mut self) {
        self.disk_io.clear();
        self.drop_cd_time();
    }

    /// Whether CD reads take the least time there is, `cd_speed=max`.
    fn cd_at_max(&self) -> bool {
        self.disk_io.settings.cd_speed == crate::diskio::CdSpeed::Maximum
    }

    /// Whether a read of a file's sectors at `max` finds them all in what
    /// the built-in Windows keeps of the files it read (`Kept`), so that
    /// it takes no time. If not, they are kept from now on. DOS keeps
    /// none; a DOS program that a Windows program started can get what
    /// Windows kept.
    fn cd_kept(&mut self, drive: u8, lba: i64, sectors: u32) -> bool {
        if !self.cd_at_max() || crate::win32::thread::current(&self.win32).is_none() {
            return false;
        }
        let Some(kept) = self.mscdex.kept.get_mut(drive as usize) else {
            return false;
        };
        if kept.has(lba, sectors) {
            return true;
        }
        kept.add(lba, sectors);
        false
    }

    /// `cd_read` of the sectors the last `bytes` read from the open file
    /// `sft` on `drive` came from (`DiskController::cd_sectors`). The
    /// first of them is in the CD driver's buffer if the drive's last
    /// read ended with it, as a read that goes on from where the last
    /// one ended in the middle of a sector does: MSCDEX and Windows'
    /// CD file system read whole sectors and keep the last in a buffer
    /// (MSCDEX's `/M` buffers), so only the sectors after it are read.
    /// At `max` a read of a file's start that carries on from the last
    /// read, as one of the next file on the disc does, waits for the disc
    /// too: small files one after the other each take time on Windows 98
    /// SE and DOS (`fixtures/probe-cd-read-time`).
    pub fn cd_file_read(&mut self, drive: u8, sft: u16, bytes: u32) {
        if !self.cd_timed(drive) {
            return;
        }
        let Some((mut lba, mut sectors)) = self.disk.cd_sectors(sft, bytes) else {
            return;
        };
        if self.cd_kept(drive, lba, sectors) {
            return;
        }
        let mut head = self.mscdex.timing.get(drive as usize).copied().unwrap_or_default();
        if self.cd_at_max()
            && lba > head.start
            && lba <= head.next
            && self.disk.position(sft) == Some(bytes as u64)
        {
            head = crate::cdrom::timing::Head { since: head.since, ..Default::default() };
            self.mscdex.timing[drive as usize] = head;
        }
        if !self.cd_at_max() && lba == head.next - 1 && head.start < head.next {
            lba += 1;
            sectors -= 1;
        }
        if sectors > 0 {
            self.cd_read(drive, lba, sectors);
        }
    }

    /// `cd_read` of `bytes` of the file open as DOS handle `handle` from
    /// its byte `offset`.
    pub fn cd_handle_range(&mut self, handle: u16, offset: u64, bytes: u32) {
        let Some(drive) = self.disk.handle_drive(handle) else {
            return;
        };
        if !self.cd_timed(drive) || bytes == 0 {
            return;
        }
        if let Some((lba, sectors)) = self.disk.cd_open_sectors(handle, offset, bytes)
            && !self.cd_kept(drive, lba, sectors)
        {
            self.cd_read(drive, lba, sectors);
        }
    }

    /// `cd_read` of the first `bytes` of the file at `dos_path`.
    pub fn cd_path_read(&mut self, dos_path: &str, bytes: u32) {
        self.cd_path_range(dos_path, 0, bytes);
    }

    /// `cd_read` of `bytes` of the file at `dos_path` from its byte
    /// `offset`.
    pub fn cd_path_range(&mut self, dos_path: &str, offset: u64, bytes: u32) {
        let Some(drive) = self.disk.drive_of(dos_path) else {
            return;
        };
        if !self.cd_timed(drive) || bytes == 0 {
            return;
        }
        if let Some((lba, sectors)) = self.disk.cd_file_sectors(dos_path, offset, bytes)
            && !self.cd_kept(drive, lba, sectors)
        {
            self.cd_read(drive, lba, sectors);
        }
    }

    /// Sectors of a drive's disk image were read or written through the
    /// BIOS or INT 25h/26h, from sector `lba` of the disk on.
    pub fn sector_activity(&mut self, drive: u8, lba: u64, sectors: u32, _write: bool) {
        let per_track = self.disk.bios_image(drive).map_or(1, |disk| disk.geometry().sectors.max(1) as u64);
        let bytes = sectors.saturating_mul(crate::diskimage::SECTOR_SIZE as u32);
        self.drive_activity(drive, bytes, crate::disknoise::Access::Track(lba / per_track));
    }

    /// Put the next image in every drive mounted from a list of images, as
    /// Ctrl+F4 does. Returns what changed, and what went wrong.
    pub fn swap_images(&mut self) -> Vec<String> {
        self.swap_images_in(None)
    }

    /// As `swap_images`, in drive `only` alone if it is given.
    pub fn swap_images_in(&mut self, only: Option<u8>) -> Vec<String> {
        let mut messages = Vec::new();
        let wanted = |drive: u8| only.is_none_or(|only| only == drive);
        // A booted system's disc made from a host folder is made again,
        // with what the folder holds now.
        let folder_cd =
            self.booted_cd_drive().filter(|&d| self.boot.is_some() && self.disk.is_folder_cd(d));
        if let Some(drive) = folder_cd.filter(|&d| wanted(d)) {
            match self.reinsert_cd(drive) {
                Ok(message) => messages.push(message),
                Err(e) => messages.push(e),
            }
        }
        for drive in (0..DRIVE_SLOTS).filter(|&d| wanted(d)) {
            match self.disk.swap_image(drive) {
                Ok(Some(message)) => {
                    self.image_changed(drive);
                    messages.push(message);
                }
                Ok(None) => {}
                Err(e) => messages.push(e),
            }
        }
        self.log_disk_notes();
        if !messages.is_empty() {
            self.sync_drive_bda();
        }
        messages
    }

    /// Put image `index` in a drive mounted from a list of images, as
    /// libretro's disk control does. Returns what changed, if anything.
    pub fn select_image(&mut self, drive: u8, index: usize) -> Result<Option<String>, String> {
        let changed = self.disk.select_image(drive, index);
        self.selected(drive, changed)
    }

    fn selected(
        &mut self,
        drive: u8,
        changed: Result<Option<String>, String>,
    ) -> Result<Option<String>, String> {
        self.log_disk_notes();
        let changed = changed?;
        if changed.is_some() {
            self.image_changed(drive);
            self.sync_drive_bda();
        }
        Ok(changed)
    }

    /// Make the disc of the host folder mounted as CD drive `drive` again,
    /// with what the folder holds now, and put it in the booted system's
    /// CD-ROM drive as a new disc. Returns what changed.
    pub fn reinsert_cd(&mut self, drive: u8) -> Result<String, String> {
        // A folder of audio tracks is a disc without a booted system too:
        // it is mounted again, with the files it has now.
        let tracks = self.disk.cd_image(drive).is_some_and(|image| image.is_track_files());
        if tracks && let Some(spec) = self.disk.drive_info(drive).and_then(|info| info.mount) {
            // A game's music CD stays the game's.
            let music = self.music_cd.clone();
            let folder = self.mount_drive(drive, &spec.path, spec.opts, true)?;
            self.music_cd = music;
            return Ok(format!(
                "Drive {} is a CD made from {}",
                crate::disk::drive_name(drive),
                crate::mount::display_host_path(&folder)
            ));
        }
        let lines = self.disk.make_boot_cd(drive)?;
        for line in &lines {
            self.log_string(&format!("[IDE] {}", line));
        }
        self.ide_cd_follows(drive);
        self.image_changed(drive);
        Ok(lines.into_iter().next().unwrap_or_default())
    }

    /// Tell the CD audio, MSCDEX, the IDE drive and the floppy disk
    /// controller that another disk is in `drive`.
    fn image_changed(&mut self, drive: u8) {
        self.cdaudio.stop_drive(drive);
        self.mscdex.disc_changed(drive);
        self.booted_media_changed(drive);
        self.disk_went_in(drive);
    }

    fn disk_went_in(&mut self, drive: u8) {
        self.disks_in |= 1 << drive;
        self.disc_used(drive);
    }

    /// `drive` was read, written or given another disk, by whichever way:
    /// DOS, the BIOS, MSCDEX or a booted system's own drivers. Ctrl+F4
    /// changes the disc of the drive this was last said of (`next_disc`).
    pub(super) fn disc_used(&mut self, drive: u8) {
        if matches!(self.disk.drive_kind(drive), Some(DriveKind::Floppy | DriveKind::CdRom)) {
            self.last_disc_drive = Some(drive);
        }
    }

    /// The drives whose disc the player can change to another image: CD
    /// and floppy drives mounted from one, those by number included.
    pub fn disc_drives(&self) -> Vec<u8> {
        (0..DRIVE_SLOTS)
            .filter(|&d| {
                matches!(self.disk.drive_kind(d), Some(DriveKind::Floppy | DriveKind::CdRom))
                    && self.disk.images(d).is_some()
            })
            .collect()
    }

    /// The drives that Ctrl+F4 changes all at once, and the others not at
    /// all while there are any, as in DOSBox: a booted system's CD of a
    /// host folder, and the drives mounted from a list of images.
    fn list_drives(&self) -> Vec<u8> {
        let folder_cd = self
            .booted_cd_drive()
            .filter(|&d| self.boot.is_some() && self.disk.is_folder_cd(d));
        let lists = (0..DRIVE_SLOTS).filter(|&d| self.disk.is_list(d));
        folder_cd.into_iter().chain(lists).collect()
    }

    /// Whether Ctrl+F4 can get to the disc in `drive`.
    pub fn key_changes(&self, drive: u8) -> bool {
        let lists = self.list_drives();
        lists.is_empty() || lists.contains(&drive)
    }

    /// The set of the disc in `drive` (`disc_sets::set_beside`) without the
    /// discs that can't go in it, such as those in another drive, or that
    /// the machine wasn't given where a batch file mounted the drive: empty
    /// if that leaves none to change to.
    fn disc_set(&self, drive: u8) -> Vec<std::path::PathBuf> {
        let Some((image, kind)) = self.disc_in(drive) else {
            return Vec::new();
        };
        // The labels are read from images that nobody picked.
        let _opening = self.disk.opening_beside(drive, &image);
        let mut set = disc_sets::set_beside(&image, kind);
        set.retain(|disc| *disc == image || self.disk.joins_alone(drive, disc));
        if set.len() < 2 {
            set.clear();
        }
        set
    }

    /// The images to offer in place of the one in `drive`
    /// (`disc_sets::choices`), without those that can't go in it.
    pub fn disc_choices(
        &self,
        drive: u8,
        within: Option<&std::path::Path>,
    ) -> Vec<std::path::PathBuf> {
        let Some((image, kind)) = self.disc_in(drive) else {
            return Vec::new();
        };
        let mut found = disc_sets::choices(&image, kind, within);
        found.retain(|disc| self.disk.joinable(drive, disc).is_ok());
        found
    }

    /// What Ctrl+F4 does: the next disk of every drive that the player
    /// mounted with a list, as `swap_images`. Without one, the drive read
    /// or changed last gets the next disc of its set (`disc_sets`), or of
    /// those that were in it, if there are no others to pick from.
    /// `within` is a running game's folder (`disc_sets::choices`).
    pub fn next_disc(&mut self, within: Option<&std::path::Path>) -> NextDisc {
        let lists = self.list_drives();
        if !lists.is_empty() {
            let mut lines = Vec::new();
            for drive in lists {
                self.disks_in &= !(1 << drive);
                let told = self.swap_images_in(Some(drive));
                lines.extend(told.into_iter().map(|line| (drive, line)));
            }
            return NextDisc::Changed(lines);
        }
        let drives = self.disc_drives();
        let last = self.last_disc_drive.filter(|d| drives.contains(d));
        let is_cd = |&d: &u8| self.disk.drive_kind(d) == Some(DriveKind::CdRom);
        let first = || drives.iter().copied().find(is_cd).or(drives.first().copied());
        let Some(drive) = last.or_else(first) else {
            return NextDisc::Nothing;
        };
        let images = |bus: &Self| bus.disk.images(drive).unwrap_or_default().0.to_vec();
        let mut discs = self.disc_set(drive);
        if discs.is_empty() {
            // Without those that joined and are gone since.
            let _ = self.disk.set_images(drive, &images(self));
            if self.disc_is_chosen(drive, within) {
                return NextDisc::Choose(drive);
            }
        }
        // The set in its order, and then the others that were in.
        let rest: Vec<_> = images(self)
            .into_iter()
            .filter(|i| !discs.contains(i))
            .collect();
        discs.extend(rest);
        self.disks_in &= !(1 << drive);
        let changed = self.disk.swap_among(drive, &discs);
        let told = self.selected(drive, changed).unwrap_or_else(Some);
        NextDisc::Changed(told.into_iter().map(|line| (drive, line)).collect())
    }

    /// Whether `next_disc` has the player pick the disc for `drive`: it has
    /// no list and no set, and either no other disc was in it or there are
    /// some that weren't.
    pub fn disc_is_chosen(&self, drive: u8, within: Option<&std::path::Path>) -> bool {
        let Some((listed, _)) = self.disk.images(drive) else {
            return false;
        };
        if self.disk.is_list(drive) || !self.disc_set(drive).is_empty() {
            return false;
        }
        listed.len() < 2 || self.disc_choices(drive, within).iter().any(|c| !listed.contains(c))
    }

    /// The image in `drive`, and the drive's kind.
    fn disc_in(&self, drive: u8) -> Option<(std::path::PathBuf, DriveKind)> {
        let (images, at) = self.disk.images(drive)?;
        Some((images[at].clone(), self.disk.drive_kind(drive)?))
    }

    /// Put the image at `path`, which the player picked, in `drive` in
    /// place of the one in it, which stays among the drive's images for
    /// `next_disc`. Returns the message of `disc_text`.
    pub fn insert_disc(
        &mut self,
        drive: u8,
        path: &std::path::Path,
        picked: Picked,
    ) -> Result<String, String> {
        let changed = self.disk.insert_image(drive, path, picked);
        self.selected(drive, changed)?;
        Ok(self.disc_text(drive).0)
    }

    /// Keep the images `before`, which were in `drive` until the player
    /// mounted another there, among those it changes between.
    pub fn keep_discs(&mut self, drive: u8, before: &Discs) {
        let _ = self.disk.keep_discs(drive, before);
    }

    /// Give `drive`, which was just mounted again as it was, the discs that
    /// had joined it back (`DiskController::joined`), and the one of them
    /// that was in.
    pub fn rejoin_discs(&mut self, drive: u8, discs: Discs) -> Result<(), String> {
        self.keep_discs(drive, &discs);
        let current = self.disk.unshown(drive, discs.current());
        let (now, _) = self.disk.images(drive).unwrap_or_default();
        match now.iter().position(|image| *image == current) {
            Some(at) => self.select_image(drive, at).map(|_| ()),
            None => {
                let image = crate::mount::display_host_path(discs.current());
                Err(format!("{} can't go back in the drive", image))
            }
        }
    }

    /// Why `next_disc` changed nothing (`NextDisc::Nothing`).
    pub fn no_disc_text(&self) -> String {
        match self.disk.drives_of_kind(DriveKind::CdRom).first() {
            Some(&drive) => format!(
                "{} is a folder or a real drive, and Ctrl+F4 only changes images",
                crate::disk::drive_name(drive)
            ),
            None => "There is no CD or floppy image to change".to_string(),
        }
    }

    /// Which disc is in `drive`, for the player ("D: NAME, disc 1 of 2"),
    /// and whether it has others to change to, counting those of its set
    /// that `next_disc` would add.
    pub fn disc_text(&self, drive: u8) -> (String, bool) {
        let letter = disc_sets::drive_title(drive);
        let Some((image, kind)) = self.disc_in(drive) else {
            return (letter, false);
        };
        let (images, at) = self.disk.images(drive).unwrap_or_default();
        let set = match images.len() {
            1 => self.disc_set(drive),
            _ => Vec::new(),
        };
        let (at, images) = match set.iter().position(|i| *i == image) {
            Some(at) => (at, &set[..]),
            None => (at, images),
        };
        let count = images.len();
        let name = crate::disc_names::in_message(&image, images, count > 1);
        let disc = if kind == DriveKind::CdRom { "disc" } else { "disk" };
        match count {
            1 => (format!("{} {}", letter, name), false),
            _ => {
                let name = if name.is_empty() { name } else { name + ", " };
                (format!("{} {}{} {} of {}", letter, name, disc, at + 1, count), true)
            }
        }
    }

    /// Tell a booted system's CD-ROM drive and floppy disk controller that
    /// the disk in `drive` changed.
    fn booted_media_changed(&mut self, drive: u8) {
        self.ide_media_changed(drive);
        self.fdc_media_changed(drive);
        // And the built-in Windows's ASPI drive.
        let has_disc = self.disk.boot_cd_image(drive).is_some();
        let now = self.clock.now_ticks();
        self.win32.cd_changed(drive, has_disc, now);
    }

    /// Copy what the booted system changed on the disks made of shared
    /// host directories into them (`drive`'s, or every one's), as it runs.
    /// Returns what happened, a line for each drive.
    pub fn sync_shared(&mut self, drive: Option<u8>) -> Vec<String> {
        let lines = self.disk.sync_shared(drive, false);
        for line in &lines {
            self.log_string(&format!("[BOOT] {}", line));
        }
        lines
    }

    /// Why `drive` can't be unmounted or mounted anew: it is a booted
    /// system's hard disk made of a host directory.
    fn shared_in_use(&self, drive: u8) -> Result<(), String> {
        match crate::boot::drive_unit(self, drive) {
            Some(unit) if self.boot.is_some() && self.disk.is_shared(drive) => Err(format!(
                "Drive {}: is the booted system's hard disk {:02X}h; shut it down first",
                crate::disk::drive_letter(drive),
                unit
            )),
            _ => Ok(()),
        }
    }

    /// Why `drive` can't go from under a booted system: it is one of its
    /// hard disks, a shared directory or an image.
    fn booted_disk(&self, drive: u8) -> Result<(), String> {
        self.shared_in_use(drive)?;
        let hard_disk = self.disk.drive_kind(drive) == Some(DriveKind::HardDisk);
        match crate::boot::drive_unit(self, drive) {
            Some(unit) if self.boot.is_some() && hard_disk => Err(format!(
                "Drive {} is the booted system's hard disk {:02X}h; shut it down first",
                crate::disk::drive_name(drive),
                unit
            )),
            _ => Ok(()),
        }
    }

    /// MOUNT -u C leaves the same empty drive as REMOUNT C. Only the
    /// player allows this, at the prompt, in the settings window or in the
    /// configuration, and it switches away from C: if it was current.
    pub fn shell_unmount(&mut self, drive: u8) -> Result<(), String> {
        use crate::disk::{DRIVE_C, DRIVE_Z, DriveKind};

        if drive != DRIVE_C {
            return self.unmount_drive(drive);
        }
        self.booted_disk(drive)?;
        if self.disk.drive_kind(drive) == Some(DriveKind::Virtual) {
            return Err("Drive C: is already empty".to_string());
        }
        self.disk.empty_drive_c();
        if self.disk.get_current_drive() == DRIVE_C {
            self.disk.set_current_drive(DRIVE_Z);
        }
        self.drive_unmounted(drive);
        Ok(())
    }

    /// Unmount a DOS drive and refresh the BIOS view of the drive set.
    pub fn unmount_drive(&mut self, drive: u8) -> Result<(), String> {
        self.shared_in_use(drive)?;
        let result = self.disk.unmount(drive);
        self.drive_unmounted(drive);
        result
    }

    fn drive_unmounted(&mut self, drive: u8) {
        self.cdaudio.stop_drive(drive);
        self.booted_media_changed(drive);
        self.sync_drive_bda();
    }

    /// The drive `from` as `to` (REMOUNT): the same
    /// folder or images, with their changes where they went. C:, which
    /// stays, is left empty, and an empty C: can be `to`.
    pub fn remount_drive(&mut self, from: u8, to: u8) -> Result<std::path::PathBuf, String> {
        if from == to {
            return Err("The drives are the same".to_string());
        }
        if !self.disk.is_free(to) && self.music_drive() != Some(to) {
            return Err(format!("Drive {}: is already mounted", crate::disk::drive_letter(to)));
        }
        let spec = self.disk.drive_info(from).and_then(|info| info.mount).ok_or("Drive not mounted, or not from the host")?;
        self.booted_disk(from)?;
        let joined = self.disk.joined(from);
        let image = self.disk.images(from).map_or(0, |(_, at)| at);
        let current = self.disk.get_current_drive() == from;
        let by_guest = self.disk.is_by_guest(from);
        let music = self.music_drive() == Some(from);
        if from == crate::disk::DRIVE_C {
            self.disk.empty_drive_c();
        } else {
            self.disk.unmount(from)?;
        }
        let mounted = self.mount_drive(to, &spec.path, spec.opts.clone(), false);
        if mounted.is_err() {
            // Back where it was.
            let _ = self.mount_drive(from, &spec.path, spec.opts, false);
        }
        let now = if mounted.is_ok() { to } else { from };
        // A game's music CD is still the game's, wherever it is now.
        if music {
            self.music_cd = Some((now, spec.path));
        }
        if current {
            self.disk.set_current_drive(now);
        }
        self.disk.set_by_guest(now, by_guest);
        // The disc that was in: of those that joined, or of the mount's own.
        let disc = match joined {
            Some(joined) => self.rejoin_discs(now, joined),
            None if image > 0 => self.select_image(now, image).map(drop),
            None => Ok(()),
        };
        if let Err(e) = disc {
            self.log_string(&format!("[DISK] {}", e));
        }
        self.cdaudio.stop_drive(from);
        self.booted_media_changed(from);
        self.sync_drive_bda();
        mounted
    }

    /// Mirror the mounted drives into the BIOS data area and DOS's data
    /// segment (`dos_data`). Must run whenever the drive set changes.
    pub fn sync_drive_bda(&mut self) {
        // A booted system's BIOS has its units from the start, and no
        // built-in DOS.
        if self.boot.is_some() {
            return;
        }
        // Equipment word: bit 0 = floppy present, bits 6-7 = floppy count - 1.
        // Only A: and B: are BIOS floppy units. Other bits are left alone.
        let floppies = self.disk.floppy_units();
        let mut equipment = self.read_16(0x0410) & !0x00C1;
        if floppies > 0 {
            equipment |= 0x0001 | ((floppies as u16 - 1) << 6);
        }
        self.write_16(0x0410, equipment);
        self.cmos.set_floppies(floppies);

        // 0x0475: number of fixed disks (INT 13h units 80h+).
        let hard_disks = self.disk.hard_disk_units(|_| true).len();
        self.write_8(0x0475, hard_disks.min(0xFF) as u8);

        crate::dos_data::write(self);
    }
}
