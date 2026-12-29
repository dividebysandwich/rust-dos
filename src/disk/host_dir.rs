//! The cache of host folder entries and FindNext listings.

use super::look::Look;
use super::*;
use std::collections::HashSet;
use std::ffi::{OsStr, OsString};
use std::time::Duration;
use web_time::Instant;

/// A host folder's entries: each long name with its DOS name.
type Entries = Rc<[(String, String)]>;

/// The entries of host folders as last read, with their DOS names. Each
/// component of a DOS path is looked up among the entries of its folder,
/// so without this every open, attribute call and FindNext reads and sorts
/// every folder on its path.
///
/// A folder's entries are read again when the guest changed anything on a
/// host drive since (`changed`), and when the folder's modification time
/// moved (another program added, removed or renamed something in it). A
/// time under `RECENT` old is too close to tell a change made in the same
/// tick of a coarse clock (2 seconds on FAT) from the read, so the entries
/// of such a folder are kept for `TRUST` alone and then read again. An
/// installer copying into a folder keeps its time recent for minutes, and
/// polls for each file before it writes it: Fields of Fire's setup looked
/// up 2,000 missing names a second in a folder of 500 files, each of them
/// read and sorted three times. A write overlay's folder (a layer, which
/// game profiles mount their drives through) has the later time of its
/// folders above and below (`hostfs::folder_time`), and is kept the same
/// way: read afresh, each of MechCommander's opens during a mission's load
/// took 1.5 to 3.7 ms reading the six folders on its path, several hundred
/// of them in a few seconds, which held single host frames for up to
/// 150 ms (#1359). Folders that only the libretro frontend's backend
/// reaches aren't kept: their times aren't known.
///
/// Checking a folder's time costs a stat, and a path names several
/// folders, so a folder whose time was checked less than `TRUST` ago is
/// used without checking it again. Another program's change shows within
/// `TRUST`; the guest's own changes show at once.
///
/// A folder's time doesn't always move when another program changes it:
/// Windows doesn't update it on FAT and exFAT, and unpackers and copy tools
/// set it back. So a name that isn't among a folder's kept entries is
/// looked for again in a fresh read (`reread`) before it counts as missing.
/// A name that a read less than `TRUST` ago didn't have counts as missing
/// without another read (`known_missing`), whether or not it was asked
/// for before: programs poll for files that aren't there (Sub Culture
/// opens a missing sound file fifty times a second), others ask for many
/// names a folder lacks (Polaris SnoCross looks for over 16,000 texture
/// files that aren't there in one load, in folders of a dozen files), and
/// a read of a folder takes far longer than the call should. Another
/// program's file shows within `TRUST` this way too. A missing name isn't
/// statted or opened on the host either (`DiskController::locate_found`):
/// Sub Culture's open asked the host five times about the missing file,
/// and now asks once (whether its folder is a folder). A name the guest
/// is about to create is looked for again (`look_again`), so that a file
/// another program made in the meantime is the one the guest gets.
///
/// The listings of the last few searches are kept the same way, for
/// FindNext (`DiskController::find_directory_entry`), whatever their size:
/// a listing stats each entry. FindFirst always lists afresh, so where a
/// folder's time doesn't move, a file another program adds mid-search
/// shows on the next FindFirst. A search keeps its listing as the slots
/// of a FAT directory: a search whose folder changed lists it again and
/// puts each entry back in its slot (`relist`), so that a program
/// deleting or renaming each file it finds gets the next one, as DOS
/// gives it on a disk. That listing reads the folder's names again, but
/// less than `TRUST` after one that statted every entry it stats only the
/// entries the guest changed since and those the search didn't have
/// (`HostStats`). Ultima VII's U7.EXE empties a folder of 175 files with
/// FindNext for a new game, and a stat of each file left for each file
/// deleted held the host for about half a second. So a size, time or
/// attribute that another program changes mid-search shows within `TRUST`
/// where a listing made then would have shown it.
#[derive(Default)]
pub(super) struct HostDirCache {
    /// Counts the guest's changes to the names in host folders.
    pub(super) changes: Cell<u64>,
    pub(super) dirs: RefCell<HashMap<PathBuf, HostDir>>,
    /// Counts the looks at kept folders (`HostDir::used`).
    uses: Cell<u64>,
    /// The most recent search last. The guest's changes are noted in the
    /// searches of the folders they were made in (`touched`).
    pub(super) searches: RefCell<Vec<HostSearch>>,
    /// What the files in host folders take, as counted for the free space
    /// of their drives, by (folder, cluster size, most counted). Counting
    /// reads every file's size, so a folder's count is kept as its entries
    /// are: until its time moves, checked once in `TRUST`, and for `TRUST`
    /// alone while that time is `RECENT`. The files the guest changes in
    /// it (`touched`) are counted again one by one on the next look, so
    /// free space drops as a file is written without the whole folder
    /// being counted again: an installer asks for it before each block it
    /// writes. A file another program resizes shows when its folder is
    /// counted again, as a change by the guest in it does once the count
    /// is `TRUST` old.
    pub(super) usage: RefCell<HashMap<(PathBuf, u64, u64), DirUsage>>,
    /// How the free space of the drive on each root folder is found, once
    /// it was asked for (`large_tree`).
    pub(super) trees: RefCell<HashMap<PathBuf, Tree>>,
    /// The work of counting free space since the emulator started
    /// (`/api/stats`): folders counted, and files whose size took a
    /// call of its own (a stat) instead of coming with their folder's
    /// listing.
    pub(super) usage_work: Cell<UsageWork>,
    /// The host handles of files the guest wrote and closed, kept for an
    /// open that follows (`ClosedFiles`).
    pub(super) closed: ClosedFiles,
    /// What the call running now found of its paths (`Look`).
    pub(super) look: Look,
    /// The time `TRUST` is measured by in tests: it stands still from the
    /// first look and moves on only by `expire`, so how long a test takes
    /// doesn't change what it sees.
    #[cfg(test)]
    clock: Cell<Option<Instant>>,
    /// Folders read for their entries, and counted for their usage: what
    /// tests check a lookup's cost by.
    #[cfg(test)]
    pub(super) reads: Cell<u32>,
    #[cfg(test)]
    pub(super) counts: Cell<u32>,
}

