//! What only the user's own configuration file can set.
//!
//! The settings in use can come from another file: one in the current
//! folder, which can be a game's, a game's profile or a package. What the
//! machine may reach on this computer (`net::outgoing`), and the programs
//! of the host that rust-dos starts for it (`HOST_CODE_KEYS`), are up to
//! the user, so they are read from the user's own file, whichever file the
//! other settings came from.

use super::Section;
use super::confine::{LEFT_OUT, key_value, lines};
use crate::hostfs;
use crate::mount;
use crate::serial::phonebook::Entry;
use std::path::{Path, PathBuf};
use std::sync::RwLock;

/// The settings that run code of the host's choice: `print_command` and
/// `open_with` go to the host's shell, and `mt32lib` is loaded as a
/// library. `guest_mounts` lets batch files and programs mount any folder
/// of the host (host_guard.rs).
pub const HOST_CODE_KEYS: [(&str, &str); 4] = [
    ("printer", "print_command"),
    ("printer", "open_with"),
    ("sound", "mt32lib"),
    ("emulator", "guest_mounts"),
];

/// What the user's own file, `file`, says.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct HostCode {
    pub file: Option<PathBuf>,
    /// The values of `HOST_CODE_KEYS`. The printer and the MT-32 take them
    /// from here, never from `Settings`, which a game's configuration is
    /// laid over.
    pub print_command: Option<String>,
    pub open_with: Option<String>,
    pub mt32lib: Option<PathBuf>,
    pub guest_mounts_anywhere: bool,
    /// `hostaccess` of `[network]`.
    pub host_access: bool,
    /// The numbers of `[phonebook]`, which may call this computer.
    pub phonebook: Vec<Entry>,
}

static HOST_CODE: RwLock<HostCode> = RwLock::new(HostCode {
    file: None,
    print_command: None,
    open_with: None,
    mt32lib: None,
    guest_mounts_anywhere: false,
    host_access: false,
    phonebook: Vec::new(),
});

/// The settings of the user's own file.
pub fn host_code() -> HostCode {
    HOST_CODE.read().unwrap_or_else(|e| e.into_inner()).clone()
}

/// Whether the user lets the machine reach this computer.
pub fn host_access() -> bool {
    HOST_CODE
        .read()
        .unwrap_or_else(|e| e.into_inner())
        .host_access
}

/// Read them from `file`, the user's own configuration, or take the
/// defaults without one. A front end calls it once, before the machine
/// starts.
pub fn set_host_code(file: Option<&Path>, home: Option<&Path>) {
    let code = file
        .map(|file| read_host_code(file, home))
        .unwrap_or_default();
    *HOST_CODE.write().unwrap_or_else(|e| e.into_inner()) = code;
}

fn read_host_code(file: &Path, home: Option<&Path>) -> HostCode {
    let file = hostfs::absolute(file).unwrap_or_else(|_| file.to_path_buf());
    let Ok(bytes) = hostfs::read(&file) else {
        return HostCode {
            file: Some(file),
            ..HostCode::default()
        };
    };
    let text = crate::dosstr::decode_cp437(&bytes);
    let config = super::parse(&text, file.parent().unwrap_or(Path::new("")), home);
    let settings = super::Settings::from_config(&config);
    HostCode {
        file: Some(file),
        print_command: settings.printer.print_command,
        open_with: settings.printer.open_with,
        mt32lib: settings.sound.mt32lib,
        guest_mounts_anywhere: config.guest_mounts_anywhere,
        host_access: given_host_access(&text).unwrap_or(false),
        phonebook: settings.serial.phonebook,
    }
}

/// The lines of `text` that set one of `HOST_CODE_KEYS`, a message for
/// each: they do nothing outside the user's own file.
pub fn host_code_notes(text: &str) -> Vec<String> {
    let own = host_code().file;
    let place = own.map_or("your own configuration file".to_string(), |own| {
        mount::display_host_path(&own)
    });
    lines(text)
        .filter_map(|(section, raw)| {
            let (key, value) = key_value(raw.trim())?;
            let host_code =
                |&&(s, k): &&(&str, &str)| s == section.name() && k.eq_ignore_ascii_case(key);
            let (_, key) = HOST_CODE_KEYS.iter().find(host_code)?;
            (!value.is_empty()).then(|| format!("{LEFT_OUT}{key} is read only from {place}"))
        })
        .collect()
}

