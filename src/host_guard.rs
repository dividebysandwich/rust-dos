//! What of the host the emulated machine may reach: the folders and disk
//! images that the player gave it. Who asks decides (`Actor`): the player
//! can mount any folder, a batch file or a program only what lies in one
//! of those. Checked as something is mounted, and where a link in a
//! mounted folder leads out of it.

use crate::disk::{DiskController, DriveKind, MountOptions};
use crate::mount::MountSpec;
use crate::{hostfs, os_images};
use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::rc::Rc;

/// Who a command line is from.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Actor {
    /// The player: their configuration's `[autoexec]`, the settings
    /// window, the debug server, and what is typed before any program has
    /// run.
    #[default]
    Host,
    /// A batch file, a program, a game's profile, and what is typed once a
    /// program has run: a program can leave keystrokes behind, or answer
    /// the shell's reads as a resident one.
    Guest,
}

/// What may be done with a host path.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Access {
    Read,
    /// It stays as it is, with the changes in a folder of their own.
    Kept,
    /// A disk image that stays as it is, with its changes in a file of
    /// their own.
    Image,
    Write,
}

/// A folder or file the player gave the machine, by the host's own name.
#[derive(Clone, Debug)]
struct Root {
    path: PathBuf,
    access: Access,
    /// Where a drive keeps its changes: another mount can keep its there
    /// too, and nothing else can be done with it.
    overlay: bool,
}

/// Where a game's changes go.
#[derive(Debug)]
struct Saves {
    /// The folder for those of what its batch files mount.
    mounts: PathBuf,
    /// The folders of its own drives, as it started, by the names those
    /// have.
    drives: Vec<(String, PathBuf)>,
}

#[derive(Debug, Default)]
struct Given {
    /// `guest_mounts=anywhere`.
    anywhere: bool,
    /// What each drive has mounted.
    mounted: BTreeMap<u8, Vec<Root>>,
    /// What was mounted before: a batch file that changes disks unmounts
    /// first.
    before: Vec<Root>,
    /// What the game that runs can mount without having had it: the disks
    /// that its BOOT lines name.
    starts: Vec<Root>,
    /// The game that runs, if its changes are kept in its saves.
    saves: Option<Saves>,
    /// The links that weren't followed, each told of once.
    links: BTreeSet<PathBuf>,
    notes: Vec<String>,
    /// Those that were asked for by name, and what to tell the player of
    /// them.
    asked: BTreeSet<PathBuf>,
    asked_notes: Vec<(String, String)>,
}

impl Given {
    fn roots(&self) -> impl Iterator<Item = &Root> {
        self.mounted.values().flatten().chain(self.unmounted())
    }

    fn unmounted(&self) -> impl Iterator<Item = &Root> {
        self.before.iter().chain(&self.starts)
    }

    /// Keep `roots`, no longer mounted: what is in them was mounted that
    /// way last.
    fn keep(&mut self, roots: Vec<Root>) {
        for new in roots {
            let same = |old: &Root| old.overlay == new.overlay && old.path.starts_with(&new.path);
            self.before.retain(|old| !same(old));
            self.before.push(new);
        }
    }
}

/// What the machine was given at one moment, for `HostGuard::put_back`.
#[derive(Debug)]
pub struct Rights {
    mounted: BTreeMap<u8, Vec<Root>>,
    before: Vec<Root>,
    starts: Vec<Root>,
}

/// What the machine was given, shared by its drives.
#[derive(Clone, Debug, Default)]
pub struct HostGuard(Rc<RefCell<Given>>);

/// What a refusal ends with.
pub const OUTSIDE: &str = "is outside the folders this machine was given";

