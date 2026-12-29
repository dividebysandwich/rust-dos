//! Portable paths are a property of the file being written. The same
//! drive can be named from a launcher, a profile and an install record.

use super::Section;
use crate::mount;
use crate::printer::PrinterOutput;
use std::path::{Path, PathBuf};

fn plain(path: &Path) -> PathBuf {
    let path = std::path::absolute(path).unwrap_or_else(|_| path.to_owned());
    let path = crate::hostfs::without_verbatim(&path);
    if path
        .components()
        .any(|c| c == std::path::Component::ParentDir)
    {
        return crate::hostfs::canonicalize_plain(&path).unwrap_or_else(|_| {
            let mut clean = PathBuf::new();
            for part in path.components() {
                if part == std::path::Component::ParentDir {
                    clean.pop();
                } else {
                    clean.push(part);
                }
            }
            clean
        });
    }
    path
}

fn relative(base: &Path, path: &Path) -> PathBuf {
    let path = plain(path);
    match crate::make_config::relative(&plain(base), &path) {
        Some(s) if s.is_empty() => PathBuf::from("."),
        Some(s) if s == "~" || s.starts_with("~/") || s.starts_with('-') => {
            PathBuf::from(".").join(s)
        }
        Some(s) => PathBuf::from(s),
        None => {
            eprintln!(
                "External path {} cannot move with this installation",
                path.display()
            );
            path
        }
    }
}

/// Use the same identity for a mounted drive and a remembered one.
pub fn install_key(path: &Path) -> PathBuf {
    match crate::hostdirs::portable() {
        Some(layout) => relative(&layout.root, path),
        None => path.to_owned(),
    }
}

/// Configuration text as a file gets it: the settings under their current
/// names (`with_current_names`), and in a portable install, host paths
/// relative to `dir`. Only host paths get rebased. In particular, launch
/// commands, game names and DOS paths are opaque even when they look like
/// host paths.
pub fn output_text(dir: &Path, text: String) -> String {
    // A setting under an old name is written under its current one.
    let text = super::text_with_current_names(&text).unwrap_or(text);
    if crate::hostdirs::portable().is_none() {
        return text;
    }
    rewrite(dir, &text, crate::hostdirs::home_dir().as_deref())
}

fn rewrite(dir: &Path, text: &str, home: Option<&Path>) -> String {
    let mut section = Section::None;
    let mut result = String::new();
    for raw in text.split_inclusive('\n') {
        let line = raw.trim_start_matches('\u{feff}').trim();
        if let Some(name) = line.strip_prefix('[').and_then(|l| l.strip_suffix(']')) {
            section = Section::parse(name);
        }
        let changed = line.split_once('=').and_then(|(key, value)| {
            // A line under a setting's old name (`OLD_NAMES`) holds the
            // same host path as one under its current name.
            let key = key.trim().to_ascii_lowercase();
            let key = super::current_name(section, &key);
            rewrite_value(section, key, value.trim(), dir, home)
        });
        if let Some(new) = changed {
            result.push_str(&raw[..=raw.find('=').unwrap()]);
            result.push_str(&new);
            result.push_str(&raw[raw.trim_end_matches(['\r', '\n']).len()..]);
        } else {
            result.push_str(raw);
        }
    }
    result
}

/// Whether `value`, of the setting `key` outside `[drives]`, is a path on
/// the host.
pub(super) fn is_host_path(section: Section, key: &str, value: &str) -> bool {
    match (section, key) {
        (Section::Game, "manual" | "launcher") => true,
        (Section::Printer, "docpath" | "fontpath") => true,
        (Section::Game, "achievements") => !crate::achievements::hash::is_hash(value),
        (
            Section::Emulator,
            "capture_dir" | "verite_rom" | "windows_dll_folder" | "windows_fonts",
        ) => true,
        (Section::Sound, "awe32rom" | "soundfont" | "mt32roms" | "mt32lib" | "sc55roms") => true,
        _ => false,
    }
}

