//! What one call of the guest's finds of a path on a host drive, kept
//! until the call ends.

use super::paths::HostWalk;
use super::*;

/// The look-ups of the call running now. An open asks for one file several
/// times: whether it is a folder, whether it is a file, whether another
/// open file shares it, and what to open. Each of them went through every
/// folder of the path and asked the host about the file again. Within a
/// call (`DiskController::one_look`) the answers of the first are used.
///
/// Nothing is kept past the call, so a change that the host or another
/// program makes shows in the next one, and a change by the call itself
/// drops what it found (`forget`).
#[derive(Default)]
pub(super) struct Look {
    /// How many calls of `one_look` are under way, one in another.
    depth: Cell<u32>,
    walks: RefCell<Vec<Walked>>,
    metas: RefCell<Vec<(PathBuf, Option<hostfs::Meta>)>>,
}

/// A path as `DiskController::locate_walk` found it.
struct Walked {
    dos_path: String,
    /// How the call takes names, which decides what the path finds: as
    /// long names, and with "..." folded.
    names: (bool, bool),
    found: Option<(u8, HostWalk)>,
}

impl Look {
    /// Drop what was found: something changed on a host drive.
    pub(super) fn forget(&self) {
        self.walks.borrow_mut().clear();
        self.metas.borrow_mut().clear();
    }

    /// What `walk` finds for `dos_path`, or found in this call.
    pub(super) fn walk(
        &self,
        dos_path: &str,
        names: (bool, bool),
        walk: impl FnOnce() -> Option<(u8, HostWalk)>,
    ) -> Option<(u8, HostWalk)> {
        if self.depth.get() == 0 {
            return walk();
        }
        let kept = |w: &&Walked| w.names == names && w.dos_path == dos_path;
        if let Some(walked) = self.walks.borrow().iter().find(kept) {
            return walked.found.clone();
        }
        let found = walk();
        self.walks.borrow_mut().push(Walked {
            dos_path: dos_path.to_string(),
            names,
            found: found.clone(),
        });
        found
    }

    /// What the host has at `path`, asked now or in this call. None for
    /// nothing there.
    pub(super) fn meta(&self, path: &Path) -> Option<hostfs::Meta> {
        if self.depth.get() == 0 {
            return hostfs::metadata(path).ok();
        }
        if let Some((_, meta)) = self.metas.borrow().iter().find(|(at, _)| at == path) {
            return *meta;
        }
        let meta = hostfs::metadata(path).ok();
        self.metas.borrow_mut().push((path.to_path_buf(), meta));
        meta
    }
}

impl DiskController {
    /// Start a call of the guest's that looks a path up more than once
    /// (`Look`), for a caller that can't run it as a closure (`one_look`).
    /// `end_look` ends it.
    pub fn start_look(&self) {
        let look = &self.host_dirs.look;
        look.depth.set(look.depth.get() + 1);
    }

    /// End what `start_look` started.
    pub fn end_look(&self) {
        let look = &self.host_dirs.look;
        look.depth.set(look.depth.get().saturating_sub(1));
        if look.depth.get() == 0 {
            look.forget();
        }
    }

    /// Run `call`, which looks a path up more than once (`Look`).
    pub(super) fn one_look<R>(&mut self, call: impl FnOnce(&mut Self) -> R) -> R {
        self.start_look();
        let result = call(self);
        self.end_look();
        result
    }

    /// What the host has at `path`, which a walk gave (`Look::meta`).
    pub(super) fn look_at(&self, path: &Path) -> Option<hostfs::Meta> {
        self.host_dirs.look.meta(path)
    }
}
