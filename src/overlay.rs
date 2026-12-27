//! A drive's write overlay: its files as they are below (a folder, or an
//! archive) with the changes made to them, which go to a folder of their
//! own, the upper one. What is below is never written: a file is copied
//! up at its first change, and a file deleted below is hidden, by its name
//! in the upper folder's `.rust-dos-deleted`. Deleting the upper folder
//! takes the drive back to what is below. A file opened for writing and
//! never written stays below: programs open their data that way to test
//! it, as The Sims 2 does with 2 GB of it (#2661).
//!
//! An `Overlay` is a `hostfs` layer (`hostfs::add_layer`): the drive's
//! root is the layer's `layerN:/`, and the drives' code reaches the files
//! through `hostfs` as it does a folder's. Paths in it are taken as
//! `hostfs::layer_path` has them, `A/B.TXT`; "" is the root.

use std::cell::RefCell;
use std::collections::btree_map::Entry;
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::ffi::OsString;
use std::io::{self, Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard, Weak};
use std::time::SystemTime;

use crate::host_guard::HostGuard;
use crate::hostfs::{self, Backend, File, Handle, Listed, Meta, Mode, OpenOptions};

/// The upper folder's list of the names deleted below, one path a line.
pub const DELETED: &str = ".rust-dos-deleted";

/// What is below an overlay: read, never written.
pub trait Lower {
    /// "" is the root, which is a folder.
    fn metadata(&self, path: &str) -> io::Result<Meta>;
    /// The names in a folder, which are folders, and the files' sizes
    /// where the listing has them.
    fn read_dir(&self, path: &str) -> io::Result<Vec<Listed>>;
    fn open(&self, path: &str) -> io::Result<Box<dyn Handle>>;
    /// A time that moves whenever the names in the folder `path` change
    /// (`hostfs::folder_time`); None for no folder, and where it can't be
    /// told. What never changes, as an archive's folders, may give any
    /// time that stays the same.
    fn folder_time(&self, _path: &str) -> Option<SystemTime> {
        None
    }
    /// `folder_time` of `path`, whose metadata is `meta`, for a lower
    /// that can tell it from that without asking again.
    fn folder_time_of(&self, path: &str, _meta: &Meta) -> Option<SystemTime> {
        self.folder_time(path)
    }
}

/// `path` (`A/B`) under the host folder `root`, and never out of it.
fn join(root: &Path, path: &str) -> PathBuf {
    let mut joined = root.to_path_buf();
    let parts = path.split('/').filter(|c| !c.is_empty());
    joined.extend(parts.map(|part| match hostfs::is_plain_name(part) {
        true => part,
        false => hostfs::NO_NAME,
    }));
    joined
}

/// The folder `A/B` is in, "" for one at the root.
fn parent(path: &str) -> &str {
    path.rsplit_once('/').map_or("", |(parent, _)| parent)
}

fn child(path: &str, name: &str) -> String {
    if path.is_empty() { name.to_string() } else { format!("{}/{}", path, name) }
}

fn not_found() -> io::Error {
    io::Error::from(io::ErrorKind::NotFound)
}

/// A host folder, below.
pub struct Folder {
    dir: PathBuf,
    guard: HostGuard,
    /// The links in it that lead out of what the machine was given, by
    /// `fold`: nothing is behind them.
    hidden: RefCell<BTreeSet<String>>,
}

impl Folder {
    pub fn new(dir: PathBuf, guard: HostGuard) -> Self {
        Self { dir, guard, hidden: RefCell::default() }
    }

    /// The host path of `path`, unless it leads through such a link. A path
    /// is asked for once the folders on it were listed (`read_dir`).
    fn at(&self, path: &str) -> io::Result<PathBuf> {
        if path.is_empty() {
            return Ok(self.dir.clone());
        }
        let hidden = self.hidden.borrow();
        if !hidden.is_empty() {
            let folded = fold(path);
            let ends = folded.match_indices('/').map(|(at, _)| at).chain([folded.len()]);
            for end in ends {
                let part = &folded[..end];
                let name = part.rsplit('/').next().unwrap_or(part);
                let alias = name.contains('~') || !name.is_ascii();
                let leaves = || {
                    let link = join(&self.dir, &path[..end]);
                    std::fs::symlink_metadata(&link).is_ok() && self.guard.link_leaves(&link)
                };
                if hidden.contains(part) || (alias && leaves()) {
                    return Err(not_found());
                }
            }
        }
        Ok(join(&self.dir, path))
    }

    /// Whether writing to `path`, one of the folder, stays in it, or goes
    /// to where a link may lead.
    fn is_inside(&self, path: &Path) -> bool {
        if hostfs::has_scheme(path) || self.guard.is_anywhere() {
            return true;
        }
        let (Some(to), Some(dir)) =
            (crate::config::resolved(path), crate::config::resolved(&self.dir))
        else {
            return false;
        };
        to.starts_with(dir) || self.guard.check_write(&to).is_ok()
    }
}

impl Lower for Folder {
    fn metadata(&self, path: &str) -> io::Result<Meta> {
        hostfs::metadata(self.at(path)?)
    }

    fn read_dir(&self, path: &str) -> io::Result<Vec<Listed>> {
        let mut entries = hostfs::read_dir(self.at(path)?)?;
        entries.retain(|entry| {
            let hide = entry.is_link && self.guard.link_leaves(&entry.path);
            let key = fold(&child(path, &entry.name.to_string_lossy()));
            match hide {
                true => self.hidden.borrow_mut().insert(key),
                false => self.hidden.borrow_mut().remove(&key),
            };
            !hide
        });
        let listed = |e: hostfs::DirEntry| Listed { name: e.name, is_dir: e.is_dir, len: e.len };
        Ok(entries.into_iter().map(listed).collect())
    }

    fn open(&self, path: &str) -> io::Result<Box<dyn Handle>> {
        Ok(Box::new(File::open(self.at(path)?)?))
    }

    fn folder_time(&self, path: &str) -> Option<SystemTime> {
        hostfs::folder_time(self.at(path).ok()?)
    }

    fn folder_time_of(&self, path: &str, meta: &Meta) -> Option<SystemTime> {
        hostfs::folder_time_of(&self.at(path).ok()?, meta)
    }
}

pub struct Overlay {
    lower: Box<dyn Lower>,
    /// Where the changes go; None keeps the drive as it is below, and
    /// refuses writes.
    upper: Option<Folder>,
    /// The paths below that were deleted, and everything in them, by
    /// `fold`, each with the spelling it was deleted by (`below`), which
    /// the list keeps.
    deleted: RefCell<BTreeMap<String, String>>,
    /// The files only below that have open handles, by `fold`: where
    /// each one is now (`Place`), which its handles share (`Below`).
    above: RefCell<HashMap<String, Weak<Mutex<Place>>>>,
}

/// Where a file that was only below when its handles opened it is now.
/// Its open handles (`Below`) share it.
enum Place {
    /// Below still: nothing has changed it.
    Below,
    /// Copied up, to this path.
    Above(PathBuf),
    /// Deleted while open. Its handles go on reading what they have, and
    /// can't change it: a copy above would bring the name back.
    Deleted,
}

/// The size of the blocks a copy up reads and writes. A spinning disk
/// with both folders on it seeks between the two files at each block, and
/// 8 KiB blocks copied a 320 MB file in over 10 minutes (#2661).
const COPY_BLOCK: usize = 4 << 20;

/// `from` copied to `to` in blocks of `COPY_BLOCK`.
fn copy_blocks(from: &mut dyn Read, to: &mut dyn Write) -> io::Result<()> {
    let mut block = vec![0; COPY_BLOCK];
    loop {
        match from.read(&mut block) {
            Ok(0) => return to.flush(),
            Ok(n) => to.write_all(&block[..n])?,
            Err(e) if e.kind() == io::ErrorKind::Interrupted => {}
            Err(e) => return Err(e),
        }
    }
}

