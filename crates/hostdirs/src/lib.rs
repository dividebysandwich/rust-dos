//! The host directories of rust-dos: the user's home and configuration
//! directories, and rust-dos's own directory, where it keeps its log,
//! shell history, downloaded ROMs and the like.
//!
//! The `dirs` crate finds the home and configuration directories, but on
//! Windows it asks the shell and frees the answer with combase.dll's
//! CoTaskMemFree, and Windows 7 has no combase.dll, so rust-dos wouldn't
//! start there. On Windows they come from the
//! environment instead, which Windows gives every program: the profile
//! (USERPROFILE) and the roaming application data (APPDATA), the folders
//! `dirs` finds.

use std::path::{Path, PathBuf};
use std::sync::OnceLock;

/// A layout is chosen once, before reading any game configuration.
/// A collection profile can supply another layout without changing
/// configuration lookup or the library readers and writers.
pub struct Portable {
    pub data: PathBuf,
    pub root: PathBuf,
}

static PORTABLE: OnceLock<Portable> = OnceLock::new();

pub fn portable() -> Option<&'static Portable> {
    PORTABLE.get()
}

impl Portable {
    fn parse(base: &Path, text: &str) -> Result<Self, String> {
        let mut layout = Self {
            data: base.to_owned(),
            root: base.to_owned(),
        };
        for line in text.trim_start_matches('\u{feff}').lines().map(str::trim) {
            if line.is_empty() || line.starts_with(['#', ';']) || line == "[portable]" {
                continue;
            }
            let Some((key, value)) = line.split_once('=') else {
                return Err(format!("portable.ini: invalid line {line}"));
            };
            let path = Path::new(value.trim().trim_matches('"'));
            if path.as_os_str().is_empty()
                || path.has_root()
                || matches!(path.components().next(), Some(std::path::Component::Prefix(_)))
            {
                return Err(format!("portable.ini: expected a relative path for {key}"));
            }
            let dest = match key.trim() {
                "data_dir" => &mut layout.data,
                "collection_root" => &mut layout.root,
                _ => return Err(format!("portable.ini: unknown option {key}")),
            };
            *dest = base.to_owned();
            for component in path.components() {
                match component {
                    std::path::Component::ParentDir => {
                        if !dest.pop() {
                            return Err(format!("portable.ini: {key} goes above the volume root"));
                        }
                    }
                    std::path::Component::Normal(name) => dest.push(name),
                    _ => {}
                }
            }
        }
        Ok(layout)
    }
}

pub fn portable_marker() -> std::io::Result<PathBuf> {
    Ok(std::env::current_exe()?.with_file_name("portable.ini"))
}

/// Change the default for future launches. Keep custom layouts intact
/// while disabled and refuse to replace a conflicting file.
pub fn set_portable_default(marker: &Path, enabled: bool) -> std::io::Result<()> {
    let disabled = marker.with_extension("ini.disabled");
    let (from, to) = if enabled {
        (disabled.as_path(), marker)
    } else {
        (marker, disabled.as_path())
    };
    match to.symlink_metadata() {
        Ok(_) => return Err(std::io::ErrorKind::AlreadyExists.into()),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
        Err(e) => return Err(e),
    }
    if enabled && !from.try_exists()? {
        use std::io::Write;
        // Normal startup picks up a configuration beside the program.
        // Reuse one already there, but keep a new one out of that search
        // so switching back restores the user's previous settings.
        let adjacent = marker.with_file_name(FILE_NAME).try_exists()?;
        let mut file = std::fs::File::create_new(from)?;
        if !adjacent
            && let Err(e) = file.write_all(b"[portable]\ndata_dir=portable-data\n")
        {
            drop(file);
            let _ = std::fs::remove_file(from);
            return Err(e);
        }
    }
    if !from.symlink_metadata()?.is_file() {
        return Err(std::io::Error::other("expected a regular file"));
    }
    if enabled {
        let text = std::fs::read_to_string(from)?;
        let base = marker.parent().ok_or(std::io::ErrorKind::InvalidInput)?;
        Portable::parse(base, &text).map_err(std::io::Error::other)?;
    }
    std::fs::rename(from, to)
}