impl HostGuard {
    /// The guard of a machine with `drives`, for who reads their folders
    /// without the machine.
    pub fn of<'a>(drives: impl IntoIterator<Item = &'a MountSpec>) -> Self {
        let guard = Self::default();
        guard.set_anywhere(crate::config::host_code().guest_mounts_anywhere);
        for spec in drives {
            guard.mounted(spec.drive, &spec.path, &spec.opts, &[]);
        }
        guard
    }

    /// Whether a batch file and a program may mount anything.
    pub fn set_anywhere(&self, on: bool) {
        self.0.borrow_mut().anywhere = on;
    }

    pub fn is_anywhere(&self) -> bool {
        self.0.borrow().anywhere
    }

    /// The game that starts keeps its changes in the folder `saves`, those
    /// of the drives that its batch files mount too. None: no game runs.
    pub fn keep_changes_in(&self, saves: Option<PathBuf>) {
        let mut given = self.0.borrow_mut();
        let own = |(&drive, roots): (&u8, &Vec<Root>)| {
            let root = roots.iter().find(|root| !root.overlay)?;
            Some((crate::disk::drive_key(drive), root.path.clone()))
        };
        let drives = given.mounted.iter().filter_map(own).collect();
        given.saves = saves.map(|saves| Saves {
            mounts: saves.join("mounts"),
            drives,
        });
    }

    /// Where the changes to `path` go, which a drive of the game shows
    /// with its own changes kept apart: a folder for each path, whatever
    /// drive has it, that no other path has.
    fn changes_of(&self, path: &Path) -> Option<PathBuf> {
        use sha2::{Digest, Sha256};
        let given = self.0.borrow();
        let saves = given.saves.as_ref()?;
        // Without links and `..`.
        let path = crate::config::resolved(path)?;
        let inside = |(drive, root): &(String, PathBuf)| {
            let rest = path.strip_prefix(root).ok()?;
            Some((drive.clone(), rest.to_path_buf()))
        };
        // By its place in the game, which can move, or as a system in an
        // `os` folder by its whole path.
        let (drive, rest) =
            saves.drives.iter().find_map(inside).unwrap_or(("os".to_string(), path.clone()));
        let mut hash = Sha256::new().chain_update(&drive);
        for part in rest.components() {
            let part = part.as_os_str().as_encoded_bytes();
            hash.update((part.len() as u64).to_le_bytes());
            hash.update(part);
        }
        let hash: String = hash.finalize()[..8].iter().map(|b| format!("{b:02x}")).collect();
        // Its name is for who looks into the folder.
        let name = rest.file_name().map(|name| name.to_string_lossy().into_owned());
        let plain = |c: &char| c.is_ascii_alphanumeric() || matches!(c, '-' | '_');
        let name: String = name.unwrap_or_default().chars().filter(plain).take(24).collect();
        Some(saves.mounts.join(format!("{drive}-{name}-{hash}")))
    }

    /// The changes to the image `path` that a run from before the game kept
    /// them in `dir` made beside it, copied there once.
    fn bring_changes(&self, path: &Path, dir: &Path) {
        let beside = crate::diskdelta::beside(path);
        let Some(name) = beside.file_name().filter(|_| hostfs::is_file(&beside)) else { return };
        let to = dir.join(name);
        if hostfs::exists(&to) || self.need(&beside, Access::Read).is_err() {
            return;
        }
        let part = crate::diskdelta::with_suffix(&to, ".partial");
        let copied = hostfs::create_dir_all(dir)
            .and_then(|()| hostfs::clear(&part))
            .and_then(|()| std::fs::copy(&beside, &part))
            .and_then(|_| hostfs::rename(&part, &to));
        let shown = crate::mount::display_host_path;
        crate::diskdelta::note(match copied {
            Ok(()) => format!("The changes in {} go on in {}", shown(&beside), shown(&to)),
            Err(e) => format!("{} can't be copied to {}: {e}", shown(&beside), shown(&to)),
        });
    }

    /// The machine is given `path`, which no drive has: a folder with all
    /// in it, or a file.
    pub fn give(&self, path: &Path, access: Access) {
        let root = Self::root(path, access, false);
        self.0.borrow_mut().keep(root.into_iter().collect());
    }

    /// What this one has, and all in `folder`: an image that the player
    /// changes to without naming it brings along what lies beside it, and
    /// not every file that it names.
    pub fn with_folder(&self, folder: &Path) -> Self {
        let given = self.0.borrow();
        let mut mounted = given.mounted.clone();
        // As if a drive of its own had it.
        let folder = Self::root(folder, Access::Write, false);
        mounted.insert(u8::MAX, folder.into_iter().collect());
        HostGuard(Rc::new(RefCell::new(Given {
            anywhere: given.anywhere,
            mounted,
            before: given.before.clone(),
            starts: given.starts.clone(),
            ..Given::default()
        })))
    }

    /// The machine may use what `drives` mount, though they aren't yet.
    pub fn give_drives(&self, drives: &[MountSpec]) {
        for spec in drives {
            let images = std::iter::once(&spec.path).chain(&spec.opts.more_images);
            let kind = spec.opts.kind;
            let beside: Vec<_> = images.flat_map(|image| opened_with(image, kind)).collect();
            let roots = Self::roots_of(spec.drive, &spec.path, &spec.opts, &beside);
            self.0.borrow_mut().starts.extend(roots);
        }
    }

    fn root(path: &Path, access: Access, overlay: bool) -> Option<Root> {
        if hostfs::is_layer(path) {
            return None;
        }
        let path = crate::config::resolved(path)?;
        Some(Root {
            path,
            access,
            overlay,
        })
    }

    /// What the machine is given with `path` mounted as `drive` with
    /// `opts`, for which the files `beside` it were opened (beside.rs).
    fn roots_of(drive: u8, path: &Path, opts: &MountOptions, beside: &[PathBuf]) -> Vec<Root> {
        let mut roots = Vec::new();
        for path in std::iter::once(path).chain(opts.more_images.iter().map(PathBuf::as_path)) {
            let written = || {
                hostfs::is_dir(path)
                    || opts.in_place
                    || DiskController::is_floppy_for(drive, path, opts)
            };
            let access = match () {
                () if opts.read_only || opts.kind == DriveKind::CdRom => Access::Read,
                () if opts.overlay.is_some() => Access::Kept,
                () if written() => Access::Write,
                () => Access::Image,
            };
            roots.extend(Self::root(path, access, false));
        }
        // It goes on needing those, mounted again too.
        roots.extend(beside.iter().filter_map(|file| Self::root(file, Access::Read, false)));
        let overlay = opts.overlay.as_deref();
        roots.extend(overlay.and_then(|dir| Self::root(dir, Access::Write, true)));
        roots
    }

    /// `drive` has `path` mounted now, with `opts` and the files `beside`.
    /// `DiskController::drive_changed` calls it.
    pub fn mounted(&self, drive: u8, path: &Path, opts: &MountOptions, beside: &[PathBuf]) {
        let roots = Self::roots_of(drive, path, opts, beside);
        self.unmounted(drive);
        self.0.borrow_mut().mounted.insert(drive, roots);
    }

    /// The image at `path`, one of those that `drive` has mounted, can only
    /// be read, whatever the mount says.
    pub fn write_protected(&self, drive: u8, path: &Path) {
        let Some(image) = Self::root(path, Access::Read, false) else {
            return;
        };
        let mut given = self.0.borrow_mut();
        let roots = given.mounted.get_mut(&drive).into_iter().flatten();
        for root in roots.filter(|root| !root.overlay && root.path == image.path) {
            root.access = Access::Read;
        }
    }

    /// `drive` has nothing mounted now.
    pub fn unmounted(&self, drive: u8) {
        let mut given = self.0.borrow_mut();
        if let Some(roots) = given.mounted.remove(&drive) {
            given.keep(roots);
        }
    }

    /// What the machine has now, before something that can fail.
    pub fn rights(&self) -> Rights {
        let given = self.0.borrow();
        Rights {
            mounted: given.mounted.clone(),
            before: given.before.clone(),
            starts: given.starts.clone(),
        }
    }

    /// The machine has what it had as `rights` was taken.
    pub fn put_back(&self, rights: Rights) {
        let mut given = self.0.borrow_mut();
        given.mounted = rights.mounted;
        given.before = rights.before;
        given.starts = rights.starts;
    }

    /// What the machine could mount without having it now, for a state:
    /// the path, the access and whether changes are kept there.
    pub fn unmounted_roots(&self) -> Vec<(String, u8, bool)> {
        let of = |root: &Root| {
            Some((
                root.path.to_str()?.to_string(),
                root.access as u8,
                root.overlay,
            ))
        };
        self.0.borrow().unmounted().filter_map(of).collect()
    }

    /// The machine is another now: besides its drives it has `roots`, of a
    /// state of this session. For None, of another state, it has what the
    /// game that runs starts from.
    pub fn restore_unmounted(&self, roots: Option<&[(String, u8, bool)]>) {
        let mut given = self.0.borrow_mut();
        given.before.clear();
        let Some(roots) = roots else { return };
        given.starts.clear();
        let all = [Access::Read, Access::Kept, Access::Image, Access::Write];
        given.before.extend(roots.iter().filter_map(|(path, access, overlay)| {
            let access = all.into_iter().find(|&a| a as u8 == *access)?;
            Some(Root { path: PathBuf::from(path), access, overlay: *overlay })
        }));
    }

    /// The machine has only what is mounted, and no longer what was: DOS
    /// starts, or a game with drives of its own.
    pub fn forget_unmounted(&self) {
        let mut given = self.0.borrow_mut();
        given.before.clear();
        given.starts.clear();
    }

    /// The shares of other computers that the roots are on: the only ones
    /// that a batch file or a program can have looked at.
    pub fn off_other_shares(&self) -> hostfs::OffShares {
        let given = self.0.borrow();
        let roots: Vec<&Path> = given.roots().map(|root| root.path.as_path()).collect();
        hostfs::keep_off_shares(&roots)
    }

    /// What a batch file or a program may do with `path`, there or not.
    /// None for one outside, which isn't looked at on another computer.
    pub fn access(&self, path: &Path) -> Option<Access> {
        if hostfs::is_layer(path) {
            // A drive's view hides a link once its folder was listed.
            let dirs: Vec<&Path> = path.ancestors().skip(1).collect();
            for dir in dirs.into_iter().rev().filter(|dir| hostfs::is_layer(dir)) {
                let _ = hostfs::read_dir(dir);
            }
        }
        let given = self.0.borrow();
        // A drive's own view of its folder, as the machine sees it.
        if given.anywhere || hostfs::is_layer(path) {
            return Some(Access::Write);
        }
        if hostfs::is_share(path) {
            let share = hostfs::share_of(path)?;
            let on_it = |path: &Path| hostfs::share_of(path).as_ref() == Some(&share);
            let known = given.roots().any(|root| on_it(&root.path))
                || os_images::dirs().iter().any(|dir| on_it(dir));
            known.then_some(())?;
        }
        let path = crate::config::resolved(path)?;
        let most = |roots: &mut dyn Iterator<Item = &Root>| {
            let holds = |root: &&Root| !root.overlay && path.starts_with(&root.path);
            roots.filter(holds).map(|root| root.access).max()
        };
        most(&mut given.mounted.values().flatten())
            .or_else(|| most(&mut given.unmounted()))
            .or_else(|| {
                // The player's operating systems, which games start by name
                // and share.
                is_system(&path).then(|| match hostfs::is_dir(&path) {
                    true => Access::Kept,
                    false => Access::Image,
                })
            })
    }

    fn need(&self, path: &Path, access: Access) -> Result<Access, String> {
        let shown = || crate::outside_drives::shown(&crate::mount::display_host_path(path));
        match self.access(path) {
            None => Err(format!("{} {OUTSIDE}", shown())),
            Some(found) if found < access => Err(format!("{} can't be written to", shown())),
            Some(found) => Ok(found),
        }
    }

    /// Whether a file or folder may be made or written at `path`.
    pub fn check_write(&self, path: &Path) -> Result<(), String> {
        self.need(path, Access::Write).map(|_| ())
    }

    /// Whether a mount may keep its changes in `dir`.
    fn check_overlay(&self, dir: &Path) -> Result<(), String> {
        let is_one = |dir: PathBuf| {
            let given = self.0.borrow();
            let saves = given.saves.as_ref();
            let saves = saves.and_then(|saves| crate::config::resolved(&saves.mounts));
            saves.is_some_and(|saves| dir.starts_with(saves))
                || given
                    .roots()
                    .any(|root| root.overlay && dir.starts_with(&root.path))
        };
        match crate::config::resolved(dir).is_some_and(is_one) {
            true => Ok(()),
            false => self.check_write(dir),
        }
    }

    /// The options that a batch file or a program mounts `path` as `drive`
    /// with, which it asked for as `opts`: what the machine can't write
    /// elsewhere, it can't write through this drive either. The files that
    /// the image needs are asked for as it is opened (beside.rs).
    pub fn check_mount(
        &self,
        drive: u8,
        path: &Path,
        mut opts: MountOptions,
    ) -> Result<MountOptions, String> {
        let _off = self.off_other_shares();
        let mut access = Access::Write;
        let mut in_image = false;
        for image in std::iter::once(path).chain(opts.more_images.iter().map(PathBuf::as_path)) {
            let found = self.need(image, Access::Read)?;
            access = access.min(found);
            in_image |= found == Access::Image && DiskController::writes_image(drive, image, &opts);
        }
        match &opts.overlay {
            Some(dir) => self.check_overlay(dir)?,
            None => opts.read_only |= access == Access::Read || in_image,
        }
        let is_cd = opts.kind == DriveKind::CdRom || DiskController::is_cd(path, &opts);
        if access == Access::Kept && opts.overlay.is_none() && !opts.read_only && !is_cd {
            opts.overlay = self.changes_of(path);
            opts.read_only = opts.overlay.is_none();
            if let Some(dir) = opts.overlay.as_ref().filter(|_| hostfs::is_file(path)) {
                self.bring_changes(path, dir);
            }
        }
        opts.in_place &= access == Access::Write;
        Ok(opts)
    }

    /// Whether the link `path` leads out of what the machine was given, or
    /// to where it may do less than in the link's own folder: it isn't
    /// followed then, and what is behind it isn't there. So for one that
    /// leads nowhere, which writing to it would make.
    pub fn link_leaves(&self, path: &Path) -> bool {
        if self.0.borrow().anywhere {
            return false;
        }
        let here = path.parent().and_then(|dir| match self.check_overlay(dir) {
            Ok(()) => Some(Access::Write),
            Err(_) => self.access(dir),
        });
        let here = here.unwrap_or(Access::Read);
        let leaves = |to: &Path| self.access(to).is_none_or(|there| there < here);
        // One to another computer isn't followed even to look, nor is one
        // that leads to such a link.
        let leaves = match share_behind(path) {
            Some(share) => leaves(&share),
            None => hostfs::canonicalize(path).map_or(true, |to| leaves(&to)),
        };
        let key = PathBuf::from(path.to_string_lossy().to_lowercase());
        let mut given = self.0.borrow_mut();
        if !leaves {
            given.links.remove(&key);
        } else if given.links.insert(key) && given.notes.len() < 16 {
            let shown = crate::mount::display_host_path(path);
            given.notes.push(format!(
                "[DISK] Warning: the link {shown} leads outside the folders this machine was \
                 given, or to one it can't write, so it isn't followed. Mounting the folder it \
                 leads to, or guest_mounts=anywhere, allows it"
            ));
        }
        leaves
    }

    /// Whether `path` was seen to be a link that isn't followed.
    pub fn is_hidden_link(&self, path: &Path) -> bool {
        let given = self.0.borrow();
        !given.links.is_empty()
            && given
                .links
                .contains(&PathBuf::from(path.to_string_lossy().to_lowercase()))
    }

    /// The machine asked for the link `path`, which isn't followed, by its
    /// name: the player is told once how to allow it.
    pub fn link_asked_for(&self, path: &Path) {
        let mut given = self.0.borrow_mut();
        if given.asked.len() >= 16 || !given.asked.insert(path.to_path_buf()) {
            return;
        }
        let shown = |path: &Path| {
            crate::outside_drives::shown(&crate::mount::display_host_path(path))
        };
        let to = match share_behind(path) {
            Some(share) => share,
            None => match hostfs::canonicalize(path) {
                Ok(to) if hostfs::is_dir(&to) => to,
                _ => return,
            },
        };
        let free = (crate::disk::DRIVE_C + 1..crate::disk::DRIVE_Z)
            .find(|drive| !given.mounted.contains_key(drive));
        let key = crate::disk::drive_key(free.unwrap_or(crate::disk::DRIVE_C + 1));
        let file = crate::config::host_code().file;
        let file = file.map_or("your rust-dos.conf".to_string(), |file| shown(&file));
        let name = shown(Path::new(path.file_name().unwrap_or_default()));
        given.asked_notes.push((
            format!("The folder {name} is a link out of its drive"),
            format!("To use it, put  {key}={}  under [drives] in {file}", shown(&to)),
        ));
    }

    /// What there is to tell of such links since this was last called.
    pub fn take_asked(&self) -> Vec<(String, String)> {
        if self.0.borrow().asked_notes.is_empty() {
            return Vec::new();
        }
        std::mem::take(&mut self.0.borrow_mut().asked_notes)
    }

    /// Whether any link isn't followed.
    pub fn hides_links(&self) -> bool {
        !self.0.borrow().links.is_empty()
    }

    /// What there is to log about links since this was last called.
    pub fn take_notes(&self) -> Vec<String> {
        if self.0.borrow().notes.is_empty() {
            return Vec::new();
        }
        std::mem::take(&mut self.0.borrow_mut().notes)
    }
}

