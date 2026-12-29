//! rust-dos's own files on the host, which the emulated machine can't
//! change even where a drive shows them.
//!
//! Without a C: given, C: is the current folder, which a double click
//! makes the program's own. What a program in the machine wrote there
//! would run on the host, or decide what may, at the next start: the
//! program itself, a library beside it, the user's configuration
//! (`config::confine`). So whatever writes to the host for the machine
//! asks `protects` first: the file calls of a folder drive
//! (disk/files.rs, disk/search.rs), an overlay's upper folder
//! (overlay.rs), a shared folder disk (shared_disk.rs), the images it
//! mounts (disk/mount.rs) and MAKEIMG.
//!
//! What rust-dos writes itself, such as the settings window's saves,
//! doesn't ask.

use crate::config::{FILE_NAME, resolved};
use crate::hostfs;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, RwLock};

/// The files and folders to protect, by the host's own names
/// (`config::resolved`).
#[derive(Debug, Default)]
struct OwnFiles {
    /// The running program: its folder's libraries and settings are
    /// protected with it.
    program: Option<PathBuf>,
    /// Configuration files, there or not.
    configs: Vec<PathBuf>,
    /// The folders of game profiles. Only the profiles in them are
    /// protected: where C: is the program's folder, its `games` folder is
    /// the C:\\GAMES that programs install into too.
    libraries: Vec<PathBuf>,
    /// The folders of the save states, with all in them: a state names the
    /// drives that loading it mounts. So with the folder of the finished
    /// shaders, which the host's graphics driver runs
    /// (`render::SHADERS_FOLDER`).
    states: Vec<PathBuf>,
}

static OWN: RwLock<Option<Arc<OwnFiles>>> = RwLock::new(None);

thread_local! {
    /// The folders asked about before, by the path given, with the
    /// resolved path of one that `OwnFiles` has anything in or below;
    /// None for the others, nearly all.
    static FOLDERS: std::cell::RefCell<HashMap<PathBuf, Option<PathBuf>>> = Default::default();
}

/// Protect the running program, the configuration files `configs`, the
/// games folders `libraries` and the save states and shaders in `states`,
/// in place of what was protected before.
pub fn protect(configs: &[PathBuf], libraries: &[PathBuf], states: &[PathBuf]) {
    let program = std::env::current_exe().ok().and_then(|exe| resolved(&exe));
    set(Some(OwnFiles {
        program,
        configs: names(configs),
        libraries: names(libraries),
        states: names(states),
    }));
}

/// The names to protect `paths` by: where each leads, and where it is
/// itself if it is a link, which another file could take the place of.
fn names(paths: &[PathBuf]) -> Vec<PathBuf> {
    let link = |path: &PathBuf| Some(resolved(path.parent()?)?.join(path.file_name()?));
    paths
        .iter()
        .flat_map(|path| [resolved(path), link(path)])
        .flatten()
        .collect()
}

fn set(own: Option<OwnFiles>) {
    *OWN.write().unwrap_or_else(|e| e.into_inner()) = own.map(Arc::new);
    forget_folders();
}

/// A folder was renamed or removed: what the paths under it name may be
/// something else now.
pub fn forget_folders() {
    FOLDERS.with(|folders| folders.borrow_mut().clear());
}

/// Whether the machine may not create, write or delete the host file or
/// folder `path`, there or not.
pub fn protects(path: &Path) -> bool {
    asked(path, false)
}

/// Whether the machine may not rename the host file or folder `path`, or
/// give another its name. A folder that has one of the files in it stays
/// where it is, and so does a games folder: another could take its place.
pub fn protects_name(path: &Path) -> bool {
    asked(path, true)
}

