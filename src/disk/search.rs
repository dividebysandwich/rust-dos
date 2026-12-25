//! Free space, attributes, directory creation and removal, and directory search.

use super::layout::HARD_DISK_CLUSTERS;
use super::*;

impl DiskController {
    // ========================================================================
    // FILESYSTEM METADATA & SEARCH
    // ========================================================================

    /// Allocation geometry of `drive` (0-based) for INT 21h AH=1Bh/1Ch:
    /// (sectors per cluster, bytes per sector, total clusters), as the old
    /// functions can tell it (`old_space`).
    pub fn drive_geometry(&self, drive: u8) -> Option<(u16, u16, u16)> {
        self.layout(drive).map(|l| {
            let (spc, _, bps, total) =
                old_space(l.sectors_per_cluster as u32, 0, l.bytes_per_sector as u32, l.clusters);
            (spc, bps, total)
        })
    }

    /// Where `drive`'s FAT, directory and data are: a disk image's own, or
    /// a plausible one for the others (see `DriveKind::layout`).
    pub fn layout(&self, drive: u8) -> Option<FatLayout> {
        let d = self.drive(drive)?;
        Some(d.fat().map_or_else(|| d.kind.layout(), |volume| volume.layout()))
    }

    /// The media descriptor byte of `drive` (0 if it isn't mounted).
    pub fn media_descriptor(&self, drive: u8) -> u8 {
        self.layout(drive).map_or(0, |l| l.media)
    }

    /// The volume serial number of a drive mounted from a disk image, or
    /// from a CD image with a file system (`IsoVolume::serial`).
    pub fn volume_serial(&self, drive: u8) -> Option<u32> {
        match self.drive(drive)?.image() {
            Some(disc) => disc.volume_serial(),
            None => self.fat_volume(drive)?.serial(),
        }
    }

    /// The serial number of the volume the open file `sft` is on: a CD's is
    /// that of the file's own disc, also while that is out of the drive
    /// (fixtures/probe-cd-change, cdmore.c).
    pub fn handle_volume_serial(&self, sft: u16) -> Option<u32> {
        let open = self.open_files.get(&sft)?;
        match &open.data {
            OpenData::Image(disc, ..) => disc.volume_serial(),
            _ => self.volume_serial(open.drive),
        }
    }

    /// INT 21h AH=36h: (sectors per cluster, free clusters, bytes per
    /// sector, total clusters) of `drive` (0 the current one, 1 A:), as
    /// the old function can tell them (`old_space`).
    pub fn get_disk_free_space(&self, drive: u8) -> Result<(u16, u16, u16, u16), u16> {
        let (spc, free, bps, total) = self.get_disk_free_space32(drive)?;
        Ok(old_space(spc, free, bps, total))
    }

    /// The work of counting free space since the emulator started: the
    /// host folders counted, the files statted for their size, and the
    /// host's own path stats and listings that counting them made.
    pub fn free_space_work(&self) -> (u64, u64, u64, u64) {
        let work = self.host_dirs.usage_work.get();
        (work.folders, work.stats, work.host_stats, work.host_listings)
    }

    /// The free space of `drive` (0 the current one, 1 A:) as AX=7303h
    /// tells it: (sectors per cluster, free clusters, bytes per sector,
    /// total clusters), whatever their size.
    pub fn get_disk_free_space32(&self, drive: u8) -> Result<(u32, u32, u32, u32), u16> {
        self.free_space(drive, false)
    }

    /// The free space of `drive` (0 the current one, 1 A:) as the built-in
    /// Windows tells it, in the numbers of `get_disk_free_space32`. A
    /// folder hard disk has more room here than DOS's fake 1 GB
    /// (`windows_hard_disk_free`): Windows 95 and 98 report a real disk's
    /// space, up to 2 GB through GetDiskFreeSpaceA and all of it through
    /// GetDiskFreeSpaceExA, and their setup programs check whole installs
    /// of more than 1 GB against it. A CD has 32 KB clusters here, as
    /// their CDFS gives them.
    pub fn windows_free_space(&self, drive: u8) -> Result<(u32, u32, u32, u32), u16> {
        self.free_space(drive, true)
    }

    /// The free space of `drive` (0 the current one, 1 A:), for DOS or,
    /// with `windows`, for the built-in Windows (`windows_free_space`).
    fn free_space(&self, drive: u8, windows: bool) -> Result<(u32, u32, u32, u32), u16> {
        let target_drive = if drive == 0 {
            self.current_drive
        } else {
            drive - 1
        };

        let d = self.drive(target_drive).ok_or(0x0Fu16)?; // Invalid Drive
        if let Some(volume) = d.fat() {
            let layout = volume.layout();
            let free = volume.free_clusters().min(layout.clusters);
            return Ok((layout.sectors_per_cluster as u32, free, layout.bytes_per_sector as u32, layout.clusters));
        }
        let (spc, bps, total) = d.kind.geometry();
        let (spc, bps, total) = (spc as u32, bps as u32, total as u32);
        // Clusters of `spc` sectors the folder's files take, up to `cap`. A
        // disc in a folder too large to count is a full one.
        let (bytes, step) = match d.kind {
            DriveKind::CdRom => (LARGE_DISC, LARGE_DISC / bps as u64),
            _ if windows => (LARGE_HARD_DISK, WINDOWS_FREE_DROP),
            _ => (LARGE_HARD_DISK, HARD_DISK_FREE_DROP),
        };
        let large = LargeUse { bytes, step };
        let used = |spc: u32, cap: u64| {
            let count = |root: &Path| self.used_clusters(root, spc as u64 * bps as u64, cap, large);
            d.host_root().map_or(0, count)
        };
        Ok(match d.kind {
            // What is on a floppy counts, so programs can tell whether a
            // save will fit.
            DriveKind::Floppy => (spc, total - used(spc, total as u64) as u32, bps, total),
            // A hard disk counts it too, so the free space drops as files
            // are written: Sierra's installer takes a disk whose free space
            // doesn't for a compressed one. DOS sees a fake 1 GB disk of
            // 16 KB clusters (`DriveKind::geometry`) with 512 MB to 1 GB
            // free (`hard_disk_free`), in no more clusters than AH=36h
            // holds, so that it doesn't count in larger clusters
            // (`old_space`) and every 16 KB written shows. The built-in
            // Windows sees between 2.75 and 3.75 GB free in 4 KB clusters
            // (`windows_hard_disk_free`).
            DriveKind::HardDisk if windows => {
                let spc = WINDOWS_SECTORS_PER_CLUSTER;
                let used = used(spc, u64::MAX);
                let free = windows_hard_disk_free(used);
                let total = (used + free as u64).min(u32::MAX as u64) as u32;
                (spc, free, bps, total)
            }
            DriveKind::HardDisk => (spc, hard_disk_free(used(spc, u64::MAX)), bps, total),
            // Windows 95 and 98's CDFS counts a disc in 32 KB clusters of
            // 16 sectors, as many as fill the volume space its primary
            // descriptor gives, and Drakan's CD check wants just that: 16
            // sectors of 2048 bytes and none free. A folder's disc is as
            // large as its files. DOS keeps MSCDEX's single sectors.
            DriveKind::CdRom if windows => {
                let sectors = d
                    .image_sectors()
                    .unwrap_or_else(|| used(spc, u64::MAX).min(u32::MAX as u64) as u32);
                let spc = CDFS_SECTORS_PER_CLUSTER;
                (spc, 0, bps, sectors / spc)
            }
            DriveKind::CdRom => (spc, 0, bps, total),
            DriveKind::Virtual => (spc, 1000, bps, total),
        })
    }

