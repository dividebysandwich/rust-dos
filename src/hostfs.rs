//! The host's files, as the drives, images and content reach them: through
//! `std::fs`, or, for paths `std::fs` can't open, through a backend the
//! embedding program installs. The libretro core installs the frontend's
//! VFS there, for Android's `saf://` and `content://` paths.
//!
//! A path is the backend's when it starts with a scheme, `name://`, and a
//! backend is installed on the thread. Others go to `std::fs` as before.
//! The backend's files have no dates or read-only flags; `modified` is
//! None for them, and setting either does nothing.
//!
//! A layer (`add_layer`) is a backend of its own, with a root of its own,
//! `layerN:/`: a drive's write overlay (`overlay`) is one. Its paths go
//! to it whatever backend the thread has.

use std::cell::RefCell;
use std::ffi::{OsStr, OsString};
use std::fs;
use std::io::{self, Read, Seek, SeekFrom, Write};
use std::path::{Component, Path, PathBuf, Prefix};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::SystemTime;

/// How a file is opened, as `std::fs::OpenOptions` has it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Mode {
    pub read: bool,
    pub write: bool,
    pub create: bool,
    pub truncate: bool,
}

/// What a path is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Meta {
    pub is_dir: bool,
    pub len: u64,
    /// None where the backend doesn't know.
    pub modified: Option<SystemTime>,
    pub readonly: bool,
}

impl Meta {
    pub fn is_file(&self) -> bool {
        !self.is_dir
    }
}

/// A name in a backend's folder (`Backend::read_dir`): whether it is a
/// folder, and a file's size where the listing gave it without another
/// call, as `DirEntry::len` has it.
#[derive(Clone, Debug)]
pub struct Listed {
    pub name: OsString,
    pub is_dir: bool,
    pub len: Option<u64>,
}

/// An entry of a folder.
#[derive(Clone, Debug)]
pub struct DirEntry {
    pub name: OsString,
    pub path: PathBuf,
    /// Whether it is a folder; a link to one isn't (`metadata` follows
    /// links).
    pub is_dir: bool,
    /// Whether it is a link, a junction among them.
    pub is_link: bool,
    /// Its size, where it is a file (not a link) and the listing gave the
    /// size without another call: on Windows, which lists names with
    /// their sizes, and in an archive, whose entries have them, under an
    /// overlay too (`Backend::read_dir`). None elsewhere, where
    /// `metadata` tells it. NTFS may leave out what a handle still open
    /// wrote, so for a file open for writing `metadata` is the one to
    /// ask.
    pub len: Option<u64>,
}

impl DirEntry {
    pub fn file_name(&self) -> OsString {
        self.name.clone()
    }

    pub fn path(&self) -> PathBuf {
        self.path.clone()
    }

    pub fn metadata(&self) -> io::Result<Meta> {
        metadata(&self.path)
    }
}

/// A file's time besides its last change, which INT 21h AX=5704h to
/// 5707h read and set.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Stamp {
    /// When it was last opened.
    Accessed,
    /// When it was made.
    Created,
}

/// A file the backend opened.
#[allow(clippy::len_without_is_empty)]
pub trait Handle: Read + Write + Seek + Send + Sync {
    fn len(&mut self) -> io::Result<u64>;
    fn set_len(&mut self, len: u64) -> io::Result<()>;
    /// The file's date, where the backend has one.
    fn modified(&mut self) -> Option<SystemTime> {
        None
    }
    fn set_modified(&mut self, _time: SystemTime) -> io::Result<()> {
        Ok(())
    }
}

/// The files of the paths with a scheme.
pub trait Backend {
    fn open(&self, path: &Path, mode: Mode) -> io::Result<Box<dyn Handle>>;
    fn metadata(&self, path: &Path) -> io::Result<Meta>;
    /// The names in a folder, which are folders, and the files' sizes
    /// where the listing has them.
    fn read_dir(&self, path: &Path) -> io::Result<Vec<Listed>>;
    fn create_dir(&self, path: &Path) -> io::Result<()>;
    fn remove_file(&self, path: &Path) -> io::Result<()>;
    fn remove_dir(&self, path: &Path) -> io::Result<()>;
    fn rename(&self, from: &Path, to: &Path) -> io::Result<()>;
    fn set_readonly(&self, _path: &Path, _readonly: bool) -> io::Result<()> {
        Err(io::Error::new(io::ErrorKind::Unsupported, "read-only flags aren't kept here"))
    }
    /// A time that moves whenever the names in the folder `path` change
    /// (`folder_time`); None for no folder, and where the backend can't
    /// tell, as the default says.
    fn folder_time(&self, _path: &Path) -> Option<SystemTime> {
        None
    }
    /// `replace`; None, with nothing done, where the backend can't, as
    /// the default says.
    fn replace(&self, _path: &Path, _write: &mut Fill) -> Option<io::Result<()>> {
        None
    }
}

/// Puts a new file's contents and dates into it (`replace`).
pub type Fill<'a> = dyn FnMut(&File) -> io::Result<()> + 'a;

thread_local! {
    static BACKEND: RefCell<Option<Arc<dyn Backend>>> = const { RefCell::new(None) };
    /// The layers, by their scheme (`layerN`).
    static LAYERS: RefCell<Vec<(String, Arc<dyn Backend>)>> = const { RefCell::new(Vec::new()) };
}

/// The numbers of the layers' schemes, which aren't used again.
static NEXT_LAYER: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(1);

/// A layer on this thread: its paths are under `root`, and go to its
/// backend until it is dropped.
pub struct Layer {
    scheme: String,
    root: PathBuf,
}

impl Layer {
    /// `layerN:/`, the root of the layer's paths.
    pub fn root(&self) -> &Path {
        &self.root
    }
}

impl std::fmt::Debug for Layer {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.scheme)
    }
}

impl Drop for Layer {
    fn drop(&mut self) {
        let _ = LAYERS.try_with(|layers| layers.borrow_mut().retain(|(scheme, _)| *scheme != self.scheme));
    }
}

/// Hand the paths under a new root to `backend`.
pub fn add_layer(backend: Arc<dyn Backend>) -> Layer {
    let scheme = format!("layer{}", NEXT_LAYER.fetch_add(1, std::sync::atomic::Ordering::Relaxed));
    LAYERS.with(|layers| layers.borrow_mut().push((scheme.clone(), backend)));
    Layer { root: PathBuf::from(format!("{}:/", scheme)), scheme }
}

