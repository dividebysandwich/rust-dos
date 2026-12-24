//! What only the user's own configuration file can set.
//!
//! The settings in use can come from another file: one in the current
//! folder, which can be a game's, a game's profile or a package. What the
//! machine may reach on this computer (`net::outgoing`) is up to the user,
//! so it is read from the user's own file, whichever file that is.

use super::Section;
use crate::serial::phonebook::Entry;
use std::path::Path;
use std::sync::RwLock;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct HostCode {
    /// `hostaccess` of `[network]`.
    pub host_access: bool,
    /// The numbers of `[phonebook]`, which may call this computer.
    pub phonebook: Vec<Entry>,
}

static HOST_CODE: RwLock<HostCode> = RwLock::new(HostCode {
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
    let Ok(bytes) = std::fs::read(file) else {
        return HostCode::default();
    };
    let text = crate::dosstr::decode_cp437(&bytes);
    let config = super::parse(&text, file.parent().unwrap_or(Path::new("")), home);
    HostCode {
        host_access: given_host_access(&text).unwrap_or(false),
        phonebook: super::Settings::from_config(&config).serial.phonebook,
    }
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
            on = super::types::parse_bool(value.trim()).or(on);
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
        assert_eq!(
            read_host_code(&dir.join("none.conf"), None),
            HostCode::default()
        );
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn hostaccess_counts_only_in_the_network_section() {
        let is_on = |text| given_host_access(text) == Some(true);
        assert!(!is_on(
            "hostaccess=true\n[serial]\nhostaccess=true\n[network]\nne2000=true\n"
        ));
        assert!(!is_on("[network]\nhostaccess=true\nhostaccess=false\n"));
        assert!(is_on("[network]\r\nhostaccess=true\r\n"));
    }
}
