//! What a configuration that came with a game may ask of the host.
//!
//! A game's folder or archive can have a configuration of its own
//! (GAME-PACKAGES.md), and nobody has read it before it runs. The user's
//! own files are the one beside the program and the per-user one
//! (`config::own_file`), and some settings are read from there only
//! (own.rs). Of every other one, the host paths of a package, an import or
//! a `rust-dos.conf` found in the current folder have to lie in its own
//! folder (`confine`), except for a few files that are only read, which can
//! also be in a folder of the libretro core's frontend (`from_frontend`).

use super::Section;
use crate::disk::DriveKind;
use crate::frontend_dirs;
use crate::hostfs;
use crate::mount::{self, MountSpec};
use std::path::{Component, Path, PathBuf};

/// How every message about a line that isn't used starts, by which the
/// front ends know what to show the player.
pub const LEFT_OUT: &str = "Left out: ";

/// What the lines of a profile that `confine` took out start with. The
/// player who trusts the line takes this away from it.
pub const OUTSIDE: &str = "#outside ";

/// A configuration's text without the lines it may not have.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Confined {
    pub text: String,
    /// What was left out, each starting with `LEFT_OUT`.
    pub notes: Vec<String>,
}

/// `text`, whose relative paths are from `base`, without the drives and
/// paths that lie outside `root`, the folder or archive it came with, and
/// the files `also`. A drive can also be one of the systems in the user's
/// own OS images folders (os_images.rs), which a configuration names
/// without knowing where they are. Nothing else in those folders is for a
/// game, and no drive changes a system itself: not with `-inplace`, nor
/// one that is a folder or a floppy, unless it has `-ro` or an overlay. A
/// hard disk's changes go to a file beside it.
/// Each line taken out stays as a comment (`OUTSIDE`), so the others keep
/// their line numbers. What is checked is what is used: a relative path
/// that `parse` leaves to the current folder is made a whole one.
pub fn confine(
    text: &str,
    base: &Path,
    root: &Path,
    also: &[PathBuf],
    home: Option<&Path>,
) -> Confined {
    check(text, base, root, also, &[], home, false)
}

/// `confine` for a game's profile, whose drives have their changes kept
/// apart with `overlay=true`. It leaves the drives `allowed` in use
/// wherever they are: a line that mounts just what one of them does, with
/// its options.
pub(crate) fn confine_but(
    text: &str,
    base: &Path,
    root: &Path,
    also: &[PathBuf],
    allowed: &[MountSpec],
    home: Option<&Path>,
) -> Confined {
    let kept_apart = super::parse(text, base, home).game_overlay;
    check(text, base, root, also, allowed, home, kept_apart)
}

