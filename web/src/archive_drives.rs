//! The drives a `?zip=` archive's rust-dos.conf names in `[drives]`: disk
//! and CD images and folders in the archive, mounted from memory before
//! DOS starts.
//!
//! The archive's files are a `hostfs` layer of their own, `layerN:/`, so
//! the program's own code reads `[drives]` (relative paths, options,
//! wildcards, lists of images) and mounts each drive by its path, as it
//! mounts a package's images from the host: a CUE sheet finds its BIN
//! files beside it there, which an image mounted from memory alone
//! (`Machine::mount_image`) can't. Paths are matched in any case, as on
//! DOS.
//!
//! The layer first holds every file's name and no contents, so that
//! `[drives]` can be read with what the archive has (`plan`). The page
//! then hands over the files the drives may need (`add`): the images, the
//! files beside an image with its name (a `.sub` file), and the files in
//! a CUE sheet's folder and below it, or another sheet's that names its
//! tracks' files, and a folder drive's files. An image with another
//! extension that the program reads as a sheet by its contents gets the
//! files beside it once its contents are here (`more`). Once the drives
//! are mounted, the files that no drive took (`track_files`) are dropped
//! (`mount`), and the page copies those to C: as the archive's other
//! files.
//!
//! A folder (`D=CD cdrom`, `E=DATA`) is mounted as the program mounts a
//! host folder. A CD is made from the layer's files. Another drive is a
//! `DirDrive` over them, as a `?dir=` directory is over the server's
//! files: its changes go to an upper layer, which the page keeps in the
//! browser by the archive's address and the folder, as it keeps a
//! `?dir=` drive's, since a game's data drive holds its saves as C:
//! does. A `-boot` line's drive boots when the machine starts
//! (`Machine::boot`).
//!
//! An archive whose rust-dos.conf has no `[drives]` section, or that has
//! no rust-dos.conf, gets its image mounted as `D=game.zip` mounts one in
//! the program (`auto_image`): a CD image in the first free drive from
//! D:, a floppy image in A: or B:, a hard disk image in the first free
//! drive from D:. A `[drives]` section, even an empty one, says which
//! drives the archive wants, so it turns this off.
//!
//! A package's `automount` folder (GAME-PACKAGES.md) is read as the
//! program reads it (`automount::scan`): its drives go on the letters
//! that `[drives]` leaves free, with their lists of discs and labels,
//! and an archive with one doesn't get the automatic pick either, which
//! never looks in the folder. The folder's C: (`c.vhd`, or a `c/`
//! folder) goes in the first free drive from D:, since C: is the page's
//! own disk. Its folders are drives as `[drives]` folders are.

