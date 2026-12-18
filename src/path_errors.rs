//! Errors for paths that a player sets up by hand: a drive whose folder
//! or image isn't there, a game profile `--game` can't find, a CD image
//! given as drive C:. Each says what failed, where the path came from (the
//! option, or the line of which file), the path in full, how much of it is
//! there, and what to change. TUTORIALS.md's "Where the files go" is the
//! layout they point to (`layout_hint`).

use std::path::{Path, PathBuf};

use crate::disk::{self, DriveKind};
use crate::mount::MountSpec;

/// The online copy of TUTORIALS.md's "Where the files go".
const LAYOUT_URL: &str =
    "https://github.com/dividebysandwich/rust-dos/blob/main/TUTORIALS.md#where-the-files-go";

/// The hint that ends each error: where the layout of a game's files is
/// described, with `what` after "each file" ("of a game", or nothing).
/// The release archives and the Windows installer put TUTORIALS.md in
/// the folder rust-dos is in; where it isn't there (the AppImage, the
/// .deb, a macOS app moved out of its folder, a build of one's own), the
/// hint gives the online copy.
fn layout_hint(what: &str) -> String {
    let beside = std::env::current_exe()
        .ok()
        .and_then(|exe| Some(exe.parent()?.join("TUTORIALS.md")))
        .is_some_and(|doc| doc.is_file());
    layout_hint_text(what, beside)
}

/// `layout_hint`, with TUTORIALS.md `beside` the program or not.
fn layout_hint_text(what: &str, beside: bool) -> String {
    let each = if what.is_empty() { "each file".to_string() } else { format!("each file {what}") };
    if beside {
        format!(
            "TUTORIALS.md, in the folder rust-dos is in, shows where {each} goes \
             (its section \"Where the files go\")."
        )
    } else {
        format!(
            "\"Where the files go\" in rust-dos's TUTORIALS.md shows where {each} goes: \
             {LAYOUT_URL}"
        )
    }
}

/// A path that is neither a folder nor a file: `what` failed, `from` gave
/// the path. The path as rust-dos got it, between quotes with what can't be
/// seen escaped, so that the user can compare it with what they typed; the
/// absolute path, where that is another; how much of the path is there; and
/// a name in its folder that differs only in the case of its letters.
pub(crate) fn missing_path(path: &Path, what: &str, from: &str) -> String {
    let mut text = format!(
        "{} can't be set up: {} gives \"{}\", which is not a folder or a disk image.",
        what,
        from,
        escape_visible(&path.to_string_lossy())
    );
    let absolute = std::path::absolute(path).unwrap_or_else(|_| path.to_path_buf());
    if absolute != path {
        let full = escape_visible(&absolute.to_string_lossy());
        text.push_str(&format!("\nIt is \"{}\" in full.", full));
    }
    match absolute.parent() {
        Some(parent) if parent.is_dir() => {
            text.push_str(&format!(
                "\nThe folder it would be in, {}, is there, but has nothing of that name.",
                parent.display()
            ));
            if let Some(other) = name_in_other_case(&absolute) {
                text.push_str(&format!(
                    "\nIt has {}, whose name differs only in the case of its letters: on \
                     this system those are two names.",
                    other
                ));
            }
        }
        _ => match absolute.ancestors().skip(2).find(|a| a.is_dir()) {
            Some(nearest) => text.push_str(&format!(
                "\nThe folder it would be in isn't there either. The nearest folder on its \
                 path that is there is {}.",
                nearest.display()
            )),
            None => text.push_str("\nNone of the folders on its path is there."),
        },
    }
    text
}

/// The name of the entry beside `path` that differs from its name only in
/// the case of its letters, if there is one.
fn name_in_other_case(path: &Path) -> Option<String> {
    let name = path.file_name()?.to_string_lossy().into_owned();
    std::fs::read_dir(path.parent()?)
        .ok()?
        .filter_map(Result::ok)
        .map(|entry| entry.file_name().to_string_lossy().into_owned())
        .find(|other| *other != name && other.eq_ignore_ascii_case(&name))
}