/// The share of another computer that the link `path` leads to, through
/// other links too.
fn share_behind(path: &Path) -> Option<PathBuf> {
    let mut at = path.to_path_buf();
    for _ in 0..40 {
        let mut links = at
            .ancestors()
            .filter_map(|part| Some((part, std::fs::read_link(part).ok()?)));
        let (part, to) = links.next()?;
        let rest = at.strip_prefix(part).ok()?.to_path_buf();
        at = part.parent().unwrap_or(part).join(to).join(rest);
        if hostfs::is_share(&at) {
            return Some(at);
        }
    }
    None
}

/// Whether the link `path` leads to another computer than its folder is on:
/// even a look at what is behind it would reach that one. The folder is one
/// that is looked into anyway, and can itself be behind a link to a share.
pub(crate) fn leads_to_other_share(path: &Path) -> bool {
    if share_behind(path).is_none() {
        return false;
    }
    let folder = path.parent().and_then(|folder| hostfs::canonicalize(folder).ok());
    let there = folder.zip(path.file_name()).map(|(folder, name)| folder.join(name));
    let there = there.as_deref().unwrap_or(path);
    share_behind(there).is_some_and(|to| hostfs::is_other_share(&to, there))
}

/// The files that the image at `path` is opened with (beside.rs): none for
/// one that can't be.
fn opened_with(path: &Path, kind: DriveKind) -> Vec<PathBuf> {
    let (opens, files) = opened_by(path, kind);
    if opens { files } else { Vec::new() }
}

