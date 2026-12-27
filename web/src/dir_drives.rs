//! Directories on the web server as drives (`?dir=`, see
//! `www/dirdrive.js`). The index lists the directory's files, and the
//! drive is a write overlay (`rust_dos::overlay`) over them: the server's
//! files are below, read and never written, and what programs change goes
//! to a folder held in memory above them, which the page keeps in the
//! browser's storage beside C:. A file is copied up at its first write; a
//! file deleted or renamed away below is hidden by its name in the upper
//! folder's list of deleted names (`overlay::DELETED`), which is a file
//! there like the others.
//!
//! Both are `hostfs` layers, so the drive is mounted as a folder is, with
//! `-overlay`, and the drives' code reaches it as it reaches a folder on
//! the host.
//!
//! A file's contents come from the server the first time a program opens
//! it (`fetch`, the page's synchronous download), unless the page fetched
//! them in the background before then (`Server::put`). They stay in memory
//! from then on.

use std::cell::{Cell, RefCell};
use std::collections::BTreeMap;
use std::io::{self, Read, Seek, SeekFrom, Write};
use std::path::Path;
use std::rc::Rc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::SystemTime;

use rust_dos::cpu::Cpu;
use rust_dos::disk::{MountOptions, dos_to_system_time};
use rust_dos::hostfs::{self, Backend, Handle, Layer, Listed, Meta, Mode};

/// Fetches a file's contents by its path in the index, or None if it
/// can't.
pub type Fetch = Rc<dyn Fn(&str) -> Option<Vec<u8>>>;

/// The date a folder of the server's has: the one the drives held in
/// memory give theirs, 1 January 2020.
const FOLDER_DATE: u16 = 0x5021;

/// The time every folder has (`FOLDER_DATE`).
pub fn folder_date() -> SystemTime {
    dos_to_system_time(0, FOLDER_DATE).unwrap_or(SystemTime::UNIX_EPOCH)
}

/// A path under a layer as the drives' maps key it: `/`-separated, in
/// lower case, "" for the root.
fn key(path: &Path) -> String {
    fold(&hostfs::layer_path(path))
}

fn fold(path: &str) -> String {
    path.to_ascii_lowercase()
}

/// The folder `a/b` is in, "" for one at the root.
fn parent(key: &str) -> &str {
    key.rsplit_once('/').map_or("", |(parent, _)| parent)
}

fn not_found() -> io::Error {
    io::Error::from(io::ErrorKind::NotFound)
}

fn read_only() -> io::Error {
    io::Error::new(
        io::ErrorKind::PermissionDenied,
        "the server's files are read-only",
    )
}

/// The names of a path in the index, without empty ones, `.` and `..`.
fn names(path: &str) -> Vec<&str> {
    path.split(['/', '\\'])
        .filter(|name| !name.is_empty() && *name != "." && *name != "..")
        .collect()
}

/// A file of the server's directory.
struct ServerFile {
    /// Its path in the index, which `fetch` is asked for.
    path: String,
    size: u64,
    modified: SystemTime,
    data: RefCell<Option<Arc<[u8]>>>,
}

/// The server's directory, as its index lists it: the layer below.
pub struct Server {
    files: BTreeMap<String, ServerFile>,
    /// Each folder's entries, by the folder's key; the root's is "".
    folders: BTreeMap<String, Vec<Listed>>,
    folder_time: SystemTime,
    fetch: Fetch,
    /// The files fetched when a program opened them.
    fetched: Cell<u32>,
}

impl Server {
    /// The directory that `files` (index path, size, DOS time and date)
    /// and the empty folders `dirs` make. A path listed twice, in any
    /// case, is the first one.
    pub fn new(files: Vec<(String, u64, (u16, u16))>, dirs: Vec<String>, fetch: Fetch) -> Server {
        let folder_time = folder_date();
        let mut server = Server {
            files: BTreeMap::new(),
            folders: BTreeMap::from([(String::new(), Vec::new())]),
            folder_time,
            fetch,
            fetched: Cell::new(0),
        };
        for (path, size, (time, date)) in files {
            let names = names(&path);
            let Some((leaf, dirs)) = names.split_last() else {
                continue;
            };
            let at = server.add_folders(dirs);
            let key = fold(&names.join("/"));
            if server.files.contains_key(&key) || server.folders.contains_key(&key) {
                continue;
            }
            let modified = dos_to_system_time(time, date).unwrap_or(folder_time);
            server.folders.entry(at).or_default().push(Listed {
                name: (*leaf).into(),
                is_dir: false,
                len: Some(size),
            });
            server.files.insert(
                key,
                ServerFile {
                    path,
                    size,
                    modified,
                    data: RefCell::new(None),
                },
            );
        }
        for dir in dirs {
            server.add_folders(&names(&dir));
        }
        server
    }