    /// Clusters occupied by the tree under `root` (one per directory plus
    /// each file rounded up), with folders' counts kept between calls
    /// (`HostDirCache::usage`). Stops counting once `cap` is reached so that
    /// mounting a huge directory as a floppy stays cheap. Without a cap, a
    /// tree of more folders or files than `COUNTED_FOLDERS` and
    /// `COUNTED_FILES` isn't counted again: `large` of it is in use, and
    /// what the guest changes from then on (`HostDirCache::large_tree`).
    /// Symlinks are not followed.
    fn used_clusters(&self, root: &Path, cluster_bytes: u64, cap: u64, large: LargeUse) -> u64 {
        // A file whose handle is kept after the guest closed it
        // (`ClosedFiles`) is still open for writing on the host.
        let kept = self.host_dirs.closed.paths();
        let writing: Vec<&Path> = self
            .open_files
            .values()
            .filter_map(|open| match &open.data {
                OpenData::Host(_, Some(path)) => Some(path.as_path()),
                _ => None,
            })
            .chain(kept.iter().map(PathBuf::as_path))
            .collect();
        let large_tree = || {
            self.host_dirs
                .large_tree(root, cluster_bytes, large, &writing)
        };
        let limited = cap == u64::MAX;
        if limited && let Some(used) = large_tree() {
            return used;
        }
        let (most_dirs, most_files) = if limited {
            self.host_dirs.count_limit(root)
        } else {
            (u64::MAX, u64::MAX)
        };
        let (mut seen_dirs, mut seen_files) = (0, 0);
        let mut used = 0u64;
        let mut pending = vec![root.to_path_buf()];
        while let Some(dir) = pending.pop() {
            let left = (most_dirs - seen_dirs, most_files - seen_files);
            let (clusters, dirs, files) = self.host_dirs.usage(&dir, cluster_bytes, cap, || {
                Self::dir_usage(&dir, cluster_bytes, cap, left, &writing)
            });
            seen_dirs += dirs.len() as u64;
            seen_files += files;
            if limited && (seen_dirs > most_dirs || seen_files > most_files) {
                self.host_dirs.found_tree(root, true);
                return large_tree().unwrap_or(1);
            }
            used += clusters + dirs.len() as u64;
            if used >= cap {
                return cap;
            }
            pending.extend(dirs.iter().cloned());
        }
        if limited {
            self.host_dirs.found_tree(root, false);
        }
        used
    }

    /// The clusters the files in the host folder `dir` take, up to `cap`,
    /// and the folders in it. A file's size comes with the listing where
    /// the host gives it (`hostfs::DirEntry::len`), or from a stat. The
    /// files in `writing`, which have a host handle open for writing (the
    /// guest's, or one kept after the guest closed it), are statted: NTFS
    /// may leave what a handle still open wrote out of the size its
    /// listing gives, and the count would then depend on when it was
    /// taken. It stops at one folder or file more than `left`, the
    /// numbers of them still counted on the drive: where each file takes
    /// a stat, one folder of a million files would hold the machine.
    fn dir_usage(
        dir: &Path,
        cluster_bytes: u64,
        cap: u64,
        left: (u64, u64),
        writing: &[&Path],
    ) -> DirCount {
        let mut clusters = 0u64;
        let mut dirs = Vec::new();
        let mut files = HashMap::new();
        let mut complete = true;
        let mut stats = 0;
        let mut seen = 0;
        for entry in hostfs::read_dir(dir).unwrap_or_default() {
            if host_private(&entry.name.to_string_lossy()) {
                continue;
            }
            if entry.is_dir {
                dirs.push(entry.path);
            } else if let Some(len) = entry
                .len
                .filter(|_| !writing.contains(&entry.path.as_path()))
                .or_else(|| {
                    stats += 1;
                    entry.metadata().ok().filter(|m| m.is_file()).map(|m| m.len)
                })
            {
                let taken = len.div_ceil(cluster_bytes);
                clusters += taken;
                seen += 1;
                files.insert(entry.name, taken);
            }
            let folders = dirs.len() as u64;
            if clusters + folders >= cap || folders > left.0 || seen > left.1 {
                complete = false;
                break;
            }
        }
        DirCount {
            clusters,
            dirs: dirs.into(),
            seen,
            files: complete.then_some(files),
            stats,
        }
    }

    // INT 21h, AH=43h: Get File Attributes
    // Returns: Attribute Byte (0x20 = Archive, 0x10 = Subdir, etc.)
    #[allow(dead_code)]
    pub fn get_file_attribute(&self, filename: &str) -> Result<u16, u8> {
        if let Some(attr) = self.system_attribute(filename) {
            return Ok(attr);
        }
        // A file in a system directory the drive hasn't is not found
        // (02h), on a disk image as on the host.
        if self.in_system_dir(filename) {
            return Err(0x02);
        }
        if let Some((_, drive, path)) = self.locate_in_memory(filename) {
            let files = drive.tree().ok_or(0x03u8)?;
            return match files.file(&path) {
                Some(node) => Ok(Self::tree_attr(Some(node), None) as u16),
                None if files.is_dir(&path) => Ok(Self::tree_attr(None, files.dir_record(&path)) as u16),
                None => Err(Self::memory_missing(files, &path)),
            };
        }
        if let Some(found) = self.find_fat(filename) {
            return found.map(|e| e.attr as u16);
        }
        // A name its folder's entries lack is no file (`locate_found`), as
        // to `is_file` and opens.
        let (drive, path, missing) = self.locate_found(filename).ok_or(0x03)?;
        if missing || !hostfs::exists(&path) {
            return Err(self.missing_error(filename));
        }

        let mut attr: u16 = 0;
        if hostfs::is_dir(&path) {
            attr |= 0x10; // Directory
        } else {
            attr |= 0x20; // Archive (standard file)
        }
        // Reflect host read-only state into DOS R/O bit. On Unix, read-only means
        // no user-write permission. On Windows, the readonly flag. Everything
        // on read-only media is R/O too.
        let host_ro = hostfs::metadata(&path).is_ok_and(|m| m.readonly);
        if host_ro || !self.is_writable(drive) {
            attr |= 0x01;
        }
        Ok(attr)
    }