/// `text` with the characters that don't show, or that would end the
/// quotes around it, escaped: `\"` for a quote and `\u{..}` for a control
/// character. Backslashes stay as they are, as Windows paths have them.
pub(crate) fn escape_visible(text: &str) -> String {
    let mut shown = String::new();
    for c in text.chars() {
        match c {
            '"' => shown.push_str("\\\""),
            c if c.is_control() => shown.push_str(&format!("\\u{{{:x}}}", c as u32)),
            c => shown.push(c),
        }
    }
    shown
}

/// Check that the folders and images a game profile's `[drives]` names are
/// there, before the game starts: a missing one would otherwise leave the
/// game's commands failing at the DOS prompt ("Invalid drive", "File not
/// found") with no word of which line is wrong, or running on the drives
/// from before it. `file` is the profile. The error names each missing
/// path and says what to change.
pub(crate) fn check_profile_drives(file: &Path, drives: &[MountSpec]) -> Result<(), MissingDrives> {
    let mut problems = Vec::new();
    let mut missing = Vec::new();
    for spec in drives {
        let key = disk::drive_key(spec.drive);
        let from = format!("{}= in [drives] of {}", key, file.display());
        for path in std::iter::once(&spec.path).chain(&spec.opts.more_images) {
            // A path into an archive (`game.dosz/automount/d.cue`, as a
            // package's profile has) is no host file: the archive being
            // there is enough here, and the mount says what it lacks.
            if rust_dos::hostfs::exists(path) || rust_dos::archive::split(path).is_some() {
                continue;
            }
            if !missing.contains(&key) {
                missing.push(key.clone());
            }
            let what = match spec.opts.kind {
                DriveKind::CdRom => format!("The CD-ROM drive {}:", key),
                _ => format!("Drive {}:", key),
            };
            let mut text = missing_path(path, &what, &from);
            text.push_str(&format!("\n{}", fix_for(spec, path, &key, file)));
            problems.push(text);
        }
    }
    if problems.is_empty() {
        return Ok(());
    }
    problems.push(layout_hint("of a game"));
    Err(MissingDrives {
        drives: missing,
        text: problems.join("\n\n"),
    })
}

/// The drives of a game profile whose folder or image isn't there
/// (`check_profile_drives`).
#[derive(Debug)]
pub(crate) struct MissingDrives {
    /// Their keys in `[drives]`, as `C`.
    drives: Vec<String>,
    /// Each missing path, where it came from and what to change, in
    /// paragraphs: for the terminal, the log and the start's message box.
    pub(crate) text: String,
}

impl MissingDrives {
    /// One line for where `text` has no room (the Games page's status
    /// line, the notice on the screen): which drives of `profile` are
    /// missing, and where the rest is told.
    pub(crate) fn summary(&self, profile: &str) -> String {
        let drives: Vec<String> = self.drives.iter().map(|key| format!("{}=", key)).collect();
        format!(
            "{}: the folder or image of {} in [drives] isn't there (see the log)",
            profile,
            drives.join(", ")
        )
    }
}

/// What to change for a missing path of `spec`.
fn fix_for(spec: &MountSpec, path: &Path, key: &str, file: &Path) -> String {
    if looks_like_image(path) || spec.opts.kind == DriveKind::CdRom {
        format!(
            "Put the image at that path, or change the {}= line in {} to the image's \
             full path (or a path from ~, your home folder).",
            key,
            file.display()
        )
    } else {
        format!(
            "Make that folder, which can be empty when the game's installer is to fill \
             it, or change the {}= line in {} to the folder's full path (or a path from \
             ~, your home folder).",
            key,
            file.display()
        )
    }
}

/// Whether `path`'s name ends in a disk or CD image's extension.
fn looks_like_image(path: &Path) -> bool {
    crate::mount::is_image_name(path)
}

