//! Resolving DOS paths to host paths, and the current directories.

use super::*;

/// The entries of a host folder, as (host name, DOS name).
type HostEntries = Rc<[(String, String)]>;

/// A DOS path on a host drive, as `DiskController::walk_host` finds it.
#[derive(Clone)]
pub(super) struct HostWalk {
    /// The host path: each component the entry's long name, or the name
    /// to create it under where it matches none.
    pub path: PathBuf,
    /// The DOS path from the root in short names.
    pub dos: String,
    /// A component isn't among its folder's entries, so the path names
    /// nothing on the host.
    pub missing: bool,
    /// Each component matched an entry of its folder, so `path` has the
    /// names the host has.
    pub matched: bool,
    /// Each component but the last matched one: the folder `path` is in
    /// has the names the host has.
    pub dirs_matched: bool,
}

impl DiskController {
    // ========================================================================
    // PATH RESOLUTION
    // ========================================================================

    /// Split a DOS path into (drive, remainder), defaulting to the current
    /// drive. Returns None for a malformed drive specifier such as "@:".
    pub(super) fn split_drive<'a>(&self, path: &'a str) -> Option<(u8, &'a str)> {
        match parse_drive_prefix(path) {
            (Some(d), rest) => Some((d, rest)),
            (None, rest) => {
                if rest.as_bytes().get(1) == Some(&b':') {
                    None
                } else {
                    Some((self.current_drive, rest))
                }
            }
        }
    }

    /// Logical path components of `rest` on `drive`, applying the drive's
    /// current directory for relative paths and folding "." / "..". Each
    /// component is the name DOS packs it into (`dos_component`). INT 21h's
    /// long name calls fold "..." and longer ones too (`folds_dots`), two
    /// folders up and more (fixtures/probe-lfn-paths).
    pub(super) fn logical_components<'a>(
        &self,
        drive: &'a Drive,
        rest: &'a str,
    ) -> Vec<Cow<'a, str>> {
        let mut components: Vec<Cow<'a, str>> = Vec::new();
        if !rest.starts_with('\\') {
            let current = drive.current_dir.split('\\').filter(|p| !p.is_empty());
            components.extend(current.map(Cow::Borrowed));
        }
        for part in rest.split('\\') {
            let part = self.dos_component(part);
            match &*part {
                "" | "." => {}
                ".." => {
                    components.pop();
                }
                dots if self.folds_dots && dots.bytes().all(|b| b == b'.') => {
                    components.truncate(components.len().saturating_sub(dots.len() - 1));
                }
                _ => components.push(part),
            }
        }
        components
    }

    /// The name a path component `part` stands for, as DOS packs it into
    /// 8 and 3 characters. Trailing spaces are padding, and go: Comanche
    /// opens "LH66.RLE    ". So does a dot that ends the name, which
    /// leaves its extension empty: DOS packs "COLORS." as COLORS, and
    /// Menzoberranzan opens its palette by that name. The host can't be
    /// left to drop it: a drive's root is a verbatim path on Windows
    /// (`\\?\`), under which the dot stays, and other hosts keep it too.
    /// "." and ".." stay, padded or not.
    ///
    /// The spaces that end the name before the dot are padding of its 8
    /// characters too, outside a long-name call: Dune CD's installer
    /// makes its launcher as "dune    .bat", DUNE.BAT, which the launcher
    /// opens as "dune.bat". A long name keeps them, as Windows does.
    pub(super) fn dos_component<'a>(&self, part: &'a str) -> Cow<'a, str> {
        let unpadded = part.trim_end_matches(' ');
        if unpadded == "." || unpadded == ".." {
            return Cow::Borrowed(unpadded);
        }
        let trimmed = match unpadded.trim_end_matches([' ', '.']) {
            "" => return Cow::Borrowed(part),
            trimmed => trimmed,
        };
        if !self.long_call && let Some((stem, ext)) = trimmed.split_once('.') {
            let stem_unpadded = stem.trim_end_matches(' ');
            if stem_unpadded.len() < stem.len() && !stem_unpadded.is_empty() {
                return Cow::Owned(format!("{stem_unpadded}.{ext}"));
            }
        }
        Cow::Borrowed(trimmed)
    }

    /// The path `rest` names on a drive held in memory, as `MemFs` keeps
    /// paths: in DOS names, where `rest` may have long ones, or, in DOS's
    /// calls, names that DOS cuts to 8.3 (`MemFs::resolve_cut`).
    pub(super) fn memory_path(&self, drive: &Drive, rest: &str) -> String {
        let components = self.logical_components(drive, rest);
        match drive.tree() {
            Some(files) if !self.opens_long_names(drive) => {
                // A primary ISO name is visible to Windows and to DOS
                // long-name calls, not to an ordinary DOS open. That
                // open may name a different entry once cut to 8.3. On a
                // Joliet or UDF disc, an ordinary open finds a long name
                // that is a valid 8.3 one, such as UDF's "B&WU.BMP" for
                // the primary tree's B_WU.BMP, as Windows 98 lists it
                // with that short name (fixtures/probe-cd-udf-names).
                files.resolve_short(&refs(&components))
            }
            Some(files) => files.resolve_cut(&refs(&components), !self.long_call),
            None => components.join("\\").to_ascii_uppercase(),
        }
    }

    /// Whether a call finds an entry of `drive`'s tree by its long name
    /// (`memory_path`): any call but an ordinary DOS one on an ISO 9660
    /// disc without Joliet or UDF names.
    pub(super) fn opens_long_names(&self, drive: &Drive) -> bool {
        self.long_call || drive.cd_long_names() != Some(LongNames::Primary)
    }

    /// Resolves a DOS path (e.g., "GAMES\DOOM.EXE", "..\FILE.TXT" or
    /// "D:\DATA") to a Host Path, ensuring it stays within the drive's root.
    /// Handles case-insensitivity and short filenames (8.3).
    pub fn resolve_path(&self, dos_path: &str) -> Option<PathBuf> {
        self.locate(dos_path).map(|(_, path)| path)
    }

    /// Like `resolve_path`, but also returns the drive the path is on.
    pub(crate) fn locate(&self, dos_path: &str) -> Option<(u8, PathBuf)> {
        self.locate_found(dos_path).map(|(drive, path, _)| (drive, path))
    }

    pub(super) fn resolve_on(&self, drive_num: u8, rest: &str) -> Option<PathBuf> {
        self.resolve_names_on(drive_num, rest).map(|(path, _)| path)
    }

    /// The host path of `rest` on a host drive, and its DOS path from the
    /// root in short names (e.g. "GAMES\DAYOFT~1").
    pub(super) fn resolve_names_on(&self, drive_num: u8, rest: &str) -> Option<(PathBuf, String)> {
        self.walk_host(drive_num, rest).map(|walk| (walk.path, walk.dos))
    }

    /// `resolve_names_on`, and whether a component of the path isn't
    /// among its folder's entries (`find_host_entry`): the path names
    /// nothing on the host then, which needs no stat to tell. Each
    /// component is the entry's long name, or, where it matches nothing,
    /// the name to create it under (`new_entry_name`). A name the entries
    /// can't rule out (`entries_settle`) is never missing. None for a path
    /// through one of the host's own files (`host_private`), by its name
    /// or by the host's short name for it.
    pub(super) fn walk_host(&self, drive_num: u8, rest: &str) -> Option<HostWalk> {
        let drive = self.drive(drive_num)?;
        // Drives held in memory have no host paths; callers look there
        // first (`locate_in_memory`).
        let root = drive.host_root()?;

        // Traverse and Resolve to Host Paths. ".." handling in
        // logical_components can't climb above the root.
        let mut full_path = root.to_path_buf();
        let mut dos_path: Vec<String> = Vec::new();
        let mut missing = false;
        // Below a name the entries can't rule out, the folders read may
        // not be the ones the host has there, so they rule out nothing.
        // Nor does a folder that reads as empty: one the host can't list
        // is taken as empty here (`read_host_entries` logs why), though
        // the host may open names in it.
        let mut sure = true;
        let mut matched = true;
        let mut dirs_matched = true;
        for part in self.logical_components(drive, rest) {
            let part = &*part;
            // The host's own files aren't the drive's (`host_private`):
            // no call reaches them, to open, make, rename or delete.
            if super::host_private(part) {
                return None;
            }
            // DOS's calls cut a name to 8.3: Redguard opens
            // "MM_SLIDER.GXA", which is MM_SLIDE.GXA on its disc. A host
            // entry of the whole name comes first, as DOS's calls make a
            // long name as asked (`new_entry_name`). Both are looked for
            // in the same entries, so that a miss reads the folder again
            // once at most (`find_host_where`).
            let find = |entries: &[(String, String)]| {
                self.host_entry_named(&full_path, entries, part).or_else(|| {
                    let cut = self.cut_name(part)?;
                    self.host_entry_named(&full_path, entries, &cut)
                })
            };
            let (entries, found) = self
                .find_host_where(&full_path, find)
                .unwrap_or_else(|_| (Rc::from([]), None));
            if found.is_none()
                && (self.is_hidden_link(&full_path, part)
                    || Self::host_alias_hidden(&full_path, part, &entries))
            {
                return None;
            }
            dirs_matched = matched;
            matched &= found.is_some();
            if found.is_none() && sure {
                if Self::entries_settle(part) && !entries.is_empty() {
                    missing = true;
                } else {
                    sure = false;
                }
            }
            let (host_name, dos_name) =
                found.unwrap_or_else(|| (self.entry_name(part), part.to_ascii_uppercase()));
            full_path.push(host_name);
            dos_path.push(dos_name);
        }

        // Final Security Check
        if full_path.starts_with(root) {
            Some(HostWalk {
                path: full_path,
                dos: dos_path.join("\\"),
                missing,
                matched,
                dirs_matched,
            })
        } else {
            None
        }
    }

    /// The 8.3 name DOS's calls cut the path component `part` to, where
    /// that is another name: "MM_SLIDER.GXA" is MM_SLIDE.GXA. None in a
    /// long-name call, which takes names as they are, and for a name
    /// DOS couldn't pack (`fat::canonical_name`).
    fn cut_name(&self, part: &str) -> Option<String> {
        if self.long_call {
            return None;
        }
        fat::canonical_name(part).filter(|cut| !cut.eq_ignore_ascii_case(part))
    }

    /// Whether `part`, which no entry of the folder `dir` matches, is a
    /// short name the Windows host has for a file the drive doesn't show
    /// by that name, so that it names nothing:
    /// - one of the host's own files (`host_private`): "RUST-D~1" for an
    ///   overlay's ".rust-dos-deleted" on a volume that makes 8.3 names;
    /// - one of the folder's `entries`, which has an alias of its own
    ///   (`HostAliases`): on Windows 9x an entry is found by its alias
    ///   only, so after "Parent two" (PARENT~1) is renamed to "Parent
    ///   moved" (PARENT~2), PARENT~1 names nothing, whatever short name
    ///   the host gave the folder.
    ///
    /// Only such names ("~") can be one, and only a name the host finds
    /// is asked for its long name.
    fn host_alias_hidden(dir: &Path, part: &str, entries: &[(String, String)]) -> bool {
        if !cfg!(windows) || !part.contains('~') {
            return false;
        }
        std::fs::canonicalize(dir.join(part)).is_ok_and(|long| {
            long.file_name().is_some_and(|name| {
                let name = name.to_string_lossy();
                super::host_private(&name) || entries.iter().any(|(long, _)| *long == name)
            })
        })
    }

    /// Whether a folder's entries settle that the path component `part`
    /// isn't in it when none matches it. The host may know a name by a
    /// spelling they don't match: Windows has short names of its own (with
    /// a "~"), and Windows and macOS fold the case of letters beyond ASCII.
    /// Such names go to the host. A name that starts with a dot is an
    /// entry like the others; the host's own files (`host_private`) never
    /// get here (`walk_host`). A dot that ends a name is gone by now
    /// (`dos_component`).
    fn entries_settle(part: &str) -> bool {
        !part.contains('~') && part.is_ascii()
    }

    /// `locate`, and whether a component of the path isn't among its
    /// folder's entries (`walk_host`), so that the path names nothing on
    /// the host. Where each is, a stat tells whether the path names a file
    /// or a folder.
    pub(super) fn locate_found(&self, dos_path: &str) -> Option<(u8, PathBuf, bool)> {
        self.locate_walk(dos_path)
            .map(|(drive, walk)| (drive, walk.path, walk.missing))
    }

    /// The drive a DOS path is on, and the path as `walk_host` finds it
    /// there.
    pub(super) fn locate_walk(&self, dos_path: &str) -> Option<(u8, HostWalk)> {
        let names = (self.long_call, self.folds_dots);
        self.host_dirs.look.walk(dos_path, names, || {
            let path_str = dos_path.replace('/', "\\");
            let (drive, rest) = self.split_drive(&path_str)?;
            Some((drive, self.walk_host(drive, rest)?))
        })
    }

    /// The host path of a DOS path, None where it names nothing on the
    /// host (`locate_found`).
    fn resolve_found(&self, dos_path: &str) -> Option<PathBuf> {
        self.locate_found(dos_path).filter(|(_, _, missing)| !missing).map(|(_, path, _)| path)
    }

    /// The names of the entries of the directory `dos_dir`, as (long
    /// name, DOS name): the host's names are the long names Windows has,
    /// as are a CD's Joliet or original ISO 9660 names. A disk image's
    /// long names come from its long name entries, or from the DOS name
    /// of an entry without one. `dos_dir` may use Win32 long names.
    /// None for a directory that isn't there. A host folder's are its
    /// kept entries (`HostDirCache`), shared rather than copied:
    /// FindFirstFileA asks for them on each call.
    pub fn long_names(&self, dos_dir: &str) -> Option<Rc<[(String, String)]>> {
        let normalized = dos_dir.replace('/', "\\");
        let (drive_num, rest) = self.split_drive(&normalized)?;
        let drive = self.drive(drive_num)?;
        if let Some(volume) = drive.fat() {
            let dir = volume
                .dos_path(&refs(&self.logical_components(drive, rest)))
                .ok()?;
            let entries = volume.list(&refs(&dir)).ok()?;
            return Some(
                entries
                    .into_iter()
                    .map(|e| (e.long_name.unwrap_or_else(|| e.name.clone()), e.name))
                    .collect(),
            );
        }
        if let Some(files) = drive.tree() {
            let dir = self.memory_path(drive, rest);
            return files.is_dir(&dir).then(|| files.long_names(&dir).into());
        }
        drive.host_root()?;
        let rest = if rest.is_empty() { "." } else { rest };
        let dir = self.resolve_on(drive_num, rest)?;
        if !hostfs::is_dir(&dir) {
            return None;
        }
        self.host_entries(&dir).ok().map(|(entries, _)| entries)
    }

    /// The entry of the host directory `dos_dir` that `name`, which no
    /// entry of `long_names` has, names by the alias DOSBox's rule gave it
    /// (`host_entry_named`), as (long name, DOS name): the Win32 and LFN
    /// calls that match names against `long_names` themselves find the
    /// entry by it as a path does. None for a name without a "~", and on
    /// other drives.
    pub fn old_alias_entry(&self, dos_dir: &str, name: &str) -> Option<(String, String)> {
        if !name.contains('~') {
            return None;
        }
        let normalized = dos_dir.replace('/', "\\");
        let (drive_num, rest) = self.split_drive(&normalized)?;
        self.drive(drive_num)?.host_root()?;
        let rest = if rest.is_empty() { "." } else { rest };
        let dir = self.resolve_on(drive_num, rest)?;
        self.find_host_entry(&dir, name).ok()?.1
    }

    /// Fully qualified DOS directory for the directory part of a search spec,
    /// e.g. "*.EXE" on C: in GAMES -> "C:\GAMES", "D:SUB\*.*" -> "D:\SUB".
    /// Purely logical; the directory need not exist.
    pub fn qualify_directory(&self, spec: &str) -> Option<String> {
        let normalized = spec.replace('/', "\\");
        let (drive_num, rest) = self.split_drive(&normalized)?;
        let drive = self.drive(drive_num)?;
        let dir_part = match rest.rfind('\\') {
            Some(0) => "\\",
            Some(i) => &rest[..i],
            None => "",
        };
        let components = self.logical_components(drive, dir_part);
        Some(format!(
            "{}:\\{}",
            drive_letter(drive_num),
            components.join("\\").to_ascii_uppercase()
        ))
    }

    /// Fully qualified DOS path of a file name, e.g. "DESCENTR.EXE" in
    /// C:\DESCENT -> "C:\DESCENT\DESCENTR.EXE" (INT 21h AH=60h, and the
    /// program path DOS puts after a program's environment). Purely
    /// logical; the file need not exist.
    pub fn qualify_path(&self, spec: &str) -> Option<String> {
        let normalized = spec.replace('/', "\\");
        let (drive_num, rest) = self.split_drive(&normalized)?;
        let drive = self.drive(drive_num)?;
        let components = self.logical_components(drive, rest);
        Some(format!(
            "{}:\\{}",
            drive_letter(drive_num),
            components.join("\\").to_ascii_uppercase()
        ))
    }

    /// Whether a DOS path names a drive's root: "C:\", "\" on drive C:,
    /// "C:\." or "C:\GAMES\..". MS-DOS refuses to create, make, delete or
    /// set the attributes of a root with access denied (05h).
    pub fn is_root(&self, dos_path: &str) -> bool {
        self.qualify_path(dos_path)
            .is_some_and(|full| full.len() == 3)
    }

    /// The error for a name that isn't there, as MS-DOS gives it: file
    /// not found (02h) when the folder it is in is there, path not found
    /// (03h) when that folder isn't, or is a file.
    pub(super) fn missing_error(&self, dos_path: &str) -> u8 {
        let Some(full) = self.qualify_path(dos_path) else {
            return 0x03;
        };
        let folder = match full.rsplit_once('\\') {
            Some((folder, _)) if folder.len() == 2 => format!("{folder}\\"),
            Some((folder, _)) => folder.to_string(),
            None => return 0x03,
        };
        if self.is_directory(&folder) {
            0x02
        } else {
            0x03
        }
    }

    /// The drive a DOS path is on and the path there, if that drive is
    /// held in memory: "X:MIDI\ACPIANO.PAT" in X:\ULTRASND is
    /// "ULTRASND\MIDI\ACPIANO.PAT" on X:.
    pub(super) fn locate_in_memory(&self, dos_path: &str) -> Option<(u8, &Drive, String)> {
        let normalized = dos_path.replace('/', "\\");
        let (drive_num, rest) = self.split_drive(&normalized)?;
        let drive = self.drive(drive_num).filter(|d| d.tree().is_some())?;
        let path = self.memory_path(drive, rest);
        Some((drive_num, drive, path))
    }

    /// The error for a path a drive held in memory hasn't: file not found
    /// (02h) in a directory it has, path not found (03h) in one it
    /// hasn't.
    pub(super) fn memory_missing(files: &MemFs, path: &str) -> u8 {
        let parent = path.rsplit_once('\\').map_or("", |(p, _)| p);
        if files.is_dir(parent) { 0x02 } else { 0x03 }
    }

    /// The drive a DOS path is on and the path there, if that drive is
    /// mounted from a disk image.
    pub(super) fn locate_fat(&self, dos_path: &str) -> Option<(u8, Rc<FatVolume>, Vec<String>)> {
        let normalized = dos_path.replace('/', "\\");
        let (drive_num, rest) = self.split_drive(&normalized)?;
        let drive = self.drive(drive_num)?;
        let volume = drive.fat()?.clone();
        let parts = self
            .logical_components(drive, rest)
            .into_iter()
            .map(Cow::into_owned)
            .collect();
        Some((drive_num, volume, parts))
    }

    /// The file or directory a DOS path names on a drive mounted from a
    /// disk image (`fat_find`): None if the path is on another drive.
    pub(super) fn find_fat(&self, dos_path: &str) -> Option<Result<fat::Entry, u8>> {
        let (_, volume, parts) = self.locate_fat(dos_path)?;
        Some(self.fat_find(&volume, &parts))
    }

    /// The file or directory `parts` names on `volume`, for the call
    /// running now: a long-name call finds entries by their long names or
    /// their whole DOS names (`FatVolume::find_long`), DOS's calls by the
    /// 8.3 names they cut names to (`FatVolume::find`).
    pub(super) fn fat_find(&self, volume: &FatVolume, parts: &[String]) -> Result<fat::Entry, u8> {
        if self.long_call {
            volume.find_long(&refs(parts))
        } else {
            volume.find(&refs(parts))
        }
    }

    /// The path `parts` names on `volume` in DOS names, as the volume's
    /// DOS functions take it, for the call running now: a long-name
    /// call's components are found as `fat_find` finds them, and must be
    /// there (02h, or 03h for a directory on the way); DOS's calls name
    /// entries by their DOS names already.
    pub(super) fn fat_dos_path(
        &self,
        volume: &FatVolume,
        parts: &[String],
    ) -> Result<Vec<String>, u8> {
        if self.long_call {
            volume.dos_path(&refs(parts))
        } else {
            Ok(parts.to_vec())
        }
    }

    /// A file on a drive held in memory.
    pub(super) fn virtual_file(&self, filename: &str) -> Option<&Node> {
        let (_, drive, path) = self.locate_in_memory(filename)?;
        drive.tree()?.file(&path)
    }

    /// The bytes of a file on a drive held in memory, if it holds them
    /// itself (a CD image's files are on the disc).
    pub fn virtual_file_bytes(&self, filename: &str) -> Option<&[u8]> {
        match self.virtual_file(filename)? {
            Node::Bytes(bytes) => Some(bytes),
            Node::Fetched(file) => file.fetched(),
            Node::Extent(_) => None,
        }
    }

    /// Whether `filename` is a file on a drive held in memory.
    pub fn is_virtual_file(&self, filename: &str) -> bool {
        self.virtual_file(filename).is_some()
    }

    /// Whether a DOS path names an existing file, on any drive, or a
    /// system file (system_files.rs).
    pub fn is_file(&self, dos_path: &str) -> bool {
        self.real_is_file(dos_path) || self.system_file(dos_path).is_some()
    }

    /// The file `dos_path` names by long names on a drive mounted from a
    /// disk image, as a full path in its DOS names, as COMMAND.COM in
    /// Windows 95 and 98 finds a program named `"Run Me.exe"` there. None
    /// if the path is on another drive or names no file.
    pub fn fat_file_by_long_name(&self, dos_path: &str) -> Option<String> {
        let (drive, volume, parts) = self.locate_fat(dos_path)?;
        if !volume.find_long(&refs(&parts)).is_ok_and(|e| !e.is_dir()) {
            return None;
        }
        let names = volume.dos_path(&refs(&parts)).ok()?;
        Some(format!("{}:\\{}", drive_letter(drive), names.join("\\")))
    }

    /// Whether a DOS path names an existing directory, on any drive, or a
    /// system directory.
    pub fn is_directory(&self, dos_path: &str) -> bool {
        self.real_is_directory(dos_path) || self.is_system_dir(dos_path)
    }

    /// Whether a DOS path names a file the drive has.
    pub(super) fn real_is_file(&self, dos_path: &str) -> bool {
        if let Some(found) = self.find_fat(dos_path) {
            return found.is_ok_and(|e| !e.is_dir());
        }
        self.is_virtual_file(dos_path)
            || self
                .resolve_found(dos_path)
                .and_then(|p| self.look_at(&p))
                .is_some_and(|m| m.is_file())
    }

    /// Whether a DOS path names a directory the drive has.
    pub(super) fn real_is_directory(&self, dos_path: &str) -> bool {
        if let Some(found) = self.find_fat(dos_path) {
            return found.is_ok_and(|e| e.is_dir());
        }
        match self.locate_in_memory(dos_path) {
            Some((_, drive, path)) => drive.tree().is_some_and(|files| files.is_dir(&path)),
            None => self
                .resolve_found(dos_path)
                .and_then(|p| self.look_at(&p))
                .is_some_and(|m| m.is_dir),
        }
    }

    /// Whether a DOS path names an existing file or directory, on any
    /// drive.
    pub fn exists(&self, dos_path: &str) -> bool {
        self.is_file(dos_path) || self.is_directory(dos_path)
    }

    /// Whether a rename or move to `dos_path` finds its name taken, as
    /// MoveFileA and msvcrt's rename check before they rename: by a file
    /// or directory the drive has, or a system directory. A shown system
    /// file doesn't take it: deleting one succeeds and changes nothing
    /// (`delete_file`), so a setup that deletes it and then moves its own
    /// copy to the name finds it still there, and the file renamed to it
    /// takes its place (`rename_file`). A move with no delete before it
    /// succeeds too, where Windows 98 refuses it (#2186).
    pub fn name_taken(&self, dos_path: &str) -> bool {
        self.real_is_file(dos_path) || self.is_directory(dos_path)
    }

    /// `file_data` of a program DOS's EXEC or the shell runs: also one
    /// of those only EXEC finds (`set_exec_programs`), when the drive
    /// has no file of that name.
    pub fn program_data(&self, dos_path: &str) -> Option<FileData> {
        self.file_data(dos_path).or_else(|| self.exec_program(dos_path).map(FileData::Memory))
    }

    /// Whether `dos_path` names a program DOS's EXEC runs: a file, or a
    /// program only EXEC finds (`program_data`).
    pub fn is_program_file(&self, dos_path: &str) -> bool {
        self.is_file(dos_path) || self.exec_program(dos_path).is_some()
    }

    /// Where the contents of the file a DOS path names are, on any drive.
    pub fn file_data(&self, dos_path: &str) -> Option<FileData> {
        if let Some(data) = self.system_file(dos_path) {
            return Some(FileData::Memory(data));
        }
        self.own_file_data(dos_path)
    }

    /// Where the contents of the file a DOS path names are, if the drive
    /// has it: a system file the machine shows there (`system_files`)
    /// doesn't count.
    pub fn own_file_data(&self, dos_path: &str) -> Option<FileData> {
        if let Some((_, volume, parts)) = self.locate_fat(dos_path) {
            let entry = self
                .fat_find(&volume, &parts)
                .ok()
                .filter(|e| !e.is_dir())?;
            return Some(FileData::Fat(volume, entry));
        }
        match self.locate_in_memory(dos_path) {
            Some((_, drive, path)) => FileData::of(drive.tree()?.file(&path)?, drive.image()),
            None => self.resolve_found(dos_path).filter(|p| hostfs::is_file(p)).map(FileData::Host),
        }
    }

    /// The entries of a host directory with their DOS names (see
    /// `short_names`), in sorted order, without the host's own files
    /// (`host_private`).
    /// Every component of a path is looked up here, so the entries are
    /// kept while the folder doesn't change (`HostDirCache`).
    /// The flag says whether they are the kept ones. The error where the
    /// host can't list the folder (`read_host_entries`).
    pub(super) fn host_entries(&self, dir: &Path) -> std::io::Result<(HostEntries, bool)> {
        self.host_dirs.entries(dir, || self.read_host_entries(dir))
    }

    /// The entries of the host folder `dir` as they are now, with the
    /// aliases they keep (`HostAliases`). A folder the host can't list
    /// gives its error, and a warning for the log (`note_listing`) unless
    /// it isn't a folder there: programs ask about paths through folders
    /// that don't exist all the time.
    pub(super) fn read_host_entries(&self, dir: &Path) -> std::io::Result<Vec<(String, String)>> {
        use std::io::ErrorKind::{NotADirectory, NotFound};
        let names = self.host_names(dir).inspect_err(|e| {
            if !matches!(e.kind(), NotFound | NotADirectory) {
                self.note_listing(format!(
                    "[DISK] Warning: the host folder {} can't be listed: {}",
                    crate::mount::display_host_path(dir),
                    e
                ));
            }
        })?;
        let short = self.host_aliases.assign(dir, &names);
        Ok(names.into_iter().zip(short).collect())
    }

    /// The names of the entries the host folder `dir` has now, without the
    /// host's own files (`host_private`) and the links that lead out of
    /// what the machine was given, sorted as they are numbered.
    pub(super) fn host_names(&self, dir: &Path) -> std::io::Result<Vec<String>> {
        let mut names: Vec<String> = hostfs::read_dir(dir)?
            .into_iter()
            .filter(|entry| !entry.is_link || !self.guard.link_leaves(&entry.path))
            .map(|entry| entry.file_name().to_string_lossy().into_owned())
            .filter(|name| !host_private(name))
            .collect();
        names.sort_by_key(|name| name.to_ascii_uppercase());
        Ok(names)
    }

    /// Whether `part` in the folder `dir`, which no entry matches, is a
    /// link that isn't followed (`HostGuard::link_leaves`), by its name or
    /// by the short name that the host has for it.
    fn is_hidden_link(&self, dir: &Path, part: &str) -> bool {
        if !self.guard.hides_links() {
            return false;
        }
        let path = dir.join(part);
        // A new file can have a `~` in its name too, and the host matches
        // other letters by rules of its own.
        let there = || std::fs::symlink_metadata(&path).is_ok_and(|m| m.file_type().is_symlink());
        let other_name = part.contains('~') || !part.is_ascii();
        let hidden = self.guard.is_hidden_link(&path)
            || (other_name && there() && self.guard.link_leaves(&path));
        if hidden {
            self.guard.link_asked_for(&path);
        }
        hidden
    }

    /// Keep `line`, a warning about a host folder a call couldn't list or
    /// an entry of it, for the bus's log (`Bus::log_listing_notes`). A call
    /// that fails this way may be repeated many times a second, so a line
    /// already waiting isn't kept twice, and only the first few are.
    pub(super) fn note_listing(&self, line: String) {
        const MOST: usize = 16;
        let mut notes = self.listing_notes.borrow_mut();
        if notes.len() < MOST && !notes.contains(&line) {
            notes.push(line);
        }
    }

    /// The warnings `note_listing` kept since this was last called.
    pub fn take_listing_notes(&self) -> Vec<String> {
        let mut notes = self.listing_notes.take();
        notes.extend(self.guard.take_notes());
        notes
    }

    /// The entries of the host folder `dir`, and the one named `name`
    /// (`host_entry_named`). A name the kept entries lack is looked for in
    /// a fresh read, unless a recent read lacked it too (`HostDirCache`).
    pub(super) fn find_host_entry(
        &self,
        dir: &Path,
        name: &str,
    ) -> std::io::Result<(HostEntries, Option<(String, String)>)> {
        self.find_host_where(dir, |entries| self.host_entry_named(dir, entries, name))
    }

    /// The entry of the host folder `dir`'s `entries` named `name`: by its
    /// long name in any case, or by its short name.
    ///
    /// Last comes a host name that is `name` with the padding the call
    /// running now drops (`dos_component`): dots or spaces after it, or,
    /// in a DOS call, spaces before its extension. Builds before they were
    /// dropped made "SAVE." on the host for a program's "SAVE.", and
    /// "dune    .bat" for Dune's "dune    .bat", and the program opens it
    /// as that name still. A long-name call keeps those spaces, so to it
    /// "read me .txt" is another file than "read me.txt", as on Windows.
    ///
    /// A name with a "~" that none of these find may be the alias DOSBox's
    /// rule gave an entry when this run first read the folder
    /// (`HostAliases::dosbox_entry`). Host folders had those aliases before
    /// they took Windows', and programs installed then, and DOSBox's
    /// configurations, keep them in their files: DEMISE~2.OCX for
    /// "DemiseAnim.ocx", now DEMISE~1.OCX. It finds that entry, which keeps
    /// its own alias, while the entry is there by the name it had then. A
    /// name that is an entry's alias by Windows' rule is that entry,
    /// whatever DOSBox's rule makes of it, and one that an entry had in
    /// this run names nothing once that entry is renamed or gone.
    pub(super) fn host_entry_named(
        &self,
        dir: &Path,
        entries: &[(String, String)],
        name: &str,
    ) -> Option<(String, String)> {
        let upper = name.to_ascii_uppercase();
        entries
            .iter()
            .find(|(long, _)| long.eq_ignore_ascii_case(name))
            .or_else(|| entries.iter().find(|(_, short)| *short == upper))
            .or_else(|| {
                entries
                    .iter()
                    .find(|(long, _)| self.dos_component(long).eq_ignore_ascii_case(name))
            })
            .or_else(|| {
                if !upper.contains('~') {
                    return None;
                }
                let long = self.host_aliases.dosbox_entry(dir, &upper)?;
                entries.iter().find(|(host, _)| *host == long)
            })
            .cloned()
    }

    /// Whether DOS's calls find a host entry of `dir` by the name they cut
    /// `name` to (`cut_name`) where none has the whole name: a rename or
    /// MKDIR to "MM_SLIDER.GXA" finds MM_SLIDE.GXA there, as DOS does,
    /// and fails, where a create opens it (`walk_host`).
    pub(super) fn cut_name_taken(&self, dir: &Path, name: &str) -> bool {
        self.cut_name(name)
            .is_some_and(|cut| {
                self.find_host_entry(dir, &cut).is_ok_and(|(_, found)| found.is_some())
            })
    }

    /// The entries of the host folder `dir`, and what `find` finds among
    /// them: in the kept entries, then in a fresh read, unless a read less
    /// than `TRUST` ago lacked it too (`HostDirCache`). The error where the
    /// host can't list the folder.
    pub(super) fn find_host_where<T>(
        &self,
        dir: &Path,
        find: impl Fn(&[(String, String)]) -> Option<T>,
    ) -> std::io::Result<(HostEntries, Option<T>)> {
        let (entries, kept) = self.host_entries(dir)?;
        if let Some(found) = find(&entries) {
            return Ok((entries, Some(found)));
        }
        if !kept || self.host_dirs.known_missing(dir) {
            return Ok((entries, None));
        }
        let entries = self.host_dirs.reread(dir, || self.read_host_entries(dir))?;
        let found = find(&entries);
        Ok((entries, found))
    }

    // ========================================================================
    // DIR OPERATIONS
    // ========================================================================

    /// DOS CHDIR: changes the current directory of the drive named in `path`
    /// (or of the current drive) without switching drives.
    pub fn set_current_directory(&mut self, path: &str) -> bool {
        if self.is_system_dir(path)
            && let Some(dir) = self.qualify_path(path)
            && let Some((drive, rest)) = self.split_drive(&dir).map(|(d, r)| (d, r.to_string()))
            && let Some(d) = self.drives[drive as usize].as_mut()
        {
            d.current_dir = rest.trim_matches('\\').to_string();
            return true;
        }
        let normalized = path.replace('/', "\\");
        let Some((drive_num, rest)) = self.split_drive(&normalized) else {
            return false;
        };
        let Some(drive) = self.drive(drive_num) else {
            return false;
        };
        if let Some(volume) = drive.fat() {
            let parts: Vec<String> = self
                .logical_components(drive, rest)
                .into_iter()
                .map(Cow::into_owned)
                .collect();
            if !self.fat_find(volume, &parts).is_ok_and(|e| e.is_dir()) {
                return false;
            }
            // DOS keeps the directory in DOS names.
            let Ok(parts) = self.fat_dos_path(volume, &parts) else {
                return false;
            };
            let dir = canonical_path(&refs(&parts));
            if let Some(d) = self.drives[drive_num as usize].as_mut() {
                d.current_dir = dir;
            }
            return true;
        }
        if let Some(files) = drive.tree() {
            let dir = self.memory_path(drive, rest);
            if !files.is_dir(&dir) {
                return false;
            }
            if let Some(d) = self.drives[drive_num as usize].as_mut() {
                d.current_dir = dir;
            }
            return true;
        }

        // Resolve the new path to check existence, and keep it in short
        // names, as programs see it.
        match self.walk_host(drive_num, rest) {
            Some(walk) if hostfs::is_dir(&walk.path) => {
                if let Some(d) = self.drives[drive_num as usize].as_mut() {
                    d.current_dir = walk.dos;
                }
                true
            }
            _ => false,
        }
    }

    /// Current directory of the current drive, without drive or leading "\".
    pub fn get_current_directory(&self) -> String {
        self.get_current_directory_of(self.current_drive)
            .unwrap_or_default()
    }

    /// Current directory of `drive`, or None if it isn't mounted.
    pub fn get_current_directory_of(&self, drive: u8) -> Option<String> {
        self.drive(drive)
            .map(|d| d.current_dir.to_ascii_uppercase())
    }
}
