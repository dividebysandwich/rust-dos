//! Opening, reading, writing and closing files, and the SFT entries behind handles.

use super::*;
use crate::hostfs::Stamp;

impl DiskController {
    // ========================================================================
    // FILE I/O OPERATIONS
    // ========================================================================

    pub(super) fn check_writable(&self, drive: u8) -> Result<(), u8> {
        match self.drive(drive) {
            None => Err(0x03),
            Some(d) if !d.writable() => Err(0x05), // Access denied
            Some(_) => Ok(()),
        }
    }

    /// A file just opened as `filename` with access `mode`, with the one
    /// reference of whoever opened it.
    pub(super) fn opened(
        &mut self,
        data: OpenData,
        drive: u8,
        owner: u16,
        id: FileId,
        filename: &str,
        mode: u8,
    ) -> OpenFile {
        let path = self.qualify_path(filename).unwrap_or_else(|| filename.to_ascii_uppercase());
        OpenFile {
            data,
            drive,
            owner,
            id,
            path,
            mode,
            refs: 1,
            fcb: false,
            empty_on_use: false,
            raw: false,
        }
    }

    /// The lowest unused entry of the file table, or for a Win32 open
    /// (`win32_open_call`) of the entries past it.
    pub(super) fn free_handle(&self) -> Result<u16, u8> {
        let last = if self.win32_open { WIN32_FILES } else { FILES };
        (FIRST_FILE..last)
            .find(|h| !self.open_files.contains_key(h))
            .ok_or(0x04) // Too many open files
    }

    /// Put an open file in the table at `sft`.
    pub(super) fn insert(&mut self, sft: u16, file: OpenFile) {
        self.open_files.insert(sft, file);
        self.mark_dirty(sft);
    }

    /// Only the entries in DOS's table have a copy in memory to bring up
    /// to date: a Win32 open's past it has none (`WIN32_FILES`).
    pub(super) fn mark_dirty(&mut self, sft: u16) {
        if sft < FILES {
            self.sft_dirty |= 1 << sft;
        }
    }

    fn mark_moved(&mut self, sft: u16) {
        if sft < FILES {
            self.position_dirty |= 1 << sft;
        }
    }

    /// The entries whose copy in DOS memory is out of date since the last
    /// call, and those of them whose position only.
    pub fn take_dirty(&mut self) -> (u128, u128) {
        let whole = std::mem::take(&mut self.sft_dirty);
        (whole, std::mem::take(&mut self.position_dirty) & !whole)
    }

    /// The character device `filename` names, EMMXXXX0 among them while
    /// there is EMS.
    pub fn device(&self, filename: &str) -> Option<CharDevice> {
        let device = char_device(filename);
        if device.is_some() || !self.emm_device {
            return device;
        }
        (device_name(filename)? == "EMMXXXX0").then_some(CharDevice::Emm)
    }

    /// Open an end of a pipe (`CharDevice::Pipe`): its entry in the file
    /// table.
    pub fn open_pipe(&mut self, owner: u16) -> Result<u16, u8> {
        let sft = self.free_handle()?;
        let data = OpenData::Device(CharDevice::Pipe);
        let drive = self.current_drive;
        let file = self.opened(data, drive, owner, FileId::Device, "PIPE", 2);
        self.insert(sft, file);
        Ok(sft)
    }

    // INT 21h, AH=3Dh: Open File. `owner` is the PSP of the calling process.
    pub fn open_file(&mut self, filename: &str, mode: u8, owner: u16) -> Result<u16, u8> {
        self.open_or_create(filename, mode, owner, false)
    }

    /// Open `filename` with access `mode`; `create` makes a missing file,
    /// as the create calls do. Opening alone never creates one: programs
    /// probe for files by opening them read/write. The host's time in it
    /// counts as blocked (`hostio`).
    pub(super) fn open_or_create(&mut self, filename: &str, mode: u8, owner: u16, create: bool) -> Result<u16, u8> {
        crate::hostio::timed(|| {
            self.one_look(|disk| disk.open_or_create_untimed(filename, mode, owner, create))
        })
    }