/// The clusters a host folder's own files take, its folders, and how many
/// files it has.
pub(super) type Usage = (u64, Rc<[PathBuf]>, u64);

/// The folders and files that a drive's free space counts one by one. A
/// folder with more, such as a whole disk of the host, is `Tree::Large`:
/// counting all of it would hold the machine for minutes. The limits are
/// numbers of things and not a time, so that two runs give the same free
/// space. Of 44 installed games one has more: Colin McRae Rally, with 656
/// folders. The Sims 2 has 255 folders and 2,371 files. A spinning disk
/// took 22 s to list 911 folders that the host had not read before.
#[cfg(not(test))]
pub(super) const COUNTED_FOLDERS: u64 = 400;
#[cfg(not(test))]
pub(super) const COUNTED_FILES: u64 = 20_000;
#[cfg(test)]
pub(super) const COUNTED_FOLDERS: u64 = 20;
#[cfg(test)]
pub(super) const COUNTED_FILES: u64 = 100;

/// How the free space of the drive on a root folder is found.
pub(super) enum Tree {
    /// By counting its files, which were all counted once.
    Counted,
    /// It has more folders or files than are counted: a fixed amount is in
    /// use, and what the guest changes in it since that was found.
    Large(HashMap<PathBuf, Change>),
}

/// What a file or folder of a `Large` drive took before the guest changed
/// it, and takes now, or took when it was last looked at, if it was changed
/// since (`stale`). None for nothing. `was` has more than one where files
/// that were there before the guest's changes had the name in turn.
#[derive(Debug, Default)]
pub(super) struct Change {
    was: Vec<Size>,
    is: Option<Size>,
    stale: bool,
}

impl Change {
    /// Nothing changed yet: it is `now`, as it was before.
    fn none(now: Option<Size>) -> Change {
        Change {
            was: now.into_iter().collect(),
            is: now,
            stale: false,
        }
    }
}

/// What the drive on a `Large` folder has in use before the guest changes
/// anything (`HostDirCache::large_tree`).
#[derive(Clone, Copy, Debug)]
pub(super) struct LargeUse {
    pub(super) bytes: u64,
    /// The clusters by which the drive's free space drops before it goes
    /// back up (`hard_disk_free`, `windows_hard_disk_free`).
    pub(super) step: u64,
}

/// What takes room on a drive: a folder, or a file of a length.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Size {
    Folder,
    File(u64),
}

impl Size {
    pub(super) fn of(meta: &hostfs::Meta) -> Size {
        if meta.is_dir {
            Size::Folder
        } else {
            Size::File(meta.len)
        }
    }

    /// What is at `path` on the host.
    pub(super) fn at(path: &Path) -> Option<Size> {
        hostfs::metadata(path).ok().map(|m| Size::of(&m))
    }
}

/// What counting free space took (`HostDirCache::usage_work`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) struct UsageWork {
    /// Folders listed and counted.
    pub(super) folders: u64,
    /// Files statted for their size.
    pub(super) stats: u64,
    /// The host's own calls that counting the folders made, their times
    /// taken included (`hostfs::host_calls`): paths statted, and folders
    /// listed.
    pub(super) host_stats: u64,
    pub(super) host_listings: u64,
}

/// What the files of a host folder take, as counted.
pub(super) struct DirCount {
    /// The clusters its files take.
    pub(super) clusters: u64,
    /// Its folders.
    pub(super) dirs: Rc<[PathBuf]>,
    /// How many files were counted.
    pub(super) seen: u64,
    /// The clusters each file takes, by its name; None where counting
    /// stopped at the most it counts, before every file.
    pub(super) files: Option<HashMap<OsString, u64>>,
    /// The files statted for their size in counting it.
    pub(super) stats: u64,
}