use std::collections::{BTreeMap, BTreeSet};
use std::io::{self, Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::SystemTime;

use std::rc::Rc;

use crate::dir_drives::{DirDrive, Fetch, Kept, Server, Upper, folder_date};
use rust_dos::automount;
use rust_dos::cdrom::image::{is_sheet as image_is_sheet, track_files};
use rust_dos::config;
use rust_dos::cpu::Cpu;
use rust_dos::disk::{
    DRIVE_C, DRIVE_D, DRIVE_Z, DriveKind, FLOPPY_DRIVES, MountOptions, dos_to_system_time,
    drive_name, has_programs, loose_image, pick_image,
};
use rust_dos::diskimage::{self, ImageKind};
use rust_dos::hostfs::{self, Backend, Handle, Layer, Listed, Meta, Mode};
use rust_dos::mount::{MountSpec, parse_drive_name};

/// The images whose tracks are in other files, which go beside them.
const SHEETS: &[&str] = &["cue", "ins", "inst", "bdn", "ccd", "mds", "b5t", "b6t"];

/// Whether a configuration warning is about a `[drives]` line.
pub fn is_drive_warning(warning: &str) -> bool {
    let text = warning
        .split_once(": ")
        .filter(|(line, _)| line.starts_with("line "))
        .map_or(warning, |(_, rest)| rest);
    text.starts_with("drive ") || text.starts_with("invalid drive letter")
}

/// A file of the archive: its path as the archive has it (`/`-separated,
/// from the archive's top), and its contents, empty until `add`; or a
/// file a drive made, such as a hard disk image's delta file.
struct File {
    name: String,
    data: Arc<Mutex<Vec<u8>>>,
    archive: bool,
    /// Its DOS time and date in the archive.
    stamp: (u16, u16),
}

impl File {
    /// The date the archive gives it, which a folder CD shows; None for a
    /// file a drive made.
    fn modified(&self) -> Option<SystemTime> {
        let (time, date) = self.stamp;
        self.archive
            .then(|| dos_to_system_time(time, date).unwrap_or_else(folder_date))
    }
}

/// The archive's files, by their paths in lower case.
#[derive(Default)]
struct Files {
    files: Mutex<BTreeMap<String, File>>,
    /// The folders the archive lists, which may hold no file, and those
    /// made on the drives (an image's delta files may want one): their
    /// paths as `File::name` has a file's, by them in lower case.
    folders: Mutex<BTreeMap<String, String>>,
}

fn key(path: &Path) -> String {
    hostfs::layer_path(path).to_ascii_lowercase()
}

fn not_found() -> io::Error {
    io::Error::from(io::ErrorKind::NotFound)
}

impl Files {
    fn is_folder(&self, key: &str) -> bool {
        let prefix = format!("{key}/");
        key.is_empty()
            || self.folders.lock().unwrap().contains_key(key)
            || self
                .files
                .lock()
                .unwrap()
                .keys()
                .any(|k| k.starts_with(&prefix))
    }

    /// Add the folder `path` that the archive lists, and those it is in.
    fn add_folder(&self, path: &str) {
        let path = path.trim_end_matches('/');
        let mut folders = self.folders.lock().unwrap();
        let ends = path.match_indices('/').map(|(at, _)| at);
        for end in ends.chain([path.len()]) {
            let name = &path[..end];
            folders
                .entry(name.to_ascii_lowercase())
                .or_insert_with(|| name.to_string());
        }
    }
}

impl Backend for Files {
    fn open(&self, path: &Path, mode: Mode) -> io::Result<Box<dyn Handle>> {
        let key = key(path);
        let mut files = self.files.lock().unwrap();
        let (data, modified) = match files.get(&key) {
            Some(file) => (file.data.clone(), file.modified()),
            None if mode.create => {
                let name = hostfs::layer_path(path);
                let data = Arc::new(Mutex::new(Vec::new()));
                files.insert(
                    key.clone(),
                    File {
                        name,
                        data: data.clone(),
                        archive: false,
                        stamp: (0, 0),
                    },
                );
                (data, None)
            }
            None => return Err(not_found()),
        };
        if mode.truncate {
            data.lock().unwrap().clear();
        }
        Ok(Box::new(Open {
            data,
            modified,
            pos: 0,
        }))
    }

    fn metadata(&self, path: &Path) -> io::Result<Meta> {
        let key = key(path);
        let found = self
            .files
            .lock()
            .unwrap()
            .get(&key)
            .map(|file| (file.data.lock().unwrap().len() as u64, file.modified()));
        match found {
            Some((len, modified)) => Ok(Meta {
                is_dir: false,
                len,
                modified,
                readonly: false,
            }),
            None if self.is_folder(&key) => Ok(Meta {
                is_dir: true,
                len: 0,
                modified: Some(folder_date()),
                readonly: false,
            }),
            None => Err(not_found()),
        }
    }

    fn read_dir(&self, path: &Path) -> io::Result<Vec<Listed>> {
        let key = key(path);
        if !self.is_folder(&key) {
            return Err(not_found());
        }
        let prefix = if key.is_empty() {
            String::new()
        } else {
            format!("{key}/")
        };
        let mut listed: BTreeMap<String, Listed> = BTreeMap::new();
        let folders = self.folders.lock().unwrap();
        let files = self.files.lock().unwrap();
        let names = files
            .iter()
            .map(|(k, f)| {
                (
                    k.as_str(),
                    f.name.as_str(),
                    Some(f.data.lock().unwrap().len() as u64),
                )
            })
            .chain(
                folders
                    .iter()
                    .map(|(k, name)| (k.as_str(), name.as_str(), None)),
            );
        for (k, name, len) in names {
            let Some(rest) = k.strip_prefix(&prefix) else {
                continue;
            };
            if rest.is_empty() {
                continue;
            }
            // The name as the archive has it, from the same place.
            let shown = name
                .split('/')
                .nth(prefix.matches('/').count())
                .unwrap_or(rest);
            let is_dir = rest.contains('/') || len.is_none();
            let entry_key = rest.split('/').next().unwrap_or(rest).to_string();
            listed.entry(entry_key).or_insert(Listed {
                name: shown.into(),
                is_dir,
                len: len.filter(|_| !is_dir),
            });
        }
        Ok(listed.into_values().collect())
    }

    fn create_dir(&self, path: &Path) -> io::Result<()> {
        self.folders
            .lock()
            .unwrap()
            .insert(key(path), hostfs::layer_path(path));
        Ok(())
    }

    fn remove_file(&self, path: &Path) -> io::Result<()> {
        self.files
            .lock()
            .unwrap()
            .remove(&key(path))
            .map(|_| ())
            .ok_or_else(not_found)
    }

    fn remove_dir(&self, path: &Path) -> io::Result<()> {
        self.folders.lock().unwrap().remove(&key(path));
        Ok(())
    }

    fn rename(&self, from: &Path, to: &Path) -> io::Result<()> {
        let mut files = self.files.lock().unwrap();
        let file = files.remove(&key(from)).ok_or_else(not_found)?;
        files.insert(
            key(to),
            File {
                name: hostfs::layer_path(to),
                data: file.data,
                archive: file.archive,
                stamp: file.stamp,
            },
        );
        Ok(())
    }

    /// The same time for every folder, as a server directory's have, so
    /// that a folder CD's drive keeps what it read of a folder
    /// (`host_dir.rs`): without one, each open and each FindNext lists
    /// every folder on the path again. The archive's names don't change
    /// once its drives are mounted.
    fn folder_time(&self, path: &Path) -> Option<SystemTime> {
        self.is_folder(&key(path)).then(folder_date)
    }
}

/// A file opened on a drive.
struct Open {
    data: Arc<Mutex<Vec<u8>>>,
    modified: Option<SystemTime>,
    pos: u64,
}

impl Read for Open {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        let data = self.data.lock().unwrap();
        let at = (self.pos as usize).min(data.len());
        let n = buf.len().min(data.len() - at);
        buf[..n].copy_from_slice(&data[at..at + n]);
        self.pos += n as u64;
        Ok(n)
    }
}