/// `from`, at most `limit` bytes of it from its start, copied to the new
/// file `target`, which gets the date `modified`. A part of the file above
/// would hide the whole one below, so the copy is made as `partial` and
/// renamed: a kill in between leaves the one below in sight. Where that
/// can't be (`hostfs::replace_by`), it is written in place, and removed if
/// it fails.
fn copy_file(
    mut from: &mut dyn Handle,
    target: &Path,
    partial: &Path,
    modified: Option<SystemTime>,
    limit: u64,
) -> io::Result<()> {
    let mut fill = |mut out: &File| {
        from.seek(SeekFrom::Start(0))?;
        copy_blocks(&mut Read::take(&mut from, limit), &mut out)?;
        if let Some(time) = modified {
            let _ = out.set_modified(time);
        }
        Ok(())
    };
    if let Some(copied) = hostfs::replace_by(target, partial, &mut fill) {
        return copied;
    }
    let copied = File::create(target).and_then(|out| fill(&out));
    if copied.is_err() {
        let _ = hostfs::remove_file(target);
    }
    copied
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(|e| e.into_inner())
}

/// The key a deleted path is kept and looked up by. Windows 9x matches
/// names without regard to case, so a name made again in another case is
/// the deleted one, and so is the name below that answers to it: below
/// matches in any case (an archive, a Windows or macOS folder), and a
/// deleted path must hide whatever it answers with. The fold is the one
/// an archive keys its entries by and `names` merges the two sides by.
fn fold(path: &str) -> String {
    path.to_lowercase()
}

impl Overlay {
    /// The overlay of `lower` with the changes in `upper`, which is made
    /// if it isn't there.
    pub fn new(lower: Box<dyn Lower>, upper: Option<PathBuf>) -> io::Result<Overlay> {
        Self::guarded(lower, upper, HostGuard::default())
    }

    /// `new` for a machine: `guard` says which links in `upper`, which can
    /// come with a game, are followed.
    pub fn guarded(
        lower: Box<dyn Lower>,
        upper: Option<PathBuf>,
        guard: HostGuard,
    ) -> io::Result<Overlay> {
        let mut deleted = BTreeMap::new();
        if let Some(dir) = &upper {
            hostfs::create_dir_all(dir)?;
            // Not one that is a link: rust-dos makes none (`save_deleted`).
            let list = dir.join(DELETED);
            if !hostfs::is_link(&list) && let Ok(text) = hostfs::read_to_string(list) {
                let paths = text.lines().map(str::trim).filter(|l| !l.is_empty());
                deleted.extend(paths.map(|p| (fold(p), p.to_string())));
            }
        }
        Ok(Overlay {
            lower,
            upper: upper.map(|dir| Folder::new(dir, guard)),
            deleted: RefCell::new(deleted),
            above: RefCell::default(),
        })
    }

    /// The upper folder's path for `path`; None without an upper folder,
    /// and for one behind a link in it that isn't followed.
    fn upper_path(&self, path: &str) -> Option<PathBuf> {
        self.upper.as_ref()?.at(path).ok()
    }

    /// The upper folder's path for `path`, to write: an error when there
    /// is no upper folder.
    fn writable(&self, path: &str) -> io::Result<PathBuf> {
        let upper = self.upper_path(path).ok_or_else(|| {
            io::Error::new(io::ErrorKind::PermissionDenied, "the drive is read-only")
        })?;
        // The upper folder can be the program's own.
        crate::own_files::check(&upper)?;
        if let Some(folder) = self.upper.as_ref().filter(|folder| !folder.is_inside(&upper)) {
            let shown = folder.dir.display();
            let why = format!("{path} is a link out of {shown}");
            return Err(io::Error::new(io::ErrorKind::PermissionDenied, why));
        }
        Ok(upper)
    }

    /// Where the new contents of `upper`, a file above, are put together
    /// (`hostfs::partial`): in the upper folder itself, so that one a kill
    /// left keeps no folder from being removed. What has the name goes
    /// before the new file is made (`hostfs::replace_by`), so a link there,
    /// which can come with a game, leads nowhere and isn't refused.
    fn partial(&self, upper: &Path) -> Option<PathBuf> {
        Some(hostfs::partial(&self.upper.as_ref()?.dir, upper))
    }

    /// Whether `path` below is hidden: it, or a folder it's in, was
    /// deleted, in any case.
    fn hidden(&self, path: &str) -> bool {
        let deleted = self.deleted.borrow();
        if deleted.is_empty() {
            return false;
        }
        let folded = fold(path);
        let mut at = folded.as_str();
        loop {
            if deleted.contains_key(at) {
                return true;
            }
            if at.is_empty() {
                return false;
            }
            at = parent(at);
        }
    }

    fn lower_meta(&self, path: &str) -> Option<Meta> {
        if self.hidden(path) { None } else { self.lower.metadata(path).ok() }
    }

    fn upper_meta(&self, path: &str) -> Option<Meta> {
        self.upper_path(path).and_then(|p| hostfs::metadata(p).ok())
    }

    fn meta(&self, path: &str) -> io::Result<Meta> {
        self.upper_meta(path).or_else(|| self.lower_meta(path)).ok_or_else(not_found)
    }

    fn is_dir(&self, path: &str) -> bool {
        self.meta(path).is_ok_and(|m| m.is_dir)
    }

    /// Write the deleted names to the upper folder.
    fn save_deleted(&self) -> io::Result<()> {
        let file = self.writable(DELETED)?;
        let deleted = self.deleted.borrow();
        if deleted.is_empty() {
            return match hostfs::remove_file(&file) {
                Err(e) if e.kind() != io::ErrorKind::NotFound => Err(e),
                _ => Ok(()),
            };
        }
        let text: String = deleted.values().map(|p| format!("{}\n", p)).collect();
        let partial = file.with_extension("partial");
        // One left there can be a link.
        let _ = hostfs::remove_file(&partial);
        hostfs::write(&partial, text)?;
        hostfs::rename(&partial, &file)
    }

    /// The path below that `path` names in any case, None if below has
    /// none: `path` itself when below answers to it (an archive, or a
    /// Windows or macOS folder, answers in any case), else the spelling
    /// below has. A folder below that matches case (on Linux) knows a
    /// folder deleted and made again in another case only by its own
    /// spelling, which is what the list must hold to hide it.
    fn below(&self, path: &str) -> Option<String> {
        if self.lower.metadata(path).is_ok() {
            return Some(path.to_string());
        }
        if path.is_empty() {
            return None;
        }
        let dir = self.below(parent(path))?;
        let leaf = fold(path.rsplit('/').next().unwrap_or(path));
        let names = self.lower.read_dir(&dir).ok()?;
        let found = names
            .into_iter()
            .find(|listed| fold(&listed.name.to_string_lossy()) == leaf)?;
        Some(child(&dir, &found.name.to_string_lossy()))
    }

    fn hide(&self, path: &str) -> io::Result<()> {
        let Some(below) = self.below(path) else {
            return Ok(());
        };
        // An entry already there keeps its spelling, which `unhide`
        // compares with.
        if let Entry::Vacant(entry) = self.deleted.borrow_mut().entry(fold(&below)) {
            entry.insert(below);
        } else {
            return Ok(());
        }
        self.save_deleted()
    }

    /// `path`, made again after it was deleted: what was below it stays
    /// hidden. Made again in the spelling it was deleted by, the entry
    /// above hides the one below by that path, and what was in a folder
    /// stays hidden by name. Made again in another spelling, the path
    /// stays in the list: on a host whose folders match case (Linux) the
    /// entry above hides nothing below by its own path, and the old
    /// spelling would reach the deleted entry.
    fn unhide(&self, path: &str) -> io::Result<()> {
        let key = fold(path);
        if self.deleted.borrow().get(&key).is_none_or(|was| was != path) {
            return Ok(());
        }
        self.deleted.borrow_mut().remove(&key);
        if self.lower.metadata(path).is_ok_and(|m| m.is_dir) {
            let names = self.lower.read_dir(path).unwrap_or_default();
            let mut deleted = self.deleted.borrow_mut();
            for listed in names {
                let below = child(path, &listed.name.to_string_lossy());
                deleted.insert(fold(&below), below);
            }
        }
        self.save_deleted()
    }