impl DirCount {
    /// Count the entry `name` of the folder `dir` again, in clusters of
    /// `cluster_bytes`: false where the folder has to be counted again
    /// instead, as one of its folders came or went, or not every file was
    /// counted. Adds 1 to `stats` for the stat it takes.
    fn recount(&mut self, dir: &Path, name: &OsStr, cluster_bytes: u64, stats: &mut u64) -> bool {
        if host_private(&name.to_string_lossy()) {
            return true;
        }
        let Some(files) = self.files.as_mut() else {
            return false;
        };
        let path = dir.join(name);
        *stats += 1;
        let meta = hostfs::metadata(&path).ok();
        if self.dirs.contains(&path) || meta.is_some_and(|m| m.is_dir) {
            return false;
        }
        let was = match meta {
            Some(meta) => files.insert(name.to_owned(), meta.len.div_ceil(cluster_bytes)),
            None => files.remove(name),
        };
        let now = files.get(name).copied().unwrap_or(0);
        self.clusters = self.clusters - was.unwrap_or(0) + now;
        // Kept in step, or whether the drive of a folder above is `Large`,
        // which is counted from this one too, would depend on when the
        // host's clock had it counted.
        self.seen = files.len() as u64;
        true
    }
}

/// A folder's count, its modification time then (None for a `RECENT`
/// one), and the entries the guest changed since.
pub(super) struct DirUsage {
    modified: Option<std::time::SystemTime>,
    /// When the folder was counted.
    counted: Instant,
    /// When its time was last found to be `modified`.
    checked: Instant,
    count: DirCount,
    /// The names of its entries the guest changed since (`touched`).
    pending: Vec<OsString>,
}

/// What a host folder's modification time says about keeping what was
/// read of it (`HostDirCache::settled`).
#[derive(Clone, Copy, PartialEq, Eq)]
enum Settled {
    /// `RECENT` or more in the past: kept until the time moves.
    At(std::time::SystemTime),
    /// Under `RECENT` old: kept for `TRUST`, then read again.
    Recent,
    /// A folder `std::fs` doesn't reach, or no folder: not kept.
    Unknown,
}

impl Settled {
    /// The time a kept read is checked against; None for one that is
    /// read again after `TRUST`.
    fn time(self) -> Option<std::time::SystemTime> {
        match self {
            Settled::At(at) => Some(at),
            _ => None,
        }
    }
}

/// A search of a host folder, as last listed.
pub(super) struct HostSearch {
    pub(super) key: SearchKey,
    /// The folder's time when listed; None for a `RECENT` folder, or one
    /// `std::fs` doesn't reach, which is listed again for each FindNext.
    modified: Option<std::time::SystemTime>,
    /// The next listing stats every entry (`HostSearch::expire`).
    stale: bool,
    /// The host names of the entries the guest changed since (`touched`).
    pending: HashSet<OsString>,
    /// The guest's renames in the folder since, old and new DOS names
    /// (`renamed`), which keep the file in its slot.
    renames: Vec<(String, String)>,
    /// The matching entries in their slots, in the order FindFirst listed
    /// them. A slot whose file went is None and stays, as a deleted entry
    /// does in a FAT directory, so FindNext's index keeps its place.
    slots: Rc<[Option<DosDirEntry>]>,
    /// The entries the last listing statted or took as they were, by host
    /// name (`HostStats::now`).
    stats: HashMap<String, DosDirEntry>,
    /// When a listing last statted every entry.
    asked: Instant,
    /// Whether the last listing did, taking none as it was.
    whole: bool,
}

impl HostSearch {
    /// The next listing stats every entry, so what is kept to spare it
    /// stats goes.
    fn expire(&mut self) {
        self.stale = true;
        self.pending = HashSet::new();
        self.stats = HashMap::new();
    }

    /// Takes the entries the guest changed nothing in since the last
    /// listing, by host name. Names are compared in lower case: a path the
    /// guest changed may spell its name in another case than the folder
    /// does. On a host that tells cases apart, an entry whose name differs
    /// from a changed one in case alone is statted for nothing.
    fn unchanged(&mut self) -> HashMap<String, DosDirEntry> {
        let mut stats = std::mem::take(&mut self.stats);
        if !self.pending.is_empty() {
            let lower = |name: &OsString| name.to_string_lossy().to_lowercase();
            let changed: HashSet<String> = self.pending.iter().map(lower).collect();
            stats.retain(|name, _| !changed.contains(&name.to_lowercase()));
        }
        stats
    }
}

/// The host's answers about a folder's entries (size, time, attributes)
/// for one listing of a search. It takes the entries in `had` as they were
/// instead of asking the host about each again (`HostDirCache::search`).
///
/// They are kept by host name, not by the DOS name programs see: a file
/// another program makes can get the alias of one that is gone, and the
/// volume label can have a folder's name. An entry that the search's
/// attributes don't take, such as a folder, is kept too, so that it isn't
/// asked about for each FindNext.
#[derive(Default)]
pub(super) struct HostStats {
    /// The entries the search had that the guest changed nothing in since.
    had: HashMap<String, DosDirEntry>,
    /// The entries of this listing.
    now: HashMap<String, DosDirEntry>,
    /// Whether one of `had` was taken.
    reused: bool,
}

impl HostStats {
    /// The entry of the host's file or folder `host`, whose DOS name is
    /// `dos`: as the search had it, or from `ask`, which gives None for
    /// one the host won't stat.
    pub(super) fn entry(
        &mut self,
        host: &str,
        dos: &str,
        ask: impl FnOnce() -> Option<DosDirEntry>,
    ) -> Option<DosDirEntry> {
        let (name, entry) = match self.had.remove_entry(host) {
            Some((name, mut entry)) => {
                self.reused = true;
                if entry.filename != dos {
                    entry.filename = dos.to_string();
                }
                (name, entry)
            }
            None => (host.to_string(), ask()?),
        };
        self.now.insert(name, entry.clone());
        Some(entry)
    }
}