    fn open_or_create_untimed(
        &mut self,
        filename: &str,
        mode: u8,
        owner: u16,
        create: bool,
    ) -> Result<u16, u8> {
        // Devices open by name, whatever the directory; there's no file to
        // create.
        if let Some(device) = self.device(filename) {
            let handle = self.free_handle()?;
            let data = OpenData::Device(device);
            let drive = self.current_drive;
            let file = self.opened(data, drive, owner, FileId::Device, filename, mode);
            self.insert(handle, file);
            return Ok(handle);
        }
        // "C:\GAMES\" names no file, nor does "C:\GAME.EXE\"; none is made.
        if ends_in_separator(filename) {
            return Err(0x03);
        }
        // DOS empties the file at the create call, so opening it again while
        // the create's handle is still unused must find it empty.
        self.settle_named(filename);
        if let Some(data) = self.system_file(filename) {
            if !create && mode & 0x03 != 1 && mode & 0x03 != 2 {
                return self.open_system_file(filename, data, mode, owner);
            }
            // Written to, it becomes a file of the drive's, which then
            // shadows the shown one: a create makes it empty, an open
            // for writing starts it as a copy.
            let start: &[u8] = if create { &[] } else { &data };
            self.write_whole_file(filename, start, None)?;
        }
        // A system directory the drive hasn't is no file to open (05h), and
        // a file in it that isn't a system file is not found (02h), as in
        // a directory that is there, on a disk image as on the host.
        if self.is_system_dir(filename) {
            return Err(0x05);
        }
        if !create && self.in_system_dir(filename) {
            return Err(if mode & 0x03 == 3 { 0x0C } else { 0x02 });
        }
        // Files held in memory are read-only: read/write opens are
        // downgraded as on a CD-ROM.
        if let Some((drive, d, path)) = self.locate_in_memory(filename) {
            let files = d.tree().ok_or(0x03u8)?;
            let data = match files.file(&path).and_then(|node| FileData::of(node, d.image())) {
                Some(FileData::Memory(data)) => OpenData::Memory(data, Rc::new(Cell::new(0))),
                Some(FileData::Image(image, extent)) => OpenData::Image(image, extent, Rc::new(Cell::new(0))),
                _ if files.is_dir(&path) => return Err(0x05),
                _ => return Err(Self::memory_missing(files, &path)),
            };
            match mode & 0x03 {
                0 | 2 => {}
                1 => return Err(0x05),
                _ => return Err(0x0C),
            }
            let handle = self.free_handle()?;
            let id = FileId::in_memory(drive, d, &path);
            let file = self.opened(data, drive, owner, id, filename, mode);
            self.insert(handle, file);
            return Ok(handle);
        }

        if let Some((drive, volume, parts)) = self.locate_fat(filename) {
            let writable = self.is_writable(drive);
            let access = mode & 0x03;
            match access {
                3 => return Err(0x0C),
                1 if !writable => return Err(0x05),
                _ => {}
            }
            let handle = self.free_handle()?;
            let entry = match self.fat_find(&volume, &parts) {
                Ok(entry) if entry.is_dir() => return Err(0x05),
                Ok(entry) => entry,
                Err(0x02) if create && writable => self.fat_create(&volume, &parts)?,
                Err(0x02) if create => return Err(0x05),
                Err(e) => return Err(e),
            };
            // Read/write opens on write-protected disks are downgraded, as
            // on CD-ROMs; read-only files can't be written.
            let write = access != 0 && writable;
            if write && entry.attr & fat::ATTR_READ_ONLY != 0 {
                return Err(0x05);
            }
            let at = entry.at.ok_or(0x05u8)?;
            let id = FileId::fat(drive, &volume, at);
            let data = OpenData::Fat { volume, at, pos: Rc::new(Cell::new(0)), write };
            let file = self.opened(data, drive, owner, id, filename, mode);
            self.insert(handle, file);
            return Ok(handle);
        }

        let (drive, walk) = self.locate_walk(filename).ok_or(0x03)?; // Path not found
        let (path, missing) = (walk.path, walk.missing);
        // A directory (or a bare "D:") isn't a file: access denied. A name
        // its folder's entries lack names nothing there (`locate_found`):
        // programs poll for files that aren't there, and a stat or an
        // open of a missing name costs the host more than the lookup.
        let existing = if missing { None } else { self.look_at(&path) };
        if existing.as_ref().is_some_and(|m| m.is_dir) {
            return Err(0x05);
        }
        // rust-dos's own files are there to read.
        let protected = (create || mode & 0x03 != 0) && crate::own_files::protects(&path);
        if create && protected {
            return Err(0x05);
        }
        let writable = self.is_writable(drive) && !protected;
        // The access the host's handle has.
        let (read, write) = match mode & 0x03 {
            0 => (true, false),
            1 => (false, true),
            _ => (true, writable),
        };

        let mut options = OpenOptions::new();
        match mode & 0x03 {
            0 => {
                options.read(true);
            }
            1 => {
                if !writable {
                    return Err(0x05);
                }
                options.write(true).create(create).truncate(false);
            }
            2 => {
                // Read/write opens on read-only media (CD-ROM) are quietly
                // downgraded to read-only, as MSCDEX does; lots of CD games
                // open their data files R/W without ever writing.
                if writable {
                    options.read(true).write(true).create(create);
                } else {
                    options.read(true);
                }
            }
            _ => return Err(0x0C),
        }

        let handle = self.free_handle()?;
        // A file the guest just wrote and closed opens through the handle
        // that wrote it, which costs the host nothing (`ClosedFiles`).
        let reused = existing
            .as_ref()
            .and_then(|meta| self.host_dirs.closed.take(&path, read, write, meta));
        if write && !(missing && !create) {
            let now = existing.as_ref().map(Size::of);
            self.host_dirs.before_change(&path, || now);
        }
        let opened = match reused {
            Some(file) => Ok(file),
            None if missing && !create => Err(std::io::ErrorKind::NotFound.into()),
            None => options.open(&path),
        };
        // Opening a file that is there already adds no name to its folder.
        if create && existing.is_none() {
            self.host_dirs.changed();
            self.host_dirs.touched(&path);
            self.host_aliases.touched(&path);
        }
        match opened {
            Ok(file) => {
                // A path each of whose names the walk found has the
                // host's names already (`host_file_id`), and so has a file
                // this call made in a folder the walk found: no second
                // walk. Others are asked of the host (`file_id`).
                let made = create && existing.is_none() && walk.dirs_matched;
                let id = if walk.matched || made {
                    FileId::Host(path.clone())
                } else {
                    self.file_id(filename)
                };
                let written = (writable && mode & 0x03 != 0).then_some(path);
                let host = HostFile::new(file);
                if create && existing.is_none() {
                    host.note_made();
                }
                let data = OpenData::Host(host, written);
                let file = self.opened(data, drive, owner, id, filename, mode);
                self.insert(handle, file);
                Ok(handle)
            }
            // Missing: file not found (02h) when its folder is there, path
            // not found (03h) when a folder on the way isn't.
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                Err(if path.parent().is_some_and(hostfs::is_dir) { 0x02 } else { 0x03 })
            }
            Err(e) if e.kind() == std::io::ErrorKind::NotADirectory => Err(0x03),
            // A name Windows refuses (a wildcard in it) is a file that
            // isn't there, as on other hosts.
            Err(e) if e.kind() == std::io::ErrorKind::InvalidFilename => Err(0x02),
            // A file that is there but can't be opened this way (read-only,
            // in use by another program) is access denied, as DOS has it.
            Err(_) => Err(0x05),
        }
    }

    /// Create the empty file `parts` on `volume`, for the call running
    /// now: a long-name call gives it the long name entries its name
    /// needs and finds its directory by long names
    /// (`FatVolume::create_long`); DOS's calls give it the 8.3 name they
    /// cut its name to.
    fn fat_create(&self, volume: &FatVolume, parts: &[String]) -> Result<fat::Entry, u8> {
        if !self.long_call {
            return volume.create(&refs(parts), 0);
        }
        let (leaf, dir) = parts.split_last().ok_or(0x05u8)?;
        volume.create_long(&refs(dir), leaf, 0)
    }

    /// Before a call that makes a file or folder unless one is there looks
    /// for it (CreateFile's dispositions that create, INT 21h AH=6Ch,
    /// CopyFile), and before the shell looks for a program to start: a
    /// name that a read of its folder less than `TRUST` ago lacked is
    /// looked for on the host again. So a file another program made since
    /// counts as there, and the call doesn't make it anew, and a program
    /// copied into the folder just before its name is typed starts.
    pub fn look_again(&self) {
        self.host_dirs.look_again();
    }

    /// INT 21h, AH=3Ch: Create File. Opens read/write, creating the file
    /// if missing. A file that was there is emptied as DOS does, but only
    /// when the program first reads, writes, seeks, resizes, stamps or
    /// closes the handle, or opens, deletes or renames the file by name:
    /// the old bytes stay on disk until then, so a crash between the
    /// create and the write that follows doesn't lose a save.
    pub fn create_file(&mut self, filename: &str, owner: u16) -> Result<u16, u8> {
        if self.device(filename).is_some() {
            return self.open_file(filename, 0x02, owner);
        }
        // Before anything is made on the way (`ends_in_separator`).
        if ends_in_separator(filename) {
            return Err(0x03);
        }
        let normalized = filename.replace('/', "\\");
        let (drive, _) = self.split_drive(&normalized).ok_or(0x03)?;
        self.check_writable(drive)?;
        self.host_dirs.look_again();
        // A system directory is there already; a system file is made a
        // file of the drive's (`open_or_create`).
        if self.is_system_dir(filename) {
            return Err(0x05);
        }
        self.make_system_dirs(filename);
        let sft = self.open_or_create(filename, 0x02, owner, true)?;
        if let Some(open) = self.open_files.get_mut(&sft) {
            open.empty_on_use = match &open.data {
                OpenData::Host(file, _) => file.len().is_ok_and(|len| len > 0),
                OpenData::Fat { volume, at, write: true, .. } => volume.reload(*at).is_ok_and(|e| e.size > 0),
                _ => false,
            };
        }
        Ok(sft)
    }

    /// Close the file `sft` that was just opened for a program that got no
    /// handle for it: a file a create call opened keeps its bytes, as DOS
    /// fails such a create before it touches the file.
    pub fn close_unused(&mut self, sft: u16) -> bool {
        if let Some(open) = self.open_files.get_mut(&sft) {
            open.empty_on_use = false;
        }
        self.close_file(sft)
    }

    /// Whether a use of the file `sft` would empty a file a create call
    /// left for its first use (`settle`).
    pub fn settles(&self, sft: u16) -> bool {
        self.open_files.get(&sft).is_some_and(|open| {
            self.open_files
                .values()
                .any(|f| f.empty_on_use && f.id == open.id)
        })
    }

    /// Empty the file `sft` names if a create call left that for its first
    /// use, through whichever handle: DOS emptied it for all of them.
    fn settle(&mut self, sft: u16) {
        if self.settles(sft) {
            let id = self.open_files[&sft].id.clone();
            self.settle_where(|_, f| f.id == id);
        }
    }

    /// Empty the file `sft` if a create call left that for its first use.
    fn settle_one(&mut self, sft: u16) {
        if let Some(open) = self.open_files.get_mut(&sft)
            && open.empty_on_use
        {
            open.empty_on_use = false;
            empty_created(open);
            // A search's listing has the file's size.
            if let OpenData::Host(_, Some(path)) = &open.data {
                self.host_dirs.touched(path);
            }
            self.mark_dirty(sft);
        }
    }

    /// Empty every file a create call left for its first use that
    /// `which` picks.
    pub(super) fn settle_where(&mut self, which: impl Fn(u16, &OpenFile) -> bool) {
        let pending: Vec<u16> =
            self.open_files.iter().filter(|&(&sft, f)| f.empty_on_use && which(sft, f)).map(|(&sft, _)| sft).collect();
        for sft in pending {
            self.settle_one(sft);
        }
    }

    /// Empty the file `filename` names if a create call left that for its
    /// first use: before it is opened again, deleted or renamed, which DOS
    /// does to the file the create already emptied.
    fn settle_named(&mut self, filename: &str) {
        if self.open_files.values().any(|f| f.empty_on_use) {
            let id = self.file_id(filename);
            self.settle_where(|_, f| f.id == id);
        }
    }

    /// INT 21h, AH=5Bh: create a file that must not exist yet.
    pub fn create_new_file(&mut self, filename: &str, owner: u16) -> Result<u16, u8> {
        // "C:\GAMES\" is no file that is there (`ends_in_separator`). No
        // device's name ends in a slash: its last name is empty.
        if ends_in_separator(filename) {
            return Err(0x03);
        }
        self.host_dirs.look_again();
        // A folder (a root among them) is no file to make, as to 3Ch:
        // access denied (05h), where a file there is file exists (50h).
        if self.device(filename).is_none() && self.is_directory(filename) {
            return Err(0x05);
        }
        if self.device(filename).is_none() && self.exists(filename) {
            return Err(0x50); // File exists
        }
        self.create_file(filename, owner)
    }

    /// INT 21h, AH=5Ah: create a file with a unique name in `directory`
    /// (which ends in a backslash). Returns the handle and the name.
    pub fn create_temp_file(&mut self, directory: &str, owner: u16) -> Result<(u16, String), u8> {
        let stamp = crate::hosttime::now().timestamp_subsec_nanos();
        for i in 0..1000u32 {
            let name = format!("{}{:08X}", directory, stamp.wrapping_add(i) & 0x0FFF_FFFF);
            if let Ok(handle) = self.create_new_file(&name, owner) {
                return Ok((handle, name));
            }
        }
        Err(0x05)
    }

    /// Write a whole file at once, as COPY does: `data` at `dos_path`,
    /// replacing a file that is there, dated `stamp` (the packed DOS time
    /// and date) or now.
    pub fn write_whole_file(&mut self, dos_path: &str, data: &[u8], stamp: Option<(u16, u16)>) -> Result<(), u8> {
        self.write_whole(dos_path, data, stamp, false)
    }

    /// `write_whole_file` for a file whose old contents mustn't be lost to
    /// a kill in the middle, as the registry's: the new one is written
    /// beside it and takes its name (`hostfs::replace`). A file that is
    /// open is written in place, so its handles see the change, and so is
    /// one in a disk image.
    pub fn replace_whole_file(&mut self, dos_path: &str, data: &[u8]) -> Result<(), u8> {
        self.write_whole(dos_path, data, None, true)
    }

    fn write_whole(
        &mut self,
        dos_path: &str,
        data: &[u8],
        stamp: Option<(u16, u16)>,
        replace: bool,
    ) -> Result<(), u8> {
        // As to a create: COMMAND's `ECHO X > C:\NEW\` makes nothing.
        if ends_in_separator(dos_path) {
            return Err(0x03);
        }
        self.host_dirs.look_again();
        // Before the file is replaced: a FAT image's entry may move.
        self.settle_named(dos_path);
        // A system file written becomes a file of the drive's, which
        // shadows the shown one; a system directory is no file.
        if self.is_system_dir(dos_path) {
            return Err(0x05);
        }
        self.make_system_dirs(dos_path);
        if let Some((drive, volume, parts)) = self.locate_fat(dos_path) {
            self.check_writable(drive)?;
            // The volume would make the folders on the way too.
            let folder = parts.split_last().map_or(&[][..], |(_, folder)| folder);
            if !folder.is_empty() && !self.fat_find(&volume, folder).is_ok_and(|e| e.is_dir()) {
                return Err(0x03);
            }
            let (time, date) = stamp.unwrap_or_else(fat::dos_now);
            return if self.long_call {
                volume.put_file_long(&refs(&parts), data, time, date)
            } else {
                volume.put_file(&refs(&parts), data, time, date)
            };
        }
        if self.locate_in_memory(dos_path).is_some() {
            return Err(0x05);
        }
        let (drive, path) = self.locate(dos_path).ok_or(0x03)?;
        self.check_writable(drive)?;
        if hostfs::is_dir(&path) {
            return Err(0x05);
        }
        if !path.parent().is_some_and(hostfs::is_dir) {
            return Err(0x03);
        }
        // A read-only file isn't replaced, even where the host would let
        // us (root on Unix writes files without write permission).
        let existing = hostfs::metadata(&path).ok();
        if existing.as_ref().is_some_and(|m| m.readonly) || crate::own_files::protects(&path) {
            return Err(0x05);
        }
        self.host_dirs.closed.drop_under(&path);
        // Without a time given, the file is dated by the machine's clock,
        // as on a disk image, where the host would date it by its own
        // (#3206). A file that wasn't there was made then too.
        let now: std::time::SystemTime = crate::hosttime::now().into();
        let when = stamp.map_or(Some(now), |(time, date)| dos_to_system_time(time, date));
        let was = existing.as_ref().map(Size::of);
        self.host_dirs.before_change(&path, || was);
        let replace = replace && {
            let id = self.file_id(dos_path);
            !self.open_files.values().any(|open| open.id == id)
        };
        // A file that replaces another keeps when that was made.
        let made = match existing {
            None => Some(now),
            Some(_) if replace => {
                hostfs::File::open(&path).ok().and_then(|file| file.stamp(Stamp::Created))
            }
            Some(_) => None,
        };
        let mut fill = |mut file: &hostfs::File| {
            file.write_all(data)?;
            file.flush()?;
            if let Some(made) = made {
                let _ = file.set_stamp(Stamp::Created, made);
            }
            if let Some(when) = when {
                let _ = file.set_modified(when);
            }
            Ok(())
        };
        let replaced = if replace { hostfs::replace(&path, &mut fill) } else { None };
        let written =
            replaced.unwrap_or_else(|| hostfs::File::create(&path).and_then(|file| fill(&file)));
        self.host_dirs.changed();
        self.host_dirs.touched(&path);
        self.host_aliases.touched(&path);
        written.map_err(|_| 0x05)?;
        Ok(())
    }

    /// Add `data` to the end of the file `dos_path`, which is there, in
    /// place of a ^Z (1Ah) it ends with, as COMMAND's >> does. What the
    /// file has is never written again, so an error leaves it.
    pub fn append_to_file(&mut self, dos_path: &str, data: &[u8]) -> Result<(), u8> {
        if data.is_empty() {
            return Ok(());
        }
        let file = self.open_file(dos_path, 2, 0)?;
        let added = self.append_to(file, data);
        self.close_file(file);
        added
    }

    fn append_to(&mut self, file: u16, data: &[u8]) -> Result<(), u8> {
        let seek = |disk: &mut Self, offset| {
            disk.seek_file(file, offset, 2).map_err(|e| e as u8)
        };
        if seek(self, 0)? > 0 {
            seek(self, -1)?;
            if self.read_file(file, 1).map_err(|e| e as u8)? == [0x1A] {
                seek(self, -1)?;
            }
        }
        for part in data.chunks(0x8000) {
            // Fewer bytes than asked for: the disk is full.
            if usize::from(self.write_file(file, part)?) < part.len() {
                return Err(0x05);
            }
        }
        // A libretro frontend keeps its files as C streams, which can take
        // the text and fail to write it only now.
        match self.open_files.get_mut(&file).map(|open| &mut open.data) {
            Some(OpenData::Host(host, _)) => host.flush().map_err(|_| 0x05),
            _ => Ok(()),
        }
    }

    /// INT 21h, AH=41h: delete a file.
    pub fn delete_file(&mut self, filename: &str) -> Result<(), u8> {
        // "C:\GAME.EXE\" names no file (`ends_in_separator`), and a root
        // is access denied (05h), where another folder is not found.
        if ends_in_separator(filename) {
            return Err(0x03);
        }
        if self.is_root(filename) {
            return Err(0x05);
        }
        // A disk image's entry must not be emptied after it is freed.
        self.settle_named(filename);
        // The built-in Windows's own files can't go: deleting one changes
        // nothing, so a setup that deletes it before it puts its own copy
        // there goes on (Windows' own files are writable).
        if self.system_file(filename).is_some() {
            return Ok(());
        }
        // A system directory the drive hasn't, or a file in it, is not
        // found (02h), as a directory or a missing file is on the host.
        if self.is_system_dir(filename) || self.in_system_dir(filename) {
            return Err(0x02);
        }
        if let Some((drive, volume, parts)) = self.locate_fat(filename) {
            let entry = self.fat_find(&volume, &parts)?;
            if entry.is_dir() {
                return Err(0x02);
            }
            self.check_writable(drive)?;
            if entry.attr & fat::ATTR_READ_ONLY != 0 {
                return Err(0x05);
            }
            return volume.remove(&refs(&self.fat_dos_path(&volume, &parts)?));
        }
        let (drive, path, missing) = self.locate_found(filename).ok_or(0x03)?;
        if !missing && hostfs::is_dir(&path) {
            return Err(0x02);
        }
        if missing || !hostfs::is_file(&path) {
            return Err(self.missing_error(filename));
        }
        self.check_writable(drive)?;
        if crate::own_files::protects(&path) {
            return Err(0x05);
        }
        self.host_dirs.closed.drop_under(&path);
        self.host_dirs.before_change(&path, || Size::at(&path));
        let removed = hostfs::remove_file(&path);
        self.host_dirs.changed();
        self.host_dirs.touched(&path);
        if removed.is_ok() {
            self.host_dirs.removed(&path);
        }
        self.host_aliases.touched(&path);
        removed.map_err(|_| 0x05)
    }

    /// INT 21h, AH=56h: rename or move a file within a drive.
    pub fn rename_file(&mut self, from: &str, to: &str) -> Result<(), u8> {
        // Neither name may end in a slash (`ends_in_separator`), and a
        // root is no name to take (05h).
        if ends_in_separator(from) || ends_in_separator(to) {
            return Err(0x03);
        }
        if self.is_root(to) {
            return Err(0x05);
        }
        // A disk image's entry may move: empty the file while it is where
        // the handle has it.
        self.settle_named(from);
        // A system directory has system files: it doesn't move, and
        // nothing takes its name.
        if self.is_system_dir(from) || self.is_system_dir(to) {
            return Err(0x05);
        }
        // A system file to rename stays, as it can't be deleted
        // (`delete_file`): the new name gets a copy of it.
        if let Some(data) = self.system_file(from) {
            if self.exists(to) && self.system_file(to).is_none() {
                return Err(0x05);
            }
            return self.write_whole_file(to, &data, None);
        }
        // A file in a system directory the drive hasn't is not found
        // (02h), on a disk image as on the host.
        if self.in_system_dir(from) {
            return Err(0x02);
        }
        // A file renamed to a system file's name shadows it: the system
        // file is gone as far as the program can tell (`delete_file`).
        self.make_system_dirs(to);
        if let Some((drive, volume, from_parts)) = self.locate_fat(from) {
            if from_parts.is_empty() {
                return Err(0x05);
            }
            let found = self.fat_find(&volume, &from_parts)?;
            self.check_writable(drive)?;
            let normalized = to.replace('/', "\\");
            let (to_drive, rest) = self.split_drive(&normalized).ok_or(0x03)?;
            if to_drive != drive {
                return Err(0x11); // Not same device
            }
            let to_parts = self.logical_components(self.drive(drive).ok_or(0x03u8)?, rest);
            let to_parts = refs(&to_parts);
            let (leaf, to_dir) = to_parts.split_last().ok_or(0x03u8)?;
            // A long-name call (MoveFileA, msvcrt's rename) names the entry
            // as VFAT does on Windows 9x: a long name gets its long name
            // entries, and the name may be the entry's own in another
            // case. DOS's rename keeps to 8.3 names and drops a long one.
            let moved_to = if self.long_call {
                volume.rename_long(&refs(&from_parts), to_dir, leaf)?.at
            } else {
                volume.rename(&refs(&from_parts), &to_parts)?;
                volume.find(&to_parts).ok().and_then(|e| e.at)
            };
            // The entry may have moved to other slots: the handles open on
            // it (which mmioRename doesn't refuse) follow it, or their
            // writes would land in the slots it left, which may now hold
            // its long name entries.
            if let (Some(old), Some(new)) = (found.at, moved_to)
                && old != new
            {
                for open in self.open_files.values_mut() {
                    if let OpenData::Fat { volume: v, at, .. } = &mut open.data
                        && Rc::ptr_eq(v, &volume)
                        && *at == old
                    {
                        *at = new;
                    }
                }
                // So do their ids, which name the entry by its slot.
                let old = FileId::fat(drive, &volume, old);
                let new = FileId::fat(drive, &volume, new);
                self.moved_files(|id| (*id == old).then(|| new.clone()));
            }
            return Ok(());
        }
        let (drive, source) = self.locate(from).ok_or(0x03)?;
        if !hostfs::exists(&source) {
            return Err(self.missing_error(from));
        }
        let source_id = self.file_id(from);
        self.check_writable(drive)?;
        let normalized = to.replace('/', "\\");
        let (to_drive, rest) = self.split_drive(&normalized).ok_or(0x03)?;
        if to_drive != drive {
            return Err(0x11); // Not same device
        }
        let (parent_dos, leaf) = match rest.rsplit_once('\\') {
            Some(("", l)) => ("\\", l),
            Some((p, l)) => (p, l),
            None => (".", rest),
        };
        // Renamed to "NEW.", the file is NEW, as opens name it.
        let leaf = self.dos_component(leaf);
        let leaf = &*leaf;
        let parent = self.resolve_on(to_drive, parent_dos).ok_or(0x03)?;
        if leaf.is_empty() || !hostfs::is_dir(&parent) {
            return Err(0x03);
        }
        // Destination exists, or is a name the host keeps for its own
        // files (`host_private`). A long-name call may give a name another
        // case, or the entry's alias, as MoveFileA does on Windows 9x: the
        // destination is then the source itself (`itself`). DOS's rename
        // finds the source there as it finds any other file, and fails,
        // as it does on a disk image. It cuts the name to 8.3, and a file
        // of that name is the destination too (`cut_name_taken`).
        self.host_dirs.look_again();
        let existing = self.find_existing_child(&parent, leaf);
        let recased = self.long_call && existing.as_ref().is_some_and(|e| parent.join(e) == source);
        let itself = recased || self.file_id(to) == source_id;
        if super::host_private(leaf)
            || (existing.is_some() && !recased)
            || (itself && !self.long_call)
            || self.cut_name_taken(&parent, leaf)
        {
            return Err(0x05);
        }
        let target = parent.join(self.entry_name(leaf));
        if [&source, &target].iter().any(|path| crate::own_files::protects_name(path)) {
            return Err(0x05);
        }
        self.host_dirs.closed.drop_under(&source);
        self.host_dirs.closed.drop_under(&target);
        // A name no entry has may still be one the host knows: a Windows
        // host's own short name of an entry. For another entry that is
        // taken (05h), as the rename would replace that entry, and so it
        // is for DOS's rename. For the file itself, renamed to its alias
        // by a long-name call, the host would take the name for the file
        // and leave it as it is: it goes by way of a name of rust-dos's
        // own. A file left by that name, by a run that stopped between
        // the two renames, is one of the program's, and isn't replaced.
        let host_short = !same_name(&source, &target) && hostfs::exists(&target);
        if host_short && !(self.long_call && same_file(&source, &target)) {
            return Err(0x05);
        }
        let aside = parent.join(RENAMING_TO_ALIAS);
        if host_short && hostfs::exists(&aside) {
            return Err(0x05);
        }
        self.host_dirs.before_change(&source, || Size::at(&source));
        let renamed = if host_short {
            hostfs::rename(&source, &aside).and_then(|()| {
                hostfs::rename(&aside, &target).inspect_err(|_| {
                    let _ = hostfs::rename(&aside, &source);
                })
            })
        } else {
            hostfs::rename(&source, &target)
        };
        self.host_dirs.changed();
        if renamed.is_ok() {
            crate::own_files::forget_folders();
            let from_leaf = from.rsplit(['\\', '/', ':']).next().unwrap_or(from);
            let from_leaf = self.dos_component(from_leaf);
            self.host_dirs.renamed(&source, &target, &from_leaf, leaf);
            // The files open there, or in the directory renamed, are
            // there under the new name now.
            if let (FileId::Host(old), FileId::Host(new)) = (source_id, self.file_id(to)) {
                self.moved_files(Self::host_files_moved(&old, &new));
            }
            self.written_files_moved(&source, &target);
            // A folder's entries keep their aliases wherever it goes.
            self.host_aliases.moved(&source, &target);
            self.host_aliases.touched(&source);
            self.host_aliases.touched(&target);
        } else {
            self.host_dirs.touched(&source);
            self.host_dirs.touched(&target);
        }
        renamed.map_err(|_| 0x05)
    }

    /// INT 21h, AX=5700h: the DOS time and date of a file's last change.
    pub fn file_time(&self, handle: u16) -> Result<(u16, u16), u8> {
        let open = self.open_files.get(&handle).ok_or(0x06)?;
        let modified = match &open.data {
            OpenData::Host(f, _) => f.modified(),
            OpenData::Memory(..) => {
                // A fetched file has its own date; the others, made in
                // memory, the drive's.
                return Ok(match &open.id {
                    FileId::Named(name) | FileId::Disc(_, name) => match self.virtual_file(name) {
                        Some(Node::Fetched(file)) => (file.time, file.date),
                        _ => (MEMORY_TIME, MEMORY_DATE),
                    },
                    _ => (MEMORY_TIME, MEMORY_DATE),
                });
            }
            OpenData::Image(_, extent, _) => return Ok((extent.time, extent.date)),
            OpenData::Fat { volume, at, .. } => {
                let entry = volume.reload(*at)?;
                return Ok((entry.time, entry.date));
            }
            OpenData::Device(_) => None,
        };
        let (time, date, _) = dos_time(modified);
        Ok((time, date))
    }

    /// The host files that the guest changed through a handle still open
    /// (`HostFile::written`), each with the time of its last change by
    /// the machine's clock: a search lists such a file with the time its
    /// handle gives, where the host has the time by its own clock until
    /// the file is closed.
    pub(super) fn written_times(&self) -> Vec<(PathBuf, std::time::SystemTime)> {
        self.open_files
            .values()
            .filter_map(|open| match &open.data {
                OpenData::Host(file, Some(at)) => Some((at.clone(), file.written_time()?)),
                _ => None,
            })
            .collect()
    }

    /// INT 21h AX=5704h and 5706h: when an open file was last opened, or
    /// made, as DOS time, DOS date and hundredths of a second (0 to 199,
    /// in units of 10 ms). A file on a disk image keeps them in its
    /// directory entry, which has only the date of the last opening, and
    /// a host file as the host's times. A file with none of its own, in
    /// memory, in an image's extent, a device, or a host file whose host
    /// or backend keeps no such time, gives its last change, so that it
    /// isn't made after it was last changed.
    pub fn file_stamp(&self, handle: u16, which: Stamp) -> Result<(u16, u16, u8), u8> {
        let open = self.open_files.get(&handle).ok_or(0x06)?;
        let at = match &open.data {
            OpenData::Host(f, _) => f.stamp(which).or_else(|| f.modified()),
            OpenData::Fat { volume, at, .. } => {
                let s = volume.stamps(*at)?;
                let word = |i: usize| u16::from_le_bytes([s[i], s[i + 1]]);
                return Ok(match which {
                    Stamp::Accessed => (0, word(5), 0),
                    Stamp::Created => (word(1), word(3), s[0]),
                });
            }
            _ => {
                let (time, date) = self.file_time(handle)?;
                return Ok((time, date, 0));
            }
        };
        let (time, date, hundredths) = dos_time(at);
        Ok(match which {
            Stamp::Accessed => (0, date, 0),
            Stamp::Created => (time, date, hundredths),
        })
    }

    /// INT 21h AX=5705h and 5707h: set when an open file was last opened
    /// (the date only), or made. As with `set_file_time`, a file on a disk
    /// image keeps them in its directory entry, and a host file opened for
    /// writing as the host's times, where the host lets them be set.
    pub fn set_file_stamp(
        &mut self,
        handle: u16,
        which: Stamp,
        (time, date, hundredths): (u16, u16, u8),
    ) -> Result<(), u8> {
        self.settle(handle);
        match &self.open_files.get(&handle).ok_or(0x06u8)?.data {
            OpenData::Fat { volume, at, .. } => volume.set_stamps(*at, |s| match which {
                Stamp::Accessed => s[5..7].copy_from_slice(&date.to_le_bytes()),
                Stamp::Created => {
                    s[0] = hundredths;
                    s[1..3].copy_from_slice(&time.to_le_bytes());
                    s[3..5].copy_from_slice(&date.to_le_bytes());
                }
            }),
            OpenData::Host(f, Some(_)) => {
                let time = if which == Stamp::Accessed { 0 } else { time };
                if let Some(mut t) = dos_to_system_time(time, date) {
                    if which == Stamp::Created {
                        t += std::time::Duration::from_millis(u64::from(hundredths) * 10);
                    }
                    // A host that refuses keeps the file's own time.
                    let _ = f.set_stamp(which, t);
                }
                Ok(())
            }
            _ => Ok(()),
        }
    }

    /// INT 21h AX=5701h: set the time and date of an open file. A file
    /// on a disk image keeps them in its directory entry, and a host file
    /// opened for writing as its modification time, which installers set
    /// to the date in their archives. A host file opened only for reading
    /// keeps its own: the host doesn't let it be changed through it.
    pub fn set_file_time(&mut self, handle: u16, time: u16, date: u16) -> Result<(), u8> {
        // Emptying a disk-image file at its first use stamps it with the
        // current time, which would replace the one set here.
        self.settle(handle);
        match &self.open_files.get(&handle).ok_or(0x06u8)?.data {
            OpenData::Fat { volume, at, .. } => volume.set_time(*at, time, date),
            OpenData::Host(f, Some(path)) => {
                if let Some(t) = dos_to_system_time(time, date) {
                    // A search's listing has the file's time.
                    self.host_dirs.touched(path);
                    // A host that refuses keeps the file's own time, as
                    // before.
                    let _ = f.set_modified(t);
                }
                Ok(())
            }
            _ => Ok(()),
        }
    }

    /// True if the file table entry `sft` is an open file.
    pub fn is_open(&self, sft: u16) -> bool {
        self.open_files.contains_key(&sft)
    }

    /// One more handle (or FCB) refers to the open file `sft`.
    pub fn add_ref(&mut self, sft: u16) -> bool {
        let Some(open) = self.open_files.get_mut(&sft) else { return false };
        open.refs = open.refs.saturating_add(1);
        self.mark_dirty(sft);
        true
    }

    /// How many files that programs have open on `drive` close when the
    /// drive is mounted again (`close_drive_files`).
    pub fn files_open_on(&self, drive: u8) -> usize {
        self.open_files
            .iter()
            .filter(|&(&sft, open)| Self::goes_with_drive(sft, open, drive))
            .count()
    }

    /// A handle (or FCB) that referred to the open file `sft` is closed
    /// (INT 21h AH=3Eh): the file closes with the last of them, but the
    /// standard devices stay. False if it isn't open.
    pub fn close_file(&mut self, sft: u16) -> bool {
        self.settle(sft);
        let Some(open) = self.open_files.get_mut(&sft) else { return false };
        open.refs = open.refs.saturating_sub(1);
        if open.refs == 0 && sft >= FIRST_FILE {
            self.forget_locks(sft);
            // The host may set a written file's time when it is closed.
            // Its handle stays open a moment for an open that follows
            // (`ClosedFiles`).
            if let Some(OpenFile { data: OpenData::Host(file, Some(path)), mode, .. }) =
                self.open_files.remove(&sft)
            {
                self.host_dirs.touched(&path);
                if file.wrote.get() {
                    file.stamp_written();
                    self.host_dirs.closed.keep(path, file.file, mode & 0x03 != 1);
                }
            }
        }
        self.mark_dirty(sft);
        true
    }

    /// Close the host handles kept of files the guest closed a while ago
    /// (`ClosedFiles`). The frame loop calls this, so that a guest that
    /// goes quiet after writing a file doesn't leave it open on the host.
    pub fn close_idle_files(&self) {
        self.host_dirs.closed.expire();
    }

    /// Whether a process started now gets a handle for the open file
    /// `sft`: unless it was opened with the no-inherit bit (80h).
    pub fn inheritable(&self, sft: u16) -> bool {
        self.open_files.get(&sft).is_some_and(|f| f.mode & 0x80 == 0 && !f.fcb)
    }

    /// The access mode the open file `sft` was opened with (INT 21h
    /// AH=3Dh's AL).
    pub fn open_mode(&self, sft: u16) -> Option<u8> {
        self.open_files.get(&sft).map(|f| f.mode)
    }

    /// The open file `sft` is an FCB's.
    pub fn set_fcb(&mut self, sft: u16) {
        if let Some(open) = self.open_files.get_mut(&sft) {
            open.fcb = true;
            self.mark_dirty(sft);
        }
    }

    /// Close the files a terminating process opened for FCBs, which no
    /// handle refers to.
    pub fn close_fcb_files(&mut self, owner: u16) {
        let gone: Vec<u16> =
            self.open_files.iter().filter(|(_, f)| f.fcb && f.owner == owner).map(|(&sft, _)| sft).collect();
        for sft in gone {
            if let Some(open) = self.open_files.remove(&sft) {
                open.stamp_written();
            }
            self.forget_locks(sft);
            self.mark_dirty(sft);
        }
    }

    /// Close every open file, for when the shell is reloaded. A file a
    /// create call left for its first use keeps its bytes: the program
    /// was aborted or the machine reset before it wrote its save. The
    /// host handles kept of closed files go too (`ClosedFiles`): a system
    /// booted next writes its disks without the guest's file calls, which
    /// would otherwise close them.
    pub fn close_all_files(&mut self) {
        for open in self.open_files.values() {
            open.stamp_written();
        }
        self.open_files.clear();
        self.host_dirs.closed.clear();
        self.locks.clear();
        self.open_standard_devices();
    }

    // INT 21h, AH=3Fh: Read from File. The host's time in it counts as
    // blocked (`hostio`).
    pub fn read_file(&mut self, handle: u16, count: usize) -> Result<Vec<u8>, u16> {
        crate::hostio::timed(|| self.read_file_untimed(handle, count))
    }

    fn read_file_untimed(&mut self, handle: u16, count: usize) -> Result<Vec<u8>, u16> {
        self.settle(handle);
        self.mark_moved(handle);
        if let Some(open) = self.open_files.get_mut(&handle) {
            let file = match &mut open.data {
                OpenData::Host(file, _) => file,
                OpenData::Memory(data, pos) => {
                    let start = (pos.get() as usize).min(data.len());
                    let end = start.saturating_add(count).min(data.len());
                    pos.set(pos.get() + (end - start) as u64);
                    return Ok(data[start..end].to_vec());
                }
                OpenData::Image(image, extent, pos) => {
                    let mut buffer = vec![0u8; count];
                    // A sector a drive can't read is a data (CRC) error,
                    // device error 4 plus 19, as MSCDEX reports it; any
                    // other failure is a read fault.
                    let n = image
                        .read_extent(extent, pos.get(), &mut buffer)
                        .map_err(|e| {
                            if crate::cdrom::image::is_unreadable(&e) {
                                0x17u16
                            } else {
                                0x1E
                            }
                        })?;
                    buffer.truncate(n);
                    pos.set(pos.get() + n as u64);
                    return Ok(buffer);
                }
                OpenData::Fat { volume, at, pos, .. } => {
                    let entry = volume.reload(*at)?;
                    let mut buffer = vec![0u8; count];
                    let n = volume.read(&entry, pos.get(), &mut buffer)?;
                    buffer.truncate(n);
                    pos.set(pos.get() + n as u64);
                    return Ok(buffer);
                }
                OpenData::Device(_) => return Ok(Vec::new()),
            };
            let mut buffer = vec![0u8; count];
            match file.read(&mut buffer) {
                Ok(bytes_read) => {
                    buffer.truncate(bytes_read);
                    Ok(buffer)
                }
                Err(_) => Err(0x05),
            }
        } else {
            Err(0x06)
        }
    }

    // INT 21h, AH=40h: Write to File
    pub fn write_file(&mut self, handle: u16, data: &[u8]) -> Result<u16, u8> {
        self.settle(handle);
        self.mark_dirty(handle);
        if let Some(open) = self.open_files.get_mut(&handle) {
            let file = match &mut open.data {
                OpenData::Host(file, path) => {
                    // A search's listing has the file's size and date.
                    if let Some(path) = path {
                        self.host_dirs.touched(path);
                    }
                    file
                }
                OpenData::Memory(..) | OpenData::Image(..) => return Err(0x05),
                OpenData::Fat { write: false, .. } => return Err(0x05),
                OpenData::Fat { volume, at, pos, .. } => {
                    let n = volume.write(*at, pos.get(), data)?;
                    pos.set(pos.get() + n as u64);
                    return Ok(n as u16);
                }
                OpenData::Device(_) => return Ok(data.len() as u16),
            };
            match file.write(data) {
                Ok(bytes_written) => Ok(bytes_written as u16),
                Err(_) => Err(0x05),
            }
        } else {
            Err(0x06)
        }
    }

    /// Seek in a file of `len` bytes that isn't a host file: past the end
    /// is fine, before the start is not.
    fn seek_in(len: u64, pos: &Cell<u64>, offset: i64, origin: u8) -> Result<u64, u16> {
        let base = match origin {
            0 => 0,
            1 => pos.get() as i64,
            2 => len as i64,
            _ => return Err(0x01),
        };
        let at = base.checked_add(offset).filter(|&at| at >= 0).ok_or(0x19u16)? as u64;
        pos.set(at);
        Ok(at)
    }

    // INT 21h, AH=42h: Seek
    pub fn seek_file(&mut self, handle: u16, offset: i64, origin: u8) -> Result<u64, u16> {
        self.settle(handle);
        self.mark_moved(handle);
        if let Some(open) = self.open_files.get_mut(&handle) {
            let file = match &mut open.data {
                OpenData::Host(file, _) => file,
                OpenData::Memory(data, pos) => return Self::seek_in(data.len() as u64, pos, offset, origin),
                OpenData::Image(_, extent, pos) => return Self::seek_in(extent.size as u64, pos, offset, origin),
                OpenData::Fat { volume, at, pos, .. } => {
                    let size = volume.reload(*at)?.size;
                    return Self::seek_in(size as u64, pos, offset, origin);
                }
                OpenData::Device(_) => return Ok(0),
            };
            let seek_from = match origin {
                0 => SeekFrom::Start(offset as u64),
                1 => SeekFrom::Current(offset),
                2 => SeekFrom::End(offset),
                _ => return Err(0x01),
            };
            match file.seek(seek_from) {
                Ok(new_pos) => Ok(new_pos),
                Err(_) => Err(0x19),
            }
        } else {
            Err(0x06)
        }
    }

    /// Make an open file `size` bytes long, cutting it or adding zeros
    /// (INT 21h AH=28h with no records, AH=40h with none to write). Host
    /// files and files on disk images opened for writing can be cut; the
    /// others grow with zeros written at their end, and get 27h when the
    /// disk fills up first. Files that can't be written get 05h. The
    /// handle's position stays where it was.
    pub fn set_file_size(&mut self, handle: u16, size: u64) -> Result<(), u8> {
        self.settle(handle);
        let open = self.open_files.get(&handle).ok_or(0x06u8)?;
        match &open.data {
            OpenData::Host(file, path) => {
                if let Some(path) = path {
                    self.host_dirs.touched(path);
                }
                let result = file.set_len(size).map_err(|_| 0x05);
                self.mark_dirty(handle);
                return result;
            }
            OpenData::Memory(..) | OpenData::Image(..) | OpenData::Fat { write: false, .. } => return Err(0x05),
            OpenData::Fat { volume, at, .. } if size < volume.reload(*at)?.size as u64 => {
                let result = volume.truncate(*at, size);
                self.mark_dirty(handle);
                return result;
            }
            OpenData::Fat { .. } | OpenData::Device(_) => {}
        }
        let was = self.position(handle).unwrap_or(0);
        let mut end = self.seek_file(handle, 0, 2).map_err(|_| 0x05u8)?;
        // A piece at a time, so a position far past the end doesn't take a
        // buffer that big. A full disk stops it short with 27h.
        let zeros = vec![0u8; size.saturating_sub(end).min(0x8000) as usize];
        let mut result = if end > size { Err(0x05) } else { Ok(()) };
        while result.is_ok() && end < size {
            let n = (size - end).min(zeros.len() as u64) as usize;
            result = match self.write_file(handle, &zeros[..n]) {
                Ok(written) if written as usize == n => Ok(()),
                Ok(_) => Err(0x27),
                Err(code) => Err(code),
            };
            end += n as u64;
        }
        let _ = self.seek_file(handle, was as i64, 0);
        result
    }
}