/// Whether a program or a batch file may set `key` to `value` while the
/// machine runs (CONFIG -SET): not the host's files and folders, nor that
/// what it prints goes to the host's printer, nor that the network card is
/// on, through which it reaches the host's network, nor whether games are
/// looked up in the almanac. Nor sections that CONFIG -SET never sets
/// (`import::dosbox::config_set`): only a save state from elsewhere has a
/// line for the modem or the LAN. The three are read as the lines of a file
/// (`with_entries`): in any case, with blanks around them and under old
/// names, which this does as well.
pub fn guest_may_set(section: &str, key: &str, value: &str) -> bool {
    // One entry is one line, whose key ends at the first `=`.
    let is_line = |text: &str| !text.contains(char::is_control);
    if ![section, key, value].into_iter().all(is_line) || key.contains('=') {
        return false;
    }
    let section = Section::parse(section);
    let key = key.trim().to_ascii_lowercase();
    let key = super::current_name(section, &key);
    let value = value.trim();
    let sets = match section {
        Section::Emulator | Section::Sound | Section::Joystick | Section::Printer => true,
        Section::Network => matches!(key, "ipx" | "ne2000" | "nicbase" | "nicirq" | "macaddr"),
        _ => false,
    };
    let printer = section == Section::Printer
        && key == "output"
        && PrinterOutput::parse(value.trim_matches('"')) == Some(PrinterOutput::Printer);
    let players = section == Section::Emulator
        && matches!(key, "run_lock" | "almanac_auto_lookup" | "almanac_auto");
    let path = players || is_host_path(section, key, value);
    let own = super::own::HOST_CODE_KEYS.contains(&(section.name(), key));
    let card = section == Section::Network
        && key == "ne2000"
        && super::parse_bool(value) != Some(false);
    sets && !printer && !path && !own && !card
}