/// The path under a layer's root, `/`-separated, without the root: ""
/// for the root itself. One that isn't of names alone, below the root, is
/// a name that no file has.
pub fn layer_path(path: &Path) -> String {
    let s = path.to_string_lossy();
    let rest = s.split_once(':').map_or(&*s, |(_, rest)| rest);
    let parts = rest.split(['/', '\\']).filter(|c| !c.is_empty() && *c != ".");
    let parts: Vec<&str> = parts.collect();
    match parts.iter().all(|part| is_plain_name(part)) {
        true => parts.join("/"),
        false => NO_NAME.to_string(),
    }
}

/// A name that no host gives a file.
pub(crate) const NO_NAME: &str = "\0";

/// Whether `name` is that of a file in a folder: no way out of there, nor
/// another drive's or a stream's.
pub(crate) fn is_plain_name(name: &str) -> bool {
    let mut parts = Path::new(name).components();
    let one = matches!(parts.next(), Some(std::path::Component::Normal(_)));
    one && parts.next().is_none() && !(cfg!(windows) && name.contains(':'))
}

/// Install the backend for paths with a scheme on this thread, or (None)
/// take it out.
pub fn set_backend(backend: Option<Arc<dyn Backend>>) {
    BACKEND.with(|b| *b.borrow_mut() = backend);
}

/// Whether `path` starts with a scheme: two or more letters, then `:/`
/// or `:\` (Windows' `C:\` is one letter). Path handling makes `//` one
/// `/`, so `saf:/x` is one too, and the parent of `saf://x` is `saf:`, the
/// root. On Windows, `Path::join` puts a `\` after `saf:`, so a name
/// joined to the root is `saf:\x`.
pub fn has_scheme(path: &Path) -> bool {
    let s = path.as_os_str().as_encoded_bytes();
    let Some(colon) = s.iter().position(|&c| c == b':') else { return false };
    colon >= 2
        && s[0].is_ascii_alphabetic()
        && s[..colon].iter().all(|&c| c.is_ascii_alphanumeric() || b"+.-".contains(&c))
        && matches!(s.get(colon + 1), Some(b'/' | b'\\') | None)
}

/// The path as the backend takes it: `scheme://rest`, whatever became of
/// the `//`. On Windows the `\`s that `Path::join` put in become `/`.
pub fn backend_path(path: &Path) -> String {
    let s = path.to_string_lossy();
    match s.split_once(':') {
        Some((scheme, rest)) if has_scheme(path) => {
            let rest = rest.trim_start_matches(['/', '\\']);
            if cfg!(windows) {
                format!("{}://{}", scheme, rest.replace('\\', "/"))
            } else {
                format!("{}://{}", scheme, rest)
            }
        }
        _ => s.into_owned(),
    }
}

/// Whether `path` is on a share of another computer (`\\server\share`, also
/// as `//server/share`, `\\?\UNC\server\share` or WebDAV's
/// `\\server@SSL\share`), or names a device (`\\.\`), which can lead there.
pub fn is_share(path: &Path) -> bool {
    let Some(Component::Prefix(prefix)) = path.components().next() else {
        return false;
    };
    match prefix.kind() {
        Prefix::Disk(_) | Prefix::VerbatimDisk(_) => false,
        // A disk of this computer without a letter, as one that is mounted
        // in a folder can be.
        Prefix::Verbatim(name) => !name.to_string_lossy().starts_with("Volume{"),
        _ => true,
    }
}

/// The computer and the share that `path` is on.
pub fn share_of(path: &Path) -> Option<(String, String)> {
    let Some(Component::Prefix(prefix)) = path.components().next() else {
        return None;
    };
    let (Prefix::UNC(server, share) | Prefix::VerbatimUNC(server, share)) = prefix.kind() else {
        return None;
    };
    let lower = |name: &std::ffi::OsStr| name.to_string_lossy().to_lowercase();
    Some((lower(server), lower(share)))
}

/// Whether `path` leads to a share of another computer that `from` isn't
/// on. A device's path can lead to any.
pub fn is_other_share(path: &Path, from: &Path) -> bool {
    is_share(path) && share_of(path).is_none_or(|share| share_of(from) != Some(share))
}

thread_local! {
    /// The shares that paths may lead to, while `keep_off_shares` holds.
    static SHARES: RefCell<Option<Vec<(String, String)>>> = const { RefCell::new(None) };
    /// The calls for a path on a share.
    #[cfg(test)]
    pub(crate) static SHARE_CALLS: std::cell::Cell<u32> = const { std::cell::Cell::new(0) };
}

/// While it lives, nothing on another computer is there for this thread,
/// but for the shares given: only looking for a file on a share signs in
/// to that computer. For reading what came with a game.
pub struct OffShares(Option<Vec<(String, String)>>);

/// Stay off shares other than those that `but` and the user's own systems
/// (os_images.rs) are on (`OffShares`).
pub fn keep_off_shares(but: &[&Path]) -> OffShares {
    let own = crate::os_images::dirs();
    let own = own.iter().filter_map(|dir| share_of(dir));
    // A drive letter can be a share's, and the host names a file by that.
    let real = |path: &Path| crate::config::resolved(path).and_then(|real| share_of(&real));
    let shares = but
        .iter()
        .filter_map(|path| share_of(path).or_else(|| real(path)))
        .chain(own)
        .collect();
    OffShares(SHARES.replace(Some(shares)))
}

impl Drop for OffShares {
    fn drop(&mut self) {
        let before = self.0.take();
        let _ = SHARES.try_with(|shares| *shares.borrow_mut() = before);
    }
}

/// The shares that nothing is on (`keep_off_shares`).
struct NoShare;

fn no_share<T>() -> io::Result<T> {
    Err(io::Error::new(io::ErrorKind::NotFound, "a path on another computer isn't used"))
}

impl Backend for NoShare {
    fn open(&self, _path: &Path, _mode: Mode) -> io::Result<Box<dyn Handle>> {
        no_share()
    }
    fn metadata(&self, _path: &Path) -> io::Result<Meta> {
        no_share()
    }
    fn read_dir(&self, _path: &Path) -> io::Result<Vec<Listed>> {
        no_share()
    }
    fn create_dir(&self, _path: &Path) -> io::Result<()> {
        no_share()
    }
    fn remove_file(&self, _path: &Path) -> io::Result<()> {
        no_share()
    }
    fn remove_dir(&self, _path: &Path) -> io::Result<()> {
        no_share()
    }
    fn rename(&self, _from: &Path, _to: &Path) -> io::Result<()> {
        no_share()
    }
}