fn asked(path: &Path, rename: bool) -> bool {
    let own = OWN.read().unwrap_or_else(|e| e.into_inner()).clone();
    // A layer's paths are its own (overlay.rs asks about the real ones).
    let Some(own) = own.filter(|_| !hostfs::has_scheme(path)) else {
        return false;
    };
    let (Some(parent), Some(name)) = (path.parent(), path.file_name()) else {
        return false;
    };
    let folder = FOLDERS.with(|folders| {
        if let Some(known) = folders.borrow().get(parent) {
            return known.clone();
        }
        let folder = resolved(parent).filter(|folder| own.concerns(folder));
        folders
            .borrow_mut()
            .insert(parent.to_path_buf(), folder.clone());
        folder
    });
    let Some(folder) = folder else {
        return false;
    };
    let name = name.to_string_lossy();
    // A stream of a file is the file, and Windows drops the dots and
    // spaces a name ends in.
    let plain = name
        .split(':')
        .next()
        .unwrap_or("")
        .trim_end_matches(['.', ' ']);
    // One that is there by the name the host has for it: `RUST-D~1.CON`
    // is `rust-dos.conf`. A stream that is there has a name of its own, so
    // its file is asked about too.
    let file = folder.join(plain);
    let file = std::fs::canonicalize(&file).unwrap_or(file);
    own.has(&file, rename) || std::fs::canonicalize(path).is_ok_and(|there| own.has(&there, rename))
}

/// `protects` as an error of the host's.
pub fn check(path: &Path) -> std::io::Result<()> {
    match protects(path) {
        true => Err(std::io::Error::new(
            std::io::ErrorKind::PermissionDenied,
            "rust-dos's own files can't be changed from the emulated machine",
        )),
        false => Ok(()),
    }
}

impl OwnFiles {
    /// Every path protected by its own name.
    fn paths(&self) -> impl Iterator<Item = &PathBuf> {
        self.program
            .iter()
            .chain(&self.configs)
            .chain(&self.libraries)
            .chain(&self.states)
    }

    /// Whether a name in `folder` can be protected: one of the paths is
    /// in it or below.
    fn concerns(&self, folder: &Path) -> bool {
        self.paths().any(|path| below(folder, path))
            || self.states.iter().any(|states| below(states, folder))
    }

    fn has(&self, path: &Path, rename: bool) -> bool {
        // One of the files, or a folder that holds one.
        let mut files = self.program.iter().chain(&self.configs);
        if files.any(|own| below(path, own)) {
            return true;
        }
        if self.states.iter().any(|states| below(path, states) || below(states, path)) {
            return true;
        }
        let Some(folder) = path.parent().map(folded) else {
            return false;
        };
        let extension = path.extension().map(|e| e.to_string_lossy().to_lowercase());
        let profile = extension.is_some_and(|e| e == "conf" || e == "meta");
        let in_library = |library: &PathBuf| {
            (rename && below(path, library)) || (profile && folder == folded(library))
        };
        if self.libraries.iter().any(in_library) {
            return true;
        }
        let name = path
            .file_name()
            .map(|n| n.to_string_lossy().to_lowercase())
            .unwrap_or_default();
        let beside = |file: &&Path| file.parent().map(folded).as_ref() == Some(&folder);
        let Some(program) = self.program.as_deref().filter(beside) else {
            return false;
        };
        let program = program
            .file_name()
            .map(|n| n.to_string_lossy().to_lowercase());
        // Windows takes `rust-dos.exe.local` and `.manifest` for where the
        // program's libraries are.
        let of_program = program.is_some_and(|program| {
            name.strip_prefix(&program)
                .is_some_and(|rest| rest.starts_with('.'))
        });
        let library = name.ends_with(".dll")
            || name.ends_with(".dylib")
            || name.ends_with(".so")
            || name.contains(".so.");
        let settings =
            [FILE_NAME, "portable.ini", "portable.ini.disabled"].contains(&name.as_str());
        of_program || library || settings
    }
}

/// Whether `path` is `folder` or below it, in any case: a host that keeps
/// case apart loses nothing by it.
fn below(folder: &Path, path: &Path) -> bool {
    folded(path).starts_with(folded(folder))
}

fn folded(path: &Path) -> PathBuf {
    PathBuf::from(path.to_string_lossy().to_lowercase())
}