/// Only the desktop program opts in. A missing marker is ordinary, but
/// an unreadable one must never send writes to the user profile.
pub fn init_portable(requested: bool) -> Result<(), String> {
    let marker = portable_marker().map_err(|e| e.to_string())?;
    let base = marker.parent().ok_or("Cannot locate executable directory")?;
    let text = match std::fs::read_to_string(&marker) {
        Ok(text) => text,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            if !requested {
                return Ok(());
            }
            String::new()
        }
        Err(e) => return Err(format!("{}: {e}", marker.display())),
    };
    let layout = Portable::parse(base, &text)?;
    if let Err(e) = std::fs::create_dir_all(&layout.data) {
        eprintln!(
            "Cannot create portable data directory {}: {e}",
            layout.data.display()
        );
    }
    PORTABLE
        .set(layout)
        .map_err(|_| "Portable mode already set".into())
}

pub fn library_dir(config: Option<&Path>) -> Option<PathBuf> {
    let parent = config?.parent()?;
    Some(portable().map_or_else(|| parent.to_owned(), |p| p.data.clone()))
}

pub fn temp_dir() -> PathBuf {
    portable().map_or_else(std::env::temp_dir, |p| p.data.join("temp"))
}

/// The name of rust-dos's configuration file.
pub const FILE_NAME: &str = "rust-dos.conf";

/// The user's home directory.
pub fn home_dir() -> Option<PathBuf> {
    #[cfg(windows)]
    return std::env::home_dir();
    #[cfg(not(windows))]
    return dirs::home_dir();
}

/// Where the user's programs keep their settings: `~/.config` on Linux,
/// `~/Library/Application Support` on macOS, and `%APPDATA%` on Windows.
pub fn config_dir() -> Option<PathBuf> {
    #[cfg(windows)]
    return std::env::var_os("APPDATA").filter(|dir| !dir.is_empty()).map(PathBuf::from);
    #[cfg(not(windows))]
    return dirs::config_dir();
}

/// Where DOSBox Staging keeps its configuration, its `mt32-roms` and its
/// `soundcanvas-roms`: `~/.config/dosbox` on Linux,
/// `~/Library/Preferences/DOSBox` on macOS, `%LOCALAPPDATA%\DOSBox` on
/// Windows.
pub fn dosbox_staging_dir() -> Option<PathBuf> {
    #[cfg(windows)]
    return std::env::var_os("LOCALAPPDATA")
        .filter(|dir| !dir.is_empty())
        .map(|dir| PathBuf::from(dir).join("DOSBox"));
    #[cfg(target_os = "macos")]
    return home_dir().map(|home| home.join("Library/Preferences/DOSBox"));
    #[cfg(not(any(windows, target_os = "macos")))]
    return config_dir().map(|dir| dir.join("dosbox"));
}

/// rust-dos's own directory, for its log, shell history, downloaded ROMs
/// and the like: the executable's directory in a portable install (one with
/// a `rust-dos.conf` beside the executable), else the per-user one, e.g.
/// `~/.config/rust-dos` on Linux.
pub fn user_dir() -> Option<PathBuf> {
    if let Some(layout) = portable() {
        return Some(layout.data.clone());
    }
    static DIR: std::sync::OnceLock<Option<PathBuf>> = std::sync::OnceLock::new();
    DIR.get_or_init(|| user_dir_for(exe_dir().as_deref(), profile_dir())).clone()
}

/// The per-user directory, e.g. `~/.config/rust-dos` on Linux.
pub fn profile_dir() -> Option<PathBuf> {
    if let Some(layout) = portable() {
        return Some(layout.data.clone());
    }
    config_dir().map(|d| d.join("rust-dos"))
}

/// `exe_dir` if it holds a `rust-dos.conf` (a portable install), else
/// `profile`.
pub fn user_dir_for(exe_dir: Option<&Path>, profile: Option<PathBuf>) -> Option<PathBuf> {
    match exe_dir {
        Some(dir) if dir.join(FILE_NAME).is_file() => Some(dir.to_path_buf()),
        _ => profile,
    }
}

/// The directory holding the rust-dos executable, where a
/// `rust-dos.conf` makes the install portable.
pub fn exe_dir() -> Option<PathBuf> {
    let exe = std::env::current_exe().ok()?;
    let exe = std::fs::canonicalize(&exe).unwrap_or(exe);
    exe.parent().map(Path::to_path_buf)
}