/// The backend `path` goes to, if it isn't `std::fs`'s.
fn backend(path: &Path) -> Option<Arc<dyn Backend>> {
    if !has_scheme(path) {
        // Paths have a prefix on Windows only.
        if !cfg!(windows) || !is_share(path) {
            return None;
        }
        let off = |shares: &Vec<_>| !share_of(path).is_some_and(|share| shares.contains(&share));
        if SHARES.with(|shares| shares.borrow().as_ref().is_some_and(off)) {
            return Some(Arc::new(NoShare));
        }
        #[cfg(test)]
        SHARE_CALLS.set(SHARE_CALLS.get() + 1);
        return None;
    }
    let s = path.as_os_str().as_encoded_bytes();
    let scheme = &s[..s.iter().position(|&c| c == b':').unwrap_or(0)];
    if scheme.starts_with(b"layer") {
        let layer = LAYERS.with(|layers| {
            layers.borrow().iter().find(|(name, _)| name.as_bytes() == scheme).map(|(_, b)| b.clone())
        });
        if layer.is_some() {
            return layer;
        }
    }
    BACKEND.with(|b| b.borrow().clone())
}

/// Whether `path` is under a layer's root (`layerN:/`).
pub fn is_layer(path: &Path) -> bool {
    has_scheme(path) && path.as_os_str().as_encoded_bytes().starts_with(b"layer")
}

/// Whether `path` is the backend's.
pub fn is_foreign(path: &Path) -> bool {
    backend(path).is_some()
}

/// An open file. As with `std::fs::File`, a `&File` reads, writes and
/// seeks too.
pub enum File {
    Std(fs::File),
    Foreign(Mutex<Box<dyn Handle>>),
}

impl std::fmt::Debug for File {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            File::Std(file) => file.fmt(f),
            File::Foreign(_) => f.write_str("File::Foreign"),
        }
    }
}

#[allow(clippy::len_without_is_empty)]
impl File {
    pub fn open(path: impl AsRef<Path>) -> io::Result<File> {
        OpenOptions::new().read(true).open(path)
    }

    pub fn create(path: impl AsRef<Path>) -> io::Result<File> {
        OpenOptions::new().write(true).create(true).truncate(true).open(path)
    }

    /// The backend's handle, held.
    fn handle(file: &Mutex<Box<dyn Handle>>) -> MutexGuard<'_, Box<dyn Handle>> {
        file.lock().unwrap_or_else(|e| e.into_inner())
    }

    pub fn len(&self) -> io::Result<u64> {
        match self {
            File::Std(file) => file.metadata().map(|m| m.len()),
            File::Foreign(file) => Self::handle(file).len(),
        }
    }

    pub fn set_len(&self, len: u64) -> io::Result<()> {
        match self {
            File::Std(file) => file.set_len(len),
            File::Foreign(file) => Self::handle(file).set_len(len),
        }
    }

    pub fn modified(&self) -> Option<SystemTime> {
        match self {
            File::Std(file) => file.metadata().and_then(|m| m.modified()).ok(),
            File::Foreign(file) => Self::handle(file).modified(),
        }
    }

    /// Whether this is the file at `path`, which `meta` describes: one
    /// host call (two on Unix) tells its size and time, which must be
    /// those, and on Unix its device and inode. Windows keeps times in
    /// 100 ns, so a file another program put at the path since has
    /// another time there. False for a backend's file, whose times aren't
    /// known.
    pub fn is_at(&self, path: &Path, meta: &Meta) -> bool {
        let File::Std(file) = self else {
            return false;
        };
        let Ok(mine) = file.metadata() else {
            return false;
        };
        if mine.len() != meta.len
            || meta.modified.is_none()
            || mine.modified().ok() != meta.modified
        {
            return false;
        }
        #[cfg(unix)]
        {
            use std::os::unix::fs::MetadataExt;
            host_metadata(path)
                .is_ok_and(|there| there.dev() == mine.dev() && there.ino() == mine.ino())
        }
        #[cfg(not(unix))]
        {
            let _ = path;
            true
        }
    }

    pub fn set_modified(&self, time: SystemTime) -> io::Result<()> {
        match self {
            File::Std(file) => file.set_modified(time),
            File::Foreign(file) => Self::handle(file).set_modified(time),
        }
    }

    /// When the file was last opened, or made (`Stamp`), where the host
    /// keeps that. None for a backend's file.
    pub fn stamp(&self, which: Stamp) -> Option<SystemTime> {
        let File::Std(file) = self else {
            return None;
        };
        let meta = file.metadata().ok()?;
        match which {
            Stamp::Accessed => meta.accessed().ok(),
            Stamp::Created => meta.created().ok(),
        }
    }

    /// Set when the file was last opened, or made. Windows and Apple's
    /// systems let a file's creation time be set; on other hosts, and for
    /// a backend's file, it keeps its own.
    pub fn set_stamp(&self, which: Stamp, time: SystemTime) -> io::Result<()> {
        let File::Std(file) = self else {
            return Ok(());
        };
        match which {
            Stamp::Accessed => file.set_times(fs::FileTimes::new().set_accessed(time)),
            #[cfg(any(windows, target_vendor = "apple"))]
            Stamp::Created => {
                #[cfg(target_vendor = "apple")]
                use std::os::darwin::fs::FileTimesExt;
                #[cfg(windows)]
                use std::os::windows::fs::FileTimesExt;
                file.set_times(fs::FileTimes::new().set_created(time))
            }
            #[cfg(not(any(windows, target_vendor = "apple")))]
            Stamp::Created => Ok(()),
        }
    }

    pub fn sync_all(&self) -> io::Result<()> {
        match self {
            File::Std(file) => file.sync_all(),
            File::Foreign(file) => Self::handle(file).flush(),
        }
    }
}

impl Read for &File {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        match self {
            File::Std(file) => (&*file).read(buf),
            File::Foreign(file) => File::handle(file).read(buf),
        }
    }
}