fn check(
    text: &str,
    base: &Path,
    root: &Path,
    also: &[PathBuf],
    allowed: &[MountSpec],
    home: Option<&Path>,
    kept_apart: bool,
) -> Confined {
    let _off = hostfs::keep_off_shares(&[root, base]);
    let mut roots = vec![root.to_path_buf()];
    roots.extend_from_slice(also);
    let systems: Vec<PathBuf> = crate::os_images::list()
        .into_iter()
        .map(|(_, path)| path)
        .collect();
    // Looking at a path on a share signs in to it: only for a game there.
    let shares: Vec<_> = roots
        .iter()
        .chain(&systems)
        .filter_map(|path| hostfs::share_of(path))
        .collect();
    let roots: Vec<PathBuf> = roots.iter().filter_map(|r| resolved(r)).collect();
    let systems: Vec<PathBuf> = systems.iter().filter_map(|s| resolved(s)).collect();
    let within = |path: &Path, folders: &[PathBuf]| {
        let near = |share| shares.contains(&share);
        (!hostfs::is_share(path) || hostfs::share_of(path).is_some_and(near))
            && resolved(path).is_some_and(|path| folders.iter().any(|f| path.starts_with(f)))
    };
    // `~` is the user's folder to who reads the text with it, and a name
    // to who doesn't.
    let user = crate::hostdirs::home_dir();
    let homes = |path: &str| match path.starts_with('~') {
        true => vec![home, None, user.as_deref()],
        false => vec![home],
    };
    let outside = |path: &str| {
        homes(path)
            .into_iter()
            .any(|home| !within(&mount::expand_host_path(path, base, home), &roots))
    };
    // Why `spec`, a drive as it would be mounted, isn't one to use.
    let spec_outside = |spec: &MountSpec, kept_apart: bool| {
        let opts = &spec.opts;
        let kept = opts.read_only || opts.overlay.is_some() || opts.kind == DriveKind::CdRom;
        let changes =
            |system: &Path| opts.in_place || !(kept || kept_apart || !written_directly(system));
        let elsewhere = format!("outside {}", mount::display_host_path(root));
        let refused = |path: &Path| Some((mount::display_host_path(path), elsewhere.clone()));
        for image in std::iter::once(&spec.path).chain(&opts.more_images) {
            if within(image, &systems) {
                if changes(image) {
                    let why = "a system of yours that it would change".to_string();
                    return Some((mount::display_host_path(image), why));
                }
                continue;
            }
            if !within(image, &roots) {
                return refused(image);
            }
            // An image can have its data in others: the disk that it is
            // over, the tracks that a sheet names.
            // A disc beside a package has its tracks beside it.
            let folder = image.parent().and_then(resolved);
            let is_track = |file: &Path| {
                (has_track_extension(file) || crate::cdrom::image::is_record_of(file, image))
                    && resolved(file).is_some_and(|file| file.parent() == folder.as_deref())
            };
            for file in crate::host_guard::files_of(image, opts.kind) {
                if !within(&file, &roots) && !within(&file, &systems) && !is_track(&file) {
                    let name = mount::display_host_path(image);
                    let file = mount::display_host_path(&file);
                    let what = format!("{name}, which uses {file}");
                    return Some((what, elsewhere.clone()));
                }
            }
        }
        let overlay = opts.overlay.as_ref();
        overlay
            .filter(|dir| !within(dir, &roots))
            .and_then(|dir| refused(dir))
    };
    // The parser reads the line, wildcards and the systems' names included:
    // what is checked is what would be mounted. A line it takes no drive
    // from now could give one later, when another file is there; one that
    // names no drive never does, and the parser says so.
    let drive_outside = |line: &str| {
        key_value(line).and_then(|(key, _)| mount::parse_drive_name(key))?;
        let homes = match line.contains('~') {
            true => vec![home, None, user.as_deref()],
            false => vec![home],
        };
        homes.into_iter().find_map(|home| {
            let config = super::parse(&format!("[drives]\n{line}\n"), base, home);
            if config.empty_c {
                return None;
            }
            let Some(spec) = config.drives.first() else {
                let value = line.split_once('=').map_or("", |(_, value)| value.trim());
                let why = config
                    .warnings
                    .first()
                    .map_or("", |w| w.trim_start_matches("line 2: "));
                return Some((value.to_string(), format!("which can't be mounted: {why}")));
            };
            spec_outside(spec, kept_apart).filter(|_| !allowed.contains(spec))
        })
    };
    // The setting's line as it would be used, which the parser reads.
    let setting_outside = |section: Section, key: &str, raw: &str| {
        let line = whole_path(section, raw, base).unwrap_or(raw.to_string());
        let homes = match line.contains('~') {
            true => vec![home, None, user.as_deref()],
            false => vec![home],
        };
        let leads_out = |home: &Option<&Path>| {
            let config = super::parse(&format!("[{}]\n{line}\n", section.name()), base, *home);
            setting_paths(&config)
                .iter()
                .any(|path| !within(path, &roots))
        };
        let (_, value) = key_value(raw.trim()).filter(|_| is_path(section, key))?;
        // Whether the folder is there now or not: the line is kept as it is,
        // and isn't looked at again.
        if frontend_dirs::named(value) {
            return (!from_frontend(section, key, value)).then(|| value.to_string());
        }
        homes.iter().any(leads_out).then(|| value.to_string())
    };
    // BOOT mounts the images it names.
    // It takes a file on a drive first, if that drive isn't left out.
    let mut drives = super::parse(text, base, home).drives;
    drives.retain(|spec| allowed.contains(spec) || spec_outside(spec, kept_apart).is_none());
    let boot_outside = |line: &str| {
        let specs = crate::boot_command::images_named([line], &drives);
        let spec = specs.first().filter(|spec| !allowed.contains(spec))?;
        let (path, why) = spec_outside(spec, false)?;
        Some(("the image of BOOT".to_string(), path, why))
    };
    let mut confined = Confined::default();
    for (section, raw) in lines(text) {
        let line = raw.trim();
        let boot = (section == Section::Autoexec).then(|| boot_outside(line));
        let refused = boot.unwrap_or_else(|| key_value(line).and_then(|(key, value)| {
            let key = key.to_ascii_lowercase();
            let key = super::current_name(section, &key);
            let (path, why) = match section {
                Section::Drives => drive_outside(line)?,
                Section::Game => {
                    let path = outside_path(key, value, &outside)?;
                    let why = match (section, key) {
                        (Section::Game, "launcher") => {
                            "another configuration, whose settings aren't looked at".to_string()
                        }
                        _ => format!("outside {}", mount::display_host_path(root)),
                    };
                    (path, why)
                }
                _ => {
                    let path = setting_outside(section, key, raw)?;
                    (path, format!("outside {}", mount::display_host_path(root)))
                }
            };
            Some((key.to_string(), path, why))
        }));
        let Some((key, path, why)) = refused else {
            match whole_path(section, raw, base) {
                Some(line) => confined.text.push_str(&line),
                None => confined.text.push_str(raw),
            }
            continue;
        };
        let what = match section {
            Section::Drives => {
                format!("drive {}", key.to_ascii_uppercase())
            }
            _ => key,
        };
        confined
            .notes
            .push(format!("{LEFT_OUT}{what} is {path}, {why}"));
        confined.text.push_str(OUTSIDE);
        confined.text.push_str(raw);
    }
    confined
}