    /// Add the folders `names` and those they are in. Returns the key of
    /// the last one. A name that a file has already stays the file's.
    fn add_folders(&mut self, names: &[&str]) -> String {
        let mut at = String::new();
        for name in names {
            let key = if at.is_empty() {
                fold(name)
            } else {
                format!("{at}/{}", fold(name))
            };
            if self.files.contains_key(&key) {
                break;
            }
            if !self.folders.contains_key(&key) {
                self.folders.insert(key.clone(), Vec::new());
                self.folders.entry(at.clone()).or_default().push(Listed {
                    name: (*name).into(),
                    is_dir: true,
                    len: None,
                });
            }
            at = key;
        }
        at
    }

    /// The number of files the index lists.
    pub fn len(&self) -> usize {
        self.files.len()
    }

    /// Whether the contents of the file at `path` in the index are here,
    /// downloaded already, or there is no such file.
    pub fn has(&self, path: &str) -> bool {
        self.files
            .get(&fold(&names(path).join("/")))
            .is_none_or(|file| file.data.borrow().is_some())
    }

    /// The contents of the file at `path` in the index, fetched in the
    /// background: kept unless a program's open fetched them first.
    /// Returns whether they were kept.
    pub fn put(&self, path: &str, data: Vec<u8>) -> bool {
        let Some(file) = self.files.get(&fold(&names(path).join("/"))) else {
            return false;
        };
        let mut held = file.data.borrow_mut();
        if held.is_some() {
            return false;
        }
        *held = Some(data.into());
        true
    }

    /// How many files a program's open had to fetch.
    pub fn fetched(&self) -> u32 {
        self.fetched.get()
    }

    fn data(&self, file: &ServerFile) -> io::Result<Arc<[u8]>> {
        if let Some(data) = &*file.data.borrow() {
            return Ok(data.clone());
        }
        let data: Arc<[u8]> = (self.fetch)(&file.path)
            .ok_or_else(|| io::Error::other(format!("{} couldn't be downloaded", file.path)))?
            .into();
        self.fetched.set(self.fetched.get() + 1);
        *file.data.borrow_mut() = Some(data.clone());
        Ok(data)
    }
}

impl Backend for Server {
    fn open(&self, path: &Path, mode: Mode) -> io::Result<Box<dyn Handle>> {
        if mode.write || mode.create || mode.truncate {
            return Err(read_only());
        }
        let file = self.files.get(&key(path)).ok_or_else(not_found)?;
        Ok(Box::new(Bytes {
            data: self.data(file)?,
            modified: file.modified,
            pos: 0,
        }))
    }

    fn metadata(&self, path: &Path) -> io::Result<Meta> {
        let key = key(path);
        if let Some(file) = self.files.get(&key) {
            let len = file
                .data
                .borrow()
                .as_ref()
                .map_or(file.size, |data| data.len() as u64);
            return Ok(Meta {
                is_dir: false,
                len,
                modified: Some(file.modified),
                readonly: false,
            });
        }
        if self.folders.contains_key(&key) {
            return Ok(Meta {
                is_dir: true,
                len: 0,
                modified: Some(self.folder_time),
                readonly: false,
            });
        }
        Err(not_found())
    }