/// A host time (or now, for none) as DOS time, DOS date and hundredths
/// of a second past the 2-second step of the time (0 to 199).
fn dos_time(at: Option<std::time::SystemTime>) -> (u16, u16, u8) {
    let t: DateTime<Local> = at.map_or_else(crate::hosttime::now, DateTime::from);
    let time = (t.hour() << 11 | t.minute() << 5 | (t.second() / 2)) as u16;
    let year = (t.year().max(1980) - 1980) as u32;
    let date = (year << 9 | t.month() << 5 | t.day()) as u16;
    let hundredths = (t.second() % 2 * 100 + t.timestamp_subsec_millis() / 10) as u8;
    (time, date, hundredths)
}

/// The host's time a DOS time and date give as the host's local time,
/// which `file_time` reads back the same, whatever the host's time zone.
/// None for one that isn't a time (a month 0, a 30th of February). A
/// time the host's clocks skip as daylight saving time starts is taken
/// as the hour after it, as `hosttime::now` does, and the earlier of
/// the two a time the clocks go through twice can be.
fn dos_to_system_time(time: u16, date: u16) -> Option<std::time::SystemTime> {
    use chrono::{NaiveDate, TimeDelta, TimeZone};
    let year = 1980 + i32::from(date >> 9);
    let (month, day) = (u32::from(date >> 5 & 15), u32::from(date & 31));
    let (hour, minute) = (u32::from(time >> 11), u32::from(time >> 5 & 63));
    let second = u32::from(time & 31) * 2;
    let at = NaiveDate::from_ymd_opt(year, month, day)?.and_hms_opt(hour, minute, second)?;
    let t = Local.from_local_datetime(&at).earliest().or_else(|| {
        Local
            .from_local_datetime(&(at + TimeDelta::hours(1)))
            .earliest()
    })?;
    Some(t.into())
}

/// The name a file renamed to its alias has on the host between the two
/// renames that give it the alias (`DiskController::rename_file`). It
/// starts with ".rust-dos", so programs never see it (`host_private`).
const RENAMING_TO_ALIAS: &str = ".rust-dos-renaming-to-alias";

/// Whether `a` and `b` name one file on the host, by its long name and its
/// short name on a Windows host.
fn same_file(a: &Path, b: &Path) -> bool {
    match (hostfs::canonicalize(a), hostfs::canonicalize(b)) {
        (Ok(a), Ok(b)) => a == b,
        _ => false,
    }
}

/// Whether the last components of `a` and `b` are one name in any case.
fn same_name(a: &Path, b: &Path) -> bool {
    let name = |p: &Path| p.file_name().map(|n| n.to_string_lossy().to_lowercase());
    name(a) == name(b)
}