fn rewrite_value(
    section: Section,
    key: &str,
    value: &str,
    dir: &Path,
    home: Option<&Path>,
) -> Option<String> {
    let rebase = |path: &str| {
        if !Path::new(path).is_absolute() && !path.starts_with("~/") {
            return None;
        }
        let resolved = mount::expand_host_path(path, dir, home);
        Some(relative(dir, &resolved).display().to_string())
    };
    match (section, key) {
        (Section::Game, "parents") => {
            let of_path = |path: &str| rebase(path).unwrap_or_else(|| path.to_string());
            return Some(value.split('|').map(of_path).collect::<Vec<_>>().join("|"));
        }
        (Section::Drives, _) => {
            mount::parse_drive_name(key)?;
            return mount::map_paths(value, rebase);
        }
        _ if is_host_path(section, key, value) => {}
        _ => return None,
    }
    let (path, title) = if key == "manual" {
        value.split_at(value.find('|').unwrap_or(value.len()))
    } else {
        (value, "")
    };
    let path = path.trim().trim_matches('"');
    Some(format!("{}{title}", rebase(path)?))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::{Settings, with_entries};

    /// CONFIG -SET of a batch file can't open the host to the machine.
    #[test]
    fn what_a_guest_may_not_set() {
        for (section, key, value) in [
            ("network", "ne2000", "true"),
            ("printer", "output", "printer"),
            ("printer", "open_with", "x"),
            ("sound", "soundfont", "x.sf2"),
            ("emulator", "guest_mounts", "anywhere"),
            ("drives", "D", "."),
            ("Drives ", "D", "."),
            ("", "ne2000", "true"),
            ("unknown", "ne2000", "true"),
        ] {
            assert!(!guest_may_set(section, key, value), "{section} {key}");
        }
        // Each of these a file's parser takes, too.
        for (section, key, value) in [
            ("emulator", "win32_dlls", "/dlls"),
            ("emulator", "win32_fonts", "/fonts"),
            ("Emulator", " Win32_DLLs ", "/dlls"),
            ("emulator", "win32_dlls=/dlls", "x"),
            ("Network", "NE2000", "true"),
            (" network\t", " ne2000 ", " ON "),
            ("network", "ne2000", "1"),
            ("printer", "output", "Printer"),
            ("PRINTER", "Output", " \"printer\" "),
            ("vr", "Scene", "scene.glb"),
            ("serial", "serial1", "modem"),
            ("serial", "modemlisten", "5000"),
            ("network", "lanhost", "on"),
            ("network", "lan", "discover"),
            ("emulator", "almanac_auto_lookup", "apply"),
            ("emulator", "almanac", "apply"),
            ("Emulator", " Almanac_Auto ", "true"),
            ("emulator", "cycles", "3000\n[network]\nne2000=true"),
            ("emulator", "cycles", "3000\r\n[network]\r\nne2000=true"),
            ("emulator", "cycles=3000\n[network]\nne2000", "true"),
            ("emulator]\n[network", "ne2000", "true"),
            ("network]\nne2000=true\n[emulator", "cycles", "3000"),
        ] {
            let before = Settings::default();
            let entry = [section, key, value].map(str::to_string).into();
            let (after, _) = with_entries(&before, &[entry], Path::new("/"), None);
            assert_ne!(before, after, "{section} {key} {value}");
            assert!(!guest_may_set(section, key, value), "{section} {key} {value}");
        }
        for (section, key, value) in [
            ("network", "ne2000", "false"),
            ("network", "nicirq", "10"),
            ("emulator", "cycles", "3000"),
            ("printer", "output", "none"),
            ("Network", "NE2000", "off"),
            ("joystick", "joysticktype", "none"),
            ("sound", "opl", "opl2"),
            ("emulator", "win32_version", "95"),
        ] {
            assert!(guest_may_set(section, key, value), "{section} {key}");
        }
    }

    #[test]
    fn keep_drive_options_and_patterns() {
        let base = std::env::current_dir().unwrap().join("example");
        let input = format!(
            "[drives]\nC=\"{0}/-games\"\nD=\"{0}/discs/*.iso\" -fs none -label DATA\n",
            base.display()
        );
        let saved = rewrite(&base.join("other/.."), &input, None);
        assert!(
            saved.contains("D=discs/*.iso -fs none -label DATA"),
            "{saved}"
        );
        let config = crate::config::parse(&saved, &base, None);
        assert_eq!(config.drive(2).unwrap().path, base.join("-games"));
    }

    #[test]
    fn portable_library_moves_with_the_collection() {
        let parent = std::env::current_dir().unwrap();
        let old = parent.join("old");
        let library = old.join("tools/player/games");
        let text = format!(
            "[game]\nmanual={0}/docs/a.pdf|Guide\n[drives]\n\
             C=\"{0}/Game Files\" -overlay \"{0}/save\"\n\
             D=\"{0}/a.iso\" \"{0}/b.iso\" cdrom\n[autoexec]\nC:\\GAME.EXE\n",
            old.display()
        );
        let saved = rewrite(&library, &text, None);
        assert!(!saved.contains(&old.display().to_string()), "{saved}");
        assert!(saved.contains("manual=../../../docs/a.pdf|Guide"));
        assert!(saved.ends_with("C:\\GAME.EXE\n"));
        let new = parent.join("new location");
        let dir = new.join("tools/player/games");
        let config = crate::config::parse(&saved, &dir, None);
        let c = config.drive(2).unwrap();
        assert_eq!(c.path, new.join("Game Files"));
        assert_eq!(c.opts.overlay, Some(new.join("save")));
        assert_eq!(
            config.drive(3).unwrap().opts.more_images,
            [new.join("b.iso")]
        );
        assert_eq!(rewrite(&dir, &saved, None), saved);
    }

    /// A host folder under a setting's old name (`config::OLD_NAMES`),
    /// as a file from before the rename still has it, moves with the
    /// collection as under the current name, and its line keeps its key.
    #[test]
    fn a_folder_under_an_old_name_moves_too() {
        let parent = std::env::current_dir().unwrap();
        let library = parent.join("library");
        let folder = parent.join("dlls");
        for key in ["windows_dll_folder", "win32_dlls", "Win32_Fonts"] {
            let text = format!("[emulator]\n{key}={}\n", folder.display());
            let saved = rewrite(&library, &text, None);
            assert_eq!(saved, format!("[emulator]\n{key}=../dlls\n"), "{key}");
        }
    }
}