/// The files of the host that the image at `path` brings along: those that
/// it is opened with, the disks and archives that it could be over, and the
/// file with its changes if that is a link. For who mounts an image that
/// came from elsewhere.
pub fn files_of(path: &Path, kind: DriveKind) -> Vec<PathBuf> {
    let (_, mut files) = opened_by(path, kind);
    files.extend(crate::vhd::parent_paths(path));
    files.extend(crate::archive::parent_paths(path));
    // What is in an archive came with it.
    let archive = |path: &Path| crate::archive::split(path).map(|(archive, _)| archive);
    let own = archive(path).unwrap_or(path.to_path_buf());
    // A `.dosz` beside it is a game's, and a `.dosc` has the name of the
    // archive that it is for. A link leads to another folder.
    let folder = |path: &Path| crate::config::resolved(path)?.parent().map(Path::to_path_buf);
    let home = folder(&own);
    let is_games = |file: &Path| {
        let ext = file.extension().map(|ext| ext.to_ascii_lowercase());
        ext.is_some_and(|ext| ext == "dosz" || ext == "dosc")
            && home.is_some()
            && folder(file) == home
    };
    files.retain(|file| {
        !hostfs::is_layer(file) && !is_games(file) && archive(file).is_none_or(|a| a != own)
    });
    let changes = crate::diskdelta::beside(path);
    files.extend(Some(changes).filter(|path| hostfs::is_link(path)));
    let mut seen = std::collections::HashSet::new();
    files.retain(|file| seen.insert(file.clone()));
    files
}