    /// DOS AH=43h AL=01: Set file attributes. We honor just the R/O bit because
    /// the host filesystem generally doesn't have direct analogs for DOS's
    /// Hidden/System bits. Directory and Volume Label bits cannot be set via
    /// this call on real DOS either.
    pub fn set_file_attribute(&self, filename: &str, attr: u16) -> Result<(), u8> {
        // A root keeps its attributes: access denied (05h).
        if self.is_root(filename) {
            return Err(0x05);
        }
        // A system file keeps its attributes, as it keeps its contents
        // until it is written to (system_files.rs); a setup that clears
        // the read-only bit before it copies over a file goes on.
        if self.system_file(filename).is_some() {
            return Ok(());
        }
        if self.is_system_dir(filename) {
            return Err(0x05);
        }
        // A file in a system directory the drive hasn't is not found
        // (02h), on a disk image as on the host.
        if self.in_system_dir(filename) {
            return Err(0x02);
        }
        if let Some((drive, volume, parts)) = self.locate_fat(filename) {
            let parts = self.fat_dos_path(&volume, &parts)?;
            volume.find(&refs(&parts))?;
            self.check_writable(drive)?;
            return volume.set_attr(&refs(&parts), attr as u8);
        }
        // A file on a CD image is there and can't be changed: access
        // denied (05h), as MSCDEX and Windows 98's CDFS answer, which
        // Drakan's CD check asks for. The drives held in memory keep no
        // attributes. A name they haven't is not found as to
        // `get_file_attribute`: 02h, or 03h in a directory they haven't.
        if let Some((drive, ..)) = self.locate_in_memory(filename) {
            self.get_file_attribute(filename)?;
            return self.check_writable(drive);
        }
        // A name its folder's entries lack is no file (`locate_found`), as
        // to `is_file` and opens.
        let (drive, path, missing) = self.locate_found(filename).ok_or(0x03)?;
        if missing || !hostfs::exists(&path) {
            return Err(self.missing_error(filename));
        }
        self.check_writable(drive)?;
        if crate::own_files::protects(&path) {
            return Err(0x05);
        }
        if let Ok(meta) = hostfs::metadata(&path) {
            // Windows makes files in a read-only directory, which a Unix
            // folder without the write permission doesn't allow.
            let want_ro = (attr & 0x01) != 0 && !(cfg!(unix) && meta.is_dir);
            if meta.readonly != want_ro {
                self.host_dirs.touched(&path);
                // Ignore permission-set errors on systems where it's not supported.
                let _ = hostfs::set_readonly(&path, want_ro);
            }
        }
        Ok(())
    }

    /// DOS AH=39h: Create a directory at the given DOS path.
    pub fn create_directory(&self, path: &str) -> Result<(), u8> {
        // A system file or directory is there already, and so is a root
        // (05h, where a name ending in a slash is 03h).
        if ends_in_separator(path) {
            return Err(0x03);
        }
        if self.is_system_entry(path) || self.is_root(path) {
            return Err(0x05);
        }
        self.make_system_dirs(path);
        self.create_drive_directory(path)
    }

    /// Make the directory `path` on its drive.
    pub(super) fn create_drive_directory(&self, path: &str) -> Result<(), u8> {
        let normalized = path.replace('/', "\\");
        let (drive, rest) = self.split_drive(&normalized).ok_or(0x03)?;
        self.check_writable(drive)?;
        if let Some((_, volume, parts)) = self.locate_fat(path) {
            // A long-name call gives the directory the long name entries
            // its name needs, in a directory found by long names.
            return match parts.split_last() {
                None => Err(0x05),
                Some((leaf, dir)) if self.long_call => {
                    volume.mkdir_long(&refs(dir), leaf).map(|_| ())
                }
                Some(_) => volume.mkdir(&refs(&parts)),
            };
        }

        // resolve_path walks any existing leaf, but MKDIR needs to create a new
        // leaf — so resolve the parent, then append the final component.
        let (parent_dos, leaf) = match rest.rsplit_once('\\') {
            Some(("", l)) => ("\\", l),
            Some((p, l)) => (p, l),
            None => (".", rest), // current directory of that drive
        };
        // MKDIR "SAVES." makes SAVES, as the paths into it name it.
        let leaf = self.dos_component(leaf);
        let leaf = &*leaf;
        if leaf.is_empty() {
            return Err(0x03); // Path not found / invalid
        }
        // A name the host keeps for its own files (`host_private`).
        if super::host_private(leaf) {
            return Err(0x05);
        }
        let parent_path = self.resolve_on(drive, parent_dos).ok_or(0x03)?;
        if !hostfs::is_dir(&parent_path) {
            return Err(0x03);
        }
        // A name a recent read lacked is looked for again (`look_again`).
        self.host_dirs.look_again();
        // Case-insensitive: MKDIR "Foo" should collide with existing "FOO".
        if let Some(existing) = self.find_existing_child(&parent_path, leaf) {
            let full = parent_path.join(existing);
            if hostfs::exists(&full) {
                return Err(0x05); // Access denied / already exists
            }
        }
        // DOS's MKDIR cuts the name to 8.3: MKDIR "SAVEGAMES" beside
        // SAVEGAME finds it there.
        if self.cut_name_taken(&parent_path, leaf) {
            return Err(0x05);
        }
        let target = parent_path.join(self.entry_name(leaf));
        if crate::own_files::protects(&target) {
            return Err(0x05);
        }
        self.host_dirs.before_change(&target, || None);
        let created = hostfs::create_dir(&target);
        self.host_dirs.changed();
        self.host_dirs.touched(&target);
        self.host_aliases.touched(&target);
        created.map_err(|_| 0x05)
    }

    /// DOS AH=3Ah: Remove an empty directory.
    pub fn remove_directory(&self, path: &str) -> Result<(), u8> {
        self.remove_directory_inner(path, true).map(|_| ())
    }

    /// Remove an empty directory without DOS's per-drive current-directory
    /// check, for Win32's RemoveDirectoryA (which compares the normalized
    /// path string against the process's single current directory itself).
    /// When a non-current drive's remembered current directory was removed
    /// (or lay beneath it), clears it and returns that drive number.
    pub fn remove_directory_for_win32(&mut self, path: &str) -> Result<Option<u8>, u8> {
        let (drive_num, dos_form) =
            self.long_name_call(|disk| disk.remove_directory_inner(path, false))?;
        let matches_dir = |current: &str| {
            current.eq_ignore_ascii_case(&dos_form)
                || (current.as_bytes().get(dos_form.len()) == Some(&b'\\')
                    && current.as_bytes()[..dos_form.len()]
                        .eq_ignore_ascii_case(dos_form.as_bytes()))
        };
        let cleared = if drive_num != self.current_drive
            && self.drive(drive_num).is_some_and(|d| matches_dir(&d.current_dir))
        {
            if let Some(d) = self.drives.get_mut(drive_num as usize).and_then(|d| d.as_mut()) {
                d.current_dir.clear();
            }
            Some(drive_num)
        } else {
            None
        };
        Ok(cleared)
    }