/// Whether `path`'s name ends in a CD image's extension.
pub(crate) fn is_cd_image_name(path: &Path) -> bool {
    path.extension().is_some_and(|ext| {
        let ext = ext.to_string_lossy().to_ascii_lowercase();
        rust_dos::diskimage::CD_EXTENSIONS.contains(&ext.as_str())
    })
}

/// The error for a CD image given as drive C: (by `from`), which can't be
/// a CD-ROM drive: games install to C: and look for their CD on another
/// drive, which a game profile sets up.
pub(crate) fn cd_image_as_c(path: &Path, from: &str) -> String {
    format!(
        "Drive C: can't be set up: {} gives the CD image {}, and C: can't be a CD-ROM \
         drive.\nA game on CD wants its CD in a CD-ROM drive and a folder as C: to \
         install to. Put both in a game profile's [drives], C=FOLDER and D=IMAGE cdrom, \
         and start it with --game NAME. {}",
        from,
        path.display(),
        layout_hint("")
    )
}

/// The error for a `--game` that names no profile: which folder was
/// searched and why it is that one, which profiles it has, and how to add
/// the one meant.
pub(crate) fn game_not_found(
    query: &str,
    dir: &Path,
    config: Option<&Path>,
    ids: &[String],
) -> String {
    let mut text = format!("--game {}: there is no game profile of that name.", query);
    if rust_dos::hostdirs::portable().is_some() {
        text.push_str("\nProfiles are read from the portable library.");
    } else if let Some(config) = config {
        text.push_str(&format!(
            "\nProfiles are read from the games folder beside the configuration file in \
             use, {}.",
            config.display()
        ));
    }
    if !dir.is_dir() {
        text.push_str(&format!("\nThat folder, {}, isn't there.", dir.display()));
    } else if ids.is_empty() {
        text.push_str(&format!(
            "\nThat folder, {}, has no profiles.",
            dir.display()
        ));
    } else {
        const SHOWN: usize = 20;
        let mut list = ids
            .iter()
            .take(SHOWN)
            .cloned()
            .collect::<Vec<_>>()
            .join(", ");
        if ids.len() > SHOWN {
            list.push_str(&format!(" and {} more", ids.len() - SHOWN));
        }
        text.push_str(&format!("\nThat folder, {}, has: {}.", dir.display(), list));
    }
    text.push_str(&format!(
        "\nSave the profile as {} (make the folder if it isn't there), then start it \
         with --game {}. --game takes the file's name without .conf, or the name= in \
         its [game]. {}",
        profile_path(dir, query).display(),
        query,
        layout_hint("")
    ));
    text
}

