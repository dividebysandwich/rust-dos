//! Giving the lines of renamed settings (`OLD_NAMES`) their current
//! names, in configuration text and in the files rust-dos reads.

use super::{OLD_NAMES, Section};
use std::fs;
use std::path::{Component, Path};

/// A line of configuration text without its line break.
fn line_body(line: &[u8]) -> &[u8] {
    let line = line.strip_suffix(b"\n").unwrap_or(line);
    line.strip_suffix(b"\r").unwrap_or(line)
}

/// The start and end of `bytes` without the whitespace around it.
fn trimmed(bytes: &[u8]) -> (usize, usize) {
    let start = bytes
        .iter()
        .position(|b| !b.is_ascii_whitespace())
        .unwrap_or(bytes.len());
    let end = bytes
        .iter()
        .rposition(|b| !b.is_ascii_whitespace())
        .map_or(start, |i| i + 1);
    (start, end)
}

/// What a line of the text is, as `parse` reads it: a section's header,
/// or a `key=value` line with where its key is, without the spaces
/// around it.
enum Kind {
    Header(Section),
    Setting(std::ops::Range<usize>),
    Other,
}

fn kind(body: &[u8]) -> Kind {
    let (start, end) = trimmed(body);
    let line = &body[start..end];
    if line.is_empty() || line[0] == b'#' || line[0] == b';' {
        return Kind::Other;
    }
    if let Some(name) = line.strip_prefix(b"[").and_then(|l| l.strip_suffix(b"]")) {
        return Kind::Header(Section::parse(&String::from_utf8_lossy(name)));
    }
    let Some(eq) = line.iter().position(|&b| b == b'=') else {
        return Kind::Other;
    };
    let (key_start, key_end) = trimmed(&line[..eq]);
    Kind::Setting(start + key_start..start + key_end)
}

/// The current name of the `[emulator]` setting `key` if `key` is an old
/// name of it (`OLD_NAMES`).
fn new_name(key: &[u8]) -> Option<&'static str> {
    OLD_NAMES
        .iter()
        .find(|&&(section, old, _)| {
            section == Section::Emulator.name() && key.eq_ignore_ascii_case(old.as_bytes())
        })
        .map(|&(_, _, new)| new)
}

/// The indices of the lines that set `almanac` in an `[emulator]` section
/// with a line for `almanac_auto_lookup`: the current name wins there,
/// whichever comes last, and these lines say nothing. Reading and saving a
/// file both go by this, so a save never changes what the setting is.
///
/// A section ends at the next header, also one of the same name: a game's
/// profile is read after the configuration's lines, under headers of its
/// own, and its `almanac` goes over theirs.
pub(super) fn overridden_almanac(text: &[u8]) -> Vec<usize> {
    let text = text.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(text);
    let mut section = Section::None;
    let (mut overridden, mut old, mut new) = (Vec::new(), Vec::new(), false);
    for (index, line) in text.split_inclusive(|&b| b == b'\n').enumerate() {
        let body = line_body(line);
        match kind(body) {
            Kind::Header(next) => {
                section = next;
                old.clear();
                new = false;
            }
            Kind::Setting(key) if section == Section::Emulator => {
                let key = &body[key];
                if key.eq_ignore_ascii_case(b"almanac_auto_lookup") {
                    new = true;
                } else if key.eq_ignore_ascii_case(b"almanac") {
                    old.push(index);
                }
                if new {
                    overridden.append(&mut old);
                }
            }
            _ => {}
        }
    }
    overridden
}

