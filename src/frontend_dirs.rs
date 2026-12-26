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

/// How such a name starts in a path.
const START: &str = "${RETROARCH_";
const SEPARATORS: [char; 2] = ['/', '\\'];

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
    if !rest.is_empty() && !rest.starts_with(SEPARATORS) {
        return None;
    }
    Some((dir(name)?, rest.trim_start_matches(SEPARATORS)))
}

/// Whether `value` has the name of such a folder in it, there or not.
pub fn named(value: &str) -> bool {
    value.contains(START)
}

/// Whether the path `raw` is in one of these folders by the way it is
/// written, wherever that folder is and also while there is none: it starts
/// with the name, and nothing after it leads out again. Where the folder is
/// there, no link does either.
pub fn holds(raw: &str) -> bool {
    let Some((_, rest)) = raw.strip_prefix("${").and_then(|r| r.split_once('}')) else {
        return false;
    };
    let ends = rest.is_empty() || rest.starts_with(SEPARATORS);
    // What is a separator, and a drive's letter, on the host that reads the
    // same file next.
    let leads_out = |part: &str| part == ".." || part.as_bytes().get(1) == Some(&b':');
    if !named(raw) || !ends || named(rest) || rest.split(SEPARATORS).any(leads_out) {
        return false;
    }
    let Some((dir, _)) = split(raw) else {
        return true;
    };
    let path = crate::mount::expand_host_path(raw, Path::new(""), None);
    // Looking at a path on another share would sign in to it.
    let share = crate::hostfs::share_of;
    let near = !crate::hostfs::is_share(&path) || share(&path) == share(&dir);
    near && crate::config::is_inside(&dir, &path)
}

/// What is wrong with the paths in `value`, if one names a folder that
/// isn't there, or not at its start. `quotes` says whether the setting takes
/// quoted paths.
pub fn problem(value: &str, quotes: bool) -> Option<String> {
    value.match_indices(START).find_map(|(at, _)| {
        let before = value[..at].chars().next_back();
        let starts = match before {
            None => true,
            Some('"') => quotes,
            Some(c) => quotes && c.is_whitespace(),
        };
        let (name, rest) = value[at + 2..].split_once('}')?;
        let ends = [' ', '\t', '"', '|'];
        let whole = rest.is_empty() || rest.starts_with(SEPARATORS) || rest.starts_with(ends);
        if !starts || !whole {
            return Some(format!(
                "${{{name}}} has to start the path, with a / after it"
            ));
        }
        if dir(name).is_some() {
            return None;
        }
        Some(match name {
            SYSTEM => format!("${{{SYSTEM}}} is a folder only in the libretro core"),
            ROMS => format!(
                "${{{ROMS}}} has no folder: it is the File Browser folder in RetroArch's \
                 Settings, Directory, and only the libretro core has it"
            ),
            _ => format!("unknown folder ${{{name}}} (${{{SYSTEM}}} or ${{{ROMS}}})"),
        })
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

    /// A path with a folder that isn't there, or with the name in the wrong
    /// place, is told of, the second one of a line too. Others aren't.
    #[test]
    fn a_name_that_does_nothing_is_told_of() {
        set("RETROARCH_TEST_THERE", Some(PathBuf::from("there")));
        for fine in [
            "${RETROARCH_TEST_THERE}/a b.sf2",
            "${RETROARCH_TEST_THERE}",
            "a",
            "${X}/a",
        ] {
            assert_eq!(problem(fine, false), None, "{fine}");
        }
        let drive = "\"${RETROARCH_TEST_THERE}/a b.cue\" ${RETROARCH_TEST_THERE}/c.cue iso";
        assert_eq!(problem(drive, true), None);
        let overlay = "${RETROARCH_TEST_THERE}/x -overlay ${RETROARCH_ROMS}/changes";
        assert!(problem(overlay, true).unwrap().contains("File Browser"));
        let gone = problem("${RETROARCH_TEST_GONE}/a", false).unwrap();
        assert!(gone.contains("unknown folder"), "{gone}");
        for wrong in [
            "${RETROARCH_TEST_THERE}a.sf2",
            "x/${RETROARCH_TEST_THERE}/a.sf2",
            "\"${RETROARCH_TEST_THERE}/a.sf2\"",
        ] {
            assert!(
                problem(wrong, false).unwrap().contains("has to start"),
                "{wrong}"
            );
        }
    }

    /// What is in a folder by its name is the same before the folder is set
    /// and after it: a file that was looked at once stays inside.
    #[test]
    fn a_path_out_of_a_folder_is_one_without_the_folder_too() {
        let dir = crate::test_dir::path("frontend_dirs");
        std::fs::create_dir_all(&dir).unwrap();
        for there in [None, Some(dir)] {
            set("RETROARCH_TEST_HOLDS", there);
            for inside in ["", "/", "/a b.sf2", "/x/y.sf2", "\\x\\y.sf2"] {
                assert!(
                    holds(&format!("${{RETROARCH_TEST_HOLDS}}{inside}")),
                    "{inside}"
                );
            }
            for out in [
                "x",
                "/../a",
                "/x/../../a",
                "\\..\\a",
                "/x\\..\\a",
                "/C:/a",
                "/x/C:/a",
            ] {
                assert!(!holds(&format!("${{RETROARCH_TEST_HOLDS}}{out}")), "{out}");
            }
        }
        assert!(!holds("a.sf2") && !holds("${OTHER}/a.sf2"));
    }
}
