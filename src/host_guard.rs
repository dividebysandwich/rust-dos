//! What of the host the emulated machine may reach: the folders and disk
//! images that the player gave it. Who asks decides (`Actor`): the player
//! can mount any folder, a batch file or a program only what lies in one
//! of those. Checked as something is mounted, and where a link in a
//! mounted folder leads out of it.

use crate::disk::{DriveKind, MountOptions};
use crate::{hostfs, os_images};
use std::cell::RefCell;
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
    /// A disk image that stays as it is, with its changes in a file of
    /// their own.
    Image,
    Write,
}

/// A folder or file the player gave the machine, by the host's own name.
#[derive(Debug)]
struct Root {
    path: PathBuf,
    access: Access,
}

#[derive(Debug, Default)]
struct Given {
    /// `guest_mounts=anywhere`.
    anywhere: bool,
    /// Kept after an unmount: a batch file that changes disks unmounts
    /// first.
    roots: Vec<Root>,
}

/// The machine's roots, shared by its drives.
#[derive(Clone, Debug, Default)]
pub struct HostGuard(Rc<RefCell<Given>>);

/// What a refusal ends with.
pub const OUTSIDE: &str = "is outside the folders this machine was given";

impl HostGuard {
    /// The guard of a machine that was given the folder `path` alone, for
    /// who reads a drive's folder without its machine.
    pub fn of(path: &Path) -> Self {
        let guard = Self::default();
        guard.give(path, Access::Read);
        guard
    }

    /// Whether a batch file and a program may mount anything.
    pub fn set_anywhere(&self, on: bool) {
        self.0.borrow_mut().anywhere = on;
    }

    /// The machine is given `path`: a folder with all in it, or a file.
    pub fn give(&self, path: &Path, access: Access) {
        if hostfs::is_layer(path) {
            return;
        }
        let Some(path) = crate::config::resolved(path) else {
            return;
        };
        let mut given = self.0.borrow_mut();
        // Mounted another way since: that is how the machine has it.
        given.roots.retain(|root| root.path != path);
        given.roots.push(Root { path, access });
    }

    /// The machine is given what the player mounts from `path` with
    /// `opts`.
    pub fn give_mount(&self, path: &Path, opts: &MountOptions) {
        let kept = opts.read_only || opts.kind == DriveKind::CdRom || opts.overlay.is_some();
        let access = match hostfs::is_dir(path) {
            _ if kept => Access::Read,
            false if !opts.in_place => Access::Image,
            _ => Access::Write,
        };
        for path in std::iter::once(path).chain(opts.more_images.iter().map(PathBuf::as_path)) {
            self.give(path, access);
            // The image goes on needing those, mounted again too.
            for parent in crate::vhd::parent_paths(path) {
                self.give(&parent, Access::Read);
            }
        }
    }

    /// The machine has only what is mounted from now on: another game
    /// starts, or one has ended.
    pub fn forget(&self) {
        self.0.borrow_mut().roots.clear();
    }

    /// The shares of other computers that the roots are on: the only ones
    /// that a batch file or a program can have looked at.
    pub fn off_other_shares(&self) -> hostfs::OffShares {
        let given = self.0.borrow();
        let roots: Vec<&Path> = given.roots.iter().map(|root| root.path.as_path()).collect();
        hostfs::keep_off_shares(&roots)
    }

    /// What a batch file or a program may do with `path`, there or not.
    /// None for one outside, which isn't looked at on another computer.
    pub fn access(&self, path: &Path) -> Option<Access> {
        let given = self.0.borrow();
        // A drive's own view of its folder, as the machine sees it.
        if given.anywhere || hostfs::is_layer(path) {
            return Some(Access::Write);
        }
        if hostfs::is_share(path) {
            let share = hostfs::share_of(path)?;
            let on_it = |root: &Root| hostfs::share_of(&root.path).as_ref() == Some(&share);
            given.roots.iter().find(|root| on_it(root))?;
        }
        let path = crate::config::resolved(path)?;
        let inside = given
            .roots
            .iter()
            .filter(|root| path.starts_with(&root.path));
        if let Some(access) = inside.map(|root| root.access).max() {
            return Some(access);
        }
        // The player's operating systems, which games start by name.
        let mut dirs = os_images::dirs()
            .into_iter()
            .filter_map(|d| crate::config::resolved(&d));
        let system = dirs.any(|dir| path.starts_with(&dir) && path != dir);
        // One that is a folder keeps what it changes there.
        let access = if hostfs::is_dir(&path) {
            Access::Write
        } else {
            Access::Image
        };
        system.then_some(access)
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

    /// The options that a batch file or a program mounts `path` with, which
    /// it asked for as `opts`: what the machine can't write elsewhere, it
    /// can't write through this drive either.
    pub fn check_mount(&self, path: &Path, mut opts: MountOptions) -> Result<MountOptions, String> {
        let _off = self.off_other_shares();
        let mut access = Access::Write;
        for image in std::iter::once(path).chain(opts.more_images.iter().map(PathBuf::as_path)) {
            access = access.min(self.need(image, Access::Read)?);
            // Its data can be in another image.
            for parent in crate::vhd::parent_paths(image) {
                if hostfs::exists(&parent) {
                    self.need(&parent, Access::Read)?;
                }
            }
        }
        match &opts.overlay {
            Some(dir) => self.check_write(dir)?,
            None if access == Access::Read => opts.read_only = true,
            None if access == Access::Image && hostfs::is_dir(path) => opts.read_only = true,
            None => {}
        }
        opts.in_place &= access == Access::Write;
        Ok(opts)
    }

    /// Whether the link `path` leads out of what the machine was given: it
    /// isn't followed then, and what is behind it isn't there. So for one
    /// that leads nowhere, which writing to it would make.
    pub fn link_leaves(&self, path: &Path) -> bool {
        if self.0.borrow().anywhere {
            return false;
        }
        // One to another computer isn't followed even to look.
        if std::fs::read_link(path).is_ok_and(|to| hostfs::is_share(&to)) {
            return std::fs::read_link(path).is_ok_and(|to| self.access(&to).is_none());
        }
        match hostfs::canonicalize(path) {
            Ok(to) => self.access(&to).is_none(),
            Err(_) => true,
        }
    }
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
        guard.give_mount(&dir.join("c"), &opts());
        let read_only = MountOptions {
            read_only: true,
            ..opts()
        };
        guard.give_mount(&dir.join("ro"), &read_only);
        guard.give_mount(&dir.join("other/a.img"), &opts());
        let check = |path: &str, opts| guard.check_mount(&dir.join(path), opts);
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
}