    fn remove_directory_inner(&self, path: &str, check_current: bool) -> Result<(u8, String), u8> {
        // It has the system files, whether the drive has it or not.
        if self.holds_system_files(path) {
            return Err(0x05);
        }
        let normalized = path.replace('/', "\\");
        let (drive_num, rest) = self.split_drive(&normalized).ok_or(0x03)?;
        if let Some((_, volume, parts)) = self.locate_fat(path) {
            let Ok(parts) = self.fat_dos_path(&volume, &parts) else {
                return Err(0x03);
            };
            let parts = refs(&parts);
            // A file is no folder to remove: access denied (05h).
            match volume.find(&parts) {
                Ok(entry) if !entry.is_dir() => return Err(0x05),
                Ok(_) => {}
                Err(_) => return Err(0x03),
            }
            self.check_writable(drive_num)?;
            let dos_form = canonical_path(&parts);
            if check_current && self.drive(drive_num).is_some_and(|d| dos_form == d.current_dir) {
                return Err(0x10);
            }
            // The root, when it isn't the current directory, stays as on
            // a host drive, where removing it fails: access denied (05h).
            if parts.is_empty() {
                return Err(0x05);
            }
            volume.rmdir(&parts)?;
            return Ok((drive_num, dos_form));
        }
        let Some((host_path, dos_form)) = self.resolve_names_on(drive_num, rest) else {
            if !check_current {
                self.check_writable(drive_num)?;
            }
            return Err(0x03);
        };
        if hostfs::is_file(&host_path) {
            return Err(0x05);
        }
        if !hostfs::is_dir(&host_path) {
            return Err(0x03);
        }
        self.check_writable(drive_num)?;
        // DOS error 0x10 = "attempt to remove current directory".
        if check_current
            && self.drive(drive_num).is_some_and(|d| dos_form.eq_ignore_ascii_case(&d.current_dir))
        {
            return Err(0x10);
        }
        // Never remove a mounted drive's root folder on the host.
        if dos_form.is_empty() {
            return Err(0x05);
        }
        if crate::own_files::protects(&host_path) {
            return Err(0x05);
        }
        self.host_dirs.closed.drop_under(&host_path);
        self.host_dirs
            .before_change(&host_path, || Some(Size::Folder));
        let removed = hostfs::remove_dir(&host_path);
        crate::own_files::forget_folders();
        self.host_dirs.changed();
        self.host_dirs.touched(&host_path);
        if removed.is_ok() {
            self.host_dirs.removed(&host_path);
            self.host_aliases.removed(&host_path);
            self.host_aliases.touched(&host_path);
        }
        removed
            .map(|()| (drive_num, dos_form))
            .map_err(|e| match e.kind() {
                std::io::ErrorKind::NotFound => 0x03,
                _ => 0x05, // Access denied (e.g. not empty)
            })
    }

    /// Case-insensitive lookup of a child by name in a host directory, by
    /// its long name or its alias (`find_host_entry`), or else by the name
    /// the call running now packs it to (`dos_component`). The folder's
    /// entries are read first, so the names the guest made in it since
    /// the last read get their aliases before the change about to be made
    /// (`HostAliases`): two folders made one after the other get ~1 and
    /// ~2 in that order, as on Windows 9x. MKDIR "SAVES.DIR" and a rename
    /// to "DUNE.BAT" meet the "saves   .dir" and "dune    .bat" that
    /// builds which kept the padding made, rather than make a second
    /// entry beside it that hides it from opens.
    pub(super) fn find_existing_child(&self, parent: &Path, name: &str) -> Option<std::ffi::OsString> {
        if let Ok((_, Some((host, _)))) = self.find_host_entry(parent, name) {
            return Some(host.into());
        }
        let upper = name.to_uppercase();
        let names: Vec<std::ffi::OsString> = hostfs::read_dir(parent)
            .into_iter()
            .flatten()
            .map(|e| e.file_name())
            .collect();
        let packed = |fname: &std::ffi::OsString| {
            self.dos_component(&fname.to_string_lossy()).to_uppercase()
        };
        names
            .iter()
            .find(|fname| fname.to_string_lossy().to_uppercase() == upper)
            .or_else(|| names.iter().find(|fname| packed(fname) == upper))
            .cloned()
    }

    /// The name and the extension a search pattern looks for. DOS packs
    /// the pattern into a name of 8 and an extension of 3, padded with
    /// spaces, so what goes past them is dropped and trailing spaces are
    /// padding: Comanche looks for "LH66.RLE    ".
    fn pattern_fields(pattern: &str) -> (String, String) {
        let (name, ext) = pattern.split_once('.').unwrap_or((pattern, ""));
        let field = |part: &str, len: usize| {
            let end = part.char_indices().nth(len).map_or(part.len(), |(i, _)| i);
            part[..end].trim_end_matches(' ').to_string()
        };
        (field(name, 8), field(ext, 3))
    }

    /// Helper: Simple DOS wildcard matching (? and *)
    pub(super) fn matches_pattern(filename: &str, pattern: &str) -> bool {
        if pattern == "*.*" {
            return true;
        }

        let (f_name, f_ext) = filename.split_once('.').unwrap_or((filename, ""));
        let (p_name, p_ext) = Self::pattern_fields(pattern);

        let match_part = |f: &str, p: &str| -> bool {
            if p == "*" {
                return true;
            }
            let mut f_chars = f.chars();
            let mut p_chars = p.chars();
            loop {
                match (f_chars.next(), p_chars.next()) {
                    (None, None) => return true,
                    (Some(_), None) => return false, // Filename longer than pattern
                    (None, Some(pc)) => {
                        if pc == '*' {
                            return true;
                        }
                        if pc == '?' {
                            continue;
                        } // Treat ? as match for "empty" (padding)
                        return false;
                    }
                    (Some(fc), Some(pc)) => {
                        if pc == '*' {
                            return true;
                        }
                        if pc == '?' {
                            continue;
                        }
                        if !pc.eq_ignore_ascii_case(&fc) {
                            return false;
                        }
                    }
                }
            }
        };

        match_part(f_name, &p_name) && match_part(f_ext, &p_ext)
    }

    /// The attributes of an entry of a tree held in memory (None for a
    /// directory, with its record on the CD if it has one): read-only, and
    /// hidden where the CD says so.
    fn tree_attr(node: Option<&Node>, dir_record: Option<crate::cdrom::Extent>) -> u8 {
        match node {
            None if dir_record.is_some_and(|r| r.hidden) => 0x13,
            None => 0x11,
            Some(Node::Extent(extent)) if extent.hidden => 0x23,
            Some(_) => 0x21,
        }
    }

    /// Whether a search asks for the volume label alone (attributes
    /// exactly 08h, in the one byte the DTA keeps of them).
    pub(super) fn label_only(search_attr: u16) -> bool {
        search_attr & 0xFF == 0x08
    }