impl Write for &File {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        match self {
            File::Std(file) => (&*file).write(buf),
            File::Foreign(file) => File::handle(file).write(buf),
        }
    }

    fn flush(&mut self) -> io::Result<()> {
        match self {
            File::Std(file) => (&*file).flush(),
            File::Foreign(file) => File::handle(file).flush(),
        }
    }
}

impl Seek for &File {
    fn seek(&mut self, pos: SeekFrom) -> io::Result<u64> {
        match self {
            File::Std(file) => (&*file).seek(pos),
            File::Foreign(file) => File::handle(file).seek(pos),
        }
    }
}

/// A file is a backend's handle too, for a backend over other files.
impl Handle for File {
    fn len(&mut self) -> io::Result<u64> {
        File::len(self)
    }
    fn set_len(&mut self, len: u64) -> io::Result<()> {
        File::set_len(self, len)
    }
    fn modified(&mut self) -> Option<SystemTime> {
        File::modified(self)
    }
    fn set_modified(&mut self, time: SystemTime) -> io::Result<()> {
        File::set_modified(self, time)
    }
}

impl Read for File {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        (&*self).read(buf)
    }
}

impl Write for File {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        (&*self).write(buf)
    }

    fn flush(&mut self) -> io::Result<()> {
        (&*self).flush()
    }
}

impl Seek for File {
    fn seek(&mut self, pos: SeekFrom) -> io::Result<u64> {
        (&*self).seek(pos)
    }
}

/// `std::fs::OpenOptions`, for both kinds of path.
#[derive(Clone, Copy, Debug, Default)]
pub struct OpenOptions(Mode);

impl OpenOptions {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn read(&mut self, on: bool) -> &mut Self {
        self.0.read = on;
        self
    }

    pub fn write(&mut self, on: bool) -> &mut Self {
        self.0.write = on;
        self
    }

    pub fn create(&mut self, on: bool) -> &mut Self {
        self.0.create = on;
        self
    }

    pub fn truncate(&mut self, on: bool) -> &mut Self {
        self.0.truncate = on;
        self
    }

    pub fn open(&self, path: impl AsRef<Path>) -> io::Result<File> {
        let path = path.as_ref();
        match backend(path) {
            Some(backend) => backend.open(path, self.0).map(|h| File::Foreign(Mutex::new(h))),
            None => fs::OpenOptions::new()
                .read(self.0.read)
                .write(self.0.write)
                .create(self.0.create)
                .truncate(self.0.truncate)
                .open(path)
                .map(File::Std),
        }
    }
}

fn std_meta(m: fs::Metadata) -> Meta {
    Meta { is_dir: m.is_dir(), len: m.len(), modified: m.modified().ok(), readonly: m.permissions().readonly() }
}

thread_local! {
    /// The host's own calls on this thread, as the backends are its own:
    /// the paths asked about (`metadata`, `folder_time`, `set_readonly`,
    /// `File::is_at`) and the folders listed (`read_dir`), where no
    /// backend answers. An open file's own stat (`File::len`) isn't one.
    static HOST_CALLS: std::cell::Cell<(u64, u64)> = const { std::cell::Cell::new((0, 0)) };
}

/// The host's calls on this thread so far (`HOST_CALLS`): (stats,
/// listings).
pub fn host_calls() -> (u64, u64) {
    HOST_CALLS.with(|calls| calls.get())
}

/// `stats` and `listings` more of the host's calls (`HOST_CALLS`).
fn count_host_calls(stats: u64, listings: u64) {
    HOST_CALLS.with(|calls| {
        let (s, l) = calls.get();
        calls.set((s + stats, l + listings));
    });
}

fn host_metadata(path: &Path) -> io::Result<fs::Metadata> {
    count_host_calls(1, 0);
    fs::metadata(path)
}

pub fn metadata(path: impl AsRef<Path>) -> io::Result<Meta> {
    let path = path.as_ref();
    match backend(path) {
        Some(backend) => backend.metadata(path),
        None => host_metadata(path).map(std_meta),
    }
}

/// A time that moves whenever the names in the folder `path` change, by
/// which `disk`'s cache of folder entries tells whether to read a folder
/// again: a host folder's modification time, or what its backend gives
/// (`Backend::folder_time`). None for no folder, and for a backend that
/// can't tell.
pub fn folder_time(path: impl AsRef<Path>) -> Option<SystemTime> {
    let path = path.as_ref();
    match backend(path) {
        Some(backend) => backend.folder_time(path),
        None if has_scheme(path) => None,
        None => host_metadata(path)
            .ok()
            .filter(|m| m.is_dir())
            .and_then(|m| m.modified().ok()),
    }
}

/// What `folder_time` gives for `path`, whose metadata is `meta`: for a
/// host folder, the modification time that `meta` has already, without
/// asking the host again.
pub fn folder_time_of(path: &Path, meta: &Meta) -> Option<SystemTime> {
    if has_scheme(path) {
        return folder_time(path);
    }
    meta.modified.filter(|_| meta.is_dir)
}

/// The entries of a folder, in no order.
pub fn read_dir(path: impl AsRef<Path>) -> io::Result<Vec<DirEntry>> {
    let path = path.as_ref();
    match backend(path) {
        Some(backend) => Ok(backend
            .read_dir(path)?
            .into_iter()
            .filter(|listed| listed.name != "." && listed.name != "..")
            .map(|listed| DirEntry {
                path: path.join(&listed.name),
                name: listed.name,
                is_dir: listed.is_dir,
                is_link: false,
                len: listed.len.filter(|_| !listed.is_dir),
            })
            .collect()),
        None => {
            count_host_calls(0, 1);
            Ok(fs::read_dir(path)?
                .filter_map(Result::ok)
                .map(|e| {
                    let kind = e.file_type().ok();
                    let is_dir = kind.is_some_and(|t| t.is_dir());
                    // Windows' listing has each file's size: the entry's
                    // metadata costs no call there, and a stat elsewhere.
                    let len = if cfg!(windows) && kind.is_some_and(|t| t.is_file()) {
                        e.metadata().ok().map(|m| m.len())
                    } else {
                        None
                    };
                    DirEntry {
                        name: e.file_name(),
                        path: e.path(),
                        is_dir,
                        is_link: kind.is_some_and(|t| t.is_symlink()),
                        len,
                    }
                })
                .collect())
        }
    }
}