/// Protect `program`, `configs` and `libraries` on this thread's behalf
/// while `test` runs. The list is the process's, so such tests take turns,
/// and each has folders of its own.
#[cfg(test)]
pub(crate) fn with_protected(
    program: &Path,
    configs: &[PathBuf],
    libraries: &[PathBuf],
    states: &[PathBuf],
    test: impl FnOnce(),
) {
    static TURN: std::sync::Mutex<()> = std::sync::Mutex::new(());
    let _turn = TURN.lock().unwrap_or_else(|e| e.into_inner());
    let own = OwnFiles {
        program: resolved(program),
        configs: names(configs),
        libraries: names(libraries),
        states: names(states),
    };
    set(Some(own));
    let done = std::panic::catch_unwind(std::panic::AssertUnwindSafe(test));
    set(None);
    if let Err(panic) = done {
        std::panic::resume_unwind(panic);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    /// What decides what runs on the host at the next start is protected
    /// by every name it goes by, there or not, and nothing else in the
    /// program's folder is.
    #[test]
    fn the_programs_own_files_are_protected() {
        let dir = crate::test_dir::path("own-files");
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(dir.join("app/games")).unwrap();
        fs::create_dir_all(dir.join("user")).unwrap();
        for file in [
            "app/rust-dos.exe",
            "app/SDL3.dll",
            "user/rust-dos.conf",
            "app/games/a.conf",
        ] {
            fs::write(dir.join(file), b"").unwrap();
        }
        let configs = [
            dir.join("user/rust-dos.conf"),
            dir.join("app/rust-dos.conf"),
        ];
        let libraries = [dir.join("app/games"), dir.join("user/games")];
        with_protected(&dir.join("app/rust-dos.exe"), &configs, &libraries, &[], || {
            for name in [
                "app/rust-dos.exe",
                "app/RUST-DOS.EXE",
                "app/rust-dos.exe.local",
                "app/rust-dos.exe.manifest",
                "app/SDL3.dll",
                "app/mt32emu-2.dll",
                "app/new.DLL",
                "app/new.dll.",
                "app/new.dll:stream",
                "app/portable.ini",
                "app/rust-dos.conf",
                "app/games/../rust-dos.conf",
                "app/games/a.conf",
                "app/games/new.conf",
                "user/rust-dos.conf",
                "user/games/new.conf",
                // The folders with them in.
                "app",
                "user",
            ] {
                assert!(protects(&dir.join(name)), "{name}");
            }
            for name in [
                "app/GAME.EXE",
                "app/GAME.CFG",
                "app/games",
                "app/games/DOOM",
                "app/games/DOOM.EXE",
                "app/games/DOOM/x.conf",
                "app/DOOM/x.dll",
                "user/saves",
                "other",
            ] {
                assert!(!protects(&dir.join(name)), "{name}");
            }
            // Under a drive that is the host's whole drive, too.
            #[cfg(windows)]
            for name in ["app/rust-dos.exe", "user/rust-dos.conf"] {
                let full = fs::canonicalize(&dir).unwrap().join(name);
                assert!(protects(&full), "{full:?}");
                let plain = full.display().to_string();
                assert!(
                    protects(Path::new(plain.trim_start_matches(r"\\?\"))),
                    "{plain}"
                );
            }
            // Another folder can't become the games folder.
            assert!(protects_name(&dir.join("app/games")));
            assert!(protects_name(&dir.join("user/games")));
            assert!(!protects_name(&dir.join("app/games/DOOM")));
        });
        assert!(!protects(&dir.join("app/rust-dos.exe")));
    }

    /// A stream that a protected file already has is the file's.
    #[cfg(windows)]
    #[test]
    fn streams_that_are_there_are_protected() {
        let dir = crate::test_dir::path("own-files-stream");
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let program = dir.join("rust-dos.exe");
        fs::write(&program, b"").unwrap();
        let stream = dir.join("rust-dos.exe:mark");
        fs::write(&stream, b"x").unwrap();
        with_protected(&program, &[], &[], &[], || assert!(protects(&stream)));
    }

    /// A configuration that is a link, as a folder of dotfiles has it, is
    /// protected where the link is and where it leads.
    #[cfg(unix)]
    #[test]
    fn a_link_to_the_configuration_is_protected() {
        let dir = crate::test_dir::path("own-files-link");
        let _ = fs::remove_dir_all(&dir);
        for folder in ["user", "dotfiles", "app"] {
            fs::create_dir_all(dir.join(folder)).unwrap();
        }
        let (link, file) = (
            dir.join("user/rust-dos.conf"),
            dir.join("dotfiles/own.conf"),
        );
        fs::write(&file, b"").unwrap();
        std::os::unix::fs::symlink(&file, &link).unwrap();
        let configs = [link.clone()];
        with_protected(&dir.join("app/rust-dos"), &configs, &[], &[], || {
            assert!(protects(&link) && protects(&file));
            assert!(protects_name(&dir.join("user")));
        });
    }
}