/// What a search lists: the matches of `pattern` (in the 8.3 form the DTA
/// keeps for FindNext) among the entries of the host folder `dir` with
/// search attributes `attr`, on a drive that is writable or not, and that
/// has `dir` as its root (no "." and ".." entries) or not.
#[derive(PartialEq, Eq)]
pub(super) struct SearchKey {
    pub(super) dir: PathBuf,
    pub(super) pattern: [u8; 11],
    pub(super) attr: u16,
    pub(super) writable: bool,
    pub(super) root: bool,
}

pub(super) struct HostDir {
    /// The folder's time when read; None for a `RECENT` one, whose
    /// entries are read again after `TRUST`.
    modified: Option<std::time::SystemTime>,
    changes: u64,
    /// When the folder's time was last found to be `modified`.
    checked: Instant,
    /// When `entries` were read.
    read: Instant,
    entries: Rc<[(String, String)]>,
    /// Whether a name `entries` lack counts as missing until `TRUST` after
    /// `read` (`known_missing`): not once the guest is about to create a
    /// file (`look_again`).
    misses_hold: bool,
    /// When the folder was last looked at, on `HostDirCache::uses`'s
    /// count: the folder looked at longest ago goes first.
    used: Cell<u64>,
}

impl HostDirCache {
    /// How recent a folder's modification time can be for its entries to
    /// be kept.
    const RECENT: std::time::Duration = std::time::Duration::from_secs(2);
    /// How long a folder's entries are used without checking its time, and
    /// how long a name a read didn't have counts as missing without
    /// reading the folder again.
    const TRUST: Duration = Duration::from_secs(1);
    /// Folders kept at most; the one looked at longest ago is dropped to
    /// make room for another, so the folders that every path goes
    /// through stay. Polaris SnoCross's race load looks in more than 64
    /// folders: dropping whichever folder the map listed first, which
    /// changes from run to run, two runs of its race scene read 1,273 and
    /// 10,392 folders, and two runs this way 304 and 292.
    const MAX_DIRS: usize = 64;
    /// Searches kept at most: a program walking a tree has one open per
    /// level.
    const MAX_SEARCHES: usize = 8;

    /// Now, as `TRUST` is measured.
    fn now(&self) -> Instant {
        #[cfg(test)]
        {
            let now = self.clock.get().unwrap_or_else(Instant::now);
            self.clock.set(Some(now));
            now
        }
        #[cfg(not(test))]
        Instant::now()
    }

    /// How long ago `then` was, as `TRUST` is measured.
    fn since(&self, then: Instant) -> Duration {
        self.now().saturating_duration_since(then)
    }

    /// The kept folder `kept` is looked at now.
    fn use_dir(&self, kept: &HostDir) {
        let tick = self.uses.get().wrapping_add(1);
        self.uses.set(tick);
        kept.used.set(tick);
    }

    /// The guest created, wrote, deleted or renamed something on a host
    /// drive: every folder is read again, and the lengths open host files
    /// keep are asked of the host again (`HostFile::len`).
    pub(super) fn changed(&self) {
        self.look.forget();
        self.changes.set(self.changes.get().wrapping_add(1));
        host_file_written();
    }

    /// Host folders changed outside the guest's file calls (a state was
    /// loaded, a shared disk copied back): nothing kept is used again. The
    /// files the guest changed on `Large` drives are looked at again, so a
    /// state loaded in the middle of an installation leaves the free space
    /// to what is on the host, as on a drive that is counted. Those it
    /// deleted aren't (`removed`).
    pub(super) fn forget(&self) {
        self.changed();
        self.searches.borrow_mut().clear();
        self.usage.borrow_mut().clear();
        self.closed.clear();
        for tree in self.trees.borrow_mut().values_mut() {
            let Tree::Large(changes) = tree else { continue };
            for change in changes.values_mut() {
                change.stale |= change.is.is_some();
            }
        }
    }

