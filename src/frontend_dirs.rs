//! The folders of the program that hosts the machine, by name: a path in a
//! configuration can start with `${RETROARCH_SYSTEM}` or
//! `${RETROARCH_ROMS}`, as it can with `~`. One configuration then finds
//! the same files on Windows, Linux and Android, where these folders are in
//! other places. The libretro core sets them (`set`) from what its frontend
//! says; the program has none.

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

/// The frontend's system folder, where it keeps BIOS files.
pub const SYSTEM: &str = "RETROARCH_SYSTEM";
/// The folder where the frontend's file browser starts.
pub const ROMS: &str = "RETROARCH_ROMS";

thread_local! {
    /// Of the machine that runs on this thread, as the core itself is.
    static DIRS: RefCell<BTreeMap<String, PathBuf>> = const { RefCell::new(BTreeMap::new()) };
}

/// `${name}` is the folder `dir` from now on, or no folder.
pub fn set(name: &str, dir: Option<PathBuf>) {
    let dir = dir.filter(|dir| !dir.as_os_str().is_empty());
    DIRS.with_borrow_mut(|dirs| match dir {
        Some(dir) => dirs.insert(name.to_string(), dir),
        None => dirs.remove(name),
    });
}

fn dir(name: &str) -> Option<PathBuf> {
    DIRS.with_borrow(|dirs| dirs.get(name).cloned())
}

/// The folder that the path `raw` starts with by name, and the path in it.
/// None for another path, and where the name has no folder.
pub fn split(raw: &str) -> Option<(PathBuf, &str)> {
    let (name, rest) = raw.strip_prefix("${")?.split_once('}')?;
    let separators = ['/', '\\'];
    if !rest.is_empty() && !rest.starts_with(separators) {
        return None;
    }
    Some((dir(name)?, rest.trim_start_matches(separators)))
}

/// Whether the path `raw` is written with one of these folders and is in
/// it, by the names the host gives them: neither a `..` nor a link leads
/// out of it.
pub fn holds(raw: &str) -> bool {
    let Some((dir, _)) = split(raw) else {
        return false;
    };
    let path = crate::mount::expand_host_path(raw, Path::new(""), None);
    // Looking at a path on another share would sign in to it.
    let share = crate::hostfs::share_of;
    let near = !crate::hostfs::is_share(&path) || share(&path) == share(&dir);
    near && crate::config::is_inside(&dir, &path)
}

/// What is wrong with the paths in `value`, if one names a folder that
/// isn't there.
pub fn missing(value: &str) -> Option<String> {
    let (_, after) = value.split_once("${RETROARCH_")?;
    let (name, _) = after.split_once('}')?;
    let name = format!("RETROARCH_{name}");
    if dir(&name).is_some() {
        return None;
    }
    Some(match name.as_str() {
        SYSTEM => format!("${{{SYSTEM}}} is a folder only in the libretro core"),
        ROMS => format!(
            "${{{ROMS}}} has no folder: it is the File Browser folder in RetroArch's \
             Settings, Directory, and only the libretro core has it"
        ),
        _ => format!("unknown folder ${{{name}}} (${{{SYSTEM}}} or ${{{ROMS}}})"),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mount::expand_host_path;

    /// A path that starts with a folder's name is in that folder, whatever
    /// the configuration's own folder and home are, and one that only looks
    /// like it is a name in the configuration's folder.
    #[test]
    fn a_path_starts_with_a_frontend_s_folder() {
        let base = Path::new("base");
        let home = Path::new("home");
        let dir = PathBuf::from("frontend").join("system");
        set("RETROARCH_TEST_PATHS", Some(dir.clone()));
        let path = |raw: &str| expand_host_path(raw, base, Some(home));
        assert_eq!(path("${RETROARCH_TEST_PATHS}"), dir);
        assert_eq!(path("${RETROARCH_TEST_PATHS}/"), dir);
        let file = dir.join("sf").join("a b.sf2");
        assert_eq!(path("${RETROARCH_TEST_PATHS}/sf/a b.sf2"), file);
        // `~` is a folder's name there.
        assert_eq!(path("${RETROARCH_TEST_PATHS}/~/x"), dir.join("~").join("x"));
        for other in [
            "${RETROARCH_TEST_PATHS}x",
            "${RETROARCH_TEST_NONE}",
            "x/${RETROARCH_TEST_PATHS}",
        ] {
            assert!(path(other).starts_with(base), "{other}");
        }
        set("RETROARCH_TEST_PATHS", None);
        assert!(path("${RETROARCH_TEST_PATHS}").starts_with(base));
    }

    /// A path with a folder that isn't there is told of, and others aren't.
    #[test]
    fn a_folder_that_isn_t_there_is_told_of() {
        set("RETROARCH_TEST_THERE", Some(PathBuf::from("there")));
        assert_eq!(missing("${RETROARCH_TEST_THERE}/a.sf2"), None);
        assert_eq!(missing("a.sf2"), None);
        assert_eq!(missing("${OTHER}/a.sf2"), None);
        assert!(
            missing("${RETROARCH_TEST_GONE}/a.sf2")
                .unwrap()
                .contains("unknown folder")
        );
        let quoted = "\"${RETROARCH_ROMS}/a b.cue\" -t iso";
        assert!(missing(quoted).unwrap().contains("File Browser"));
    }
}