    /// The folder `path` in the upper folder, with the folders it's in.
    fn upper_dir(&self, path: &str) -> io::Result<()> {
        // One that is there may be the program's own folder, in which most
        // files can be made.
        if self.upper_path(path).is_some_and(|dir| hostfs::is_dir(&dir)) {
            return Ok(());
        }
        hostfs::create_dir_all(self.writable(path)?)
    }

    /// `path`, a file below, copied up with its date.
    fn copy_up(&self, path: &str, target: &Path) -> io::Result<()> {
        let mut source = self.lower.open(path)?;
        let modified = self.lower.metadata(path).ok().and_then(|m| m.modified);
        let partial = self.partial(target).ok_or_else(not_found)?;
        copy_file(source.as_mut(), target, &partial, modified, u64::MAX)?;
        self.copied_up(path, target);
        Ok(())
    }

    /// The place that the open handles of `path`, a file only below,
    /// share.
    fn above(&self, path: &str) -> Arc<Mutex<Place>> {
        let mut above = self.above.borrow_mut();
        let key = fold(path);
        if let Some(slot) = above.get(&key).and_then(Weak::upgrade) {
            return slot;
        }
        if above.len() >= 64 {
            above.retain(|_, slot| slot.strong_count() > 0);
        }
        let slot = Arc::new(Mutex::new(Place::Below));
        above.insert(key, Arc::downgrade(&slot));
        slot
    }

    /// `path` has a file above now, at `upper`: the handles open on it
    /// below go on there.
    fn copied_up(&self, path: &str, upper: &Path) {
        if let Some(slot) = self.above.borrow().get(&fold(path)).and_then(Weak::upgrade) {
            *lock(&slot) = Place::Above(upper.to_path_buf());
        }
    }

    /// `path` was deleted: its open handles keep what they read and can't
    /// change it, and a file made again by its name is another file.
    fn removed(&self, path: &str) {
        let slot = self.above.borrow_mut().remove(&fold(path));
        if let Some(slot) = slot.as_ref().and_then(Weak::upgrade) {
            *lock(&slot) = Place::Deleted;
        }
    }

    /// `from`, a file or a folder, renamed to `to`: the handles open on
    /// it and on what is in it go with it, by the new name, and to where
    /// its copy above is now. A case-only rename moves the copy above
    /// (`recase`), and a handle that hasn't opened the copy yet would
    /// look for it at the old path.
    fn moved(&self, from: &str, to: &str) {
        let (Some(old_upper), Some(new_upper)) = (self.upper_path(from), self.upper_path(to))
        else {
            return;
        };
        let (old, new) = (fold(from), fold(to));
        let inside = format!("{old}/");
        let mut above = self.above.borrow_mut();
        let keys: Vec<String> = above
            .keys()
            .filter(|key| **key == old || key.starts_with(&inside))
            .cloned()
            .collect();
        for key in keys {
            let Some(slot) = above.remove(&key).as_ref().and_then(Weak::upgrade) else {
                continue;
            };
            if let Place::Above(copy) = &mut *lock(&slot)
                && let Ok(rest) = copy.strip_prefix(&old_upper)
            {
                *copy = if rest.as_os_str().is_empty() {
                    new_upper.clone()
                } else {
                    new_upper.join(rest)
                };
            }
            above.insert(format!("{new}{}", &key[old.len()..]), Arc::downgrade(&slot));
        }
    }

    /// A handle of `path`, a file only below (`meta`), opened as `mode`
    /// says. Without an upper folder nothing copies it up.
    fn below_handle(&self, path: &str, meta: Meta, mode: Mode) -> io::Result<Box<dyn Handle>> {
        let file = self.lower.open(path)?;
        let upper = self.upper_path(path);
        let partial = upper.as_ref().and_then(|upper| self.partial(upper));
        let (Some(upper), Some(partial)) = (upper, partial) else {
            return Ok(file);
        };
        Ok(Box::new(Below {
            file,
            above: self.above(path),
            upper,
            partial,
            modified: meta.modified,
            mode,
            up: false,
        }))
    }

    /// The names in the folder `path`, from above and below, with the
    /// sizes their listings give; a name above hides the one below in
    /// any case.
    fn names(&self, path: &str) -> io::Result<Vec<Listed>> {
        // Each side is asked once: what is above decides whether `path` is
        // a folder, as `is_dir` does, and each side that is one is listed.
        // A file above hides the folder below, which isn't asked about.
        let above = self.upper_meta(path);
        if above.is_some_and(|m| !m.is_dir) {
            return Err(not_found());
        }
        let below = self.lower_meta(path);
        if !above.as_ref().or(below.as_ref()).is_some_and(|m| m.is_dir) {
            return Err(not_found());
        }
        let mut names: Vec<Listed> = Vec::new();
        if below.is_some_and(|m| m.is_dir) {
            let deleted = self.deleted.borrow();
            let shown = |name: &OsString| {
                deleted.is_empty()
                    || !deleted.contains_key(&fold(&child(path, &name.to_string_lossy())))
            };
            names.extend(
                self.lower
                    .read_dir(path)?
                    .into_iter()
                    .filter(|listed| shown(&listed.name)),
            );
        }
        if let Some(folder) = self
            .upper
            .as_ref()
            .filter(|_| above.is_some_and(|m| m.is_dir))
        {
            for entry in folder.read_dir(path)? {
                if path.is_empty() && (entry.name == DELETED || hostfs::is_partial(&entry.name)) {
                    continue;
                }
                let upper = entry.name.to_string_lossy().to_lowercase();
                names.retain(|listed| listed.name.to_string_lossy().to_lowercase() != upper);
                names.push(entry);
            }
        }
        Ok(names)
    }

    /// `from`, a file or a folder and what's in it, copied to `to` above.
    fn copy_tree(&self, from: &str, to: &str) -> io::Result<()> {
        let target = self.writable(to)?;
        if self.is_dir(from) {
            hostfs::create_dir_all(&target)?;
            self.unhide(to)?;
            for Listed { name, .. } in self.names(from)? {
                let name = name.to_string_lossy();
                self.copy_tree(&child(from, &name), &child(to, &name))?;
            }
            return Ok(());
        }
        match self.upper_path(from).filter(|p| hostfs::is_file(p)) {
            Some(source) => {
                hostfs::copy(&source, &target)?;
            }
            None => self.copy_up(from, &target)?,
        }
        self.unhide(to)
    }

    /// `path`, a file or a folder and what's in it, all above: what is
    /// only below is copied up, by the spelling the folder lists it by,
    /// and a file read-only below stays read-only.
    fn copy_up_whole(&self, path: &str) -> io::Result<()> {
        // Nothing of it below, or hidden: it is all above already.
        let Some(below) = self.lower_meta(path) else {
            return Ok(());
        };
        let target = self.writable(path)?;
        if self.is_dir(path) {
            self.upper_dir(path)?;
            for Listed { name, .. } in self.names(path)? {
                self.copy_up_whole(&child(path, &name.to_string_lossy()))?;
            }
        } else if !hostfs::is_file(&target) {
            self.upper_dir(parent(path))?;
            self.copy_up(path, &target)?;
            if below.readonly {
                hostfs::set_readonly(&target, true)?;
            }
        }
        Ok(())
    }