    /// A volume label as FindFirst reports it: labels longer than 8
    /// characters get a dot after the 8th, like a filename. The split
    /// counts characters, as a label read off a disk can hold bytes
    /// above 7Fh, which are two bytes each here.
    fn label_entry(label: &str) -> DosDirEntry {
        let filename = match label.char_indices().nth(8) {
            Some((at, _)) => format!("{}.{}", &label[..at], &label[at..]),
            None => label.to_string(),
        };
        DosDirEntry {
            filename,
            size: 0,
            is_dir: false,
            is_readonly: false,
            dos_time: 0x0000,
            dos_date: 0x5021,
            attr: 0x08,
        }
    }

    /// The ".." and "." entries of a directory below the root that match
    /// `pattern`, with the DOS time and date of each: the parent's for "..",
    /// the directory's own for ".". Being directories, they are found only
    /// by a search whose attributes take directories (an installer copying
    /// "*.*" with attribute 0 gets files alone).
    pub(super) fn dot_entries(
        pattern: &str,
        search_attr: u16,
        times: [(u16, u16); 2],
    ) -> impl Iterator<Item = DosDirEntry> + '_ {
        ["..", "."]
            .into_iter()
            .zip(times)
            .filter(move |(dot, _)| search_attr & 0x10 != 0 && Self::matches_pattern(dot, pattern))
            .map(|(dot, (dos_time, dos_date))| DosDirEntry {
                filename: dot.to_string(),
                size: 0,
                is_dir: true,
                is_readonly: false,
                dos_time,
                dos_date,
                attr: 0x10,
            })
    }

    // INT 21h, AH=4E/4F: Find First / Find Next
    // search_spec contains the path AND the pattern e.g. "C:\GAMES\*.EXE" or "*.EXE"
    /// The entry at or after `search_index` of the listing of
    /// `search_spec`. Off a FAT disk FindNext passes the same spec with
    /// the next index each call (`find_entry_from`); on a host drive the
    /// listing FindFirst (index 0) made is kept for it, as long as the
    /// folder doesn't change (`HostDirCache`), rather than listing the
    /// folder again for each entry.
    pub fn find_directory_entry(
        &self,
        search_spec: &str,
        search_index: usize,
        search_attr: u16,
    ) -> Result<DosDirEntry, u8> {
        self.find_listed_entry(search_spec, search_index, search_attr)
            .map(|(entry, _)| entry)
    }

    /// `find_directory_entry`, with where the search goes on from: past
    /// the entry, which in a host folder the guest deleted or renamed
    /// files in mid-search may be past an empty slot
    /// (`HostDirCache::relist`).
    fn find_listed_entry(
        &self,
        search_spec: &str,
        search_index: usize,
        search_attr: u16,
    ) -> Result<(DosDirEntry, usize), u8> {
        let Some(key) = self.search_key(search_spec, search_attr) else {
            let listed = self.list_directory(search_spec, search_attr)?;
            let entry = listed.into_iter().nth(search_index).ok_or(0x12)?;
            return Ok((entry, search_index + 1));
        };
        let slots = self.host_dirs.search(key, search_index, |stats| {
            let listed = self.list_drive_directory(search_spec, search_attr, None, Some(stats));
            self.with_system_entries(search_spec, search_attr, listed)
        })?;
        slots
            .iter()
            .enumerate()
            .skip(search_index)
            .find_map(|(at, slot)| Some((slot.clone()?, at + 1)))
            .ok_or(0x12)
    }

    /// The entry FindFirst or FindNext finds for `search_spec` at or after
    /// `from`, and where the search goes on from. On a FAT disk `from` is
    /// a slot of the directory, as in DOS: a program that deletes each
    /// file it finds (Windows 98 Setup's DELTEMP emptying its folder)
    /// doesn't make the next file move up to a slot the search has
    /// passed. A search of a host folder keeps its entries in slots the
    /// same way (`HostDirCache::relist`). Elsewhere it counts the entries
    /// found.
    pub fn find_entry_from(
        &self,
        search_spec: &str,
        from: usize,
        search_attr: u16,
    ) -> Result<(DosDirEntry, usize), u8> {
        let Some(listing) = self.fat_slots(search_spec, search_attr) else {
            return self.find_listed_entry(search_spec, from, search_attr);
        };
        listing
            .into_iter()
            .find(|(slot, _)| *slot >= from)
            .map(|(slot, entry)| (entry, slot + 1))
            .ok_or(0x12)
    }

    /// The entries of a FAT disk's directory that a search lists, each
    /// with its slot, and the system entries after them
    /// (`with_system_entries`). None for other drives, for searches that
    /// take the volume label and for a directory that isn't there.
    ///
    /// The system entries take slots from `SYSTEM_SLOTS` on, not from
    /// the last file listed: deleting that file, or adding one after it,
    /// would move them under a search that is going through them.
    fn fat_slots(&self, search_spec: &str, search_attr: u16) -> Option<Vec<(usize, DosDirEntry)>> {
        if search_attr & 0x08 != 0 {
            return None;
        }
        let normalized = search_spec.replace('/', "\\");
        let (drive_num, rest) = self.split_drive(&normalized)?;
        let drive = self.drive(drive_num)?;
        let volume = drive.fat()?;
        let (dir, pattern) = Self::dir_and_pattern(rest);
        let dir: Vec<String> = self
            .logical_components(drive, dir)
            .into_iter()
            .map(Cow::into_owned)
            .collect();
        let dir = self.fat_dos_path(volume, &dir).ok()?;
        let (slots, entries): (Vec<usize>, Vec<DosDirEntry>) = volume
            .list_slots(&refs(&dir))
            .ok()?
            .into_iter()
            .filter_map(|(slot, entry)| {
                Some((slot, Self::fat_dir_entry(entry, pattern, search_attr)?))
            })
            .unzip();
        let listed = self
            .with_system_entries(search_spec, search_attr, Ok(entries))
            .ok()?;
        let system = slots.last().map_or(0, |slot| slot + 1).max(SYSTEM_SLOTS);
        Some(slots.into_iter().chain(system..).zip(listed).collect())
    }

    /// The directory part of what follows a search spec's drive (".",
    /// the current one, when there is none) and the pattern after it.
    fn dir_and_pattern(rest: &str) -> (&str, &str) {
        match rest.rfind('\\') {
            Some(idx) => rest.split_at(idx + 1),
            None => (".", rest),
        }
    }

    /// A FAT disk's directory entry as a search lists it: None when its
    /// name doesn't match `pattern` or it is hidden, system or a directory
    /// and `search_attr` doesn't take that.
    fn fat_dir_entry(entry: fat::Entry, pattern: &str, search_attr: u16) -> Option<DosDirEntry> {
        let attr = entry.attr;
        let restricted_bits = 0x02 | 0x04 | 0x10;
        if (attr as u16 & restricted_bits) & !search_attr != 0
            || !Self::matches_pattern(&entry.name, pattern)
        {
            return None;
        }
        Some(DosDirEntry {
            is_dir: entry.is_dir(),
            is_readonly: attr & fat::ATTR_READ_ONLY != 0,
            filename: entry.name,
            size: entry.size,
            dos_time: entry.time,
            dos_date: entry.date,
            attr,
        })
    }

    /// What a search of a folder on a host drive lists (see
    /// `list_directory`); None for other drives and volume label searches.
    fn search_key(&self, search_spec: &str, search_attr: u16) -> Option<SearchKey> {
        if Self::label_only(search_attr) {
            return None;
        }
        let normalized = search_spec.replace('/', "\\");
        let (drive_num, rest) = self.split_drive(&normalized)?;
        let drive = self.drive(drive_num)?;
        if drive.fat().is_some() || drive.tree().is_some() {
            return None;
        }
        let (dir, pattern) = Self::dir_and_pattern(rest);
        let dir = self.resolve_on(drive_num, dir)?;
        // FindNext gets the pattern back from the DTA ("RGN*.GFF" comes
        // back as "RGN?????.GFF"), so both are keyed in that form.
        let pattern = crate::interrupts::utils::pattern_to_fcb(pattern);
        let root = drive.host_root() == Some(dir.as_path());
        // FindNext gets the attributes back from the DTA's one byte.
        Some(SearchKey { dir, pattern, attr: search_attr & 0xFF, writable: drive.writable(), root })
    }

    /// The files a path names, with wildcards in its last part or not,
    /// each with its fully qualified DOS path, as DEL, COPY, REN, FOR and
    /// IF EXIST take them: directories, hidden and system files are left
    /// out.
    pub fn matching_files(&self, spec: &str) -> Result<Vec<(String, DosDirEntry)>, u8> {
        let entries = self.list_directory(spec, 0)?;
        let dir = self.qualify_directory(spec).ok_or(0x03u8)?;
        let dir = dir.trim_end_matches('\\');
        Ok(entries
            .into_iter()
            .filter(|e| !e.is_dir)
            .map(|e| (format!("{}\\{}", dir, e.filename), e))
            .collect())
    }

    /// All entries matching a search spec, in the order FindFirst/FindNext
    /// return them, the system files after the drive's own
    /// (system_files.rs). Directory listings (DIR) use this directly.
    pub fn list_directory(
        &self,
        search_spec: &str,
        search_attr: u16,
    ) -> Result<Vec<DosDirEntry>, u8> {
        let listed = self.list_drive_directory(search_spec, search_attr, None, None);
        self.with_system_entries(search_spec, search_attr, listed)
    }

    /// `list_directory`, with each entry of a disc held in memory by the
    /// name an ordinary DOS open finds it by that fits the search: its
    /// long name where that is an 8.3 name with another extension than
    /// the DOS name's, such as a remastered disc's Joliet "SETUP.EXE" for
    /// the primary tree's SETUP_44, else its DOS name. Tab completion
    /// offers these, so that it finds the programs such a disc has. DIR
    /// and FindFirst keep the DOS names, as MSCDEX gives them.
    pub fn list_directory_by_open_names(
        &self,
        search_spec: &str,
        search_attr: u16,
    ) -> Result<Vec<DosDirEntry>, u8> {
        let mut entries = self.list_directory(search_spec, search_attr)?;
        let normalized = search_spec.replace('/', "\\");
        let Some((drive_num, rest)) = self.split_drive(&normalized) else {
            return Ok(entries);
        };
        let Some(drive) = self.drive(drive_num) else {
            return Ok(entries);
        };
        let Some(files) = drive.tree() else {
            return Ok(entries);
        };
        if !self.opens_long_names(drive) {
            return Ok(entries);
        }
        let (dir_str, pattern) = Self::dir_and_pattern(rest);
        let dir = self.memory_path(drive, dir_str);
        // (DOS name, the long name it is opened by), for the entries an
        // open finds by their long name where that is a whole 8.3 name
        // that fits the search, not one cut to fit, and where the DOS name
        // can't stand for the file: its extension isn't the long name's
        // (SETUP_44 for SETUP.EXE). A DOS name with the long name's
        // extension (WIN_95.EXE for "Win-95.exe") is the one to offer: a
        // program run by its long name gets that name in its environment
        // block (`exec::find_program`), and FindFirst and MSCDEX's
        // directory entry call look up DOS names only.
        let extension = |name: &str| {
            name.rsplit_once('.')
                .map(|(_, ext)| ext.to_ascii_uppercase())
        };
        let opened: HashMap<String, String> = files
            .found_by_long_name(&dir)
            .into_iter()
            .filter_map(|(dos, long)| {
                let name = fat::canonical_name(&long)?;
                let whole = name.is_ascii() && name == long.to_ascii_uppercase();
                let needed = extension(&dos) != extension(&name);
                (whole && needed && Self::matches_pattern(&name, pattern)).then_some((dos, name))
            })
            .collect();
        if opened.is_empty() {
            return Ok(entries);
        }
        // The whole directory, as the entries offered by their long names
        // may not fit the search by their DOS names.
        let prefix = &normalized[..normalized.len() - pattern.len()];
        let whole = self.list_directory(&format!("{}*.*", prefix), search_attr)?;
        entries.retain(|e| !opened.contains_key(&e.filename));
        for mut entry in whole {
            let Some(name) = opened.get(&entry.filename) else {
                continue;
            };
            entry.filename = name.clone();
            entries.push(entry);
        }
        Ok(entries)
    }

    /// `list_directory`, where the caller wants only the entries `wanted`
    /// takes and drops the others itself. On a host drive the others are
    /// left out before the stat each entry listed costs, and a search for
    /// one name looks it up as a path does (`NameFilter::name`). Other
    /// drives list as `list_directory` does.
    pub fn list_directory_where(
        &self,
        search_spec: &str,
        search_attr: u16,
        wanted: &NameFilter,
    ) -> Result<Vec<DosDirEntry>, u8> {
        let listed = self.list_drive_directory(search_spec, search_attr, Some(wanted), None);
        self.with_system_entries(search_spec, search_attr, listed)
    }

    /// The entries of the drive's own matching a search spec, on a host
    /// drive only those `wanted` takes, and as `stats` has them for a
    /// search that goes on (`HostStats`).
    fn list_drive_directory(
        &self,
        search_spec: &str,
        search_attr: u16,
        wanted: Option<&NameFilter>,
        mut stats: Option<&mut HostStats>,
    ) -> Result<Vec<DosDirEntry>, u8> {
        let normalized = search_spec.replace('/', "\\");
        let (drive_num, rest) = self.split_drive(&normalized).ok_or(0x03)?;
        let drive = self.drive(drive_num).ok_or(0x03)?;

        // A search for the volume label alone (attribute 08h) finds the
        // label wherever it looks, as DOS 3 and later do; a disk without
        // a label has none to find.
        let label = || {
            Some(drive.shown_label())
                .filter(|label| !label.is_empty())
                .map(Self::label_entry)
        };
        if Self::label_only(search_attr) {
            return Ok(label().into_iter().collect());
        }

        // Split Spec into Directory and Pattern
        let (search_dir_str, pattern) = Self::dir_and_pattern(rest);

        // Search attribute bits an entry needs to be listed.
        let restricted_bits = 0x02 | 0x04 | 0x10;
        let mut valid_entries: Vec<DosDirEntry> = Vec::new();

        // Other searches that take the label (08h with other bits, as
        // Windows 98 Setup's 0Eh for "is this name taken?") find it as
        // the entry of the root directory it is, by its name, and the
        // files besides. In a subdirectory there is no label to find.
        if search_attr & 0x08 != 0 && self.logical_components(drive, search_dir_str).is_empty() {
            valid_entries.extend(label().filter(|e| Self::matches_pattern(&e.filename, pattern)));
        }

        if let Some(volume) = drive.fat() {
            let dir: Vec<String> = self
                .logical_components(drive, search_dir_str)
                .into_iter()
                .map(Cow::into_owned)
                .collect();
            let dir = self.fat_dos_path(volume, &dir).map_err(|_| 0x03u8)?;
            let entries = volume.list(&refs(&dir)).map_err(|_| 0x03u8)?;
            valid_entries.extend(
                entries
                    .into_iter()
                    .filter_map(|entry| Self::fat_dir_entry(entry, pattern, search_attr)),
            );
            return Ok(valid_entries);
        }

        if let Some(files) = drive.tree() {
            let dir = self.memory_path(drive, search_dir_str);
            if !files.is_dir(&dir) {
                return Err(0x03);
            }
            // A directory's time and date: its record's on a CD, the
            // drive's default elsewhere.
            let dir_time = |path: &str| {
                files.dir_record(path).map_or((MEMORY_TIME, MEMORY_DATE), |r| (r.time, r.date))
            };
            if !dir.is_empty() {
                let parent = dir.rsplit_once('\\').map_or("", |(parent, _)| parent);
                let times = [dir_time(parent), dir_time(&dir)];
                valid_entries.extend(Self::dot_entries(pattern, search_attr, times));
            }
            for (name, node) in files.list(&dir) {
                let dir_record = match node {
                    None if dir.is_empty() => files.dir_record(name),
                    None => files.dir_record(&format!("{}\\{}", dir, name)),
                    Some(_) => None,
                };
                let attr = Self::tree_attr(node, dir_record);
                if (attr as u16 & restricted_bits) & !search_attr != 0 || !Self::matches_pattern(name, pattern) {
                    continue;
                }
                let (dos_time, dos_date) = match (node, dir_record) {
                    (Some(Node::Extent(extent)), _) => (extent.time, extent.date),
                    (Some(Node::Fetched(file)), _) => (file.time, file.date),
                    (None, Some(record)) => (record.time, record.date),
                    _ => (MEMORY_TIME, MEMORY_DATE),
                };
                valid_entries.push(DosDirEntry {
                    filename: name.to_string(),
                    size: node.map_or(0, |n| n.len() as u32),
                    is_dir: node.is_none(),
                    is_readonly: true,
                    dos_time,
                    dos_date,
                    attr,
                });
            }
            return Ok(valid_entries);
        }

        // Host Filesystem Listing
        let host_dir = self.resolve_on(drive_num, search_dir_str).ok_or(0x03)?;

        if !hostfs::is_dir(&host_dir) {
            return Err(0x03);
        }
        let is_host_root = drive.host_root() == Some(host_dir.as_path());
        let media_ro = !drive.writable();
        let keep = |long: &str, dos: &str| wanted.is_none_or(|w| (w.keep)(long, dos));

        // "." and ".." go where the caller takes them, as the folder's
        // entries do, so that a search that finds nothing lists nothing
        // (`find_entries` then reads no long names).
        if !is_host_root {
            let dots = Self::dot_entries(pattern, search_attr, [(0, 0); 2]);
            valid_entries.extend(dots.filter(|dot| keep(&dot.filename, &dot.filename)));
        }

        // The folder may have changed without its time moving
        // (`HostDirCache`). A wildcard search lists what is there now: it
        // stats every match anyway, so the read adds little. A search for
        // one name looks it up as a path does: the folder is read again
        // when nothing kept has it, unless a recent read hadn't it either.
        let listed = if wanted.is_some_and(|w| w.name.is_some()) {
            let find = |entries: &[(String, String)]| {
                entries.iter().any(|(l, d)| keep(l, d)).then_some(())
            };
            self.find_host_where(&host_dir, find).map(|(entries, _)| entries)
        } else if pattern.contains(['*', '?']) {
            match self.host_entries(&host_dir) {
                Ok((_, true)) => {
                    self.host_dirs.reread(&host_dir, || self.read_host_entries(&host_dir))
                }
                listed => listed.map(|(entries, _)| entries),
            }
        } else {
            let (name, ext) = Self::pattern_fields(pattern);
            let name = if ext.is_empty() { name } else { format!("{}.{}", name, ext) };
            self.find_host_entry(&host_dir, &name).map(|(entries, _)| entries)
        };
        // A folder the host can't list fails the call instead of listing
        // as empty: path not found (03h) for a folder gone since, access
        // denied (05h) where the host refuses it.
        let entries = listed.map_err(|e| match e.kind() {
            std::io::ErrorKind::NotFound => 0x03,
            _ => 0x05,
        })?;
        // A search for one name with a "~" that no entry's alias is finds
        // the entry DOSBox's rule gives that alias, as a path does
        // (`host_entry_named`), listed by the alias it has.
        let old_alias;
        let pattern = if !pattern.contains(['*', '?'])
            && pattern.contains('~')
            && !entries.iter().any(|(_, dos)| Self::matches_pattern(dos, pattern))
            && let Some((_, dos)) = self.host_entry_named(&host_dir, &entries, pattern)
        {
            old_alias = dos;
            old_alias.as_str()
        } else {
            pattern
        };
        // Files the guest changed through a handle still open, with the
        // time that handle gives (`written_times`): seldom any.
        let written = self.written_times();
        for (original_name, final_name) in entries.iter() {
            // The name decides first: a stat per entry is what a listing
            // costs, and a search for one name needs only its own.
            if !Self::matches_pattern(final_name, pattern) || !keep(original_name, final_name) {
                continue;
            }
            let ask =
                || self.stat_host_entry(&host_dir, original_name, final_name, media_ro, &written);
            let entry = match stats.as_deref_mut() {
                Some(stats) => stats.entry(original_name, final_name, ask),
                None => ask(),
            };
            let Some(entry) = entry else {
                continue;
            };
            if (entry.attr as u16 & restricted_bits) & !search_attr != 0 {
                continue;
            }
            valid_entries.push(entry);
        }

        Ok(valid_entries)
    }

    /// The entry `name` of the host folder `dir` as the host has it now,
    /// listed by the DOS name `dos`, on a drive that is read-only
    /// (`media_ro`) or not, with the times of the files being written
    /// (`written_times`). None for one the host won't stat (gone since the
    /// folder was read, or its access denied), which isn't listed.
    fn stat_host_entry(
        &self,
        dir: &Path,
        name: &str,
        dos: &str,
        media_ro: bool,
        written: &[(PathBuf, std::time::SystemTime)],
    ) -> Option<DosDirEntry> {
        let host_path = dir.join(name);
        let metadata = match hostfs::metadata(&host_path) {
            Ok(metadata) => metadata,
            Err(e) => {
                if e.kind() != std::io::ErrorKind::NotFound {
                    self.note_listing(format!(
                        "[DISK] Warning: {} in the host folder {} can't be read, \
                         and isn't listed: {}",
                        name,
                        crate::mount::display_host_path(dir),
                        e
                    ));
                }
                return None;
            }
        };

        let is_dir = metadata.is_dir;
        let is_readonly = media_ro || metadata.readonly;
        let mut attr: u8 = if is_dir { 0x10 } else { 0x20 };
        if is_readonly {
            attr |= 0x01;
        }

        let modified = written
            .iter()
            .filter(|(path, _)| *path == host_path)
            .map(|&(_, at)| at)
            .max()
            .or(metadata.modified);
        // The time now, as `hosttime` has it, where the host gives no
        // time: `SystemTime::now` panics in the browser, where the server
        // directories' drives are listed here too.
        let modified = modified.unwrap_or_else(|| crate::hosttime::now().into());
        let (dos_time, dos_date) = system_time_to_dos(modified);

        Some(DosDirEntry {
            filename: dos.to_string(),
            size: metadata.len as u32,
            is_dir,
            is_readonly,
            dos_time,
            dos_date,
            attr,
        })
    }
}