    fn read_dir(&self, path: &Path) -> io::Result<Vec<Listed>> {
        let key = key(path);
        let mut listed = self.folders.get(&key).ok_or_else(not_found)?.clone();
        // The sizes of the files fetched already, which may differ from
        // the index's.
        for entry in listed.iter_mut().filter(|entry| !entry.is_dir) {
            let name = fold(&entry.name.to_string_lossy());
            let at = if key.is_empty() {
                name
            } else {
                format!("{key}/{name}")
            };
            if let Some(file) = self.files.get(&at) {
                entry.len = Some(
                    file.data
                        .borrow()
                        .as_ref()
                        .map_or(file.size, |d| d.len() as u64),
                );
            }
        }
        Ok(listed)
    }

    fn create_dir(&self, _path: &Path) -> io::Result<()> {
        Err(read_only())
    }

    fn remove_file(&self, _path: &Path) -> io::Result<()> {
        Err(read_only())
    }

    fn remove_dir(&self, _path: &Path) -> io::Result<()> {
        Err(read_only())
    }

    fn rename(&self, _from: &Path, _to: &Path) -> io::Result<()> {
        Err(read_only())
    }

    /// The same time for every folder: the server's files don't change
    /// while the drive is mounted, so the drives keep what they read of
    /// a folder (`host_dir.rs`) until the guest changes something.
    fn folder_time(&self, path: &Path) -> Option<SystemTime> {
        self.folders
            .contains_key(&key(path))
            .then_some(self.folder_time)
    }
}

/// A file of the server's, opened to read.
struct Bytes {
    data: Arc<[u8]>,
    modified: SystemTime,
    pos: u64,
}

impl Read for Bytes {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        let at = (self.pos as usize).min(self.data.len());
        let n = buf.len().min(self.data.len() - at);
        buf[..n].copy_from_slice(&self.data[at..at + n]);
        self.pos += n as u64;
        Ok(n)
    }
}