impl Write for Open {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        let mut data = self.data.lock().unwrap();
        let at = self.pos as usize;
        if data.len() < at + buf.len() {
            data.resize(at + buf.len(), 0);
        }
        data[at..at + buf.len()].copy_from_slice(buf);
        self.pos += buf.len() as u64;
        Ok(buf.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

impl Seek for Open {
    fn seek(&mut self, pos: SeekFrom) -> io::Result<u64> {
        let len = self.data.lock().unwrap().len() as i64;
        let to = match pos {
            SeekFrom::Start(at) => at as i64,
            SeekFrom::End(by) => len + by,
            SeekFrom::Current(by) => self.pos as i64 + by,
        };
        if to < 0 {
            return Err(io::Error::from(io::ErrorKind::InvalidInput));
        }
        self.pos = to as u64;
        Ok(self.pos)
    }
}

impl Handle for Open {
    fn len(&mut self) -> io::Result<u64> {
        Ok(self.data.lock().unwrap().len() as u64)
    }

    fn set_len(&mut self, len: u64) -> io::Result<()> {
        self.data.lock().unwrap().resize(len as usize, 0);
        Ok(())
    }

    fn modified(&mut self) -> Option<SystemTime> {
        self.modified
    }
}

/// An archive's drives: its files, and the drives to mount from them.
pub struct ArchiveDrives {
    /// The archive's name, which the drives are shown under.
    pub name: String,
    files: Arc<Files>,
    layer: Layer,
    /// The archive's files, as `plan` had them, and those of them handed
    /// over (`add`).
    paths: Vec<String>,
    handed: BTreeSet<usize>,
    /// The images that `[drives]` names whose extension isn't a sheet's,
    /// which `more` reads by their contents once they are here.
    unnamed_sheets: Vec<PathBuf>,
    /// The drives to mount, once their files are there.
    specs: Vec<MountSpec>,
    /// The `[drives]` lines as the file has them, by drive.
    lines: BTreeMap<u8, String>,
    /// The image picked to mount without `[drives]` (`auto_image`).
    auto: Option<PathBuf>,
    /// Whether the archive's `automount` folder has drives, which `mount`
    /// reads once their files are there.
    automount: bool,
    /// The folders that are drives, by their keys, as `[drives]` spells
    /// them, or the archive for its automount folder's.
    folders: BTreeMap<String, String>,
    /// The changes the page keeps for each folder drive (`keep`), by the
    /// folder's key: what it keeps them by, and the changes.
    kept: BTreeMap<String, (String, Vec<Kept>)>,
    /// The folder drives that keep their changes, mounted
    /// (`mount_folder`).
    dirs: Vec<(u8, DirDrive)>,
    /// The `[drives]` lines that can't be used, as the page shows them,
    /// and what kept the automatic pick from mounting an image (these
    /// don't start with `[drives]`).
    pub warnings: Vec<String>,
    /// The drives mounted from the archive.
    pub drives: Vec<u8>,
}

/// What `ArchiveDrives::mount` mounted.
#[derive(Default)]
pub struct Mounted {
    /// A message for each drive.
    pub messages: Vec<String>,
    /// The paths of the files the drives took, which stay out of C:.
    pub taken: Vec<String>,
    /// The folder drives that keep their changes, as a server
    /// directory's drive does, by drive.
    pub dirs: Vec<(u8, DirDrive)>,
}

impl ArchiveDrives {
    /// Read the `[drives]` of the configuration text `text` against the
    /// archive `name` with the files `paths` (`/`-separated, from its
    /// top), and after them the folders it lists, each with a `/` at the
    /// end, which tell of the empty ones. Returns the drives, and the
    /// indices in `paths` of the files they need, for `add`.
    pub fn plan(name: &str, text: &str, paths: &[String]) -> (ArchiveDrives, Vec<usize>) {
        let count = paths
            .iter()
            .position(|path| path.ends_with('/'))
            .unwrap_or(paths.len());
        let (paths, listed_folders) = paths.split_at(count);
        let files = Arc::new(Files::default());
        for folder in listed_folders {
            files.add_folder(folder);
        }
        for path in paths {
            let file = File {
                name: path.clone(),
                data: Arc::new(Mutex::new(Vec::new())),
                archive: true,
                stamp: (0, 0),
            };
            files
                .files
                .lock()
                .unwrap()
                .insert(path.to_ascii_lowercase(), file);
        }
        let layer = hostfs::add_layer(files.clone());
        let root = layer.root().to_path_buf();
        let parsed = config::parse(text, &root, None);
        let mut warnings: Vec<String> = parsed
            .warnings
            .into_iter()
            .filter(|w| is_drive_warning(w))
            .collect();
        let lines = drive_lines(text);
        let mut specs = Vec::new();
        let mut wanted = BTreeSet::new();
        let mut folders = BTreeMap::new();
        let mut unnamed_sheets = Vec::new();
        for mut spec in parsed.drives {
            let line = line_of(&lines, spec.drive);
            // The archive's own spelling, so that one file named in two
            // cases is one image to the drives.
            spec.path = spelled(&files, &root, &spec.path);
            for image in &mut spec.opts.more_images {
                *image = spelled(&files, &root, image);
            }
            let folder = hostfs::is_dir(&spec.path);
            let images: Vec<&PathBuf> = std::iter::once(&spec.path)
                .chain(&spec.opts.more_images)
                .collect();
            let shown = |path: &Path| inside(path, &root).unwrap_or_default();
            let refused = if spec.drive == DRIVE_C {
                Some(
                    "C: is the page's own disk, which the archive's files are copied to"
                        .to_string(),
                )
            } else if images.iter().any(|path| inside(path, &root).is_none()) {
                Some(
                    "the path is outside the archive; only its files and folders can be mounted"
                        .to_string(),
                )
            } else {
                images
                    .iter()
                    .find(|path| !hostfs::is_file(path) && !(folder && **path == &spec.path))
                    .map(|path| format!("the archive has no {}", shown(path)))
            };
            if let Some(reason) = refused {
                warnings.push(format!("[drives] {line}: {reason}"));
                continue;
            }
            if spec.opts.overlay.is_some() {
                let what = match folder {
                    true if spec.opts.kind != DriveKind::CdRom => {
                        "the drive's changes are kept as a ?dir= drive's are"
                    }
                    true => "a CD can't be written to",
                    false => "changes to the drive last for the visit",
                };
                warnings.push(format!("[drives] {line}: -overlay is left out: {what}"));
            }
            for image in std::iter::once(&spec.path).chain(&spec.opts.more_images) {
                let image_key = key(image);
                if folder && image == &spec.path {
                    folders.insert(image_key.clone(), shown(image));
                    for (i, path) in paths.iter().enumerate() {
                        if in_folder(&image_key, &path.to_ascii_lowercase()) {
                            wanted.insert(i);
                        }
                    }
                    continue;
                }
                if !is_sheet(&image_key) {
                    unnamed_sheets.push(image.clone());
                }
                for (i, path) in paths.iter().enumerate() {
                    if may_need(&image_key, &path.to_ascii_lowercase()) {
                        wanted.insert(i);
                    }
                }
            }
            specs.push(spec);
        }
        // The automount folder's drives, by their names: `mount` reads the
        // folder again with the sheets' contents, which tell a disc's
        // tracks from discs of their own.
        let mut automount = false;
        if let Some((folder, entries)) = automount::entries(&root) {
            for entry in &entries {
                let image = format!("{folder}/{}", entry.name).to_ascii_lowercase();
                if automount::drive_of_name(&entry.name, entry.is_dir).is_none() {
                    // A sheet that isn't a drive can still name a drive's
                    // file as its track, which the scan then leaves out.
                    if !entry.is_dir
                        && is_sheet(&entry.name)
                        && let Some(i) = paths.iter().position(|p| p.to_ascii_lowercase() == image)
                    {
                        wanted.insert(i);
                    }
                    continue;
                }
                automount = true;
                if entry.is_dir {
                    folders.insert(image.clone(), format!("{folder}/{}", entry.name));
                }
                for (i, path) in paths.iter().enumerate() {
                    let path = path.to_ascii_lowercase();
                    let needed = match entry.is_dir {
                        true => in_folder(&image, &path),
                        false => automount_needs(&image, &path),
                    };
                    if needed {
                        wanted.insert(i);
                    }
                }
            }
        }
        let mut auto = None;
        if !has_drives_section(text) && !automount {
            let outside: Vec<String> = paths.iter().filter(|p| !in_automount(p)).cloned().collect();
            match auto_image(&outside) {
                Ok(Some(image)) => {
                    let image = spelled(&files, &root, &root.join(&image));
                    let image_key = key(&image);
                    for (i, path) in paths.iter().enumerate() {
                        if may_need(&image_key, &path.to_ascii_lowercase()) {
                            wanted.insert(i);
                        }
                    }
                    auto = Some(image);
                }
                Ok(None) => {}
                Err(several) => warnings.push(format!(
                    "the archive has several disk or CD images ({}) and no [drives] \
                     section to name the ones to mount, so none is mounted and they are \
                     copied to C:",
                    several.join(", ")
                )),
            }
        }
        // Only the files handed over stay.
        let keep: BTreeSet<String> = wanted
            .iter()
            .map(|&i| paths[i].to_ascii_lowercase())
            .collect();
        files.files.lock().unwrap().retain(|k, _| keep.contains(k));
        let drives = ArchiveDrives {
            name: name.to_string(),
            files,
            layer,
            paths: paths.to_vec(),
            handed: wanted.clone(),
            unnamed_sheets,
            specs,
            lines,
            auto,
            automount,
            folders,
            kept: BTreeMap::new(),
            dirs: Vec::new(),
            warnings,
            drives: Vec::new(),
        };
        (drives, wanted.into_iter().collect())
    }

    /// The contents of the file `path`, one `plan` or `more` asked for,
    /// and its DOS time and date in the archive.
    pub fn add(&self, path: &str, data: Vec<u8>, stamp: (u16, u16)) {
        if let Some(file) = self
            .files
            .files
            .lock()
            .unwrap()
            .get_mut(&path.to_ascii_lowercase())
        {
            *file.data.lock().unwrap() = data;
            file.stamp = stamp;
        }
    }

    /// The indices in `plan`'s paths of more files the drives need, now
    /// that the files asked for are here: the files beside an image that
    /// the program reads as a CUE sheet by its contents
    /// (`cdrom::image::is_sheet`), as it reads `GAME.SHT`. Empty once
    /// none is left; the page hands these over with `add` and asks again.
    pub fn more(&mut self) -> Vec<usize> {
        let mut more = BTreeSet::new();
        for image in std::mem::take(&mut self.unnamed_sheets) {
            if !image_is_sheet(&image) {
                continue;
            }
            let image = key(&image);
            for (i, path) in self.paths.iter().enumerate() {
                if !self.handed.contains(&i) && sheet_needs(&image, &path.to_ascii_lowercase()) {
                    more.insert(i);
                }
            }
        }
        let mut files = self.files.files.lock().unwrap();
        for &i in &more {
            let path = &self.paths[i];
            files.insert(
                path.to_ascii_lowercase(),
                File {
                    name: path.clone(),
                    data: Arc::new(Mutex::new(Vec::new())),
                    archive: true,
                    stamp: (0, 0),
                },
            );
        }
        self.handed.extend(&more);
        more.into_iter().collect()
    }

    /// The folders in the archive that are drives (`/`-separated, from
    /// its top, "" for the top), whose changes the page keeps (`keep`).
    pub fn folders(&self) -> Vec<String> {
        self.folders.values().cloned().collect()
    }

    /// The changes `saved` that the page keeps by `scope` for the folder
    /// `folder` (one of `folders`), which its drive starts with.
    pub fn keep(&mut self, folder: &str, scope: &str, saved: Vec<Kept>) {
        let folder = folder.to_ascii_lowercase();
        self.kept.insert(folder, (scope.to_string(), saved));
    }

    /// Mount the drives, but not on the drives in `held`, which an earlier
    /// archive's images are in, or in `dirs`, the server directories
    /// (`?dir=`). Gives a message for each drive mounted, and the paths of
    /// the files the drives took (each image of a drive, the files a sheet
    /// keeps its tracks in, every disc's of a list, and a folder drive's
    /// files), which stay out of C:. The others are dropped. A folder that
    /// isn't a CD comes as a `DirDrive` that keeps its changes.
    pub fn mount(&mut self, cpu: &mut Cpu, held: &BTreeSet<u8>, dirs: &BTreeSet<u8>) -> Mounted {
        let mut out = Mounted::default();
        let mut taken: BTreeSet<String> = BTreeSet::new();
        for spec in std::mem::take(&mut self.specs) {
            let letter = drive_name(spec.drive);
            let line = line_of(&self.lines, spec.drive);
            if held.contains(&spec.drive) {
                self.warnings.push(format!(
                    "[drives] {line}: an earlier archive's image is in drive {letter}"
                ));
                continue;
            }
            if dirs.contains(&spec.drive) {
                self.warnings.push(format!(
                    "[drives] {line}: a directory on the server (?dir=) is drive {letter}"
                ));
                continue;
            }
            let mut opts = spec.opts;
            opts.overlay = None;
            if hostfs::is_dir(&spec.path) {
                match self.mount_folder(cpu, spec.drive, &spec.path, opts, &mut taken) {
                    Ok(message) => out.messages.push(message),
                    Err(e) => self.warnings.push(format!("[drives] {line}: {e}")),
                }
                continue;
            }
            let images: Vec<PathBuf> = std::iter::once(&spec.path)
                .chain(&opts.more_images)
                .cloned()
                .collect();
            match cpu.bus.mount_drive(spec.drive, &spec.path, opts, true) {
                Ok(_) => {
                    let name = self.shown(&spec.path).unwrap_or_default();
                    out.messages
                        .push(format!("{name} from {} is in drive {letter}", self.name));
                    for image in &images {
                        taken.insert(key(image));
                        taken.extend(track_files(image).iter().map(|file| key(file)));
                    }
                    self.drives.push(spec.drive);
                }
                Err(e) => {
                    // The paths in it as the archive's.
                    let e = e.replace(&*self.layer.root().to_string_lossy(), "");
                    self.warnings.push(format!("[drives] {line}: {e}"));
                }
            }
        }
        if std::mem::take(&mut self.automount) {
            self.mount_automount(cpu, held, dirs, &mut out.messages, &mut taken);
        }
        if let Some(image) = self.auto.take() {
            let name = self.shown(&image).unwrap_or_default();
            match self.mount_auto(cpu, &image) {
                Ok((drive, kind)) => {
                    out.messages.push(format!(
                        "{name} from {} is in drive {}, as the archive's {kind} image",
                        self.name,
                        drive_name(drive)
                    ));
                    taken.insert(key(&image));
                    taken.extend(track_files(&image).iter().map(|file| key(file)));
                    self.drives.push(drive);
                }
                Err(e) => {
                    let e = e.replace(&*self.layer.root().to_string_lossy(), "");
                    self.warnings.push(format!(
                        "{name} couldn't be mounted, so it is copied to C: ({e})"
                    ));
                }
            }
        }
        out.dirs = std::mem::take(&mut self.dirs);
        self.kept.clear();
        let mut files = self.files.files.lock().unwrap();
        files.retain(|k, file| !file.archive || taken.contains(k));
        out.taken = files
            .values()
            .filter(|file| file.archive)
            .map(|file| file.name.clone())
            .collect();
        out
    }

    /// Mount the archive's folder `path` as the drive `drive` with `opts`,
    /// as the program mounts a folder: a CD from the archive's files, and
    /// another drive over them with the changes the page keeps (`keep`),
    /// which goes in `self.dirs`. Adds its files to `taken`, and returns
    /// the message for it.
    fn mount_folder(
        &mut self,
        cpu: &mut Cpu,
        drive: u8,
        path: &Path,
        opts: MountOptions,
        taken: &mut BTreeSet<String>,
    ) -> Result<String, String> {
        let folder = key(path);
        let shown = self.folders.get(&folder).cloned().unwrap_or_else(|| folder.clone());
        let named = match shown.is_empty() {
            true => format!("The files of {}", self.name),
            false => format!("{shown} from {}", self.name),
        };
        let letter = drive_name(drive);
        let keys: Vec<String> = {
            let files = self.files.files.lock().unwrap();
            files
                .iter()
                .filter(|(k, file)| file.archive && in_folder(&folder, k))
                .map(|(k, _)| k.clone())
                .collect()
        };
        if opts.kind == DriveKind::CdRom {
            cpu.bus.mount_drive(drive, path, opts, true)?;
            taken.extend(keys);
            self.drives.push(drive);
            return Ok(format!("{named} is drive {letter}, a CD"));
        }
        // The folders and files below the folder, by their paths in it. A
        // game that saves in an empty folder needs it there.
        let at = if folder.is_empty() { 0 } else { folder.len() + 1 };
        let empty: Vec<String> = {
            let folders = self.files.folders.lock().unwrap();
            folders
                .iter()
                .filter(|(k, _)| in_folder(&folder, k))
                .map(|(_, name)| name[at..].to_string())
                .collect()
        };
        let files = self.files.files.lock().unwrap();
        let listed = keys
            .iter()
            .map(|k| {
                let file = &files[k];
                let len = file.data.lock().unwrap().len() as u64;
                (file.name[at..].to_string(), len, file.stamp)
            })
            .collect();
        // The contents stay in the layer, where an image drive may read
        // them too; the drive takes a copy of a file a program opens.
        let source = self.files.clone();
        let prefix = if folder.is_empty() { String::new() } else { format!("{folder}/") };
        let fetch: Fetch = Rc::new(move |path: &str| {
            let files = source.files.lock().unwrap();
            let file = files.get(&format!("{prefix}{}", path.to_ascii_lowercase()))?;
            Some(file.data.lock().unwrap().clone())
        });
        let server = Server::new(listed, empty, fetch);
        // Two drives can be the same folder: each starts with its changes,
        // as two drives of one `?dir=` directory do.
        let (scope, saved) = self
            .kept
            .get(&folder)
            .cloned()
            .unwrap_or_else(|| (format!("{}#{shown}", self.name), Vec::new()));
        let mut dir = DirDrive::new(&scope, server, Upper::restored(saved));
        dir.opts = opts;
        drop(files);
        dir.mount(cpu, drive)?;
        taken.extend(keys);
        self.drives.push(drive);
        self.dirs.push((drive, dir));
        let message = format!("{named} is drive {letter}");
        Ok(message)
    }

    /// Mount the drives of the archive's automount folder, as the program
    /// arranges them (`import::dosbox::arrange`): on the letters that no
    /// `[drives]` line names, and its C: in the first free drive from D:.
    /// `held` and `dirs` are `mount`'s. Adds to `mounted` and `taken` as
    /// `mount` does.
    fn mount_automount(
        &mut self,
        cpu: &mut Cpu,
        held: &BTreeSet<u8>,
        dirs: &BTreeSet<u8>,
        mounted: &mut Vec<String>,
        taken: &mut BTreeSet<String>,
    ) {
        let scan = automount::scan(self.layer.root());
        self.warnings.extend(scan.warnings.iter().cloned());
        let mut drives: Vec<automount::Mount> = scan.mounts;
        // C: last, so that it takes a letter that the others leave free.
        drives.sort_by_key(|m| m.drive == DRIVE_C);
        let wanted: BTreeSet<u8> = drives.iter().map(|m| m.drive).collect();
        for mount in drives {
            let name = self.shown(&mount.paths[0]).unwrap_or_default();
            let mut spec = mount.spec();
            if let Some(line) = self.lines.get(&spec.drive) {
                self.warnings.push(format!(
                    "{name} is left out: rust-dos.conf's [drives] mounts {} itself ({line})",
                    drive_name(spec.drive)
                ));
                continue;
            }
            if spec.drive == DRIVE_C {
                let disk = &cpu.bus.disk;
                let free = (DRIVE_D..DRIVE_Z).find(|&d| {
                    !disk.is_mounted(d)
                        && !held.contains(&d)
                        && !dirs.contains(&d)
                        && !wanted.contains(&d)
                        && !self.lines.contains_key(&d)
                });
                let Some(free) = free else {
                    self.warnings.push(format!(
                        "{name} is left out: C: is the page's own disk, and drives D: to Y: \
                         are all taken"
                    ));
                    continue;
                };
                self.warnings.push(format!(
                    "{name} is in drive {} because C: is the page's own disk, which the \
                     archive's other files are copied to",
                    drive_name(free)
                ));
                spec.drive = free;
            }
            let letter = drive_name(spec.drive);
            if held.contains(&spec.drive) {
                self.warnings.push(format!(
                    "{name} is left out: an earlier archive's image is in drive {letter}"
                ));
                continue;
            }
            if dirs.contains(&spec.drive) {
                self.warnings.push(format!(
                    "{name} is left out: a directory on the server (?dir=) is drive {letter}"
                ));
                continue;
            }
            if hostfs::is_dir(&spec.path) {
                match self.mount_folder(cpu, spec.drive, &spec.path, spec.opts, taken) {
                    Ok(message) => mounted.push(message),
                    Err(e) => self.warnings.push(format!(
                        "{name} couldn't be mounted, so its files are copied to C: ({e})"
                    )),
                }
                continue;
            }
            match cpu.bus.mount_drive(spec.drive, &spec.path, spec.opts, true) {
                Ok(_) => {
                    let message = match mount.paths.len() {
                        1 => format!("{name} from {} is in drive {letter}", self.name),
                        n => format!(
                            "{name} and {} more from {} are in drive {letter}; Ctrl+F4 \
                             changes the disk",
                            n - 1,
                            self.name
                        ),
                    };
                    mounted.push(message);
                    for image in &mount.paths {
                        taken.insert(key(image));
                        taken.extend(track_files(image).iter().map(|file| key(file)));
                    }
                    self.drives.push(spec.drive);
                }
                Err(e) => {
                    let e = e.replace(&*self.layer.root().to_string_lossy(), "");
                    self.warnings.push(format!(
                        "{name} couldn't be mounted, so it is copied to C: ({e})"
                    ));
                }
            }
        }
    }

    /// Mount the image `image` that `auto_image` picked, in the drive for
    /// its kind: a floppy in A: or B:, a CD or hard disk in the first
    /// drive from D: that nothing is in. Returns the drive and the kind's
    /// name.
    fn mount_auto(&self, cpu: &mut Cpu, image: &Path) -> Result<(u8, &'static str), String> {
        let opening = rust_dos::beside::Opening::as_around();
        let found = diskimage::detect(image, DriveKind::HardDisk)?;
        drop(opening);
        let (kind, name, drives) = match found {
            ImageKind::Cd => (DriveKind::CdRom, "CD", DRIVE_D..DRIVE_Z),
            ImageKind::Floppy => (DriveKind::Floppy, "floppy", 0..FLOPPY_DRIVES),
            ImageKind::HardDisk => (DriveKind::HardDisk, "hard disk", DRIVE_D..DRIVE_Z),
        };
        let disk = &cpu.bus.disk;
        let drive = drives
            .clone()
            .find(|&d| !disk.is_mounted(d))
            .ok_or_else(|| {
                let (first, last) = (drives.start, drives.end - 1);
                format!(
                    "drives {} to {} are all taken",
                    drive_name(first),
                    drive_name(last)
                )
            })?;
        let opts = MountOptions {
            kind,
            ..MountOptions::default()
        };
        cpu.bus.mount_drive(drive, image, opts, false)?;
        Ok((drive, name))
    }

    /// The path in the archive of `path`, if it is one of its files, in
    /// the case the archive has it.
    pub fn shown(&self, path: &Path) -> Option<String> {
        let rest = inside(path, self.layer.root())?;
        let files = self.files.files.lock().unwrap();
        Some(
            files
                .get(&rest.to_ascii_lowercase())
                .map_or(rest, |file| file.name.clone()),
        )
    }
}

/// Whether the image `image` may need the archive's file `path` (both
/// keys, lower case, from the archive's top): the image itself; a file
/// beside it with its name, such as its subchannel's `.sub`; and for a
/// sheet, the files in its folder and below, which may hold its tracks.
fn may_need(image: &str, path: &str) -> bool {
    let (folder, name) = image.rsplit_once('/').unwrap_or(("", image));
    let (path_folder, path_name) = path.rsplit_once('/').unwrap_or(("", path));
    let stem = |name: &str| {
        name.split_once('.')
            .map_or(name, |(stem, _)| stem)
            .to_string()
    };
    let sheet = Path::new(name)
        .extension()
        .is_some_and(|e| SHEETS.iter().any(|s| e.eq_ignore_ascii_case(s)));
    path == image
        || (path_folder == folder && stem(path_name) == stem(name))
        || (sheet && sheet_needs(image, path))
}

/// Whether the file `path` is in the folder `folder` or below it (both
/// keys, as `may_need` takes them; "" is the archive's top).
fn in_folder(folder: &str, path: &str) -> bool {
    folder.is_empty() || path.strip_prefix(folder).is_some_and(|rest| rest.starts_with('/'))
}

/// Whether the image `image`, which the program reads as a CUE sheet by
/// its contents, may need the archive's file `path` (both keys, as
/// `may_need` takes them): the files in its folder and below, which may
/// hold its tracks.
fn sheet_needs(image: &str, path: &str) -> bool {
    let folder = image.rsplit_once('/').map_or("", |(folder, _)| folder);
    path != image && in_folder(folder, path)
}

/// Whether the automount folder's image `image` may need the archive's
/// file `path` (both keys, as `may_need` takes them). A sheet there names
/// its tracks without folders, so it needs the files at the folder's top,
/// but not the systems for `os=` beside it, which can be large.
fn automount_needs(image: &str, path: &str) -> bool {
    let (folder, _) = image.rsplit_once('/').unwrap_or(("", image));
    let at_top = path
        .strip_prefix(&format!("{folder}/"))
        .is_some_and(|name| !name.contains('/'));
    let name = path.rsplit('/').next().unwrap_or(path);
    let stem = |name: &str| name.split_once('.').map_or(name, |(stem, _)| stem).to_string();
    let image_name = image.rsplit('/').next().unwrap_or(image);
    // A CloneCD descriptor's `d.img` is its own, by its name.
    let system = Path::new(path).extension().is_some_and(|e| {
        ["vhd", "img", "ima", "dosz", "zip", "7z"].iter().any(|s| e.eq_ignore_ascii_case(s))
    }) && stem(name) != stem(image_name);
    path == image || (may_need(image, path) && at_top && !system)
}

/// Whether the file `name` is a CUE sheet or a descriptor, which names
/// its tracks' files (`SHEETS`).
fn is_sheet(name: &str) -> bool {
    Path::new(name)
        .extension()
        .is_some_and(|e| SHEETS.iter().any(|s| e.eq_ignore_ascii_case(s)))
}

/// The drive letters that the automount folder of an archive with the
/// files and folders `paths` (as `ArchiveDrives::plan` takes them) takes
/// by its images' and folders' names: not its C:, which goes in a free
/// drive.
pub fn automount_drives(paths: &[String]) -> BTreeSet<u8> {
    paths
        .iter()
        .filter_map(|p| {
            let (top, rest) = p.split_once('/')?;
            if !top.eq_ignore_ascii_case(automount::FOLDER) {
                return None;
            }
            match rest.split_once('/') {
                Some((folder, _)) => automount::drive_of_name(folder, true),
                None => automount::drive_of_name(rest, false),
            }
        })
        .filter(|&d| d != DRIVE_C)
        .collect()
}

/// Whether `path`, from the archive's top, is in its automount folder.
fn in_automount(path: &str) -> bool {
    path.split_once('/')
        .is_some_and(|(top, _)| top.eq_ignore_ascii_case(automount::FOLDER))
}

/// The image to mount of an archive with the files `paths` whose
/// rust-dos.conf has no `[drives]`: a package's one loose disc image, as
/// the program picks it (`loose_image`). An archive of nothing but
/// images, the files beside them with their names and its rust-dos.conf
/// gets the pick from all its images (`pick_image`), as the program
/// mounts it for `D=game.zip`, so a `.bin` or `.img` alone goes in a
/// drive too. Err with the images when there are several.
fn auto_image(paths: &[String]) -> Result<Option<String>, Vec<String>> {
    match only_images(paths) {
        true => pick_image(paths),
        false => loose_image(paths),
    }
}

/// Whether the archive's files `paths` are only disk and CD images, the
/// files beside them with their names (a `.sub`, a CUE sheet's `.bin`),
/// the files a sheet's folder holds and a rust-dos.conf, with no
/// programs among them.
fn only_images(paths: &[String]) -> bool {
    let lower: Vec<String> = paths.iter().map(|p| p.to_ascii_lowercase()).collect();
    let images: Vec<&String> = lower
        .iter()
        .filter(|p| rust_dos::mount::is_image_name(Path::new(p.as_str())))
        .collect();
    !images.is_empty()
        && !has_programs(paths)
        && lower.iter().all(|path| {
            path == "rust-dos.conf"
                || path.ends_with("/rust-dos.conf")
                || images.iter().any(|image| may_need(image, path))
        })
}

/// Whether the configuration text `text` has a `[drives]` section.
fn has_drives_section(text: &str) -> bool {
    text.lines().map(str::trim).any(|line| {
        line.strip_prefix('[')
            .and_then(|rest| rest.strip_suffix(']'))
            .is_some_and(|name| name.trim().eq_ignore_ascii_case("drives"))
    })
}

/// `path` in the layer at `root`, with the name the archive gives the
/// file, in its case, where the archive has it.
fn spelled(files: &Files, root: &Path, path: &Path) -> PathBuf {
    match files.files.lock().unwrap().get(&key(path)) {
        Some(file) if inside(path, root).is_some() => root.join(&file.name),
        _ => path.to_path_buf(),
    }
}

/// The lines of the `[drives]` section of the configuration text `text`,
/// `D=CD/POOL.CUE`, by the drive each is for.
fn drive_lines(text: &str) -> BTreeMap<u8, String> {
    let mut lines = BTreeMap::new();
    let mut in_drives = false;
    for line in text.lines().map(str::trim) {
        if line.starts_with('[') && line.ends_with(']') {
            in_drives = line[1..line.len() - 1]
                .trim()
                .eq_ignore_ascii_case("drives");
        } else if in_drives
            && let Some((key, _)) = line.split_once('=')
            && let Some(drive) = parse_drive_name(key.trim())
        {
            lines.insert(drive, line.to_string());
        }
    }
    lines
}

/// The line of `drive`, or its name where the line gave another drive
/// (`-fs none` makes C: the disk mounted as 2).
fn line_of(lines: &BTreeMap<u8, String>, drive: u8) -> String {
    lines
        .get(&drive)
        .cloned()
        .unwrap_or_else(|| drive_name(drive))
}

/// The path in the archive that `path` names, `/`-separated, if it is in
/// the layer at `root`; None for a path outside it (`..` past the top, a
/// host path).
fn inside(path: &Path, root: &Path) -> Option<String> {
    let scheme = root.to_string_lossy();
    let scheme = scheme.split_once(':')?.0;
    let text = path.to_string_lossy();
    let (before, _) = text.split_once(':')?;
    if before != scheme {
        return None;
    }
    let rest = hostfs::layer_path(path);
    let parts_ok = rest
        .split('/')
        .all(|part| part != ".." && !part.contains(':'));
    parts_ok.then_some(rest)
}