/// The entries a caller of `DiskController::list_directory_where` wants.
pub struct NameFilter<'a> {
    /// Takes an entry by its long name and its DOS name, which are the
    /// same where it has no long name.
    pub keep: &'a dyn Fn(&str, &str) -> bool,
    /// The one name `keep` takes, by its long or its DOS name, where it
    /// takes one alone (no wildcards). The folder's kept entries are then
    /// used and read again only when none has the name, unless a read less
    /// than `HostDirCache::TRUST` ago hadn't it either (`find_host_where`),
    /// as for a path. Without it a host folder is read afresh: a wildcard
    /// may match a file another program added without the folder's time
    /// moving.
    pub name: Option<&'a str>,
}

/// The free 16 KB clusters of a hard disk made of a host folder as DOS
/// sees it, `used` of them in use: all of its fake 1 GB when the folder
/// is empty, and otherwise what is left after the clusters written since
/// free space last went back up. Free space drops cluster by cluster as
/// files are written, from 65,517 to 32,768 clusters (512 MB), then goes
/// back up to 65,517, so it never falls below 512 MB whatever the folder
/// holds, and only an empty folder shows all of the disk free. An empty
/// folder has room for a whole CD, and any folder for Perfect Assassin's
/// LARGE install (361 MB), as the 1 to 2 GB disk of a PC of 1996 or 1997
/// had. A real FAT16 disk of that size gave counts past 32,767 as soon as
/// it was half empty. The count leaves the host's own free space out, so
/// a run doesn't depend on the host.
///
/// DOS sees the clusters written since free space last went back up as
/// the disk's used space (total less free), not all of the folder: a
/// fixed 1 GB total can't hold both the folder and 512 MB free. And the
/// one write that crosses a step makes free space go up by 512 MB
/// instead of down, which Sierra's installer would take for a compressed
/// disk if its test file landed just there.
pub(super) fn hard_disk_free(used: u64) -> u32 {
    match used.checked_sub(1) {
        None => HARD_DISK_CLUSTERS as u32,
        Some(past_first) => {
            (HARD_DISK_CLUSTERS as u64 - 1 - past_first % HARD_DISK_FREE_DROP) as u32
        }
    }
}