pub fn is_dir(path: impl AsRef<Path>) -> bool {
    metadata(path).is_ok_and(|m| m.is_dir)
}

pub fn is_file(path: impl AsRef<Path>) -> bool {
    metadata(path).is_ok_and(|m| !m.is_dir)
}

pub fn exists(path: impl AsRef<Path>) -> bool {
    metadata(path).is_ok()
}

pub fn read(path: impl AsRef<Path>) -> io::Result<Vec<u8>> {
    let path = path.as_ref();
    if backend(path).is_none() {
        return fs::read(path);
    }
    let mut data = Vec::new();
    File::open(path)?.read_to_end(&mut data)?;
    Ok(data)
}

pub fn read_to_string(path: impl AsRef<Path>) -> io::Result<String> {
    String::from_utf8(read(path)?).map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e))
}

pub fn write(path: impl AsRef<Path>, data: impl AsRef<[u8]>) -> io::Result<()> {
    let path = path.as_ref();
    if backend(path).is_none() {
        return fs::write(path, data);
    }
    let mut file = File::create(path)?;
    file.write_all(data.as_ref())?;
    file.flush()
}

/// How the name of a file on its way to its own ends (`partial`): as that
/// of a file copied back from a shared disk, which programs never see
/// (`disk::host_private`).
pub const PARTIAL: &str = crate::shared_disk::PARTIAL;

/// Where in `folder` the new contents of the file `path` are put together
/// (`replace_by`): `.NAME.rust-dos-partial`. Each file has its own, as two
/// rust-dos on one folder, for a LAN game, could give a file the contents
/// of another by a name they share. One that a kill left there is written
/// over when the same file is next written.
pub fn partial(folder: &Path, path: &Path) -> PathBuf {
    let mut name = OsString::from(".");
    name.push(path.file_name().unwrap_or_default());
    name.push(PARTIAL);
    folder.join(name)
}

/// Whether `name` is one that `partial` gives.
pub fn is_partial(name: &OsStr) -> bool {
    let name = name.to_string_lossy();
    name.starts_with('.') && name.ends_with(PARTIAL)
}

/// Make the file `path`, or replace it, in one step: `write` fills a file
/// beside it, which then gets its name. A kill or a full disk in between
/// leaves what was there. None, with nothing done, where that can't be
/// (`replace_by`): the caller writes the file as it is.
pub fn replace(path: &Path, write: &mut Fill) -> Option<io::Result<()>> {
    match backend(path) {
        Some(backend) => backend.replace(path, write),
        None => replace_by(path, &partial(path.parent()?, path), write),
    }
}

/// `replace` for the host's own file `path`, by way of `partial`. None for
/// a frontend's files, which can't always be renamed; for a link, which
/// would go, and a file with a second name (a hard link), which would keep
/// the old contents; for a hidden or system file on Windows, which the new
/// one wouldn't be; where the new one can't have the old one's owner and
/// permissions (`keep_rights`); and where no file can be made or renamed
/// there.
pub fn replace_by(path: &Path, partial: &Path, write: &mut Fill) -> Option<io::Result<()>> {
    if is_foreign(path) || is_foreign(partial) || is_link(path) {
        return None;
    }
    let old = fs::metadata(path).ok();
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        const HIDDEN_OR_SYSTEM: u32 = 0x06;
        if old.as_ref().is_some_and(|m| m.file_attributes() & HIDDEN_OR_SYSTEM != 0) {
            return None;
        }
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        if old.as_ref().is_some_and(|m| m.nlink() > 1) {
            return None;
        }
    }
    // The rename gives the file the name in `path`. A drive passes letters
    // beyond ASCII on as a program spelled them, so on a host that folds
    // their case that can be the file's own name in another case.
    let folds = cfg!(any(windows, target_vendor = "apple"));
    let own = old.as_ref().filter(|_| folds).and_then(|_| {
        let own = fs::canonicalize(path).ok()?;
        Some(path.with_file_name(own.file_name()?))
    });
    let path = own.as_deref().unwrap_or(path);
    clear(partial).ok()?;
    let file = OpenOptions::new().write(true).create(true).truncate(true).open(partial).ok()?;
    // Before it has anything that the old one keeps from other users.
    if old.is_some_and(|m| keep_rights(partial, &m).is_err()) {
        drop(file);
        let _ = fs::remove_file(partial);
        return None;
    }
    let filled = write(&file);
    drop(file);
    if let Err(e) = filled {
        let _ = fs::remove_file(partial);
        return Some(Err(e));
    }
    if fs::rename(partial, path).is_err() {
        let _ = fs::remove_file(partial);
        return None;
    }
    Some(Ok(()))
}

/// Give the file `new` the owner and the permissions of the one it is to
/// replace, `old`. An error where the host refuses, as for the file of
/// another user, which rust-dos may have no right to write: the folder
/// alone would let it be replaced.
fn keep_rights(new: &Path, old: &fs::Metadata) -> io::Result<()> {
    let made = fs::metadata(new)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::{MetadataExt, chown};
        if (made.uid(), made.gid()) != (old.uid(), old.gid()) {
            chown(new, Some(old.uid()), Some(old.gid()))?;
        }
    }
    // Asked for only where they differ: some file systems refuse any.
    if made.permissions() != old.permissions() {
        fs::set_permissions(new, old.permissions())?;
    }
    Ok(())
}

pub fn create_dir(path: impl AsRef<Path>) -> io::Result<()> {
    let path = path.as_ref();
    match backend(path) {
        Some(backend) => backend.create_dir(path),
        None => fs::create_dir(path),
    }
}

pub fn create_dir_all(path: impl AsRef<Path>) -> io::Result<()> {
    let path = path.as_ref();
    if backend(path).is_none() {
        return fs::create_dir_all(path);
    }
    if is_dir(path) {
        return Ok(());
    }
    if let Some(parent) = path.parent().filter(|p| has_scheme(p)) {
        create_dir_all(parent)?;
    }
    match create_dir(path) {
        Err(_) if is_dir(path) => Ok(()),
        result => result,
    }
}

pub fn remove_file(path: impl AsRef<Path>) -> io::Result<()> {
    let path = path.as_ref();
    match backend(path) {
        Some(backend) => backend.remove_file(path),
        None => fs::remove_file(path),
    }
}