/// Where the profile `query` would be.
fn profile_path(dir: &Path, query: &str) -> PathBuf {
    let name = query.strip_suffix(".conf").unwrap_or(query);
    dir.join(format!("{}.conf", name))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::disk::MountOptions;

    fn scratch(name: &str) -> PathBuf {
        let dir = crate::test_dir::path(&format!("path-errors-{}", name));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn spec(drive: u8, path: PathBuf, kind: DriveKind) -> MountSpec {
        MountSpec {
            drive,
            path,
            opts: MountOptions {
                kind,
                ..Default::default()
            },
        }
    }

    #[test]
    fn a_profile_with_missing_drives_names_each_line_and_its_fix() {
        let base = scratch("profile");
        let file = base.join("games").join("sorry.conf");
        let c = base.join("sorry").join("c");
        let iso = base.join("sorry").join("Sorry.iso");
        let drives = [
            spec(2, c.clone(), DriveKind::HardDisk),
            spec(3, iso.clone(), DriveKind::CdRom),
        ];
        let missing = check_profile_drives(&file, &drives).expect_err("an error");
        assert_eq!(
            missing.summary("games/sorry.conf"),
            "games/sorry.conf: the folder or image of C=, D= in [drives] isn't there (see the log)"
        );
        let error = missing.text;
        assert!(
            error.contains(&format!("C= in [drives] of {}", file.display())),
            "{error}"
        );
        assert!(
            error.contains(&format!("D= in [drives] of {}", file.display())),
            "{error}"
        );
        assert!(error.contains("Make that folder"), "{error}");
        assert!(error.contains("Put the image at that path"), "{error}");
        assert!(error.contains("The CD-ROM drive D:"), "{error}");
        assert!(error.contains("Where the files go"), "{error}");
        // With both there, the check passes.
        std::fs::create_dir_all(&c).unwrap();
        std::fs::write(&iso, b"").unwrap();
        check_profile_drives(&file, &drives).unwrap();
        std::fs::remove_dir_all(&base).unwrap();
    }

    /// The hint names the folder TUTORIALS.md ships in, or the online
    /// copy where the program has none beside it.
    #[test]
    fn the_layout_hint_says_where_tutorials_md_is() {
        assert_eq!(
            layout_hint_text("of a game", true),
            "TUTORIALS.md, in the folder rust-dos is in, shows where each file of a game goes \
             (its section \"Where the files go\")."
        );
        assert_eq!(
            layout_hint_text("", false),
            "\"Where the files go\" in rust-dos's TUTORIALS.md shows where each file goes: \
             https://github.com/dividebysandwich/rust-dos/blob/main/TUTORIALS.md#where-the-files-go"
        );
        // The anchor is the heading's.
        let tutorials = include_str!("../TUTORIALS.md");
        assert!(tutorials.lines().any(|l| l == "## Where the files go"));
    }

    #[test]
    fn paths_into_an_archive_that_is_there_pass() {
        let base = scratch("archive");
        let file = base.join("games").join("pool.conf");
        let package = base.join("Pool.dosz");
        let drives = [
            spec(2, package.clone(), DriveKind::HardDisk),
            spec(3, package.join("automount").join("d.cue"), DriveKind::CdRom),
        ];
        let missing = check_profile_drives(&file, &drives).expect_err("no archive yet");
        assert!(missing.text.contains("C= in [drives]"), "{}", missing.text);
        assert!(missing.text.contains("D= in [drives]"), "{}", missing.text);
        // The mount reads what is in the archive; its file being there is
        // what the check asks.
        std::fs::write(&package, b"").unwrap();
        check_profile_drives(&file, &drives).unwrap();
        std::fs::remove_dir_all(&base).unwrap();
    }

    #[test]
    fn a_name_in_another_case_is_pointed_out() {
        let base = scratch("case");
        std::fs::write(base.join("Sorry.ISO"), b"").unwrap();
        let wanted = base.join("Sorry.iso");
        // A file system that ignores case finds it under either name.
        if !wanted.exists() {
            let error = missing_path(&wanted, "Drive D:", "D= in [drives]");
            assert!(error.contains("It has Sorry.ISO"), "{error}");
        }
        std::fs::remove_dir_all(&base).unwrap();
    }

    #[test]
    fn a_missing_game_lists_the_folder_and_its_profiles() {
        let base = scratch("game");
        let dir = base.join("games");
        let config = base.join("rust-dos.conf");
        let error = game_not_found("sorry", &dir, Some(&config), &[]);
        assert!(
            error.contains(&format!("{}, isn't there", dir.display())),
            "{error}"
        );
        assert!(error.contains(&config.display().to_string()), "{error}");
        assert!(
            error.contains(&dir.join("sorry.conf").display().to_string()),
            "{error}"
        );
        std::fs::create_dir_all(&dir).unwrap();
        let ids = vec!["doom".to_string(), "keen4".to_string()];
        let error = game_not_found("sorry.conf", &dir, Some(&config), &ids);
        assert!(error.contains("has: doom, keen4."), "{error}");
        assert!(
            error.contains(&dir.join("sorry.conf").display().to_string()),
            "{error}"
        );
        std::fs::remove_dir_all(&base).unwrap();
    }

    #[test]
    fn cd_images_are_told_by_their_names() {
        assert!(is_cd_image_name(Path::new("games/Sorry.ISO")));
        assert!(is_cd_image_name(Path::new("disc.cue")));
        assert!(!is_cd_image_name(Path::new("c.img")));
        assert!(!is_cd_image_name(Path::new("games/sorry")));
    }
}