    /// The guest created, wrote, resized, deleted or renamed the host file
    /// or folder `path`, or changed its time or attributes: the searches of
    /// its folder, and of `path` and the folders under it, list them again.
    /// Those of its folder ask the host about `path` and not about the
    /// entries the guest left alone (`HostStats`), so each change the guest
    /// makes to a host file has to come here. Searches of other folders are
    /// kept, so a program copying the files it finds into another folder
    /// doesn't list its source each time.
    ///
    /// `path` is counted again in its folder's count on the next look, and
    /// the counts of `path` and the folders under it, as folders, are
    /// dropped, so a folder renamed or removed leaves no counts behind.
    pub(super) fn touched(&self, path: &Path) {
        self.look.forget();
        let parent = path.parent();
        let name = path.file_name();
        self.usage.borrow_mut().retain(|(dir, ..), kept| {
            if dir.starts_with(path) {
                return false;
            }
            if Some(dir.as_path()) != parent {
                return true;
            }
            match name {
                Some(name) if kept.count.files.is_some() => {
                    if !kept.pending.iter().any(|p| p == name) {
                        kept.pending.push(name.to_owned());
                    }
                    true
                }
                _ => false,
            }
        });
        for tree in self.trees.borrow_mut().values_mut() {
            if let Tree::Large(changes) = tree
                && let Some(change) = changes.get_mut(path)
            {
                change.stale = true;
            }
        }
        for search in self.searches.borrow_mut().iter_mut() {
            if search.stale {
                continue;
            }
            if search.key.dir.starts_with(path) {
                search.expire();
            } else if Some(search.key.dir.as_path()) == parent {
                match name {
                    Some(name) if self.since(search.asked) < Self::TRUST => {
                        if !search.pending.contains(name) {
                            search.pending.insert(name.to_owned());
                        }
                    }
                    // Its next listing stats every entry by now. DOS has no
                    // call that ends a search, so a kept one may never go
                    // on, and an installer that fills its folder would add
                    // a name for each file.
                    _ => search.expire(),
                }
            }
        }
    }

    /// The guest is about to create, write, delete or rename the host file
    /// or folder `path`, which is `now` (None for nothing): the drives on
    /// `Large` folders above it take what it was from their files.
    /// `touched` follows once it is done.
    pub(super) fn before_change(&self, path: &Path, now: impl Fn() -> Option<Size>) {
        for (root, tree) in self.trees.borrow_mut().iter_mut() {
            let Tree::Large(changes) = tree else { continue };
            if path == root || !path.starts_with(root) {
                continue;
            }
            match changes.get_mut(path) {
                None => {
                    changes.insert(path.to_path_buf(), Change::none(now()));
                }
                // The guest deleted what was there, and gave the folder's
                // name to another, whose file it hasn't changed yet.
                Some(change) if change.is.is_none() && !change.stale => {
                    change.is = now();
                    change.was.extend(change.is);
                }
                Some(_) => {}
            }
        }
    }

    /// The guest deleted the host file or folder `path`: it takes nothing
    /// now (after `touched`). The host isn't asked, since one that folds
    /// case would answer with a file made since by the same name in another
    /// case, which is counted by its own: SAVE.DAT from a DOS program that
    /// deleted "save.dat" first.
    pub(super) fn removed(&self, path: &Path) {
        for tree in self.trees.borrow_mut().values_mut() {
            if let Tree::Large(changes) = tree
                && let Some(mut change) = changes.remove(path)
                // Nothing is left to know of a file that the guest made.
                && !change.was.is_empty()
            {
                (change.is, change.stale) = (None, false);
                changes.insert(path.to_path_buf(), change);
            }
        }
    }

    /// The guest renamed the host file or folder `source` to `target`:
    /// what it changed there, and in that folder, goes by the new names,
    /// and nothing by the old ones, which a host may still answer to (a
    /// name in another case).
    fn moved_changes(&self, source: &Path, target: &Path) {
        if source == target {
            return;
        }
        for (root, tree) in self.trees.borrow_mut().iter_mut() {
            let Tree::Large(changes) = tree else { continue };
            // Another drive's folder may hold this one, and move things out
            // of it and into it.
            let inside = |path: &Path| path != root && path.starts_with(root);
            let moved: Vec<PathBuf> = changes
                .keys()
                .filter(|p| p.starts_with(source))
                .cloned()
                .collect();
            for old in moved {
                let Some(mut change) = changes.remove(&old) else {
                    continue;
                };
                if let Some(new) = moved_path(&old, source, target).filter(|new| inside(new)) {
                    let there = changes.entry(new).or_default();
                    (there.is, there.stale) = (change.is, change.stale);
                    there.was.append(&mut change.was);
                } else if !change.was.is_empty() {
                    (change.is, change.stale) = (None, false);
                    changes.insert(old, change);
                }
            }
            if inside(target) {
                changes.entry(target.to_path_buf()).or_default().stale = true;
            }
        }
    }

    /// The clusters of `cluster_bytes` in use on the drive on `root`, if
    /// its folder is `Large`: `base`, with what the guest changed since
    /// that was found. Nothing but the files it changed since the last call
    /// is looked at, and the files in `writing`, which were open before
    /// that and grow without another `before_change`. At least one, so that
    /// deleting files never makes the drive an empty one. Once the guest
    /// deleted more than `base`, the free space goes on from the other end
    /// of its step, as a counted drive's does, so that it still drops with
    /// what is written next.
    pub(super) fn large_tree(
        &self,
        root: &Path,
        cluster_bytes: u64,
        base: LargeUse,
        writing: &[&Path],
    ) -> Option<u64> {
        let mut trees = self.trees.borrow_mut();
        let Tree::Large(changes) = trees.get_mut(root)? else {
            return None;
        };
        let mut used = base.bytes.div_ceil(cluster_bytes) as i64;
        let mut stats = 0;
        for &path in writing {
            if path.starts_with(root) && !changes.contains_key(path) {
                stats += 1;
                changes.insert(path.to_path_buf(), Change::none(Size::at(path)));
            }
        }
        for (path, change) in changes.iter_mut() {
            if std::mem::take(&mut change.stale) {
                stats += 1;
                change.is = Size::at(path);
            }
            let clusters = |size: &Size| match size {
                Size::Folder => 1,
                Size::File(len) => len.div_ceil(cluster_bytes) as i64,
            };
            used += change.is.as_ref().map_or(0, clusters);
            used -= change.was.iter().map(clusters).sum::<i64>();
        }
        let mut work = self.usage_work.get();
        work.stats += stats;
        self.usage_work.set(work);
        if used < 0 {
            used = used.rem_euclid(base.step as i64);
        }
        Some(used.max(1) as u64)
    }