/// The least free space of a folder hard disk under DOS, 512 MB in 16 KB
/// clusters (`hard_disk_free`).
const HARD_DISK_MIN_FREE: u64 = 0x8000;

/// How many clusters a folder hard disk's free space under DOS drops by
/// before it goes back up: from 65,517 down to `HARD_DISK_MIN_FREE`.
const HARD_DISK_FREE_DROP: u64 = HARD_DISK_CLUSTERS as u64 - HARD_DISK_MIN_FREE;

/// The bytes in use on a folder hard disk with too many files to count
/// (`HostDirCache::large_tree`): little of a step of the free space
/// (`hard_disk_free`, `windows_hard_disk_free`), so that most of the free
/// space is there to install into, and enough that deleting files makes it
/// grow.
const LARGE_HARD_DISK: u64 = 64 << 20;

/// The bytes on a disc made of a folder with too many files to count: a
/// full CD-ROM of 74 minutes.
const LARGE_DISC: u64 = 333_000 * 2048;

/// The sectors in a cluster of a folder hard disk as the built-in Windows
/// sees it: 4 KB, as FAT32 has on the disks of up to 8 GB of the time.
const WINDOWS_SECTORS_PER_CLUSTER: u32 = 8;

/// The free 4 KB clusters of a hard disk made of a host folder as the
/// built-in Windows sees it (`windows_free_space`), `used` of them in
/// use: 3.75 GB less what was written since the last 1 GB, so that free
/// space drops cluster by cluster as files are written and stays above
/// 2.75 GB, whatever the folder holds. That is room for any install of
/// up to 2.75 GB, such as Silent Hill 2's 2.2 GB with its films on the
/// hard disk (#3171) or Need for Speed Underground 2's 2 GB. A larger
/// one fits only while less of the last 1 GB is in use. It stays below
/// 4 GB, so a program that reads only the low 32 bits of
/// GetDiskFreeSpaceExA's numbers still sees it all. GetDiskFreeSpaceA
/// gives at most 2 GB of it (`old_space`), as Windows 95 and 98 do.
pub(super) fn windows_hard_disk_free(used: u64) -> u32 {
    (WINDOWS_FREE_MOST - used % WINDOWS_FREE_DROP) as u32
}

/// The most free space of a folder hard disk under the built-in Windows,
/// 3.75 GB in 4 KB clusters (`windows_hard_disk_free`).
const WINDOWS_FREE_MOST: u64 = 0xF_0000;

/// How far that free space drops before it goes back up, 1 GB in 4 KB
/// clusters (`windows_hard_disk_free`).
const WINDOWS_FREE_DROP: u64 = 0x4_0000;

/// The sectors in a CD's cluster as Windows 95 and 98 report them, 32 KB
/// of 2048-byte sectors (`windows_free_space`).
const CDFS_SECTORS_PER_CLUSTER: u32 = 16;

/// The first slot a FAT disk's search gives the system entries listed
/// after its own (`DiskController::fat_slots`): past any directory short
/// of 65280 entries, and with room below 65536 for them all, as the DTA
/// and the FCB keep the slot in a word.
const SYSTEM_SLOTS: usize = 0xFF00;
