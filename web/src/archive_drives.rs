//! The drives a `?zip=` archive's rust-dos.conf names in `[drives]`: disk
//! and CD images in the archive, mounted from memory before DOS starts.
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
//! tracks' files. Once the drives are mounted, the files that no drive
//! took (`track_files`) are dropped (`mount`), and the page copies those
//! to C: as the archive's other files. A sheet with another extension,
//! which the program reads by its contents, isn't handed its tracks.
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
//! never looks in the folder. The folder's C: (`c.vhd`) goes in the
//! first free drive from D:, since C: is the page's own disk. Its
//! folders go to C: with the other files, as `[drives]` folders do.

use std::collections::{BTreeMap, BTreeSet};
use std::io::{self, Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use rust_dos::automount;
use rust_dos::cdrom::image::track_files;
use rust_dos::config;
use rust_dos::cpu::Cpu;
use rust_dos::disk::{
    DRIVE_C, DRIVE_D, DRIVE_Z, DriveKind, FLOPPY_DRIVES, MountOptions, drive_name, has_programs,
    image_of,
};
use rust_dos::diskimage::{self, ImageKind};
use rust_dos::hostfs::{self, Backend, Handle, Layer, Listed, Meta, Mode};
use rust_dos::mount::{MountSpec, parse_drive_name};

/// The images whose tracks are in other files, which go beside them.
const SHEETS: &[&str] = &["cue", "ins", "inst", "bdn", "ccd", "mds", "b5t", "b6t"];

/// The images that the automatic pick takes from among a game's files:
/// those whose extension only images have. Games keep their data in
/// `.bin`, `.img` and `.dsk` files too. GOG's sheets, `.ins` and `.inst`,
/// count only beside their `.gog` (`GOG_SHEETS`): InstallShield's scripts
/// and AdLib's instruments are `.ins` files too.
const SURE_IMAGES: &[&str] = &[
    "cue", "bdn", "ccd", "mds", "b5t", "b6t", "iso", "chd", "vhd",
];

/// GOG's CUE sheets, which name a `.gog` file with their own name.
const GOG_SHEETS: &[&str] = &["ins", "inst"];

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
}

/// The archive's files, by their paths in lower case.
#[derive(Default)]
struct Files {
    files: Mutex<BTreeMap<String, File>>,
    /// Folders made on the drives (an image's delta files may want one).
    folders: Mutex<BTreeSet<String>>,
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
            || self.folders.lock().unwrap().contains(key)
            || self
                .files
                .lock()
                .unwrap()
                .keys()
                .any(|k| k.starts_with(&prefix))
    }
}

impl Backend for Files {
    fn open(&self, path: &Path, mode: Mode) -> io::Result<Box<dyn Handle>> {
        let key = key(path);
        let mut files = self.files.lock().unwrap();
        let data = match files.get(&key) {
            Some(file) => file.data.clone(),
            None if mode.create => {
                let name = hostfs::layer_path(path);
                let data = Arc::new(Mutex::new(Vec::new()));
                files.insert(
                    key.clone(),
                    File {
                        name,
                        data: data.clone(),
                        archive: false,
                    },
                );
                data
            }
            None => return Err(not_found()),
        };
        if mode.truncate {
            data.lock().unwrap().clear();
        }
        Ok(Box::new(Open { data, pos: 0 }))
    }

