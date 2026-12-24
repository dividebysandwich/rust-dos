//! What a configuration that came with a game may ask of the host.
//!
//! A game's folder or archive can have a configuration of its own
//! (GAME-PACKAGES.md), and nobody has read it before it runs. Some settings
//! are read from the user's own file only (own.rs).

use super::Section;
use crate::hostfs;
use std::path::{Component, Path, PathBuf};

/// How every message about a line that isn't used starts, by which the
/// front ends know what to show the player.
pub const LEFT_OUT: &str = "Left out: ";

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

/// The key and value of `line`, which is no comment.
pub(super) fn key_value(line: &str) -> Option<(&str, &str)> {
    if line.starts_with(['#', ';', '[']) {
        return None;
    }
    let (key, value) = line.split_once('=')?;
    Some((key.trim(), value.trim()))
}

/// The host's own name of `path`: the part of it that exists as the host
/// resolves it, and the rest as it is. None where that rest goes up
/// again, or it depends on a drive's current folder.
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