/// Whether the image at `path` opens, and the files beside it that were
/// opened for it.
fn opened_by(path: &Path, kind: DriveKind) -> (bool, Vec<PathBuf>) {
    let opening = crate::beside::Opening::as_around();
    if hostfs::is_file(path) || crate::archive::split(path).is_some() {
        // As the mount takes it, whatever its name says.
        let opened = match crate::diskimage::detect(path, kind) {
            Ok(crate::diskimage::ImageKind::Cd) => {
                crate::cdrom::image::CdImage::open(path).is_ok()
            }
            _ => crate::diskimage::open_read_only(path).is_ok(),
        };
        return (opened, opening.opened());
    }
    (false, Vec::new())
}

/// Whether `path`, by the host's own name, is one of the operating systems
/// in the `os` folders, or in one. They can be links to elsewhere.
pub fn is_system(path: &Path) -> bool {
    let inside = |dir: &Path| crate::config::resolved(dir).is_some_and(|dir| path.starts_with(dir));
    os_images::dirs()
        .iter()
        .any(|dir| inside(dir) && !crate::config::resolved(dir).is_some_and(|dir| dir == path))
        || os_images::list().iter().any(|(_, system)| inside(system))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    fn scratch(name: &str) -> PathBuf {
        let dir = crate::test_dir::path("host-guard").join(name);
        let _ = fs::remove_dir_all(&dir);
        for folder in ["c/GAME", "ro/SUB", "other"] {
            fs::create_dir_all(dir.join(folder)).unwrap();
        }
        fs::write(dir.join("c/GAME/a.img"), b"").unwrap();
        fs::write(dir.join("other/a.img"), b"").unwrap();
        dir
    }

    /// Only what lies in a given folder is there for the machine, however
    /// the path is written, and with no more rights than that has.
    #[test]
    fn only_given_folders_are_there() {
        let dir = scratch("access");
        let guard = HostGuard::default();
        guard.give(&dir.join("c"), Access::Write);
        guard.give(&dir.join("ro"), Access::Read);
        guard.give(&dir.join("other/a.img"), Access::Image);
        let access = |path: &str| guard.access(&dir.join(path));
        assert_eq!(access("c"), Some(Access::Write));
        assert_eq!(access("c/GAME/../GAME/a.img"), Some(Access::Write));
        assert_eq!(access("c/not there/yet"), Some(Access::Write));
        assert_eq!(access("ro/SUB"), Some(Access::Read));
        assert_eq!(access("other/a.img"), Some(Access::Image));
        for path in [
            "",
            "other",
            "other/b.img",
            "c/../other",
            "c/no/../../other",
            "cc",
        ] {
            assert_eq!(access(path), None, "{path}");
        }
        #[cfg(windows)]
        {
            let c = dir.join("c").display().to_string();
            assert!(guard.access(Path::new(&c.to_uppercase())).is_some());
            assert!(guard.access(Path::new(&format!(r"\\?\{c}"))).is_some());
            for path in [r"\\.\C:\", r"\\localhost\C$", r"\\rust-dos.invalid\x"] {
                assert_eq!(guard.access(Path::new(path)), None, "{path}");
            }
        }
        guard.set_anywhere(true);
        assert_eq!(access("other"), Some(Access::Write));
    }

    /// Mounted again by a batch file, a folder that the machine can't
    /// write is still read-only, and an image isn't written in place.
    #[test]
    fn a_guests_mount_gets_no_more_rights() {
        let dir = scratch("mount");
        let guard = HostGuard::default();
        let opts = MountOptions::default;
        guard.mounted(2, &dir.join("c"), &opts(), &[]);
        let read_only = MountOptions {
            read_only: true,
            ..opts()
        };
        guard.mounted(3, &dir.join("ro"), &read_only, &[]);
        guard.mounted(4, &dir.join("other/a.img"), &opts(), &[]);
        let check = |path: &str, opts| guard.check_mount(5, &dir.join(path), opts);
        assert_eq!(check("c/GAME", opts()), Ok(opts()));
        assert_eq!(check("ro/SUB", opts()), Ok(read_only));
        let in_place = MountOptions {
            in_place: true,
            ..opts()
        };
        assert_eq!(
            check("c/GAME/a.img", in_place.clone()),
            Ok(in_place.clone())
        );
        assert_eq!(check("other/a.img", in_place), Ok(opts()));

        assert!(check("other", opts()).unwrap_err().ends_with(OUTSIDE));
        let more = MountOptions {
            more_images: vec![dir.join("other/b.img")],
            ..opts()
        };
        assert!(check("c/GAME/a.img", more).unwrap_err().ends_with(OUTSIDE));
        let overlay = |to: &str| MountOptions {
            overlay: Some(dir.join(to)),
            ..opts()
        };
        assert!(check("ro", overlay("c/changes")).is_ok());
        assert!(
            check("ro", overlay("ro/changes"))
                .unwrap_err()
                .contains("can't be written")
        );
        assert!(
            check("ro", overlay("other"))
                .unwrap_err()
                .ends_with(OUTSIDE)
        );
    }

    /// A folder has the most that a drive mounted now gives it, and the
    /// last way it was mounted once none does.
    #[test]
    fn rights_follow_the_drives_mounted_now() {
        let dir = scratch("live");
        let guard = HostGuard::default();
        let folder = dir.join("c");
        let read_only = MountOptions {
            read_only: true,
            ..MountOptions::default()
        };
        let writes = |path: &str| guard.check_write(&dir.join(path)).is_ok();
        guard.mounted(2, &folder, &MountOptions::default(), &[]);
        guard.mounted(3, &folder, &read_only, &[]);
        assert!(writes("c/GAME"), "C: still writes it");
        guard.unmounted(2);
        assert!(!writes("c/GAME"));
        guard.unmounted(3);
        assert_eq!(guard.access(&folder), Some(Access::Read));
        guard.forget_unmounted();
        assert_eq!(guard.access(&folder), None);

        // Where a drive keeps its changes, only a mount can keep them.
        let overlay = MountOptions {
            overlay: Some(dir.join("other")),
            ..MountOptions::default()
        };
        guard.mounted(2, &folder, &overlay, &[]);
        assert_eq!(guard.access(&dir.join("other")), None);
        assert_eq!(
            guard.check_mount(4, &folder, overlay.clone()),
            Ok(overlay.clone())
        );
        let other = dir.join("other");
        assert!(guard.check_mount(4, &other, MountOptions::default()).is_err());
    }

    /// The files beside an image are there while it is opened, and the
    /// machine itself has got nothing by that.
    #[test]
    fn a_folder_is_there_for_one_opening() {
        let dir = scratch("with_folder");
        let guard = HostGuard::default();
        guard.give(&dir.join("ro"), Access::Read);
        let wider = guard.with_folder(&dir.join("other"));
        assert_eq!(wider.access(&dir.join("other/a.img")), Some(Access::Write));
        assert_eq!(wider.access(&dir.join("ro/SUB")), Some(Access::Read));
        assert_eq!(wider.access(&dir.join("other/../c/GAME")), None);
        assert_eq!(guard.access(&dir.join("other/a.img")), None);
    }

    /// A floppy's image has no delta file: one that isn't the machine's to
    /// write is read-only.
    #[test]
    fn a_floppy_that_isnt_the_machines_is_read_only() {
        let dir = scratch("images");
        let guard = HostGuard::default();
        let floppy = dir.join("other/floppy.img");
        fs::write(&floppy, vec![0; 1_474_560]).unwrap();
        guard.give(&floppy, Access::Image);
        let checked = guard.check_mount(0, &floppy, MountOptions::default());
        assert!(checked.unwrap().read_only);
    }

    /// A game's batch file mounts folders of a drive whose changes are kept
    /// apart, as many mount the disk that the player chooses as A:. The
    /// changes to each go to the game's saves, the same place each time.
    #[test]
    fn a_games_own_mounts_keep_their_changes_in_its_saves() {
        let dir = scratch("kept");
        let guard = HostGuard::default();
        let overlay = Some(dir.join("other/C"));
        let kept = MountOptions {
            overlay,
            ..MountOptions::default()
        };
        guard.mounted(2, &dir.join("c"), &kept, &[]);
        let mount = |drive| {
            let checked = guard.check_mount(drive, &dir.join("c/GAME"), MountOptions::default());
            checked.unwrap()
        };
        assert!(mount(0).read_only, "no game runs");
        guard.keep_changes_in(Some(dir.join("other")));
        let first = mount(0);
        assert!(!first.read_only);
        let place = first.overlay.clone().unwrap();
        let name = place.file_name().unwrap().to_string_lossy().into_owned();
        assert_eq!(place.parent(), Some(dir.join("other/mounts").as_path()));
        assert!(name.starts_with("C-GAME-"), "{name}");
        assert_eq!(mount(1), first);
        // No two folders have one place, and none is outside `mounts`.
        fs::create_dir_all(dir.join("c/A/B")).unwrap();
        fs::create_dir_all(dir.join("c/A+B")).unwrap();
        let of = |path: &str| guard.changes_of(&dir.join(path)).unwrap();
        assert_ne!(of("c/A/B"), of("c/A+B"));
        assert_eq!(of("c/A/../GAME"), of("c/GAME"));
        for path in ["c", "c/A/..", "ro", "ro/../other", "c/A/B/../../.."] {
            let place = of(path);
            assert_eq!(place.parent(), Some(dir.join("other/mounts").as_path()));
            assert!(place.file_name().is_some_and(|name| name != ".."));
        }
        // As a state that was saved then names it.
        let again = guard.check_mount(0, &dir.join("c/GAME"), first.clone());
        assert_eq!(again, Ok(first));
        assert!(guard.check_write(&dir.join("c/GAME/NEW")).is_err());
    }
}