impl Write for Bytes {
    fn write(&mut self, _buf: &[u8]) -> io::Result<usize> {
        Err(read_only())
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

impl Seek for Bytes {
    fn seek(&mut self, pos: SeekFrom) -> io::Result<u64> {
        self.pos = seek(self.pos, self.data.len() as u64, pos)?;
        Ok(self.pos)
    }
}

impl Handle for Bytes {
    fn len(&mut self) -> io::Result<u64> {
        Ok(self.data.len() as u64)
    }

    fn set_len(&mut self, _len: u64) -> io::Result<()> {
        Err(read_only())
    }

    /// The date in the index, which a drive mounted `-ro` gives a program
    /// from here: without an overlay, nothing else has it.
    fn modified(&mut self) -> Option<SystemTime> {
        Some(self.modified)
    }
}

fn seek(pos: u64, len: u64, to: SeekFrom) -> io::Result<u64> {
    let to = match to {
        SeekFrom::Start(at) => at as i128,
        SeekFrom::End(by) => len as i128 + by as i128,
        SeekFrom::Current(by) => pos as i128 + by as i128,
    };
    u64::try_from(to).map_err(|_| io::Error::from(io::ErrorKind::InvalidInput))
}

/// A file of the upper folder. Its handles share its contents and date,
/// and count their changes in `version`.
#[derive(Clone)]
struct UpperFile {
    /// Tells this file apart from every other the drives made, for
    /// `changes`, as long as the program runs.
    id: u64,
    /// Its path as it was made, `/`-separated.
    name: String,
    data: Arc<Mutex<Vec<u8>>>,
    modified: Arc<Mutex<SystemTime>>,
    version: Arc<AtomicU64>,
}

impl UpperFile {
    fn new(name: String, data: Vec<u8>, modified: SystemTime) -> UpperFile {
        static NEXT: AtomicU64 = AtomicU64::new(1);
        UpperFile {
            id: NEXT.fetch_add(1, Ordering::Relaxed),
            name,
            data: Arc::new(Mutex::new(data)),
            modified: Arc::new(Mutex::new(modified)),
            version: Arc::new(AtomicU64::new(0)),
        }
    }

    /// What tells this file's state apart from another's: which file it
    /// is, and the number of its handles' changes.
    fn stamp(&self) -> Stamp {
        Stamp::File(self.id, self.version.load(Ordering::Relaxed))
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
enum Stamp {
    File(u64, u64),
    Folder,
}

/// A file or folder of the upper folder, as the page keeps it.
#[derive(Clone, Debug, PartialEq)]
pub struct Kept {
    /// Its path as it was made, `/`-separated.
    pub name: String,
    /// A file's contents and date (milliseconds since 1970); None for a
    /// folder.
    pub file: Option<(Vec<u8>, f64)>,
}

/// A change to the upper folder since the page last took them
/// (`Upper::changes`): the entry's key (its path in lower case), and what
/// is there now, None where nothing is.
#[derive(Clone, Debug, PartialEq)]
pub struct Change {
    pub key: String,
    pub now: Option<Kept>,
}

/// The upper folder: the drive's changes, held in memory. Names match in
/// any case, as on DOS.
#[derive(Default)]
pub struct Upper {
    files: RefCell<BTreeMap<String, UpperFile>>,
    /// The folders, by key, with their paths as they were made.
    folders: RefCell<BTreeMap<String, String>>,
    /// What the page has, by key, with the path it has it by.
    saved: RefCell<BTreeMap<String, (String, Stamp)>>,
}

fn millis(time: SystemTime) -> f64 {
    match time.duration_since(SystemTime::UNIX_EPOCH) {
        Ok(since) => since.as_millis() as f64,
        Err(before) => -(before.duration().as_millis() as f64),
    }
}

/// The time `ms` milliseconds after 1970, kept within the years DOS has
/// (1980 to 2107), which an export from anywhere may lie outside of.
fn from_millis(ms: f64) -> SystemTime {
    let ms = if ms.is_finite() {
        ms.clamp(DOS_FIRST_MS, DOS_LAST_MS)
    } else {
        DOS_FIRST_MS
    };
    let at = std::time::Duration::from_millis(ms.abs() as u64);
    if ms < 0.0 {
        SystemTime::UNIX_EPOCH - at
    } else {
        SystemTime::UNIX_EPOCH + at
    }
}

/// 1 January 1980 and 31 December 2107, in milliseconds after 1970.
const DOS_FIRST_MS: f64 = 315_532_800_000.0;
const DOS_LAST_MS: f64 = 4_354_819_199_000.0;

/// The time now, for what the drive makes.
fn now() -> SystemTime {
    rust_dos::hosttime::now().into()
}

impl Upper {
    /// The upper folder with the entries the page kept, which count as
    /// saved.
    pub fn restored(saved: Vec<Kept>) -> Upper {
        let upper = Upper::default();
        for entry in saved {
            let key = fold(&entry.name);
            if key.is_empty() {
                continue;
            }
            let stamp = match entry.file {
                Some((data, ms)) => {
                    let file = UpperFile::new(entry.name.clone(), data, from_millis(ms));
                    let stamp = file.stamp();
                    upper.files.borrow_mut().insert(key.clone(), file);
                    stamp
                }
                None => {
                    upper
                        .folders
                        .borrow_mut()
                        .insert(key.clone(), entry.name.clone());
                    Stamp::Folder
                }
            };
            upper.saved.borrow_mut().insert(key, (entry.name, stamp));
        }
        upper
    }

    /// What changed since the last call (or `restored`), which then counts
    /// as saved.
    pub fn changes(&self) -> Vec<Change> {
        let mut now: BTreeMap<String, (String, Stamp)> = BTreeMap::new();
        for (key, file) in self.files.borrow().iter() {
            now.insert(key.clone(), (file.name.clone(), file.stamp()));
        }
        for (key, name) in self.folders.borrow().iter() {
            now.insert(key.clone(), (name.clone(), Stamp::Folder));
        }
        let mut saved = self.saved.borrow_mut();
        let mut changes = Vec::new();
        for key in saved.keys() {
            if !now.contains_key(key) {
                changes.push(Change {
                    key: key.clone(),
                    now: None,
                });
            }
        }
        let files = self.files.borrow();
        for (key, entry) in &now {
            if saved.get(key) == Some(entry) {
                continue;
            }
            let file = files.get(key).map(|file| {
                (
                    file.data.lock().unwrap().clone(),
                    millis(*file.modified.lock().unwrap()),
                )
            });
            changes.push(Change {
                key: key.clone(),
                now: Some(Kept {
                    name: entry.0.clone(),
                    file,
                }),
            });
        }
        *saved = now;
        changes
    }

    /// What the upper folder holds now, files and folders, as the page
    /// keeps them, in the order of their keys.
    pub fn entries(&self) -> Vec<Kept> {
        let files = self.files.borrow();
        let folders = self.folders.borrow();
        let mut all: BTreeMap<&String, Kept> = BTreeMap::new();
        for (key, file) in files.iter() {
            let data = file.data.lock().unwrap().clone();
            let time = millis(*file.modified.lock().unwrap());
            all.insert(
                key,
                Kept {
                    name: file.name.clone(),
                    file: Some((data, time)),
                },
            );
        }
        for (key, name) in folders.iter() {
            all.insert(
                key,
                Kept {
                    name: name.clone(),
                    file: None,
                },
            );
        }
        all.into_values().collect()
    }

    /// The upper folder with `entries` in place of what `old` holds. The
    /// page has what `old` held when its changes were last taken, so the
    /// next `changes` gives the differences, for the page to keep.
    pub fn replacing(old: &Upper, entries: Vec<Kept>) -> Upper {
        let upper = Upper::restored(entries);
        *upper.saved.borrow_mut() = old.saved.borrow().clone();
        upper
    }

    /// Whether `key` is a folder: the root, a folder made, or one that
    /// something is in.
    fn is_folder(&self, key: &str) -> bool {
        if key.is_empty() || self.folders.borrow().contains_key(key) {
            return true;
        }
        let prefix = format!("{key}/");
        self.files.borrow().keys().any(|k| k.starts_with(&prefix))
            || self.folders.borrow().keys().any(|k| k.starts_with(&prefix))
    }
}

impl Backend for Upper {
    /// The same time for every folder, as the server's have: all the
    /// changes here are the guest's, which the drives see at once.
    fn folder_time(&self, path: &Path) -> Option<SystemTime> {
        self.is_folder(&key(path)).then(folder_date)
    }

    fn open(&self, path: &Path, mode: Mode) -> io::Result<Box<dyn Handle>> {
        let key = key(path);
        let found = self.files.borrow().get(&key).cloned();
        let file = match found {
            Some(file) => file,
            None if mode.create => {
                if !self.is_folder(parent(&key)) {
                    return Err(not_found());
                }
                if self.folders.borrow().contains_key(&key) {
                    return Err(io::Error::from(io::ErrorKind::IsADirectory));
                }
                let file = UpperFile::new(hostfs::layer_path(path), Vec::new(), now());
                self.files.borrow_mut().insert(key, file.clone());
                file
            }
            None => return Err(not_found()),
        };
        if mode.truncate && (mode.write || mode.create) {
            file.data.lock().unwrap().clear();
            file.version.fetch_add(1, Ordering::Relaxed);
        }
        Ok(Box::new(Open { file, pos: 0 }))
    }

    fn metadata(&self, path: &Path) -> io::Result<Meta> {
        let key = key(path);
        if let Some(file) = self.files.borrow().get(&key) {
            return Ok(Meta {
                is_dir: false,
                len: file.data.lock().unwrap().len() as u64,
                modified: Some(*file.modified.lock().unwrap()),
                readonly: false,
            });
        }
        if self.is_folder(&key) {
            return Ok(Meta {
                is_dir: true,
                len: 0,
                modified: Some(folder_date()),
                readonly: false,
            });
        }
        Err(not_found())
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
        let files = self.files.borrow();
        let folders = self.folders.borrow();
        let entries = files
            .iter()
            .map(|(k, f)| (k, &f.name, Some(f.data.lock().unwrap().len() as u64)))
            .chain(folders.iter().map(|(k, name)| (k, name, None)));
        for (k, name, len) in entries {
            let Some(rest) = k.strip_prefix(&prefix) else {
                continue;
            };
            if rest.is_empty() {
                continue;
            }
            let depth = prefix.matches('/').count();
            let shown = name.split('/').nth(depth).unwrap_or(rest);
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
        let key = key(path);
        if self.files.borrow().contains_key(&key) || self.is_folder(&key) {
            return Err(io::Error::from(io::ErrorKind::AlreadyExists));
        }
        if !self.is_folder(parent(&key)) {
            return Err(not_found());
        }
        self.folders
            .borrow_mut()
            .insert(key, hostfs::layer_path(path));
        Ok(())
    }

    fn remove_file(&self, path: &Path) -> io::Result<()> {
        self.files
            .borrow_mut()
            .remove(&key(path))
            .map(|_| ())
            .ok_or_else(not_found)
    }

    fn remove_dir(&self, path: &Path) -> io::Result<()> {
        let key = key(path);
        if !self.is_folder(&key) || key.is_empty() {
            return Err(not_found());
        }
        let prefix = format!("{key}/");
        if self.files.borrow().keys().any(|k| k.starts_with(&prefix))
            || self.folders.borrow().keys().any(|k| k.starts_with(&prefix))
        {
            return Err(io::Error::from(io::ErrorKind::DirectoryNotEmpty));
        }
        self.folders.borrow_mut().remove(&key);
        Ok(())
    }

    fn rename(&self, from: &Path, to: &Path) -> io::Result<()> {
        let (old, new) = (key(from), key(to));
        let new_name = hostfs::layer_path(to);
        if !self.is_folder(parent(&new)) {
            return Err(not_found());
        }
        let mut files = self.files.borrow_mut();
        if let Some(mut file) = files.remove(&old) {
            file.name = new_name;
            files.insert(new, file);
            return Ok(());
        }
        drop(files);
        if old.is_empty() || !self.is_folder(&old) {
            return Err(not_found());
        }
        if new == old || new.starts_with(&format!("{old}/")) {
            // A folder renamed to its own name in another case moves on;
            // one into itself can't.
            if new != old {
                return Err(io::Error::from(io::ErrorKind::InvalidInput));
            }
        } else if self.files.borrow().contains_key(&new) || self.is_folder(&new) {
            return Err(io::Error::from(io::ErrorKind::AlreadyExists));
        }
        // The folder, and everything in it, by the new path.
        let inside = format!("{old}/");
        let moved = |k: &str, name: &str| -> (String, String) {
            let rest_key = &k[old.len()..];
            let rest_name = name.get(old.len()..).unwrap_or_default();
            (format!("{new}{rest_key}"), format!("{new_name}{rest_name}"))
        };
        let mut files = self.files.borrow_mut();
        let keys: Vec<String> = files
            .keys()
            .filter(|k| k.starts_with(&inside))
            .cloned()
            .collect();
        for k in keys {
            let mut file = files.remove(&k).unwrap();
            let (k, name) = moved(&k, &file.name);
            file.name = name;
            files.insert(k, file);
        }
        let mut folders = self.folders.borrow_mut();
        let keys: Vec<String> = folders
            .keys()
            .filter(|k| **k == old || k.starts_with(&inside))
            .cloned()
            .collect();
        let made = folders.contains_key(&old);
        for k in keys {
            let name = folders.remove(&k).unwrap();
            let (k, name) = moved(&k, &name);
            folders.insert(k, name);
        }
        if !made {
            folders.insert(new, new_name);
        }
        Ok(())
    }
}

/// A file of the upper folder, opened.
struct Open {
    file: UpperFile,
    pos: u64,
}

impl Open {
    fn changed(&self) {
        self.file.version.fetch_add(1, Ordering::Relaxed);
    }
}

impl Read for Open {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        let data = self.file.data.lock().unwrap();
        let at = (self.pos as usize).min(data.len());
        let n = buf.len().min(data.len() - at);
        buf[..n].copy_from_slice(&data[at..at + n]);
        self.pos += n as u64;
        Ok(n)
    }
}

impl Write for Open {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        {
            let mut data = self.file.data.lock().unwrap();
            let at = self.pos as usize;
            if data.len() < at + buf.len() {
                data.resize(at + buf.len(), 0);
            }
            data[at..at + buf.len()].copy_from_slice(buf);
        }
        self.pos += buf.len() as u64;
        self.changed();
        Ok(buf.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

impl Seek for Open {
    fn seek(&mut self, pos: SeekFrom) -> io::Result<u64> {
        let len = self.file.data.lock().unwrap().len() as u64;
        self.pos = seek(self.pos, len, pos)?;
        Ok(self.pos)
    }
}

impl Handle for Open {
    fn len(&mut self) -> io::Result<u64> {
        Ok(self.file.data.lock().unwrap().len() as u64)
    }

    fn set_len(&mut self, len: u64) -> io::Result<()> {
        self.file.data.lock().unwrap().resize(len as usize, 0);
        self.changed();
        Ok(())
    }

    fn modified(&mut self) -> Option<SystemTime> {
        Some(*self.file.modified.lock().unwrap())
    }

    fn set_modified(&mut self, time: SystemTime) -> io::Result<()> {
        *self.file.modified.lock().unwrap() = time;
        self.changed();
        Ok(())
    }
}

/// A server directory's drive, or an archive's folder drive
/// (`ArchiveDrives`): its two layers, which live as long as the drive.
pub struct DirDrive {
    /// What the page keeps the drive's changes by: the directory's
    /// address, or the archive's with the folder's path.
    pub scope: String,
    /// What the drive is mounted with (its label, a `[drives]` line's
    /// type and options), but for the layers.
    pub opts: MountOptions,
    pub server: Arc<Server>,
    pub upper: Arc<Upper>,
    pub lower_layer: Layer,
    pub upper_layer: Layer,
}

impl DirDrive {
    /// The layers of `server` and of `upper`.
    #[allow(clippy::arc_with_non_send_sync)]
    pub fn new(scope: &str, server: Server, upper: Upper) -> DirDrive {
        DirDrive::over(scope, Arc::new(server), upper)
    }

    /// The layers of `server`, which another drive may share, and of
    /// `upper`.
    #[allow(clippy::arc_with_non_send_sync)]
    pub fn over(scope: &str, server: Arc<Server>, upper: Upper) -> DirDrive {
        let upper = Arc::new(upper);
        DirDrive {
            scope: scope.to_string(),
            opts: MountOptions::default(),
            lower_layer: hostfs::add_layer(server.clone()),
            upper_layer: hostfs::add_layer(upper.clone()),
            server,
            upper,
        }
    }

    /// Mount the layers as the drive `drive`: the files below, the
    /// changes over them, and not shared with a booted system as a disk.
    pub fn mount(&self, cpu: &mut Cpu, drive: u8) -> Result<(), String> {
        let opts = MountOptions {
            overlay: Some(self.upper_layer.root().to_path_buf()),
            share: Some(false),
            ..self.opts.clone()
        };
        cpu.bus
            .mount_drive(drive, self.lower_layer.root(), opts, true)?;
        cpu.bus.sync_drive_bda();
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn write(upper: &Upper, path: &str, data: &[u8]) {
        let mode = Mode {
            write: true,
            create: true,
            truncate: true,
            ..Mode::default()
        };
        let mut file = upper.open(Path::new(path), mode).unwrap();
        file.write_all(data).unwrap();
    }

    /// A file deleted and made again with the same contents between two
    /// saves is a change: the page must store it again, though its new
    /// contents may sit where the old ones did in memory.
    #[test]
    fn a_file_made_again_is_a_change() {
        let upper = Upper::default();
        write(&upper, "x:/SAVE.DAT", b"one");
        assert_eq!(upper.changes().len(), 1);
        for _ in 0..50 {
            upper.remove_file(Path::new("x:/SAVE.DAT")).unwrap();
            write(&upper, "x:/SAVE.DAT", b"one");
            let changes = upper.changes();
            assert_eq!(changes.len(), 1, "{changes:?}");
            assert_eq!(changes[0].key, "save.dat");
        }
    }

    /// A file made in a folder that only the files kept in it make (no
    /// record of its own) is made there, without the upper folder's maps
    /// being borrowed twice.
    #[test]
    fn a_file_goes_in_a_folder_its_files_make() {
        let upper = Upper::restored(vec![Kept {
            name: "SAVES/ONE.SAV".to_string(),
            file: Some((b"1".to_vec(), 0.0)),
        }]);
        write(&upper, "x:/SAVES/TWO.SAV", b"2");
        let names: Vec<_> = upper
            .read_dir(Path::new("x:/saves"))
            .unwrap()
            .into_iter()
            .map(|e| e.name.into_string().unwrap())
            .collect();
        assert_eq!(names, ["ONE.SAV", "TWO.SAV"]);
    }
}