pub fn remove_dir(path: impl AsRef<Path>) -> io::Result<()> {
    let path = path.as_ref();
    match backend(path) {
        Some(backend) => backend.remove_dir(path),
        None => fs::remove_dir(path),
    }
}

/// The name a file is kept by in the middle of a rename to its own name
/// in another case, where the backend can't rename (`rename`). It starts
/// with ".rust-dos", so programs never see it (`disk::host_private`).
const RENAMING: &str = ".rust-dos-renaming";

/// Rename a file or folder. Where the backend can't (Android's SAF
/// can't), a file is copied to the new name and the old one deleted. A
/// new name that is the old one in another case is, where names match
/// in any case, the file itself: copied there, the file would be emptied
/// and then deleted. It goes through a name of its own instead
/// (`RENAMING`): copied there, deleted, and copied back by the new name.
pub fn rename(from: impl AsRef<Path>, to: impl AsRef<Path>) -> io::Result<()> {
    let (from, to) = (from.as_ref(), to.as_ref());
    let Some(backend) = backend(from).or_else(|| backend(to)) else { return fs::rename(from, to) };
    let error = match backend.rename(from, to) {
        Ok(()) => return Ok(()),
        Err(e) => e,
    };
    if !is_file(from) {
        return Err(error);
    }
    let recased = from.to_string_lossy().to_lowercase() == to.to_string_lossy().to_lowercase();
    if recased {
        return rename_through(from, &to.with_file_name(RENAMING), to);
    }
    copy(from, to)?;
    remove_file(from).inspect_err(|_| {
        let _ = remove_file(to);
    })
}

/// The file `from` copied to `to` by way of `aside`, for a backend that
/// can't rename and a `to` that may be `from` itself. When a step fails,
/// the file is left whole by its old name, or by `aside` when even the
/// copy back fails.
fn rename_through(from: &Path, aside: &Path, to: &Path) -> io::Result<()> {
    if let Err(e) = copy(from, aside).and_then(|_| remove_file(from)) {
        let _ = remove_file(aside);
        return Err(e);
    }
    if let Err(e) = copy(aside, to) {
        let _ = remove_file(to);
        if copy(aside, from).is_ok() {
            let _ = remove_file(aside);
        }
        return Err(e);
    }
    let _ = remove_file(aside);
    Ok(())
}

/// Whether `path` itself is a link.
pub fn is_link(path: &Path) -> bool {
    backend(path).is_none() && fs::symlink_metadata(path).is_ok_and(|m| m.is_symlink())
}

/// Take away what is at `path`, a link itself, for a file of rust-dos's
/// own to be made there.
pub fn clear(path: &Path) -> io::Result<()> {
    match remove_file(path) {
        Err(e) if e.kind() != io::ErrorKind::NotFound => Err(e),
        _ => Ok(()),
    }
}

/// Copy a file, returning the bytes copied.
pub fn copy(from: impl AsRef<Path>, to: impl AsRef<Path>) -> io::Result<u64> {
    let (from, to) = (from.as_ref(), to.as_ref());
    if backend(from).is_none() && backend(to).is_none() {
        return fs::copy(from, to);
    }
    let mut source = File::open(from)?;
    let mut target = File::create(to)?;
    let n = io::copy(&mut source, &mut target)?;
    target.flush()?;
    Ok(n)
}

/// `std::fs::canonicalize`; the backend's paths are as they are.
pub fn canonicalize(path: impl AsRef<Path>) -> io::Result<PathBuf> {
    let path = path.as_ref();
    match backend(path) {
        Some(backend) => backend.metadata(path).map(|_| path.to_path_buf()),
        None => fs::canonicalize(path),
    }
}

/// `canonicalize` without Windows' `\\?\` verbatim prefix
/// (`without_verbatim`): the path as the user writes it, and as profiles,
/// settings and messages keep it. A folder drive's root keeps the prefix
/// (`canonicalize`), under which names ending in a dot or a space work.
pub fn canonicalize_plain(path: impl AsRef<Path>) -> io::Result<PathBuf> {
    canonicalize(path).map(|path| without_verbatim(&path))
}

/// `path` without the `\\?\` verbatim prefix that `std::fs::canonicalize`
/// adds on Windows: `\\?\C:\dos` is `C:\dos`, and `\\?\UNC\server\share`
/// is `\\server\share`. Other paths, a volume's GUID path among them
/// (`\\?\Volume{...}\`), which has no other form, are as they are.
pub fn without_verbatim(path: &Path) -> PathBuf {
    path.to_str()
        .and_then(verbatim_stripped)
        .map_or_else(|| path.to_path_buf(), PathBuf::from)
}