/// The files with the data of a disc whose sheet or descriptor is another.
const TRACK_EXTENSIONS: &[&str] = &[
    "bin", "img", "iso", "mdf", "b5i", "b6i", "sub", "subcode", "bwa", "bwi", "wav", "ogg", "mp3",
    "flac", "opus", "aiff", "aif",
];

fn has_track_extension(file: &Path) -> bool {
    file.extension().is_some_and(|ext| {
        TRACK_EXTENSIONS.iter().any(|track| ext.eq_ignore_ascii_case(track))
    })
}

/// Whether what a drive writes goes into `path` itself without a folder for
/// its changes: a hard disk image has a file beside it (`diskdelta`).
fn written_directly(path: &Path) -> bool {
    use crate::diskimage::{ImageKind, detect};
    let _opening = crate::beside::Opening::as_around();
    let floppy = || matches!(detect(path, DriveKind::HardDisk), Ok(ImageKind::Floppy));
    hostfs::is_dir(path) || floppy()
}

/// Whether a line of `section` can mount something: a drive, or the image
/// that a BOOT in `[autoexec]` names.
fn mounts(section: Section) -> bool {
    matches!(section, Section::Drives | Section::Autoexec)
}

/// The drives that `confine` left out of a profile and that still are:
/// the lines of `[drives]` under `OUTSIDE`, without it, and those of BOOT
/// in `[autoexec]`.
pub fn drives_outside(text: &str) -> Vec<String> {
    lines(text)
        .filter(|(section, _)| mounts(*section))
        .filter_map(|(_, raw)| {
            raw.strip_prefix(OUTSIDE)
                .map(|line| line.trim().to_string())
        })
        .collect()
}

/// `text` with those of its lines that mount something and that `leave_out`
/// says so of under `OUTSIDE`.
pub(crate) fn without_mounts(text: &str, leave_out: &dyn Fn(&str) -> bool) -> String {
    lines(text)
        .map(|(section, raw)| match mounts(section) && leave_out(raw.trim()) {
            true => format!("{OUTSIDE}{raw}"),
            false => raw.to_string(),
        })
        .collect()
}

/// The drive that `line` of `[drives]` is for.
pub(crate) fn drive_of_line(line: &str) -> Option<u8> {
    key_value(line).and_then(|(key, _)| mount::parse_drive_name(key))
}

/// `text` with those of the lines under `OUTSIDE` that mount something and
/// are in `allowed` (as `drives_outside` gives them) in use again.
pub fn allow_drives(text: &str, allowed: &[&str]) -> String {
    lines(text)
        .map(|(section, raw)| match raw.strip_prefix(OUTSIDE) {
            Some(line) if mounts(section) && allowed.contains(&line.trim()) => line,
            _ => raw,
        })
        .collect()
}

/// What a game can't start without, if `line`, one of `drives_outside`, is
/// that: its C:, or the disk it boots.
pub fn needed_drive(line: &str) -> Option<&'static str> {
    if is_boot(line) {
        return Some("the disk it boots");
    }
    (drive_of_line(line) == Some(crate::disk::DRIVE_C)).then_some("its drive C:")
}

/// Whether `line` is a BOOT command.
pub(crate) fn is_boot(line: &str) -> bool {
    let command = line.trim_start().trim_start_matches('@');
    let verb = command.split_whitespace().next();
    verb.is_some_and(|verb| verb.eq_ignore_ascii_case("BOOT"))
}

/// `text` with the relative paths in it that `parse` leaves to the current
/// folder from the folder `base` instead.
pub(crate) fn with_whole_paths(text: &str, base: &Path) -> String {
    let line = |(section, raw)| match whole_path(section, raw, base) {
        Some(line) => line,
        None => String::from(raw),
    };
    lines(text).map(line).collect()
}

/// The line `raw`, if it sets a path that `parse` leaves to the current
/// folder, with a whole path from `base`.
fn whole_path(section: Section, raw: &str, base: &Path) -> Option<String> {
    let (key, value) = key_value(raw.trim())?;
    let lower = key.to_ascii_lowercase();
    let key = super::current_name(section, &lower);
    let from_current = matches!(
        (section, key),
        (
            Section::Emulator,
            "capture_dir" | "verite_rom" | "windows_dll_folder"
        ) | (Section::Printer, "docpath" | "fontpath")
    );
    let value = value.trim_matches('"');
    let whole = Path::new(value).is_absolute() || hostfs::has_scheme(Path::new(value));
    // `~name` is a name in the current folder; only these are the user's.
    let in_home = value == "~" || value.starts_with("~/") || value.starts_with("~\\");
    let in_home = in_home || frontend_dirs::split(value).is_some();
    if !from_current || value.is_empty() || in_home || whole {
        return None;
    }
    let path = mount::expand_host_path(value, base, None);
    let end = &raw[raw.trim_end_matches(['\r', '\n']).len()..];
    Some(format!("{key}={}{end}", path.display()))
}