/// The last `hostaccess` in `text`, or none.
pub(super) fn given_host_access(text: &str) -> Option<bool> {
    let mut section = Section::None;
    let mut on = None;
    for line in text.lines() {
        let line = line.trim_start_matches('\u{feff}').trim();
        if let Some(name) = line.strip_prefix('[').and_then(|l| l.strip_suffix(']')) {
            section = Section::parse(name);
        } else if section == Section::Network
            && let Some((key, value)) = line.split_once('=')
            && key.trim().eq_ignore_ascii_case("hostaccess")
        {
            let value = value.trim();
            // `default` takes back the lines above it, as for any setting.
            on = match value.eq_ignore_ascii_case(super::DEFAULT) {
                true => None,
                false => super::types::parse_bool(value).or(on),
            };
        }
    }
    on
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::{FILE_NAME, own_file};
    use std::path::PathBuf;

    #[test]
    fn the_own_file_is_the_one_beside_the_program_or_the_per_user_one() {
        let dir = std::env::temp_dir().join(format!("rust-dos-own-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let per_user = PathBuf::from("per-user.conf");
        let file = dir.join(FILE_NAME);
        assert_eq!(
            own_file(Some(&dir), Some(per_user.clone())),
            Some(per_user.clone())
        );
        std::fs::write(
            &file,
            "[network]\n#hostaccess=false\nHostAccess = true\n[phonebook]\n555-0199 = localhost:23\n",
        )
        .unwrap();
        assert_eq!(own_file(Some(&dir), Some(per_user)), Some(file.clone()));
        let own = read_host_code(&file, None);
        assert!(own.host_access);
        assert_eq!(own.phonebook[0].address, "localhost:23");
        std::fs::remove_dir_all(&dir).unwrap();
    }

    /// The lines that would start a program or load a library are told of,
    /// each once, and an empty one asks for nothing.
    #[test]
    fn host_code_lines_are_told_of() {
        let text = "[printer]\nopen_with=other.cmd\nPrint_Command = other.cmd\noutput=pdf\n\
                    [sound]\nmt32lib=other.dll\n";
        let notes = host_code_notes(text);
        assert_eq!(notes.len(), 3, "{notes:?}");
        assert!(
            notes[0].starts_with("Left out: open_with is read only from "),
            "{notes:?}"
        );
        assert!(host_code_notes("[printer]\nopen_with=\n[autoexec]\nopen_with=x\n").is_empty());
    }

    /// The programs come from the file given, not from another's settings.
    #[test]
    fn host_code_is_read_from_the_own_file() {
        let dir = crate::test_dir::path("own-file");
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("rust-dos.conf");
        std::fs::write(
            &file,
            "[printer]\nopen_with=view\nprint_command=lpr\n[sound]\nmt32lib=m.so\n",
        )
        .unwrap();
        let code = read_host_code(&file, None);
        assert_eq!(code.open_with.as_deref(), Some("view"));
        assert_eq!(code.print_command.as_deref(), Some("lpr"));
        assert_eq!(code.mt32lib, Some(dir.join("m.so")));
        let missing = dir.join("none.conf");
        let none = read_host_code(&missing, None);
        let nothing = HostCode {
            file: Some(missing),
            ..HostCode::default()
        };
        assert_eq!(none, nothing);
    }

    #[test]
    fn hostaccess_counts_only_in_the_network_section() {
        let is_on = |text| given_host_access(text) == Some(true);
        assert!(!is_on(
            "hostaccess=true\n[serial]\nhostaccess=true\n[network]\nne2000=true\n"
        ));
        assert!(!is_on("[network]\nhostaccess=true\nhostaccess=false\n"));
        assert!(is_on("[network]\r\nhostaccess=true\r\n"));
        let back = "[network]\nhostaccess=true\nhostaccess=default\n";
        assert!(!is_on(back));
        let config = crate::config::parse(back, std::path::Path::new("/cfg"), None);
        assert!(config.warnings.is_empty(), "{:?}", config.warnings);
    }
}