    /// How many folders and files the drive on `root` counts before it is
    /// `Large`. The first count decides: a drive that was counted in full
    /// is counted for as long as it is mounted, so that its free space
    /// doesn't jump while the guest installs something.
    pub(super) fn count_limit(&self, root: &Path) -> (u64, u64) {
        match self.trees.borrow().get(root) {
            Some(Tree::Counted) => (u64::MAX, u64::MAX),
            _ => (COUNTED_FOLDERS, COUNTED_FILES),
        }
    }

    /// A drive was mounted on `root`, which no other drive is on: it is
    /// counted. Returns how its free space was found before.
    pub(super) fn mounted(&self, root: &Path) -> Option<Tree> {
        self.trees.borrow_mut().remove(root)
    }

    /// A load that took `tree` for `root` (`mounted`) failed.
    pub(super) fn put_tree_back(&self, root: PathBuf, tree: Tree) {
        self.trees.borrow_mut().insert(root, tree);
    }

    /// The drives are on `roots`: nothing is kept for another folder.
    pub(super) fn keep_trees(&self, roots: &[&Path]) {
        let mut trees = self.trees.borrow_mut();
        trees.retain(|root, _| roots.contains(&root.as_path()));
    }

    /// The drive on `root` was counted in full, or is `Large`.
    pub(super) fn found_tree(&self, root: &Path, large: bool) {
        let tree = if large {
            // The folders' counts are of no use any more.
            let mut usage = self.usage.borrow_mut();
            usage.retain(|(dir, ..), _| !dir.starts_with(root));
            Tree::Large(HashMap::new())
        } else {
            Tree::Counted
        };
        self.trees.borrow_mut().insert(root.to_path_buf(), tree);
    }

    /// The guest renamed the host file or folder `source` to `target`,
    /// whose DOS names are `from` and `to` (`touched` for both). In one
    /// folder, DOS renames the entry in its slot: a search of the folder
    /// that found it doesn't find it again under its new name, and one
    /// that hasn't finds it there.
    pub(super) fn renamed(&self, source: &Path, target: &Path, from: &str, to: &str) {
        self.touched(source);
        self.touched(target);
        self.moved_changes(source, target);
        let dir = source.parent();
        if dir.is_none() || dir != target.parent() {
            return;
        }
        let names = (from.to_ascii_uppercase(), to.to_ascii_uppercase());
        for search in self.searches.borrow_mut().iter_mut() {
            if Some(search.key.dir.as_path()) == dir {
                search.renames.push(names.clone());
            }
        }
    }

    /// What the files in the host folder `dir` take with clusters of
    /// `cluster_bytes`, counted up to `cap`, kept or from `count`.
    pub(super) fn usage(
        &self,
        dir: &Path,
        cluster_bytes: u64,
        cap: u64,
        count: impl FnOnce() -> DirCount,
    ) -> Usage {
        let key = (dir.to_path_buf(), cluster_bytes, cap);
        let mut kept = self.usage.borrow_mut();
        if let Some(found) = kept.get_mut(&key)
            && self.usage_holds(dir, found, cluster_bytes)
        {
            let count = &found.count;
            return (count.clusters, count.dirs.clone(), count.seen);
        }
        // The time is taken before the count, so that a change made in
        // between shows as a newer time on a later look.
        let before = crate::hostfs::host_calls();
        let settled = Self::settled(dir);
        #[cfg(test)]
        self.counts.set(self.counts.get() + 1);
        let count = count();
        let after = crate::hostfs::host_calls();
        let mut work = self.usage_work.get();
        work.folders += 1;
        work.stats += count.stats;
        work.host_stats += after.0 - before.0;
        work.host_listings += after.1 - before.1;
        self.usage_work.set(work);
        let usage = (count.clusters, count.dirs.clone(), count.seen);
        if settled == Settled::Unknown {
            kept.remove(&key);
        } else {
            let now = self.now();
            let modified = settled.time();
            let pending = Vec::new();
            kept.insert(
                key,
                DirUsage {
                    modified,
                    counted: now,
                    checked: now,
                    count,
                    pending,
                },
            );
        }
        usage
    }