/// The lines of `text` with their line ends, and the section each is in,
/// as `parse` has them. A byte order mark is one at the start of the text
/// only. `parse` skips one: were there another after it, what is left here
/// would start with that one, and `parse` would find a header under it that
/// the check didn't see. So all of them go.
pub(super) fn lines(text: &str) -> impl Iterator<Item = (Section, &str)> {
    let mut section = Section::None;
    let text = text.trim_start_matches('\u{feff}');
    text.split_inclusive('\n').map(move |raw| {
        let line = raw.trim();
        if let Some(name) = line.strip_prefix('[').and_then(|l| l.strip_suffix(']')) {
            section = Section::parse(name);
        }
        (section, raw)
    })
}

/// The values of `key` in `[game]`, as `parse` finds them, the empty ones
/// too.
pub(crate) fn game_values<'a>(text: &'a str, key: &str) -> Vec<&'a str> {
    let of_game = |(section, _): &(Section, &str)| *section == Section::Game;
    lines(text)
        .filter(of_game)
        .filter_map(|(_, raw)| key_value(raw.trim()))
        .filter(|(k, _)| k.eq_ignore_ascii_case(key))
        .map(|(_, value)| value)
        .collect()
}

/// `text` without the lines that set one of `keys` in `[game]`, as `parse`
/// finds them.
pub(crate) fn without_game_keys(text: &str, keys: &[&str]) -> String {
    let named = |(section, raw): &(Section, &str)| {
        let key = key_value(raw.trim()).map(|(key, _)| key);
        *section == Section::Game
            && key.is_some_and(|key| keys.iter().any(|k| k.eq_ignore_ascii_case(key)))
    };
    lines(text)
        .filter(|line| !named(line))
        .map(|(_, raw)| raw)
        .collect()
}

/// The key and value of `line`, which is no comment.
pub(super) fn key_value(line: &str) -> Option<(&str, &str)> {
    if line.starts_with(['#', ';', '[']) {
        return None;
    }
    let (key, value) = line.split_once('=')?;
    Some((key.trim(), value.trim()))
}

/// The host path of `[game]`'s `key`, if `outside` refuses it.
fn outside_path(key: &str, value: &str, outside: &dyn Fn(&str) -> bool) -> Option<String> {
    // Another configuration file, which could name any path itself.
    if key == "launcher" {
        return (!value.is_empty()).then(|| value.to_string());
    }
    if !super::portable::is_host_path(Section::Game, key, value) {
        return None;
    }
    let path = match key {
        "manual" => value.split_once('|').map_or(value, |(path, _)| path),
        _ => value,
    };
    let path = path.trim().trim_matches('"');
    let refused = match frontend_dirs::named(path) {
        true => !from_frontend(Section::Game, key, path),
        false => !path.is_empty() && outside(path),
    };
    refused.then(|| path.to_string())
}

/// Whether `path`, of the setting `key`, is one that a game's configuration
/// may have though it is outside the game's folder: a SoundFont, a synth's
/// ROMs or a manual in a folder of the frontend's (`frontend_dirs`), written
/// with that folder's name. Those are only read. `mt32lib` isn't among them,
/// as a library runs.
fn from_frontend(section: Section, key: &str, path: &str) -> bool {
    let read = matches!(
        (section, key),
        (
            Section::Sound,
            "awe32rom" | "soundfont" | "mt32roms" | "sc55roms"
        ) | (Section::Game, "manual")
    );
    read && frontend_dirs::holds(path)
}

/// Whether the setting `key`, outside `[drives]` and `[game]`, names a file
/// or folder of the host.
fn is_path(section: Section, key: &str) -> bool {
    let own = matches!(
        (section, key),
        (Section::Vr, "scene") | (Section::Emulator, "run_lock")
    );
    own || super::portable::is_host_path(section, key, "")
}

/// What the settings of `is_path` are in `config`.
fn setting_paths(config: &super::Config) -> Vec<PathBuf> {
    let fonts = match &config.win32_fonts {
        Some(super::Win32Fonts::Folder(dir)) => Some(dir),
        _ => None,
    };
    let lock = match &config.run_lock {
        Some(super::RunLockSetting::Dir(dir)) => Some(dir),
        _ => None,
    };
    let (sound, printer) = (&config.sound, &config.printer);
    let paths = [
        config.capture_dir.as_ref(),
        config.verite_rom.as_ref(),
        config.win32_dlls.as_ref(),
        fonts,
        lock,
        Some(&printer.docpath),
        printer.fontpath.as_ref(),
        sound.awe32rom.as_ref(),
        sound.soundfont.as_ref(),
        sound.mt32roms.as_ref(),
        sound.mt32lib.as_ref(),
        sound.sc55roms.as_ref(),
        config.vr.scene.as_ref(),
    ];
    let named = |path: &&PathBuf| !path.as_os_str().is_empty();
    paths.into_iter().flatten().filter(named).cloned().collect()
}

/// Whether `path` is `root` or in it, by the names the host itself gives
/// them: other spellings, short names and links make no difference.
pub fn is_inside(root: &Path, path: &Path) -> bool {
    match (resolved(root), resolved(path)) {
        (Some(root), Some(path)) => path.starts_with(root),
        _ => false,
    }
}