    /// `from` renamed to `to`, its own name in another case. Windows 9x
    /// renames the entry in place, and so does this: the entry is made
    /// whole above, the upper folder's own rename changes its case there,
    /// and what is below stays hidden by its old spelling. The general
    /// rename can't do it: on a host whose folders ignore case, and over
    /// an archive, `to` is `from`, so a copy to `to` would write over the
    /// source and removing `from` would delete the copy.
    fn recase(&self, from: &str, to: &str) -> io::Result<()> {
        let target = self.writable(to)?;
        self.copy_up_whole(from)?;
        hostfs::rename(self.writable(from)?, &target)?;
        self.moved(from, to);
        self.hide(from)?;
        self.unhide(to)
    }

    /// `path`, a file or a folder and what's in it, deleted.
    fn remove_tree(&self, path: &str) -> io::Result<()> {
        if self.is_dir(path) {
            for Listed { name, .. } in self.names(path)? {
                self.remove_tree(&child(path, &name.to_string_lossy()))?;
            }
            self.remove_dir_at(path)
        } else {
            self.remove_file_at(path)
        }
    }

    fn remove_file_at(&self, path: &str) -> io::Result<()> {
        if self.meta(path)?.is_dir {
            return Err(io::Error::new(io::ErrorKind::PermissionDenied, "a folder"));
        }
        let upper = self.writable(path)?;
        if hostfs::is_file(&upper) {
            hostfs::remove_file(&upper)?;
        }
        self.removed(path);
        self.hide(path)
    }

    fn remove_dir_at(&self, path: &str) -> io::Result<()> {
        if !self.meta(path)?.is_dir || path.is_empty() {
            return Err(io::Error::new(io::ErrorKind::PermissionDenied, "not a folder"));
        }
        if !self.names(path)?.is_empty() {
            return Err(io::Error::new(io::ErrorKind::DirectoryNotEmpty, "the folder isn't empty"));
        }
        let upper = self.writable(path)?;
        if hostfs::is_dir(&upper) {
            hostfs::remove_dir(&upper)?;
        }
        self.hide(path)
    }
}

impl Backend for Overlay {
    fn open(&self, path: &Path, mode: Mode) -> io::Result<Box<dyn Handle>> {
        let path = hostfs::layer_path(path);
        if !(mode.write || mode.create || mode.truncate) {
            if let Some(upper) = self.upper_path(&path).filter(|p| hostfs::is_file(p)) {
                return Ok(Box::new(File::open(upper)?));
            }
            return match self.lower_meta(&path) {
                Some(m) if !m.is_dir => self.below_handle(&path, m, mode),
                _ => Err(not_found()),
            };
        }
        let upper = self.writable(&path)?;
        match self.meta(&path) {
            Ok(m) if m.is_dir => return Err(io::Error::new(io::ErrorKind::PermissionDenied, "a folder")),
            Err(_) if !mode.create => return Err(not_found()),
            _ => {}
        }
        if path.is_empty() || !self.is_dir(parent(&path)) {
            return Err(not_found());
        }
        self.upper_dir(parent(&path))?;
        if !hostfs::exists(&upper) {
            match self.lower_meta(&path) {
                // Copied up at its first change, if there is one.
                Some(m) if !mode.truncate => return self.below_handle(&path, m, mode),
                _ => {}
            }
        }
        self.unhide(&path)?;
        let file = OpenOptions::new()
            .read(mode.read)
            .write(mode.write)
            .create(mode.create)
            .truncate(mode.truncate)
            .open(&upper)?;
        self.copied_up(&path, &upper);
        Ok(Box::new(file))
    }

    fn metadata(&self, path: &Path) -> io::Result<Meta> {
        self.meta(&hostfs::layer_path(path))
    }

    fn read_dir(&self, path: &Path) -> io::Result<Vec<Listed>> {
        self.names(&hostfs::layer_path(path))
    }

    /// The later of the two folders' times, where the folder is in both:
    /// a change of names above or below moves its own folder's time, and
    /// that is the time of now, later than the other's. A folder only
    /// below (none above yet) has the time below; the guest's calls that
    /// make it above add a name, which `disk` notes by itself. What is
    /// hidden below changes only by the guest's calls too. Each side's
    /// time is what its own folder gives (`hostfs::folder_time`), so an
    /// upper folder on a backend that can't tell leaves it unknown.
    fn folder_time(&self, path: &Path) -> Option<SystemTime> {
        let path = hostfs::layer_path(path);
        let above = match self.upper_meta(&path) {
            Some(meta) if !meta.is_dir => return None,
            Some(meta) => Some(hostfs::folder_time_of(&self.upper_path(&path)?, &meta)?),
            None => None,
        };
        let below = match self.lower_meta(&path) {
            Some(meta) if meta.is_dir => Some(self.lower.folder_time_of(&path, &meta)?),
            _ => None,
        };
        above.max(below)
    }

    fn create_dir(&self, path: &Path) -> io::Result<()> {
        let path = hostfs::layer_path(path);
        if self.meta(&path).is_ok() {
            return Err(io::Error::from(io::ErrorKind::AlreadyExists));
        }
        if !self.is_dir(parent(&path)) {
            return Err(not_found());
        }
        hostfs::create_dir_all(self.writable(&path)?)?;
        self.unhide(&path)
    }

    fn remove_file(&self, path: &Path) -> io::Result<()> {
        self.remove_file_at(&hostfs::layer_path(path))
    }

    fn remove_dir(&self, path: &Path) -> io::Result<()> {
        self.remove_dir_at(&hostfs::layer_path(path))
    }

    fn rename(&self, from: &Path, to: &Path) -> io::Result<()> {
        let (from, to) = (hostfs::layer_path(from), hostfs::layer_path(to));
        self.meta(&from)?;
        if fold(&from) == fold(&to) {
            // The entry itself, in its own folder: a folder on the way
            // spelled another way is the same folder, and keeps its case.
            let leaf = to.rsplit('/').next().unwrap_or(&to);
            let to = child(parent(&from), leaf);
            if from == to {
                return Ok(());
            }
            return self.recase(&from, &to);
        }
        if self.meta(&to).is_ok() {
            return Err(io::Error::from(io::ErrorKind::AlreadyExists));
        }
        if from.is_empty() || to.is_empty() || !self.is_dir(parent(&to)) {
            return Err(not_found());
        }
        let (source, target) = (self.writable(&from)?, self.writable(&to)?);
        self.upper_dir(parent(&to))?;
        // Nothing of it below: the upper folder's own rename.
        if self.lower_meta(&from).is_none() {
            if [&source, &target].iter().any(|path| crate::own_files::protects_name(path)) {
                return Err(io::Error::from(io::ErrorKind::PermissionDenied));
            }
            hostfs::rename(&source, &target)?;
            crate::own_files::forget_folders();
            self.moved(&from, &to);
            return self.unhide(&to);
        }
        self.copy_tree(&from, &to)?;
        // Before the delete, which would leave the handles behind.
        self.moved(&from, &to);
        self.remove_tree(&from)
    }

    /// The new file is above, and what is below by its name is hidden.
    fn replace(&self, path: &Path, write: &mut hostfs::Fill) -> Option<io::Result<()>> {
        let path = hostfs::layer_path(path);
        if path.is_empty() || self.is_dir(&path) || !self.is_dir(parent(&path)) {
            return None;
        }
        let upper = self.writable(&path).ok()?;
        let partial = self.partial(&upper)?;
        self.upper_dir(parent(&path)).ok()?;
        let replaced = hostfs::replace_by(&upper, &partial, write)?;
        Some(replaced.and_then(|()| {
            self.copied_up(&path, &upper);
            self.unhide(&path)
        }))
    }

    fn set_readonly(&self, path: &Path, readonly: bool) -> io::Result<()> {
        let path = hostfs::layer_path(path);
        let meta = self.meta(&path)?;
        let upper = self.writable(&path)?;
        if !hostfs::exists(&upper) {
            if meta.is_dir {
                self.upper_dir(&path)?;
            } else {
                self.upper_dir(parent(&path))?;
                self.copy_up(&path, &upper)?;
            }
        }
        hostfs::set_readonly(&upper, readonly)
    }
}