    /// Whether the kept count `found` of the host folder `dir`, in
    /// clusters of `cluster_bytes`, still holds, with the entries the
    /// guest changed since counted again. Its time is checked once in
    /// `TRUST`, and a `RECENT` folder is counted again after `TRUST`.
    /// Changed entries are counted one by one within `TRUST` of the count,
    /// and the whole folder again after that, so that a file another
    /// program resized shows too.
    fn usage_holds(&self, dir: &Path, found: &mut DirUsage, cluster_bytes: u64) -> bool {
        if self.since(found.checked) >= Self::TRUST {
            match (Self::settled(dir), found.modified) {
                (Settled::At(at), Some(kept)) if at == kept => found.checked = self.now(),
                _ => return false,
            }
        }
        if found.pending.is_empty() {
            return true;
        }
        if self.since(found.counted) >= Self::TRUST {
            return false;
        }
        let pending = std::mem::take(&mut found.pending);
        let mut stats = 0;
        let holds = pending
            .iter()
            .all(|name| found.count.recount(dir, name, cluster_bytes, &mut stats));
        let mut work = self.usage_work.get();
        work.stats += stats;
        self.usage_work.set(work);
        holds
    }

    /// What the modification time of the host folder `dir` says about
    /// keeping what was read of it: whether it is a folder with a time
    /// (`hostfs::folder_time`), and that time if it is `RECENT` or more in
    /// the past.
    fn settled(dir: &Path) -> Settled {
        let Some(at) = hostfs::folder_time(dir) else {
            return Settled::Unknown;
        };
        // `web_time`'s clock: `SystemTime::elapsed` panics in the
        // browser, whose server directories' drives come here too.
        let now = web_time::SystemTime::now().duration_since(web_time::UNIX_EPOCH).ok();
        let then = at.duration_since(std::time::UNIX_EPOCH).ok();
        let age = now.zip(then).and_then(|(now, then)| now.checked_sub(then));
        if age.is_some_and(|age| age >= Self::RECENT) {
            Settled::At(at)
        } else {
            Settled::Recent
        }
    }

    /// The entries of `dir` from `read`, kept in place of the ones kept:
    /// what was kept lacked a name the guest looked for. The folder's time
    /// is taken again first: a folder changed within `RECENT` is kept for
    /// `TRUST` from now, and a name the new entries lack counts as missing
    /// until then (`known_missing`). A folder that can't be read is no
    /// longer kept, and the read's error is returned.
    pub(super) fn reread(
        &self,
        dir: &Path,
        read: impl Fn() -> std::io::Result<Vec<(String, String)>>,
    ) -> std::io::Result<Entries> {
        let settled = Self::settled(dir);
        #[cfg(test)]
        self.reads.set(self.reads.get() + 1);
        let entries: Rc<[(String, String)]> = match read() {
            Ok(entries) => entries.into(),
            Err(e) => {
                self.dirs.borrow_mut().remove(dir);
                return Err(e);
            }
        };
        let mut dirs = self.dirs.borrow_mut();
        if settled == Settled::Unknown {
            dirs.remove(dir);
        } else if let Some(kept) = dirs.get_mut(dir) {
            let now = self.now();
            kept.misses_hold = true;
            kept.modified = settled.time();
            kept.checked = now;
            kept.read = now;
            kept.entries = entries.clone();
        }
        Ok(entries)
    }

    /// Whether a name the kept folder `dir`'s entries lack is missing
    /// without reading the folder again: they were read less than `TRUST`
    /// ago, with no change by the guest since, and the guest isn't about
    /// to create a file (`look_again`).
    pub(super) fn known_missing(&self, dir: &Path) -> bool {
        self.dirs.borrow().get(dir).is_some_and(|kept| {
            kept.misses_hold
                && kept.changes == self.changes.get()
                && self.since(kept.read) < Self::TRUST
        })
    }

    /// The guest is about to create a file, or the shell to look for a
    /// program: a name the kept entries lack is looked for in a fresh
    /// read, so that a file another program made since isn't made a
    /// second time beside it (in another case, on a host that tells cases
    /// apart), and a program copied in just before starts.
    pub(super) fn look_again(&self) {
        self.look.forget();
        for kept in self.dirs.borrow_mut().values_mut() {
            kept.misses_hold = false;
        }
    }

    /// The entries of `dir`, kept or from `read`, and whether they are the
    /// kept ones. A folder that can't be read isn't kept, and the read's
    /// error is returned.
    pub(super) fn entries(
        &self,
        dir: &Path,
        read: impl Fn() -> std::io::Result<Vec<(String, String)>>,
    ) -> std::io::Result<(Entries, bool)> {
        let changes = self.changes.get();
        let trusted = self
            .dirs
            .borrow()
            .get(dir)
            .filter(|k| k.changes == changes && self.since(k.checked) < Self::TRUST)
            .map(|k| {
                self.use_dir(k);
                k.entries.clone()
            });
        if let Some(entries) = trusted {
            return Ok((entries, true));
        }
        let settled = Self::settled(dir);
        if settled == Settled::Unknown {
            self.dirs.borrow_mut().remove(dir);
            #[cfg(test)]
            self.reads.set(self.reads.get() + 1);
            return Ok((read()?.into(), false));
        }
        // A recent folder's time doesn't tell whether it changed since.
        let modified = settled.time();
        let mut dirs = self.dirs.borrow_mut();
        if let Some(kept) = dirs
            .get_mut(dir)
            .filter(|k| modified.is_some() && k.modified == modified && k.changes == changes)
        {
            kept.checked = self.now();
            self.use_dir(kept);
            return Ok((kept.entries.clone(), true));
        }
        drop(dirs);
        // Read after the time was taken, so that a change made in between
        // shows as a newer time on the next call.
        #[cfg(test)]
        self.reads.set(self.reads.get() + 1);
        let entries: Rc<[(String, String)]> = match read() {
            Ok(entries) => entries.into(),
            Err(e) => {
                self.dirs.borrow_mut().remove(dir);
                return Err(e);
            }
        };
        let mut dirs = self.dirs.borrow_mut();
        if dirs.len() >= Self::MAX_DIRS
            && !dirs.contains_key(dir)
            && let Some((dropped, _)) = dirs.iter().min_by_key(|(_, k)| k.used.get())
        {
            let dropped = dropped.clone();
            dirs.remove(&dropped);
        }
        let now = self.now();
        let kept = HostDir {
            modified,
            changes,
            checked: now,
            read: now,
            entries: entries.clone(),
            misses_hold: true,
            used: Cell::new(0),
        };
        self.use_dir(&kept);
        dirs.insert(dir.to_path_buf(), kept);
        Ok((entries, false))
    }