/// The host's own name of `path`: the part of it that exists as the host
/// resolves it, and the rest as it is. None where that rest goes up
/// again, a link leads nowhere, or it depends on a drive's current folder.
pub(crate) fn resolved(path: &Path) -> Option<PathBuf> {
    if hostfs::has_scheme(path) {
        // The front end's paths have no links to follow.
        let up = |part: Component| part == Component::ParentDir;
        return (!path.components().any(up)).then(|| path.to_path_buf());
    }
    // `D:name` is from D:'s current folder, which is another one later.
    let has_prefix = matches!(path.components().next(), Some(Component::Prefix(_)));
    if has_prefix && !path.is_absolute() {
        return None;
    }
    let path = std::path::absolute(path).ok()?;
    let mut rest = Vec::new();
    let mut there = path.as_path();
    loop {
        if let Ok(mut found) = std::fs::canonicalize(there) {
            found.extend(rest.iter().rev());
            return Some(found);
        }
        // A link to nowhere: writing to it would make what it names.
        if std::fs::symlink_metadata(there).is_ok_and(|m| m.file_type().is_symlink()) {
            return None;
        }
        // A `..` here comes after a name that isn't there.
        let Some(parent) = there.parent() else {
            // Some RAM disks of Windows don't tell the names of what is on
            // them: they are as they were written.
            return cfg!(windows).then_some(path);
        };
        rest.push(there.file_name()?.to_os_string());
        there = parent;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    fn scratch(name: &str) -> PathBuf {
        let dir = crate::test_dir::path("confine").join(name);
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(dir.join("game/CD")).unwrap();
        fs::create_dir_all(dir.join("other")).unwrap();
        fs::write(dir.join("game/CD/disc.iso"), b"").unwrap();
        dir
    }

    /// A disc beside a package keeps its drive with all the files that it
    /// reads beside it: its tracks, and the files of its first pregap.
    #[test]
    fn a_disc_beside_a_package_has_its_files_beside_it() {
        let dir = scratch("beside");
        let (game, cue) = (dir.join("game"), dir.join("Game.cue"));
        let sheet = "FILE \"Game.bin\" BINARY\n  TRACK 01 MODE1/2352\n    INDEX 01 00:00:00\n";
        fs::write(&cue, sheet).unwrap();
        let sector = crate::cdrom::mode1_sector(0, 1);
        fs::write(dir.join("Game.bin"), sector).unwrap();
        let before = crate::cdrom::mode1_sector(1u32.wrapping_neg(), 1);
        fs::write(dir.join("Game (Track 0).bin"), before).unwrap();
        let record = crate::cdrom::pregap_record::json(1, &[(-150, -1, "data")]);
        fs::write(dir.join("Game.pregap.json"), record).unwrap();
        let files = crate::host_guard::files_of(&cue, DriveKind::CdRom);
        assert!(files.iter().any(|f| f.ends_with("Game.pregap.json")), "{files:?}");
        let text = "[drives]\nD=../Game.cue cdrom\n";
        let confined = confine(text, &game, &game, std::slice::from_ref(&cue), None);
        assert!(confined.notes.is_empty(), "{:?}", confined.notes);
    }

    /// A game's own configuration can't have the machine shown the rest of
    /// the host: every way to write a path out of the folder is refused,
    /// and those in it, there or not, stay.
    #[test]
    fn paths_outside_the_folder_are_left_out() {
        let dir = scratch("outside");
        let game = dir.join("game");
        let other = dir.join("other").display().to_string();
        let text = |lines: &[&str]| format!("[drives]\n{}\n", lines.join("\n"));
        let refused = [
            "E=../other".to_string(),
            "E=CD/../../other".to_string(),
            "E=not-there/../../other".to_string(),
            format!("E=\"{other}\""),
            "E=~/other".to_string(),
            "D=CD/disc.iso ../other/b.iso -t iso".to_string(),
            "C=. -overlay ../other".to_string(),
            "E=../other/*.iso".to_string(),
        ];
        for line in &refused {
            let given = text(&[line, "F=CD"]);
            let confined = confine(&given, &game, &game, &[], Some(&dir));
            assert_eq!(confined.notes.len(), 1, "{line}");
            assert!(confined.notes[0].starts_with(LEFT_OUT), "{line}");
            assert_eq!(
                confined.text,
                text(&[&format!("{OUTSIDE}{line}"), "F=CD"]),
                "{line}"
            );
            assert_eq!(drives_outside(&confined.text), [line.as_str()]);
            // A comment now, for the parser.
            let parsed = crate::config::parse(&confined.text, &game, None);
            assert!(parsed.warnings.is_empty(), "{:?}", parsed.warnings);
            assert_eq!(parsed.drives.len(), 1, "{line}");
        }
        let kept = text(&[
            "C=.",
            "D=CD/disc.iso -t iso -label \"A B\"",
            "E=CD/not/there",
            "F=CD/../CD",
            "G=. -overlay changes",
        ]);
        let confined = confine(&kept, &game, &game, &[], None);
        assert_eq!(
            confined,
            Confined {
                text: kept,
                notes: Vec::new()
            }
        );
        // Of a profile, whose folder isn't the game's: a type and a label
        // are no paths, and a folder can be called as a type is.
        let games = dir.join("games");
        let notes = |line: &str| {
            confine(&text(&[line]), &games, &game, &[], None)
                .notes
                .len()
        };
        let kept = "D=../game/CD/disc.iso iso -label other -t cdrom -ide 2m";
        assert_eq!((notes(kept), notes("D=iso -t cdrom")), (0, 1));
    }

    /// A game's own configuration may name a SoundFont, ROMs and a manual in
    /// a folder of the frontend's, by that folder's name, and nothing else
    /// there, nor anything above it.
    #[test]
    fn a_frontend_s_folder_is_for_files_that_are_read() {
        let dir = scratch("frontend");
        let game = dir.join("game");
        let system = dir.join("system");
        fs::create_dir_all(&system).unwrap();
        let confined = |section: &str, line: &str| {
            let text = format!("[{section}]\n{line}\n");
            confine(&text, &game, &game, &[], None)
        };
        let kept = [
            ("sound", "soundfont=${RETROARCH_TEST_CONFINE}/sf/General.sf2"),
            ("sound", "awe32rom=${RETROARCH_TEST_CONFINE}/awe32.raw"),
            ("sound", "mt32roms=${RETROARCH_TEST_CONFINE}"),
            ("sound", "sc55roms=${RETROARCH_TEST_CONFINE}/sc55"),
            ("game", "manual=${RETROARCH_TEST_CONFINE}/Manuals/game.pdf|Rules"),
        ];
        let whole = format!("soundfont={}", system.join("a.sf2").display());
        let refused = [
            ("sound", "soundfont=${RETROARCH_TEST_CONFINE}/../other/a.sf2"),
            ("sound", "soundfont=${RETROARCH_TEST_CONFINE}/x/../../other/a.sf2"),
            ("sound", "mt32lib=${RETROARCH_TEST_CONFINE}/libmt32emu.so"),
            ("sound", &whole),
            ("game", "manual=${RETROARCH_TEST_CONFINE}/../other/game.pdf"),
            ("game", "launcher=${RETROARCH_TEST_CONFINE}/other.conf"),
            ("drives", "E=${RETROARCH_TEST_CONFINE}"),
            ("emulator", "capture_dir=${RETROARCH_TEST_CONFINE}"),
            ("emulator", "windows_fonts=${RETROARCH_TEST_CONFINE}"),
            ("printer", "docpath=${RETROARCH_TEST_CONFINE}"),
        ];
        // Before RetroArch has the folder, and after: a profile is looked at
        // once, and can be used with a folder that is set later.
        for there in [None, Some(system)] {
            frontend_dirs::set("RETROARCH_TEST_CONFINE", there);
            for (section, line) in kept {
                let confined = confined(section, line);
                assert!(confined.notes.is_empty(), "{:?}", confined.notes);
                // The name stays, for the same file on another computer.
                assert_eq!(confined.text, format!("[{section}]\n{line}\n"));
            }
            for (section, line) in refused {
                assert_eq!(confined(section, line).notes.len(), 1, "{line}");
            }
        }
    }

    /// The settings that name host files and folders are held to the
    /// folder as the drives are, under their old names too; other
    /// settings, and commands that look like them, aren't.
    #[test]
    fn path_settings_outside_the_folder_are_left_out() {
        let dir = scratch("settings");
        let game = dir.join("game");
        let refused = [
            ("printer", "docpath"),
            ("printer", "fontpath"),
            ("emulator", "capture_dir"),
            ("emulator", "windows_dll_folder"),
            ("emulator", "win32_dlls"),
            ("emulator", "run_lock"),
            ("sound", "soundfont"),
            ("sound", "mt32roms"),
            ("sound", "sc55roms"),
            ("sound", "awe32rom"),
            ("sound", "mt32lib"),
            ("emulator", "verite_rom"),
            ("emulator", "windows_fonts"),
            ("vr", "scene"),
            ("game", "manual"),
            ("game", "achievements"),
        ];
        for (section, key) in refused {
            let given = format!("[{section}]\n{key}=../other/x\n");
            let confined = confine(&given, &game, &game, &[], None);
            assert_eq!(
                confined.text,
                format!("[{section}]\n#outside {key}=../other/x\n")
            );
            let kept = format!("[{section}]\n{key}=CD/x\n");
            let confined = confine(&kept, &game, &game, &[], None);
            assert!(confined.notes.is_empty(), "{:?}", confined.notes);
            // From the folder, wherever rust-dos was started.
            let from_current = [
                "docpath",
                "fontpath",
                "capture_dir",
                "windows_dll_folder",
                "win32_dlls",
                "verite_rom",
            ];
            if from_current.contains(&key) {
                let whole = game.join("CD").join("x").display().to_string();
                assert!(
                    confined.text.ends_with(&format!("={whole}\n")),
                    "{}",
                    confined.text
                );
            } else {
                assert_eq!(confined.text, kept);
            }
        }
        // Nothing looks at what another configuration names, so one in the
        // folder is left out as well.
        let launcher = confine("[game]\nlauncher=CD/x.conf\n", &game, &game, &[], None);
        assert_eq!(launcher.text, "[game]\n#outside launcher=CD/x.conf\n");
        assert_eq!(launcher.notes.len(), 1);
        // A name that starts with `~` is in the game's folder as well.
        let kept = confine("[printer]\ndocpath=~x\n", &game, &game, &[], None);
        let whole = game.join("~x").display().to_string();
        assert_eq!(kept.text, format!("[printer]\ndocpath={whole}\n"));
        let fonts = "[emulator]\nwindows_fonts=Auto\n";
        assert_eq!(confine(fonts, &dir, &game, &[], None).text, fonts);
        let kept = "[emulator]\ncycles=../3\n[autoexec]\nC=../other\ndocpath=../other\n";
        assert_eq!(confine(kept, &game, &game, &[], None).text, kept);
    }

    /// The check and the parser read the same text the same way: whatever
    /// the check leaves in use, the parser takes nothing outside from.
    #[test]
    fn the_parser_takes_nothing_outside_from_what_is_left() {
        let dir = scratch("same");
        let game = dir.join("game");
        let other = dir.join("other").display().to_string();
        let lines = [
            "E=\"../other\"".to_string(),
            "E=\"..\"/other".to_string(),
            "E=CD/disc.iso \"../other/a b.iso\" ../other/c.iso cdrom".to_string(),
            "E=-t cdrom ../other".to_string(),
            "E=-label -ro ../other".to_string(),
            "E=-label ../other CD".to_string(),
            "E=-ide ../other CD".to_string(),
            "E=-t ../other CD".to_string(),
            "E=CD -overlay \"../other\"".to_string(),
            "E=-pr ../other".to_string(),
            "e:=./CD/./../../other".to_string(),
            "2=../other/disk.img".to_string(),
            "E=~\\..\\..\\other".to_string(),
            "E=~/other".to_string(),
            format!("E={other}/"),
            "E=$HOME".to_string(),
            "E=C:".to_string(),
            "E=C:other".to_string(),
            "E=%USERPROFILE%".to_string(),
            // A mark in the text hides no header from the check.
            "\u{feff}[autoexec]\nE=../other".to_string(),
            "[drives\nE=../other".to_string(),
            "[Drives ]\r\nE=../other\r".to_string(),
            "#outside E=../other\rF=../other".to_string(),
        ];
        for line in &lines {
            let text = format!("[drives]\n{line}\n");
            for (base, home) in [(&game, None), (&game, Some(&*dir)), (&dir, None)] {
                let left = confine(&text, base, &game, &[], home).text;
                for reads in [None, Some(&*dir)] {
                    for spec in crate::config::parse(&left, base, reads).drives {
                        let paths = std::iter::once(&spec.path).chain(&spec.opts.more_images);
                        for path in paths.chain(&spec.opts.overlay) {
                            assert!(is_inside(&game, path), "{line:?}: {}", path.display());
                        }
                    }
                }
            }
        }
    }

    /// `parse` skips one byte order mark at the start. However many there
    /// are, the header after them is one to the check too.
    #[test]
    fn marks_at_the_start_hide_no_header() {
        let dir = scratch("marks");
        let game = dir.join("game");
        for marks in 1..4 {
            let text = format!("{}[drives]\nE=../other\n", "\u{feff}".repeat(marks));
            let confined = confine(&text, &game, &game, &[], None);
            assert_eq!(confined.notes.len(), 1, "{marks}");
            let left = crate::config::parse(&confined.text, &game, None).drives;
            assert!(left.is_empty(), "{marks}: {left:?}");
        }
    }

    /// The user's own systems can be drives, by name or by path. The rest
    /// of the folder they are in can't, and nothing writes their images.
    #[test]
    fn a_system_can_be_a_drive_and_its_folder_not() {
        let dir = scratch("systems");
        let (game, os) = (dir.join("game"), dir.join("os"));
        fs::create_dir_all(os.join("confine-files")).unwrap();
        fs::write(os.join("confine-own.img"), b"").unwrap();
        fs::write(os.join("notes.txt"), b"").unwrap();
        crate::os_images::add_search_dir(os);
        let left_out = |line: &str| {
            let text = format!("[drives]\n{line}\n");
            confine(&text, &game, &game, &[], None).notes.len()
        };
        for line in ["C=CONFINE-OWN", "C=../os/confine-own.img"] {
            assert_eq!(left_out(line), 0, "{line}");
        }
        for line in [
            "E=../os",
            "E=../os/notes.txt",
            "E=CD -overlay ../os",
            "C=confine-own -inplace",
            "C=../os/confine-own.img -inplace",
        ] {
            assert_eq!(left_out(line), 1, "{line}");
        }
        // One of files is written itself unless the saves have the changes.
        assert_eq!(left_out("C=confine-files"), 1);
        assert_eq!(left_out("C=confine-files -ro"), 0);
        assert_eq!(left_out("C=confine-files -overlay CD"), 0);
        let kept = "[game]\noverlay=true\n[drives]\nC=confine-files\n";
        let of_a_game = confine_but(kept, &game, &game, &[], &[], None);
        assert!(of_a_game.notes.is_empty());
        // Which only games have, and not the file rust-dos starts with.
        assert_eq!(confine(kept, &game, &game, &[], None).notes.len(), 1);
        // For a drive only: a setting's path stays in the folder.
        let font = "[sound]\nsoundfont=../os/confine-own.img\n";
        assert_eq!(confine(font, &game, &game, &[], None).notes.len(), 1);
    }

    /// An empty C: names nothing outside the folder.
    #[test]
    fn an_empty_c_stays() {
        let game = scratch("empty-c");
        let confined = confine("[drives]\nC=\n", &game, &game, &[], None);
        assert_eq!((confined.notes, confined.text.as_str()), (vec![], "[drives]\nC=\n"));
    }

    /// A drive that was allowed is the one with its options: the same
    /// folder to write to is another.
    #[test]
    fn an_allowed_drive_is_that_drive_only() {
        let dir = scratch("allowed");
        let game = dir.join("game");
        let given = "[drives]\nE=../other -ro\nF=../other -ro\n";
        let allowed = crate::config::parse(given, &game, None).drives;
        let notes = |text: &str| {
            let confined = confine_but(text, &game, &game, &[], &allowed[..1], None);
            confined.notes.len()
        };
        assert_eq!(notes("[drives]\nE=\"../other\" -ro\n"), 0);
        assert_eq!(notes("[drives]\nE=../other\n"), 1);
        assert_eq!(notes(given), 1);
    }

    /// A whole drive of the host is one folder however it is written, and
    /// all that is on it is inside.
    #[test]
    fn a_whole_drive_is_a_folder() {
        let dir = scratch("root");
        let root = dir.ancestors().last().unwrap().to_path_buf();
        let mut spellings = vec![root.clone(), std::fs::canonicalize(&root).unwrap()];
        if cfg!(windows) {
            let bare = root.display().to_string();
            let bare = bare
                .trim_start_matches(r"\\?\")
                .trim_end_matches('\\')
                .to_string();
            spellings.push(format!("{bare}\\").into());
            spellings.push(format!("{}/", bare.to_lowercase()).into());
            spellings.push(format!(r"\\?\{bare}\").into());
        }
        for a in &spellings {
            for b in &spellings {
                assert!(is_inside(a, b), "{a:?} {b:?}");
            }
            assert!(is_inside(a, &dir.join("game")), "{a:?}");
            assert!(is_inside(a, &a.join("not there/yet")), "{a:?}");
            assert!(!is_inside(&dir, a), "{a:?}");
        }
    }

    /// A path to another computer is outside without a look at it, which
    /// would sign in there: each would take seconds to fail here.
    #[cfg(windows)]
    #[test]
    fn shares_are_outside_unseen() {
        let dir = scratch("shares");
        let game = dir.join("game");
        let paths = [
            r"\\rust-dos.invalid\share\x",
            "//rust-dos.invalid/share/x",
            r"\/rust-dos.invalid/share\x",
            r"\\?\UNC\rust-dos.invalid\share\x",
            "//?/UNC/rust-dos.invalid/share/x",
            r"\\.\UNC\rust-dos.invalid\share\x",
            r"\\?\GLOBALROOT\Device\Mup\rust-dos.invalid\share\x",
            r"\\rust-dos.invalid@SSL\DavWWWRoot\x",
            r"\\rust-dos.invalid@8080\DavWWWRoot\x",
        ];
        for path in paths {
            assert!(hostfs::is_share(Path::new(path)), "{path}");
            for line in [
                format!("E={path}"),
                format!("E=\"{path}\""),
                format!("E=. -overlay {path}"),
            ] {
                let confined = confine(&format!("[drives]\n{line}\n"), &game, &game, &[], None);
                assert_eq!(confined.notes.len(), 1, "{line}");
            }
        }
        for path in [r"C:\x", r"\\?\C:\x", "x", r"..\x", r"\x"] {
            assert!(!hostfs::is_share(Path::new(path)), "{path}");
        }
    }

    /// A link in the game's folder leads to where it leads.
    #[cfg(unix)]
    #[test]
    fn a_link_out_of_the_folder_is_outside() {
        let dir = scratch("link");
        let game = dir.join("game");
        std::os::unix::fs::symlink(dir.join("other"), game.join("LINK")).unwrap();
        assert_eq!(
            confine("[drives]\nE=LINK\n", &game, &game, &[], None)
                .notes
                .len(),
            1
        );
        // And a folder that is itself reached by a link is the folder.
        std::os::unix::fs::symlink(&game, dir.join("same")).unwrap();
        assert!(is_inside(&dir.join("same"), &game.join("CD")));
    }
}