/// `without_verbatim` of a path as text; None when it has no prefix to
/// take off.
pub fn verbatim_stripped(path: &str) -> Option<String> {
    if let Some(rest) = path.strip_prefix(r"\\?\UNC\") {
        return Some(format!(r"\\{}", rest));
    }
    let rest = path.strip_prefix(r"\\?\")?;
    let drive = rest.as_bytes();
    let is_drive = drive.len() >= 2 && drive[0].is_ascii_alphabetic() && drive[1] == b':';
    is_drive.then(|| rest.to_string())
}

/// `std::path::absolute`; a path with a scheme is as it is.
pub fn absolute(path: impl AsRef<Path>) -> io::Result<PathBuf> {
    let path = path.as_ref();
    if has_scheme(path) { Ok(path.to_path_buf()) } else { std::path::absolute(path) }
}

/// Make a file read-only or writable; the backend's stay as they are.
pub fn set_readonly(path: impl AsRef<Path>, readonly: bool) -> io::Result<()> {
    let path = path.as_ref();
    if let Some(backend) = backend(path) {
        return backend.set_readonly(path, readonly);
    }
    let mut permissions = host_metadata(path)?.permissions();
    #[allow(clippy::permissions_set_readonly_false)]
    permissions.set_readonly(readonly);
    fs::set_permissions(path, permissions)
}

/// Remove a folder and everything in it.
pub fn remove_dir_all(path: impl AsRef<Path>) -> io::Result<()> {
    let path = path.as_ref();
    if backend(path).is_none() {
        return fs::remove_dir_all(path);
    }
    for entry in read_dir(path)? {
        if entry.is_dir { remove_dir_all(&entry.path)? } else { remove_file(&entry.path)? }
    }
    remove_dir(path)
}

#[cfg(test)]
pub mod tests {
    use super::*;

    /// Make `name` a link to the folder `to`. False where the host won't.
    pub(crate) fn link_folder(to: &Path, name: &Path) -> bool {
        #[cfg(unix)]
        let made = std::os::unix::fs::symlink(to, name).is_ok();
        // A junction needs no rights. After a `/` mklink reads an option.
        #[cfg(windows)]
        let made = std::process::Command::new("cmd")
            .args(["/c", "mklink", "/J"])
            .args([name, to].map(|path| path.display().to_string().replace('/', "\\")))
            .output()
            .is_ok_and(|done| done.status.success());
        made || no_link(name)
    }

    /// Make the link `name` to the file `to`, there or not, and whether it
    /// could be: Windows needs a right for it.
    pub(crate) fn link_file(to: &Path, name: &Path) -> bool {
        #[cfg(unix)]
        let made = std::os::unix::fs::symlink(to, name).is_ok();
        #[cfg(windows)]
        let made = std::os::windows::fs::symlink_file(to, name).is_ok();
        made || no_link(name)
    }

    /// Say in the output, which the test harness would keep from a macro,
    /// that a test goes no further.
    fn no_link(name: &Path) -> bool {
        let test = std::thread::current().name().unwrap_or("a test").to_string();
        let _ = writeln!(io::stderr(), "SKIPPED {test}: no link {} here", name.display());
        false
    }

    /// A disk that Windows mounts in a folder is this computer's.
    #[cfg(windows)]
    #[test]
    fn a_volume_is_no_share() {
        let volume = r"\\?\Volume{0f8a1c2e-0000-0000-0000-100000000000}\GAMES";
        for (path, share) in [
            (volume, false),
            (r"C:\GAMES", false),
            (r"\\?\C:\GAMES", false),
            (r"\\server\share\a", true),
            (r"\\?\UNC\server\share\a", true),
            (r"\\?\GLOBALROOT\Device\Mup\server\share", true),
            (r"\\.\C:\", true),
        ] {
            assert_eq!(is_share(Path::new(path)), share, "{path}");
        }
    }

    /// A backend over a folder: `mem://a/b` is `<root>/a/b`. It can't
    /// rename, as SAF can't, and has no dates.
    pub struct Mapped(pub PathBuf);

    struct MappedFile(fs::File);

    impl Read for MappedFile {
        fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
            self.0.read(buf)
        }
    }
    impl Write for MappedFile {
        fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
            self.0.write(buf)
        }
        fn flush(&mut self) -> io::Result<()> {
            self.0.flush()
        }
    }
    impl Seek for MappedFile {
        fn seek(&mut self, pos: SeekFrom) -> io::Result<u64> {
            self.0.seek(pos)
        }
    }
    impl Handle for MappedFile {
        fn len(&mut self) -> io::Result<u64> {
            self.0.metadata().map(|m| m.len())
        }
        fn set_len(&mut self, len: u64) -> io::Result<()> {
            self.0.set_len(len)
        }
    }

    impl Mapped {
        fn host(&self, path: &Path) -> PathBuf {
            let s = backend_path(path);
            self.0.join(s.strip_prefix("mem://").expect("a mem:// path"))
        }
    }

    impl Backend for Mapped {
        fn open(&self, path: &Path, mode: Mode) -> io::Result<Box<dyn Handle>> {
            let file = fs::OpenOptions::new()
                .read(mode.read)
                .write(mode.write)
                .create(mode.create)
                .truncate(mode.truncate)
                .open(self.host(path))?;
            Ok(Box::new(MappedFile(file)))
        }
        fn metadata(&self, path: &Path) -> io::Result<Meta> {
            let m = fs::metadata(self.host(path))?;
            Ok(Meta { is_dir: m.is_dir(), len: m.len(), modified: None, readonly: false })
        }
        fn read_dir(&self, path: &Path) -> io::Result<Vec<Listed>> {
            Ok(fs::read_dir(self.host(path))?
                .filter_map(Result::ok)
                .map(|e| Listed { name: e.file_name(), is_dir: e.path().is_dir(), len: None })
                .collect())
        }
        fn create_dir(&self, path: &Path) -> io::Result<()> {
            fs::create_dir(self.host(path))
        }
        fn remove_file(&self, path: &Path) -> io::Result<()> {
            fs::remove_file(self.host(path))
        }
        fn remove_dir(&self, path: &Path) -> io::Result<()> {
            fs::remove_dir(self.host(path))
        }
        fn rename(&self, _from: &Path, _to: &Path) -> io::Result<()> {
            Err(io::Error::new(io::ErrorKind::Unsupported, "no rename"))
        }
    }

    /// A scratch folder with a `Mapped` backend over it installed.
    pub fn mapped(name: &str) -> PathBuf {
        let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("target/test-hostfs").join(name);
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        set_backend(Some(Arc::new(Mapped(dir.clone()))));
        dir
    }

    /// A new, empty folder of the host's own.
    fn plain(name: &str) -> PathBuf {
        let dir = crate::test_dir::path("hostfs").join(name);
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    /// Two rust-dos on one folder can each replace a file of it at the same
    /// time. By a name that both used, `A.INI` got what was meant for
    /// `B.INI`, or its new contents were gone.
    #[test]
    fn two_files_replaced_at_once_keep_their_own_contents() {
        let dir = plain("replace-two");
        let (a, b) = (dir.join("A.INI"), dir.join("B.INI"));
        fs::write(&a, b"old").unwrap();
        let done = replace(&a, &mut |mut out| {
            out.write_all(b"a")?;
            let other = replace(&b, &mut |mut out| out.write_all(b"b"));
            assert!(matches!(other, Some(Ok(()))));
            assert_eq!(fs::read(&a)?, b"old");
            out.write_all(b"a")
        });
        assert!(matches!(done, Some(Ok(()))));
        assert_eq!(fs::read_to_string(&a).unwrap(), "aa");
        assert_eq!(fs::read_to_string(&b).unwrap(), "b");
        assert_eq!(fs::read_dir(&dir).unwrap().count(), 2);
    }

    /// A rename gives a file the name it is asked for: a path that spells
    /// the file's name in another case must not change it.
    #[cfg(windows)]
    #[test]
    fn a_replaced_file_keeps_the_case_of_its_name() {
        let dir = plain("replace-case");
        fs::write(dir.join("Mixed.ini"), b"old").unwrap();
        let done = replace(&dir.join("MIXED.INI"), &mut |mut out| out.write_all(b"new"));
        assert!(matches!(done, Some(Ok(()))));
        let names: Vec<_> = fs::read_dir(&dir)
            .unwrap()
            .map(|e| e.unwrap().file_name())
            .collect();
        assert_eq!(names, ["Mixed.ini"]);
        assert_eq!(fs::read_to_string(dir.join("Mixed.ini")).unwrap(), "new");
    }

    /// A file with two names on the host isn't replaced by one of them: the
    /// other would keep the old contents.
    #[cfg(unix)]
    #[test]
    fn a_file_with_a_second_name_isnt_replaced() {
        let dir = plain("replace-hard-link");
        fs::write(dir.join("A.INI"), b"old").unwrap();
        fs::hard_link(dir.join("A.INI"), dir.join("B.INI")).unwrap();
        assert!(replace(&dir.join("A.INI"), &mut |mut out| out.write_all(b"new")).is_none());
        assert_eq!(fs::read_to_string(dir.join("B.INI")).unwrap(), "old");
        assert_eq!(fs::read_dir(&dir).unwrap().count(), 2);
    }

    #[test]
    fn schemes_are_told_from_drive_letters() {
        assert!(has_scheme(Path::new("saf://tree/a")));
        assert!(has_scheme(Path::new("saf:/tree/a")));
        assert!(has_scheme(Path::new("content://com.android/x")));
        assert!(!has_scheme(Path::new("C:/games")));
        assert!(!has_scheme(Path::new("C:\\games")));
        assert!(!has_scheme(Path::new("/home/user/games")));
        assert!(!has_scheme(Path::new("games/a:b")));
        assert!(has_scheme(Path::new("layer1:/GAME").parent().unwrap()));
        assert!(!has_scheme(Path::new("C:")));
        assert_eq!(backend_path(Path::new("saf://t%2Fx").join("GAME").as_path()), "saf://t%2Fx/GAME");
        let collapsed: PathBuf = Path::new("saf://t/GAME").components().collect();
        assert_eq!(backend_path(&collapsed), "saf://t/GAME");
    }

    #[test]
    fn a_name_joined_to_the_root_on_windows_keeps_its_scheme() {
        // Windows' `Path::join` gives `saf:\GAME` for the root `saf:`.
        assert!(has_scheme(Path::new("saf:\\GAME")));
        assert!(has_scheme(Path::new("layer1:\\GAME")));
        assert_eq!(backend_path(Path::new("saf:\\GAME")), "saf://GAME");
        assert!(!has_scheme(Path::new("C:\\GAME")));
        let joined = Path::new("saf://t/GAME").parent().unwrap().join("DATA");
        assert!(has_scheme(&joined));
        assert_eq!(backend_path(&joined), "saf://t/DATA");
        let at_root = Path::new("saf://GAME").parent().unwrap().join("DATA");
        assert!(has_scheme(&at_root));
        assert_eq!(backend_path(&at_root), "saf://DATA");
    }

    #[test]
    fn paths_with_a_scheme_go_to_the_backend() {
        let dir = mapped("dispatch");
        create_dir_all("mem://a/b").unwrap();
        assert!(dir.join("a/b").is_dir());
        write("mem://a/b/FILE.TXT", "hello").unwrap();
        assert_eq!(read_to_string("mem://a/b/FILE.TXT").unwrap(), "hello");
        let meta = metadata("mem://a/b/FILE.TXT").unwrap();
        assert_eq!((meta.is_dir, meta.len, meta.modified), (false, 5, None));
        let names: Vec<_> = read_dir("mem://a/b").unwrap().into_iter().map(|e| e.path).collect();
        assert_eq!(names, [PathBuf::from("mem://a/b/FILE.TXT")]);

        let mut file = OpenOptions::new().read(true).write(true).open("mem://a/b/FILE.TXT").unwrap();
        file.seek(SeekFrom::End(0)).unwrap();
        file.write_all(b", world").unwrap();
        file.set_len(9).unwrap();
        assert_eq!(file.len().unwrap(), 9);
        drop(file);
        assert_eq!(fs::read_to_string(dir.join("a/b/FILE.TXT")).unwrap(), "hello, wo");
        assert_eq!(canonicalize("mem://a/b").unwrap(), PathBuf::from("mem://a/b"));
        assert_eq!(absolute("mem://a/b").unwrap(), PathBuf::from("mem://a/b"));
        assert!(set_readonly("mem://a/b/FILE.TXT", true).is_err());

        // The parent of a file at the root is the root, not a folder
        // `mem:` here.
        assert!(is_dir(Path::new("mem://FILE.TXT").parent().unwrap()));

        // Other paths are std::fs's.
        assert!(is_dir(&dir));
        assert!(!exists("mem://nothing"));
    }

    #[test]
    fn renames_the_backend_cant_do_copy_the_file() {
        let dir = mapped("rename");
        write("mem://OLD.TXT", "data").unwrap();
        rename("mem://OLD.TXT", "mem://NEW.TXT").unwrap();
        assert!(!dir.join("OLD.TXT").exists());
        assert_eq!(fs::read_to_string(dir.join("NEW.TXT")).unwrap(), "data");
        create_dir("mem://SUB").unwrap();
        assert!(rename("mem://SUB", "mem://SUB2").is_err(), "folders aren't copied");
    }

    /// A new name that is the old one in another case is, where names
    /// match in any case, the file itself: copying it there would empty
    /// it, and the delete would remove it. The file goes through a name
    /// of its own, and nothing else is left.
    #[test]
    fn a_rename_to_another_case_is_never_a_copy_onto_itself() {
        let dir = mapped("recase");
        write("mem://GAME.EXE", "data").unwrap();
        rename("mem://GAME.EXE", "mem://game.exe").unwrap();
        let names: Vec<_> = fs::read_dir(&dir)
            .unwrap()
            .map(|e| e.unwrap().file_name())
            .collect();
        assert_eq!(names, ["game.exe"]);
        assert_eq!(fs::read_to_string(dir.join("game.exe")).unwrap(), "data");
    }

    #[test]
    fn without_a_backend_paths_with_a_scheme_are_std_fs_paths() {
        set_backend(None);
        assert!(!is_foreign(Path::new("mem://a")));
        assert!(!exists("mem://a"));
    }
}