/// An open file that is only below. It reads below until the file is
/// copied up, at this handle's first change or by another handle or the
/// overlay, and then goes on above, at the same place. Windows shows each
/// handle what the others wrote.
struct Below {
    /// The file below, then the copy above.
    file: Box<dyn Handle>,
    /// Where the file is now, shared by its open handles.
    above: Arc<Mutex<Place>>,
    /// Where this handle copies the file up to.
    upper: PathBuf,
    /// What the copy is called until it is whole.
    partial: PathBuf,
    /// The date below, which the copy keeps.
    modified: Option<SystemTime>,
    mode: Mode,
    /// Whether `file` is the copy above.
    up: bool,
}

impl Below {
    /// Go on above if the file has been copied up since.
    fn follow(&mut self) -> io::Result<()> {
        if self.up {
            return Ok(());
        }
        let copy = match &*lock(&self.above) {
            Place::Above(copy) => copy.clone(),
            Place::Below | Place::Deleted => return Ok(()),
        };
        self.reopen(&copy)
    }

    /// The copy at `copy`, opened as this handle was, at its place. A
    /// copy made read-only since (`set_readonly`) opens to read: a write
    /// through it fails, where its reads would all fail otherwise.
    fn reopen(&mut self, copy: &Path) -> io::Result<()> {
        let at = self.file.stream_position()?;
        let opened = OpenOptions::new()
            .read(self.mode.read || !self.mode.write)
            .write(self.mode.write)
            .open(copy);
        let mut file = match opened {
            Err(e) if self.mode.write && e.kind() == io::ErrorKind::PermissionDenied => {
                OpenOptions::new().read(true).open(copy)?
            }
            opened => opened?,
        };
        file.seek(SeekFrom::Start(at))?;
        self.file = Box::new(file);
        self.up = true;
        Ok(())
    }

    /// The file above, copied up now unless it is already, before a
    /// change. The copy takes no more than `limit` bytes, for a change
    /// that cuts the file there. A handle opened to read changes nothing,
    /// and nor does one on a file deleted since.
    fn change(&mut self, limit: u64) -> io::Result<()> {
        if !self.mode.write {
            return Err(io::Error::new(io::ErrorKind::PermissionDenied, "opened to read"));
        }
        if self.up {
            return Ok(());
        }
        let above = Arc::clone(&self.above);
        let mut place = lock(&above);
        if matches!(*place, Place::Below) {
            let at = self.file.stream_position()?;
            if let Some(folder) = self.upper.parent() {
                hostfs::create_dir_all(folder)?;
            }
            let copied = copy_file(
                self.file.as_mut(),
                &self.upper,
                &self.partial,
                self.modified,
                limit,
            );
            self.file.seek(SeekFrom::Start(at))?;
            copied?;
            *place = Place::Above(self.upper.clone());
        }
        let copy = match &*place {
            Place::Above(copy) => copy.clone(),
            Place::Below | Place::Deleted => {
                return Err(io::Error::new(io::ErrorKind::PermissionDenied, "deleted"));
            }
        };
        drop(place);
        self.reopen(&copy)
    }
}

impl Read for Below {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        // As the copy above, opened the same way, would refuse.
        if self.mode.write && !self.mode.read {
            return Err(io::Error::new(io::ErrorKind::PermissionDenied, "opened to write"));
        }
        self.follow()?;
        self.file.read(buf)
    }
}

impl Write for Below {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        self.change(u64::MAX)?;
        self.file.write(buf)
    }

    fn flush(&mut self) -> io::Result<()> {
        if self.up { self.file.flush() } else { Ok(()) }
    }
}

impl Seek for Below {
    fn seek(&mut self, pos: SeekFrom) -> io::Result<u64> {
        self.follow()?;
        self.file.seek(pos)
    }
}

impl Handle for Below {
    fn len(&mut self) -> io::Result<u64> {
        self.follow()?;
        self.file.len()
    }

    /// A create call that finds the file there empties it this way
    /// (`empty_created`): the copy up takes only what is kept.
    fn set_len(&mut self, len: u64) -> io::Result<()> {
        self.change(len)?;
        self.file.set_len(len)
    }

    fn modified(&mut self) -> Option<SystemTime> {
        self.follow().ok()?;
        self.file.modified().or(self.modified)
    }

    fn set_modified(&mut self, time: SystemTime) -> io::Result<()> {
        self.change(u64::MAX)?;
        self.file.set_modified(time)
    }
}

#[cfg(test)]
#[allow(clippy::arc_with_non_send_sync)]
mod tests {
    use super::*;
    use crate::host_guard::Access;
    use std::sync::Arc;