/// `text` with each line that sets a renamed setting under an old name
/// (`OLD_NAMES`) under the current name, or None if it has no such line.
/// Only the key changes, to the current name in lower case: the spaces
/// around it, the value, comments, blank lines, the order of the lines
/// and their line breaks stay as they are. Commented-out lines stay too.
///
/// A setting that has lines under both names keeps them as they are.
/// The last line sets it either way (`OLD_NAMES`), so its value is the
/// same, and the person who wrote both still sees which line is which.
/// An `almanac` line that doesn't count (`overridden_almanac`) goes.
/// The keys are ASCII, so the text may be in any encoding that keeps
/// ASCII as it is: UTF-8 and code page 437 alike.
pub fn with_current_names(text: &[u8]) -> Option<Vec<u8>> {
    let lines: Vec<&[u8]> = text.split_inclusive(|&b| b == b'\n').collect();
    // Each line's section and kind; the first line without a BOM.
    let mut section = Section::None;
    let mut layout = Vec::with_capacity(lines.len());
    for (i, line) in lines.iter().enumerate() {
        let mut body = line_body(line);
        let mut offset = 0;
        if i == 0 && body.starts_with(b"\xEF\xBB\xBF") {
            body = &body[3..];
            offset = 3;
        }
        let kind = match kind(body) {
            Kind::Header(s) => {
                section = s;
                Kind::Other
            }
            Kind::Setting(key) if section == Section::Emulator => {
                Kind::Setting(key.start + offset..key.end + offset)
            }
            _ => Kind::Other,
        };
        layout.push(kind);
    }
    // The settings with a line under their current name.
    let under_new: Vec<String> = lines
        .iter()
        .zip(&layout)
        .filter_map(|(line, kind)| match kind {
            Kind::Setting(key) => Some(String::from_utf8_lossy(&line[key.clone()]).to_lowercase()),
            _ => None,
        })
        .collect();
    let mut out = Vec::with_capacity(text.len() + 64);
    let mut changed = false;
    let overridden = overridden_almanac(text);
    for (index, (line, kind)) in lines.iter().zip(&layout).enumerate() {
        if overridden.contains(&index) {
            changed = true;
            continue;
        }
        let renamed = match kind {
            Kind::Setting(key) => new_name(&line[key.clone()])
                .filter(|new| !under_new.iter().any(|k| k == new))
                .map(|new| (key, new)),
            _ => None,
        };
        match renamed {
            Some((key, new)) => {
                out.extend_from_slice(&line[..key.start]);
                out.extend_from_slice(new.as_bytes());
                out.extend_from_slice(&line[key.end..]);
                changed = true;
            }
            None => out.extend_from_slice(line),
        }
    }
    changed.then_some(out)
}

/// `with_current_names` for text in a `String`.
pub fn text_with_current_names(text: &str) -> Option<String> {
    // Only ASCII keys change, so the text stays UTF-8.
    with_current_names(text.as_bytes()).map(|bytes| String::from_utf8(bytes).expect("ASCII keys"))
}

/// Whether rust-dos may give the settings of the file at `path` their
/// current names: a file of the host's own, not one in a frontend's file
/// system, an archive or a disc image (`hostfs`), and not a test's
/// configuration in a `fixtures` folder, which has to stay as it was
/// committed or recorded. `replace_file` writes through a link, so the
/// file a link leads to counts too.
fn may_rename(path: &Path) -> bool {
    let in_fixtures = |path: &Path| {
        path.components()
            .any(|c| matches!(c, Component::Normal(n) if n.eq_ignore_ascii_case("fixtures")))
    };
    !crate::hostfs::has_scheme(path)
        && !in_fixtures(path)
        && !fs::canonicalize(path).is_ok_and(|real| in_fixtures(&real))
}

/// Give the settings that the configuration file at `path` sets under an
/// old name their current names (`with_current_names`), in the file,
/// before rust-dos reads it. A file that can't be written (read-only, on
/// a CD, without permission) is left as it is, and so is any file
/// `may_rename` excludes; either way it reads as it did. Nothing tells
/// the player. True if the file was rewritten.
pub fn rename_in_file(path: &Path) -> bool {
    if !may_rename(path) {
        return false;
    }
    let Ok(meta) = fs::metadata(path) else {
        return false;
    };
    if !meta.is_file() || meta.permissions().readonly() {
        return false;
    }
    let Ok(bytes) = fs::read(path) else {
        return false;
    };
    let Some(new) = with_current_names(&bytes) else {
        return false;
    };
    super::edit::replace_file(path, &new).is_ok()
}