    /// Moves the test clock on by `TRUST`: the next look at each folder
    /// checks its time again, and a name a read lacked is looked for again.
    #[cfg(test)]
    pub(super) fn expire(&self) {
        self.clock.set(Some(self.now() + Self::TRUST));
    }

    /// The slots of the search `key` (`HostSearch::slots`) for its entry
    /// `index`: those kept, unless `index` is 0 (a new search lists the
    /// folder as it is now) or the folder changed since, when they come
    /// from `list`. A search that goes on puts the new listing in the
    /// slots it had (`relist`), so `index` keeps its place. Less than
    /// `TRUST` after a listing that statted every entry, `list` gets those
    /// the guest changed nothing in, to take as they were (`HostStats`). A
    /// listing that took some so is made again after that, even in a folder
    /// whose time stays, so that what another program changed shows.
    pub(super) fn search(
        &self,
        key: SearchKey,
        index: usize,
        list: impl FnOnce(&mut HostStats) -> Result<Vec<DosDirEntry>, u8>,
    ) -> Result<Rc<[Option<DosDirEntry>]>, u8> {
        let mut searches = self.searches.borrow_mut();
        let at = searches.iter().position(|s| s.key == key);
        let kept = at.map(|i| searches.remove(i)).filter(|_| index > 0);
        let modified = Self::settled(&key.dir).time();
        let trusted = kept
            .as_ref()
            .is_some_and(|k| !k.stale && self.since(k.asked) < Self::TRUST);
        let search = match kept {
            Some(kept)
                if !kept.stale
                    && kept.pending.is_empty()
                    && modified.is_some()
                    && kept.modified == modified
                    && (kept.whole || trusted) =>
            {
                kept
            }
            mut kept => {
                let mut stats = HostStats::default();
                if let Some(kept) = kept.as_mut().filter(|_| trusted) {
                    stats.had = kept.unchanged();
                }
                let listed = list(&mut stats)?;
                let slots = match &kept {
                    Some(kept) => Self::relist(&kept.slots, &kept.renames, listed).into(),
                    None => listed.into_iter().map(Some).collect(),
                };
                let asked = match &kept {
                    Some(kept) if stats.reused => kept.asked,
                    _ => self.now(),
                };
                HostSearch {
                    key,
                    modified,
                    stale: false,
                    pending: HashSet::new(),
                    renames: Vec::new(),
                    slots,
                    stats: stats.now,
                    asked,
                    whole: !stats.reused,
                }
            }
        };
        let slots = search.slots.clone();
        if searches.len() >= Self::MAX_SEARCHES {
            searches.remove(0);
        }
        searches.push(search);
        Ok(slots)
    }

    /// The slots of a search that had `old`, with `new`, a listing of its
    /// folder made since, put in them as DOS keeps a FAT directory's
    /// entries: a file still there stays in its slot, under its new name
    /// when the guest renamed it (`renames`, in order), a file gone leaves
    /// its slot empty, and a new file takes the first empty slot or one
    /// after the last. A program that deletes each file it finds (Ultima
    /// VII's U7.EXE emptying GAMEDAT for a new game) so gets every one,
    /// and one that renames each file it finds gets none of them twice.
    fn relist(
        old: &[Option<DosDirEntry>],
        renames: &[(String, String)],
        new: Vec<DosDirEntry>,
    ) -> Vec<Option<DosDirEntry>> {
        let mut new: Vec<Option<DosDirEntry>> = new.into_iter().map(Some).collect();
        let at: HashMap<String, usize> = new
            .iter()
            .enumerate()
            .filter_map(|(i, e)| Some((e.as_ref()?.filename.to_ascii_uppercase(), i)))
            .collect();
        let mut slots: Vec<Option<DosDirEntry>> = old
            .iter()
            .map(|slot| {
                let mut name = slot.as_ref()?.filename.to_ascii_uppercase();
                for (from, to) in renames {
                    if name == *from {
                        name.clone_from(to);
                    }
                }
                new[*at.get(&name)?].take()
            })
            .collect();
        for entry in new.into_iter().flatten() {
            match slots.iter_mut().find(|slot| slot.is_none()) {
                Some(slot) => *slot = Some(entry),
                None => slots.push(Some(entry)),
            }
        }
        slots
    }
}