    fn metadata(&self, path: &Path) -> io::Result<Meta> {
        let key = key(path);
        let len = self
            .files
            .lock()
            .unwrap()
            .get(&key)
            .map(|file| file.data.lock().unwrap().len() as u64);
        match len {
            Some(len) => Ok(Meta {
                is_dir: false,
                len,
                modified: None,
                readonly: false,
            }),
            None if self.is_folder(&key) => Ok(Meta {
                is_dir: true,
                len: 0,
                modified: None,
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
            .chain(folders.iter().map(|k| (k.as_str(), k.as_str(), None)));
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
        self.folders.lock().unwrap().insert(key(path));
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
            },
        );
        Ok(())
    }
}

/// A file opened on a drive.
struct Open {
    data: Arc<Mutex<Vec<u8>>>,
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
}

/// An archive's drives: its files, and the drives to mount from them.
pub struct ArchiveDrives {
    /// The archive's name, which the drives are shown under.
    pub name: String,
    files: Arc<Files>,
    layer: Layer,
    /// The drives to mount, once their files are there.
    specs: Vec<MountSpec>,
    /// The `[drives]` lines as the file has them, by drive.
    lines: BTreeMap<u8, String>,
    /// The image picked to mount without `[drives]` (`auto_image`).
    auto: Option<PathBuf>,
    /// Whether the archive's `automount` folder has drives, which `mount`
    /// reads once their files are there.
    automount: bool,
    /// The `[drives]` lines that can't be used, as the page shows them,
    /// and what kept the automatic pick from mounting an image (these
    /// don't start with `[drives]`).
    pub warnings: Vec<String>,
    /// The drives mounted from the archive.
    pub drives: Vec<u8>,
}

impl ArchiveDrives {
    /// Read the `[drives]` of the configuration text `text` against the
    /// archive `name` with the files `paths` (`/`-separated, from its
    /// top). Returns them, and the indices in `paths` of the files the
    /// drives need, for `add`.
    pub fn plan(name: &str, text: &str, paths: &[String]) -> (ArchiveDrives, Vec<usize>) {
        let files = Arc::new(Files::default());
        for path in paths {
            let file = File {
                name: path.clone(),
                data: Arc::new(Mutex::new(Vec::new())),
                archive: true,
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
        for mut spec in parsed.drives {
            let line = line_of(&lines, spec.drive);
            // The archive's own spelling, so that one file named in two
            // cases is one image to the drives.
            spec.path = spelled(&files, &root, &spec.path);
            for image in &mut spec.opts.more_images {
                *image = spelled(&files, &root, image);
            }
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
                    "the path is outside the archive; only disk and CD images in it can be mounted"
                        .to_string(),
                )
            } else if hostfs::is_dir(&spec.path) {
                Some(format!(
                    "{} is a folder; only disk and CD images in the archive can be mounted",
                    shown(&spec.path)
                ))
            } else {
                images
                    .iter()
                    .find(|path| !hostfs::is_file(path))
                    .map(|path| format!("the archive has no {}", shown(path)))
            };
            if let Some(reason) = refused {
                warnings.push(format!("[drives] {line}: {reason}"));
                continue;
            }
            if spec.opts.overlay.is_some() {
                warnings.push(format!(
                    "[drives] {line}: -overlay is left out: changes to the drive last for the visit"
                ));
            }
            if spec.opts.boot {
                warnings.push(format!(
                    "[drives] {line}: -boot is left out: the page starts its own DOS; \
                     BOOT starts the drive's system"
                ));
                spec.opts.boot = false;
            }
            for image in std::iter::once(&spec.path).chain(&spec.opts.more_images) {
                let image = key(image);
                for (i, path) in paths.iter().enumerate() {
                    if may_need(&image, &path.to_ascii_lowercase()) {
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
                    warnings.push(format!(
                        "{folder}/{} is a folder; only disk and CD images in the archive can \
                         be mounted, so its files are copied to C:",
                        entry.name
                    ));
                    continue;
                }
                for (i, path) in paths.iter().enumerate() {
                    if automount_needs(&image, &path.to_ascii_lowercase()) {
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
            specs,
            lines,
            auto,
            automount,
            warnings,
            drives: Vec::new(),
        };
        (drives, wanted.into_iter().collect())
    }

    /// The contents of the file `path`, one `plan` asked for.
    pub fn add(&self, path: &str, data: Vec<u8>) {
        if let Some(file) = self
            .files
            .files
            .lock()
            .unwrap()
            .get(&path.to_ascii_lowercase())
        {
            *file.data.lock().unwrap() = data;
        }
    }

    /// Mount the drives, but not on the drives in `held`, which an earlier
    /// archive's images are in, or in `dirs`, the server directories
    /// (`?dir=`). Returns a message for each drive mounted,
    /// and the paths of the files the drives took (each image of a drive,
    /// and the files a sheet keeps its tracks in, every disc's of a list),
    /// which stay out of C:. The others are dropped.
    pub fn mount(
        &mut self,
        cpu: &mut Cpu,
        held: &BTreeSet<u8>,
        dirs: &BTreeSet<u8>,
    ) -> (Vec<String>, Vec<String>) {
        let mut mounted = Vec::new();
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
            let images: Vec<PathBuf> = std::iter::once(&spec.path)
                .chain(&opts.more_images)
                .cloned()
                .collect();
            match cpu.bus.mount_drive(spec.drive, &spec.path, opts, true) {
                Ok(_) => {
                    let name = self.shown(&spec.path).unwrap_or_default();
                    mounted.push(format!("{name} from {} is in drive {letter}", self.name));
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
            self.mount_automount(cpu, held, dirs, &mut mounted, &mut taken);
        }
        if let Some(image) = self.auto.take() {
            let name = self.shown(&image).unwrap_or_default();
            match self.mount_auto(cpu, &image) {
                Ok((drive, kind)) => {
                    mounted.push(format!(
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
        let mut files = self.files.files.lock().unwrap();
        files.retain(|k, file| !file.archive || taken.contains(k));
        let names = files
            .values()
            .filter(|file| file.archive)
            .map(|file| file.name.clone())
            .collect();
        (mounted, names)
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
        let mut drives: Vec<automount::Mount> = scan
            .mounts
            .into_iter()
            // Its folders, which `plan` told of, aren't in the layer.
            .filter(|m| hostfs::is_file(&m.paths[0]))
            .collect();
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
        let found = diskimage::detect(image, DriveKind::HardDisk)?;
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
    let below = folder.is_empty() || path.starts_with(&format!("{folder}/"));
    path == image || (path_folder == folder && stem(path_name) == stem(name)) || (sheet && below)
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
/// files `paths` (from its top) takes by its images' names: not its
/// folders, which go to C:, nor its C:, which goes in a free drive.
pub fn automount_drives(paths: &[String]) -> BTreeSet<u8> {
    paths
        .iter()
        .filter_map(|p| {
            let (top, rest) = p.split_once('/')?;
            (top.eq_ignore_ascii_case(automount::FOLDER) && !rest.contains('/'))
                .then(|| automount::drive_of_name(rest, false))
                .flatten()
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
/// rust-dos.conf has no `[drives]`: the one the program mounts for
/// `D=game.zip` (`image_of`), from among the images `sure_images` lets
/// through. An archive of nothing but images, the files beside them with
/// their names and its rust-dos.conf gets the program's pick from all
/// its images, so a `.bin` or `.img` alone goes in a drive too. Err with
/// the images when there are several.
fn auto_image(paths: &[String]) -> Result<Option<String>, Vec<String>> {
    let images: Vec<String> = match only_images(paths) {
        true => paths.to_vec(),
        false => sure_images(paths),
    };
    if let Some(picked) = image_of(&images) {
        return Ok(Some(picked));
    }
    let several: Vec<String> = images
        .into_iter()
        .filter(|p| rust_dos::mount::is_image_name(Path::new(p)))
        .collect();
    match several.len() {
        0 | 1 => Ok(None),
        _ => Err(several),
    }
}

/// The files of `paths` that can only be disk or CD images: those with
/// an extension of `SURE_IMAGES`, and GOG's sheets beside a `.gog` with
/// their name. The program mounts nothing from an archive with programs
/// in it, whose files the drive then holds; here those go to C:, and an
/// image among a game's files is picked only from these, so that a data
/// file is never taken for one.
fn sure_images(paths: &[String]) -> Vec<String> {
    let has = |path: &str, list: &[&str]| {
        Path::new(path)
            .extension()
            .is_some_and(|e| list.iter().any(|s| e.eq_ignore_ascii_case(s)))
    };
    let lower: BTreeSet<String> = paths.iter().map(|p| p.to_ascii_lowercase()).collect();
    let gog_beside = |path: &str| {
        let stem = path.rsplit_once('.').map_or(path, |(stem, _)| stem);
        lower.contains(&format!("{stem}.gog").to_ascii_lowercase())
    };
    paths
        .iter()
        .filter(|p| has(p, SURE_IMAGES) || (has(p, GOG_SHEETS) && gog_beside(p)))
        .cloned()
        .collect()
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