    fn scratch(name: &str) -> PathBuf {
        let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("target/test-overlay").join(name);
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("lower/SAVES")).unwrap();
        std::fs::write(dir.join("lower/GAME.EXE"), b"game").unwrap();
        std::fs::write(dir.join("lower/SAVES/SLOT1.SAV"), b"one").unwrap();
        dir
    }

    fn layer(dir: &Path) -> hostfs::Layer {
        let overlay = Overlay::new(
            Box::new(Folder::new(dir.join("lower"), HostGuard::default())),
            Some(dir.join("upper")),
        )
        .unwrap();
        hostfs::add_layer(Arc::new(overlay))
    }

    fn names(path: PathBuf) -> Vec<String> {
        let mut names: Vec<String> =
            hostfs::read_dir(path).unwrap().into_iter().map(|e| e.name.to_string_lossy().into_owned()).collect();
        names.sort();
        names
    }

    /// Below, a file `GAME.EXE` of 100,000 bytes. Each read of it notes
    /// whether `copy`, the one above, is there already, and the last ones
    /// fail with `broken`.
    struct Slow {
        copy: PathBuf,
        seen: Arc<Mutex<Vec<bool>>>,
        broken: bool,
    }

    struct SlowFile {
        data: std::io::Cursor<Vec<u8>>,
        copy: PathBuf,
        seen: Arc<Mutex<Vec<bool>>>,
        broken: bool,
    }

    impl Lower for Slow {
        fn metadata(&self, path: &str) -> io::Result<Meta> {
            match path {
                "" => Ok(Meta { is_dir: true, len: 0, modified: None, readonly: false }),
                "GAME.EXE" => {
                    Ok(Meta { is_dir: false, len: 100_000, modified: None, readonly: false })
                }
                _ => Err(not_found()),
            }
        }

        fn read_dir(&self, _: &str) -> io::Result<Vec<Listed>> {
            Ok(Vec::new())
        }

        fn open(&self, _: &str) -> io::Result<Box<dyn Handle>> {
            Ok(Box::new(SlowFile {
                data: std::io::Cursor::new(vec![7; 100_000]),
                copy: self.copy.clone(),
                seen: Arc::clone(&self.seen),
                broken: self.broken,
            }))
        }
    }

    impl Read for SlowFile {
        fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
            lock(&self.seen).push(self.copy.exists());
            if self.broken && self.data.position() >= 50_000 {
                return Err(io::Error::other("the disk is broken"));
            }
            let most = buf.len().min(50_000);
            self.data.read(&mut buf[..most])
        }
    }

    impl Write for SlowFile {
        fn write(&mut self, _: &[u8]) -> io::Result<usize> {
            Err(io::Error::from(io::ErrorKind::PermissionDenied))
        }

        fn flush(&mut self) -> io::Result<()> {
            Ok(())
        }
    }

    impl Seek for SlowFile {
        fn seek(&mut self, to: SeekFrom) -> io::Result<u64> {
            self.data.seek(to)
        }
    }

    impl Handle for SlowFile {
        fn len(&mut self) -> io::Result<u64> {
            Ok(100_000)
        }

        fn set_len(&mut self, _: u64) -> io::Result<()> {
            Err(io::Error::from(io::ErrorKind::PermissionDenied))
        }
    }

    fn slow(name: &str, broken: bool) -> (PathBuf, Arc<Mutex<Vec<bool>>>, hostfs::Layer) {
        let dir = scratch(name);
        let upper = dir.join("upper");
        let seen = Arc::new(Mutex::new(Vec::new()));
        let copy = upper.join("GAME.EXE");
        let below = Slow { copy, seen: Arc::clone(&seen), broken };
        let overlay = Overlay::new(Box::new(below), Some(upper.clone())).unwrap();
        (upper, seen, hostfs::add_layer(Arc::new(overlay)))
    }

    /// A kill in the middle of a copy up leaves what is there then: the
    /// copy must not have the file's name before it is whole, or it hides
    /// the whole file below (#5523).
    #[test]
    fn a_copy_up_is_in_sight_only_when_it_is_whole() {
        let (upper, seen, layer) = slow("whole-copy", false);
        let file = layer.root().join("GAME.EXE");
        let mut open = OpenOptions::new().read(true).write(true).open(&file).unwrap();
        open.write_all(b"new").unwrap();
        drop(open);
        let seen = lock(&seen).clone();
        assert!(seen.len() >= 2 && !seen.contains(&true), "{seen:?}");
        let copy = std::fs::read(upper.join("GAME.EXE")).unwrap();
        assert_eq!((copy.len(), &copy[..4]), (100_000, &b"new\x07"[..]));
        let partial = hostfs::partial(&upper, Path::new("GAME.EXE"));
        assert!(!partial.exists());
        // One that a kill left isn't in the drive's listing.
        std::fs::write(&partial, b"part").unwrap();
        assert_eq!(names(layer.root().to_path_buf()), ["GAME.EXE"]);
    }

    #[test]
    fn a_copy_up_that_fails_leaves_the_file_below_in_sight() {
        let (upper, _, layer) = slow("broken-copy", true);
        let file = layer.root().join("GAME.EXE");
        let mut open = OpenOptions::new().read(true).write(true).open(&file).unwrap();
        assert!(open.write_all(b"new").is_err());
        assert_eq!(std::fs::read_dir(&upper).unwrap().count(), 0);
        assert_eq!(hostfs::metadata(&file).unwrap().len, 100_000);
    }

    /// `hostfs::replace` on a drive with an overlay: what is below stays,
    /// and until the new file is whole, so does what is in sight.
    #[test]
    fn a_file_is_replaced_above_in_one_step() {
        let dir = scratch("replace");
        let layer = layer(&dir);
        let file = layer.root().join("SAVES/SLOT1.SAV");
        for (old, new) in [("one", "two"), ("two", "three")] {
            let done = hostfs::replace(&file, &mut |mut out| {
                out.write_all(new.as_bytes())?;
                assert_eq!(hostfs::read_to_string(&file)?, old);
                Ok(())
            });
            assert!(matches!(done, Some(Ok(()))));
            assert_eq!(hostfs::read_to_string(&file).unwrap(), new);
        }
        let failed = hostfs::replace(&file, &mut |mut out| {
            out.write_all(b"half")?;
            Err(io::Error::other("the disk is full"))
        });
        assert!(matches!(failed, Some(Err(_))));
        assert_eq!(hostfs::read_to_string(&file).unwrap(), "three");
        assert_eq!(std::fs::read(dir.join("lower/SAVES/SLOT1.SAV")).unwrap(), b"one");
        assert_eq!(names(dir.join("upper")), ["SAVES"]);
    }

    /// An overlay's folder can come with a game, and hold a link by the
    /// name that a copy up has until it is whole. The link goes: it neither
    /// leads the copy out of the folder nor stops the game's writes.
    #[test]
    fn a_link_by_the_name_of_a_copy_up_stops_no_write() {
        let dir = scratch("partial-link");
        let (upper, outside) = (dir.join("upper"), dir.join("outside"));
        std::fs::create_dir_all(&upper).unwrap();
        std::fs::write(&outside, b"out").unwrap();
        let partial = hostfs::partial(&upper, Path::new("GAME.EXE"));
        if !hostfs::tests::link_file(&outside, &partial) {
            return;
        }
        let guard = HostGuard::default();
        guard.give(&dir.join("lower"), Access::Write);
        guard.give(&upper, Access::Write);
        let below = Box::new(Folder::new(dir.join("lower"), guard.clone()));
        let overlay = Overlay::guarded(below, Some(upper.clone()), guard).unwrap();
        let layer = hostfs::add_layer(Arc::new(overlay));
        // The listing is what finds the links that aren't followed.
        assert_eq!(names(layer.root().to_path_buf()), ["GAME.EXE", "SAVES"]);
        let file = layer.root().join("GAME.EXE");
        let mut open = OpenOptions::new()
            .read(true)
            .write(true)
            .open(&file)
            .unwrap();
        open.write_all(b"new!").unwrap();
        drop(open);
        assert_eq!(std::fs::read(upper.join("GAME.EXE")).unwrap(), b"new!");
        assert_eq!(std::fs::read(&outside).unwrap(), b"out");
        assert!(std::fs::symlink_metadata(&partial).is_err());
    }

    /// `ECHO x >> file` whose old contents can't be read says so and leaves
    /// the file, where it had replaced it with the new text (#5525).
    #[test]
    fn an_append_that_fails_leaves_the_file() {
        let (upper, _, layer) = slow("append", true);
        let mut disk = crate::disk::DiskController::new(layer.root().to_path_buf());
        assert!(disk.append_to_file("C:\\GAME.EXE", b"x\r\n").is_err());
        assert!(!upper.join("GAME.EXE").exists());
    }

    /// A layer's listing gives each file's size, above and below, where
    /// the host's listing does (Windows): counting a drive's free space
    /// then stats no file (#3400).
    #[test]
    fn listings_give_the_sizes_above_and_below() {
        let dir = scratch("sizes");
        let layer = layer(&dir);
        let root = layer.root().to_path_buf();
        hostfs::write(root.join("SAVES/SLOT2.SAV"), b"second").unwrap();
        let mut sizes: Vec<(String, Option<u64>)> = hostfs::read_dir(root.join("SAVES"))
            .unwrap()
            .into_iter()
            .map(|e| (e.name.to_string_lossy().into_owned(), e.len))
            .collect();
        sizes.sort();
        let listed = |n| cfg!(windows).then_some(n);
        assert_eq!(
            sizes,
            [("SLOT1.SAV".to_string(), listed(3)), ("SLOT2.SAV".to_string(), listed(6))]
        );
        let root_dir = hostfs::read_dir(&root).unwrap();
        let saves = root_dir.iter().find(|e| e.name == "SAVES").unwrap();
        assert_eq!(saves.len, None, "a folder has no size");
    }

    #[test]
    fn a_folder_in_both_takes_one_stat_a_side_to_list_or_time() {
        let dir = scratch("calls");
        let layer = layer(&dir);
        let root = layer.root().to_path_buf();
        hostfs::write(root.join("SAVES/SLOT2.SAV"), b"second").unwrap();
        let saves = root.join("SAVES");
        let before = hostfs::host_calls();
        assert_eq!(hostfs::read_dir(&saves).unwrap().len(), 2);
        let listed = hostfs::host_calls();
        assert_eq!((listed.0 - before.0, listed.1 - before.1), (2, 2));
        let time = hostfs::folder_time(&saves).unwrap();
        let timed = hostfs::host_calls();
        assert_eq!((timed.0 - listed.0, timed.1 - listed.1), (2, 0));
        let above = std::fs::metadata(dir.join("upper/SAVES"))
            .unwrap()
            .modified()
            .unwrap();
        let below = std::fs::metadata(dir.join("lower/SAVES"))
            .unwrap()
            .modified()
            .unwrap();
        assert_eq!(time, above.max(below));
    }

    /// A file above hides the folder below it: listing it fails after
    /// one stat, above, and below isn't asked about.
    #[test]
    fn a_file_above_a_folder_lists_nothing_after_one_stat() {
        let dir = scratch("file-above");
        let layer = layer(&dir);
        std::fs::write(dir.join("upper/SAVES"), b"file").unwrap();
        let saves = layer.root().join("SAVES");
        let before = hostfs::host_calls();
        assert!(hostfs::read_dir(&saves).is_err());
        let after = hostfs::host_calls();
        assert_eq!((after.0 - before.0, after.1 - before.1), (1, 0));
    }

    #[test]
    fn writes_go_above_and_leave_what_is_below() {
        let dir = scratch("writes");
        let layer = layer(&dir);
        let root = layer.root().to_path_buf();
        let mut file = OpenOptions::new().read(true).write(true).open(root.join("SAVES/SLOT1.SAV")).unwrap();
        file.write_all(b"ONE").unwrap();
        drop(file);
        hostfs::write(root.join("SAVES/SLOT2.SAV"), b"two").unwrap();
        assert_eq!(hostfs::read(root.join("SAVES/SLOT1.SAV")).unwrap(), b"ONE");
        assert_eq!(std::fs::read(dir.join("lower/SAVES/SLOT1.SAV")).unwrap(), b"one");
        assert_eq!(std::fs::read(dir.join("upper/SAVES/SLOT2.SAV")).unwrap(), b"two");
        assert!(!dir.join("lower/SAVES/SLOT2.SAV").exists());
        assert_eq!(names(root.join("SAVES")), ["SLOT1.SAV", "SLOT2.SAV"]);
        assert_eq!(names(root.clone()), ["GAME.EXE", "SAVES"]);
        assert_eq!(hostfs::metadata(root.join("GAME.EXE")).unwrap().len, 4);
    }

    #[test]
    fn deleted_files_stay_deleted_until_made_again() {
        let dir = scratch("deletes");
        {
            let layer = layer(&dir);
            hostfs::remove_file(layer.root().join("GAME.EXE")).unwrap();
            assert!(!hostfs::exists(layer.root().join("GAME.EXE")));
            assert!(dir.join("lower/GAME.EXE").exists());
        }
        // Again, from the upper folder's list.
        let layer = layer(&dir);
        let root = layer.root().to_path_buf();
        assert_eq!(names(root.clone()), ["SAVES"]);
        hostfs::write(root.join("GAME.EXE"), b"new").unwrap();
        assert_eq!(hostfs::read(root.join("GAME.EXE")).unwrap(), b"new");
        assert!(!dir.join("upper").join(DELETED).exists());
    }

    #[test]
    fn a_folder_made_again_is_empty() {
        let dir = scratch("folders");
        let layer = layer(&dir);
        let root = layer.root().to_path_buf();
        assert!(hostfs::remove_dir(root.join("SAVES")).is_err(), "not empty");
        hostfs::remove_file(root.join("SAVES/SLOT1.SAV")).unwrap();
        hostfs::remove_dir(root.join("SAVES")).unwrap();
        assert!(!hostfs::is_dir(root.join("SAVES")));
        hostfs::create_dir(root.join("SAVES")).unwrap();
        assert!(names(root.join("SAVES")).is_empty());
        assert!(!hostfs::exists(root.join("SAVES/SLOT1.SAV")));
    }

    /// Windows 9x matches names without regard to case: a folder deleted
    /// and made again in another case is the folder deleted, and empty.
    /// Deleted again, it stays deleted.
    #[test]
    fn a_folder_made_again_in_another_case_is_empty() {
        let dir = scratch("folder_case");
        {
            let layer = layer(&dir);
            let root = layer.root().to_path_buf();
            hostfs::remove_file(root.join("SAVES/SLOT1.SAV")).unwrap();
            hostfs::remove_dir(root.join("SAVES")).unwrap();
            hostfs::create_dir(root.join("saves")).unwrap();
            assert_eq!(names(root.clone()), ["GAME.EXE", "saves"]);
            assert!(names(root.join("saves")).is_empty());
            assert!(!hostfs::exists(root.join("saves/SLOT1.SAV")));
            hostfs::remove_dir(root.join("saves")).unwrap();
            assert_eq!(names(root.clone()), ["GAME.EXE"]);
        }
        // Again, from the upper folder's list.
        let layer = layer(&dir);
        assert_eq!(names(layer.root().to_path_buf()), ["GAME.EXE"]);
    }

    /// A file deleted and opened again in another case, to be made if it
    /// isn't there, is a new, empty file.
    #[test]
    fn a_file_made_again_in_another_case_is_new() {
        let dir = scratch("file_case");
        let layer = layer(&dir);
        let root = layer.root().to_path_buf();
        hostfs::remove_file(root.join("GAME.EXE")).unwrap();
        let mut open = OpenOptions::new();
        drop(
            open.read(true)
                .write(true)
                .create(true)
                .open(root.join("game.exe"))
                .unwrap(),
        );
        assert_eq!(hostfs::read(root.join("game.exe")).unwrap(), b"");
        assert_eq!(names(root.clone()), ["SAVES", "game.exe"]);
        // The old spelling reaches the new file, or nothing (a host
        // whose folders match case), never the deleted one.
        assert!(hostfs::read(root.join("GAME.EXE")).unwrap_or_default().is_empty());
        assert_eq!(std::fs::read(dir.join("lower/GAME.EXE")).unwrap(), b"game");
    }

    /// An archive below matches names in any case on every host, as a
    /// folder does only on Windows and macOS.
    #[test]
    fn a_folder_made_again_in_another_case_over_an_archive_is_empty() {
        let dir = scratch("archive_case");
        let zip = crate::archive::zip::tests::zip(&[
            ("GAME.EXE", b"game", false),
            ("SAVES/SLOT1.SAV", b"one", false),
        ]);
        std::fs::write(dir.join("game.zip"), zip).unwrap();
        let archive = crate::archive::Archive::open(&dir.join("game.zip"), true).unwrap();
        let overlay = Overlay::new(Box::new(archive), Some(dir.join("upper"))).unwrap();
        let layer = hostfs::add_layer(Arc::new(overlay));
        let root = layer.root().to_path_buf();
        hostfs::remove_file(root.join("SAVES/SLOT1.SAV")).unwrap();
        hostfs::remove_dir(root.join("SAVES")).unwrap();
        hostfs::create_dir(root.join("saves")).unwrap();
        assert!(names(root.join("saves")).is_empty());
        assert!(!hostfs::exists(root.join("saves/SLOT1.SAV")));
        hostfs::remove_file(root.join("GAME.EXE")).unwrap();
        let mut open = OpenOptions::new();
        drop(
            open.read(true)
                .write(true)
                .create(true)
                .open(root.join("game.exe"))
                .unwrap(),
        );
        assert_eq!(hostfs::read(root.join("game.exe")).unwrap(), b"");
        assert!(hostfs::read(root.join("GAME.EXE")).unwrap_or_default().is_empty());
        assert!(!hostfs::exists(root.join("SAVES/SLOT1.SAV")));
    }

    /// An open for writing copies the file up at its first change, not
    /// before: a program that opens its data to write and never writes
    /// leaves it below (#2661).
    #[test]
    fn a_file_opened_to_write_is_copied_up_at_its_first_change() {
        let dir = scratch("first_change");
        let layer = layer(&dir);
        let root = layer.root().to_path_buf();
        let above = dir.join("upper/SAVES/SLOT1.SAV");
        let mut open = OpenOptions::new();
        let mut file = open.read(true).write(true).open(root.join("SAVES/SLOT1.SAV")).unwrap();
        let mut read = [0; 2];
        file.read_exact(&mut read).unwrap();
        assert_eq!(&read, b"on");
        drop(file);
        assert!(!above.exists(), "opened and read, not written");

        let mut file = open.open(root.join("SAVES/SLOT1.SAV")).unwrap();
        file.seek(SeekFrom::Start(1)).unwrap();
        file.write_all(b"NE").unwrap();
        drop(file);
        assert_eq!(std::fs::read(&above).unwrap(), b"oNE");
        assert_eq!(std::fs::read(dir.join("lower/SAVES/SLOT1.SAV")).unwrap(), b"one");

        let file = open.open(root.join("GAME.EXE")).unwrap();
        file.set_len(2).unwrap();
        drop(file);
        assert_eq!(std::fs::read(dir.join("upper/GAME.EXE")).unwrap(), b"ga");
    }

    /// The handles open on a file below go on with the copy once one of
    /// them writes, each at its own place, as Windows shows every handle
    /// what the others wrote.
    #[test]
    fn handles_open_below_follow_the_copy_up() {
        let dir = scratch("follow");
        let layer = layer(&dir);
        let root = layer.root().to_path_buf();
        let path = root.join("SAVES/SLOT1.SAV");
        let mut reader = OpenOptions::new().read(true).open(&path).unwrap();
        let mut writer = OpenOptions::new().read(true).write(true).open(&path).unwrap();
        let mut first = [0; 1];
        reader.read_exact(&mut first).unwrap();
        assert_eq!(&first, b"o");
        writer.write_all(b"ONE").unwrap();
        writer.flush().unwrap();
        let mut rest = Vec::new();
        reader.read_to_end(&mut rest).unwrap();
        assert_eq!(rest, b"NE");
        assert!(reader.write_all(b"x").is_err(), "opened to read");
        assert_eq!(hostfs::read(&path).unwrap(), b"ONE");
    }

    /// A file deleted while a handle is open on it below stays deleted:
    /// the handle reads what it had, and a write through it can't copy
    /// the file up and bring its name back.
    #[test]
    fn a_handle_open_below_does_not_bring_a_deleted_file_back() {
        let dir = scratch("deleted_open");
        let layer = layer(&dir);
        let root = layer.root().to_path_buf();
        let path = root.join("SAVES/SLOT1.SAV");
        let mut file = OpenOptions::new().read(true).write(true).open(&path).unwrap();
        hostfs::remove_file(&path).unwrap();
        let mut read = Vec::new();
        file.read_to_end(&mut read).unwrap();
        assert_eq!(read, b"one");
        assert!(file.write_all(b"x").is_err(), "deleted");
        drop(file);
        assert!(!hostfs::exists(&path));
        assert!(!dir.join("upper/SAVES/SLOT1.SAV").exists());
    }

    /// A handle open below follows its file through a rename that only
    /// changes its case, which moves the copy above it made.
    #[test]
    fn a_handle_open_below_follows_a_change_of_case() {
        let dir = scratch("recased_open");
        let layer = layer(&dir);
        let root = layer.root().to_path_buf();
        let mut file = OpenOptions::new().read(true).open(root.join("SAVES/SLOT1.SAV")).unwrap();
        hostfs::rename(root.join("SAVES/SLOT1.SAV"), root.join("SAVES/Slot1.sav")).unwrap();
        let mut read = Vec::new();
        file.read_to_end(&mut read).unwrap();
        assert_eq!(read, b"one");
        assert_eq!(names(root.join("SAVES")), ["Slot1.sav"]);
    }

    /// A handle open below to write still reads its file after the file
    /// is made read-only, which copies it up.
    #[test]
    fn a_handle_open_below_reads_its_file_made_read_only() {
        let dir = scratch("readonly_open");
        let layer = layer(&dir);
        let root = layer.root().to_path_buf();
        let path = root.join("SAVES/SLOT1.SAV");
        let mut file = OpenOptions::new().read(true).write(true).open(&path).unwrap();
        hostfs::set_readonly(&path, true).unwrap();
        let mut read = Vec::new();
        let result = file.read_to_end(&mut read);
        drop(file);
        hostfs::set_readonly(&path, false).unwrap();
        result.unwrap();
        assert_eq!(read, b"one");
    }

    #[test]
    fn renames_copy_up() {
        let dir = scratch("renames");
        let layer = layer(&dir);
        let root = layer.root().to_path_buf();
        hostfs::rename(root.join("SAVES"), root.join("OLD")).unwrap();
        assert_eq!(names(root.clone()), ["GAME.EXE", "OLD"]);
        assert_eq!(hostfs::read(root.join("OLD/SLOT1.SAV")).unwrap(), b"one");
        assert!(dir.join("lower/SAVES/SLOT1.SAV").exists());
        hostfs::write(root.join("NEW.TXT"), b"x").unwrap();
        hostfs::rename(root.join("NEW.TXT"), root.join("OLD/NEW.TXT")).unwrap();
        assert_eq!(names(root.join("OLD")), ["NEW.TXT", "SLOT1.SAV"]);
    }

    /// A rename to the name in another case renames the entry in its own
    /// folder, whatever case `to` spells the folders on the way in, and a
    /// file read-only below is read-only above.
    #[test]
    fn a_rename_to_another_case_keeps_the_folder_and_the_read_only_flag() {
        let dir = scratch("recase");
        let lower = dir.join("lower/SAVES/SLOT1.SAV");
        let set_readonly = |path: &Path, readonly: bool| {
            let mut perms = std::fs::metadata(path).unwrap().permissions();
            perms.set_readonly(readonly);
            std::fs::set_permissions(path, perms).unwrap();
        };
        set_readonly(&lower, true);
        let layer = layer(&dir);
        let root = layer.root().to_path_buf();
        hostfs::rename(root.join("SAVES/SLOT1.SAV"), root.join("saves/Slot1.sav")).unwrap();
        assert_eq!(names(root.clone()), ["GAME.EXE", "SAVES"]);
        assert_eq!(names(root.join("SAVES")), ["Slot1.sav"]);
        assert_eq!(hostfs::read(root.join("SAVES/Slot1.sav")).unwrap(), b"one");
        assert!(hostfs::metadata(root.join("SAVES/Slot1.sav")).unwrap().readonly);
        set_readonly(&lower, false);
        set_readonly(&dir.join("upper/SAVES/Slot1.sav"), false);
    }

    #[test]
    fn without_an_upper_folder_nothing_is_written() {
        let dir = scratch("readonly");
        let overlay = Overlay::new(
            Box::new(Folder::new(dir.join("lower"), HostGuard::default())),
            None,
        )
        .unwrap();
        let layer = hostfs::add_layer(Arc::new(overlay));
        assert_eq!(hostfs::read(layer.root().join("GAME.EXE")).unwrap(), b"game");
        assert!(hostfs::write(layer.root().join("NEW.TXT"), b"x").is_err());
        assert!(hostfs::remove_file(layer.root().join("GAME.EXE")).is_err());
    }

    #[test]
    fn names_joined_to_the_parent_of_a_file_at_the_root_reach_the_layer() {
        // The parent of `layerN:/GAME.EXE` is `layerN:`, and on Windows a
        // name joined to it is `layerN:\SAVES`.
        let dir = scratch("joined");
        let layer = layer(&dir);
        let parent = layer.root().join("GAME.EXE").parent().unwrap().to_path_buf();
        assert_eq!(hostfs::read(parent.join("GAME.EXE")).unwrap(), b"game");
        assert!(hostfs::is_dir(parent.join("SAVES")));
        assert_eq!(names(parent.clone()), ["GAME.EXE", "SAVES"]);
        let backslashed = PathBuf::from(format!("{:?}:\\SAVES\\SLOT1.SAV", layer));
        assert_eq!(hostfs::read(&backslashed).unwrap(), b"one");
        hostfs::write(PathBuf::from(format!("{:?}:\\NEW.TXT", layer)), b"x").unwrap();
        assert_eq!(std::fs::read(dir.join("upper/NEW.TXT")).unwrap(), b"x");
    }
}
