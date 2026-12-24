//! Short names for disc images, for the messages and the chooser of
//! disc_sets.rs: without the extension, and with the part that tells the
//! discs of a game apart kept whole. Images are often named as
//! `Game (USA) (Play CD) (Special Edition).cue`, where only "Play CD"
//! says which one it is.

use crate::disc_sets::only_number;
use std::path::{Path, PathBuf};

/// The most of a disc's name that a message has, so that it fits on a
/// line of 640 pixels with the key's name.
const MESSAGE: usize = 30;

fn stem(path: &Path) -> String {
    path.file_stem()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_default()
}

/// A name's title, up to the first bracket, and what follows: each pair of
/// brackets' text, and the text between them.
fn parts(name: &str) -> (String, Vec<String>) {
    let mut pieces = name.split(['(', ')', '[', ']']).map(str::trim);
    let title = pieces.next().unwrap_or_default().to_string();
    (
        title,
        pieces
            .filter(|p| !p.is_empty())
            .map(str::to_string)
            .collect(),
    )
}

fn same(a: &str, b: &str) -> bool {
    a.to_lowercase() == b.to_lowercase()
}

/// The title of the image at `path`, whether an image in `among` has
/// another, and the parts of its name that tell it apart from those that
/// have the same.
fn told_apart(path: &Path, among: &[PathBuf]) -> (String, bool, Vec<String>) {
    let (title, own) = parts(&stem(path));
    let others: Vec<(String, Vec<String>)> = among
        .iter()
        .filter(|p| *p != path)
        .map(|p| parts(&stem(p)))
        .collect();
    let (alike, different): (Vec<_>, Vec<_>) = others
        .into_iter()
        .partition(|(other, _)| same(other, &title));
    let shared = |part: &String| alike.iter().all(|(_, o)| o.iter().any(|o| same(o, part)));
    let own = own.into_iter().filter(|part| !shared(part)).collect();
    (title, !different.is_empty(), own)
}

/// The name of the disc at `path` in a message, by what tells it apart
/// from `among`. `counted` is for a message that says which one of how
/// many it is: a name that only has the disc's number is empty then.
pub fn in_message(path: &Path, among: &[PathBuf], counted: bool) -> String {
    let (title, others, own) = told_apart(path, among);
    let wanted = |part: &String| !counted || !only_number(part);
    let own = own
        .into_iter()
        .filter(wanted)
        .collect::<Vec<_>>()
        .join(", ");
    let name = match (others, own.is_empty()) {
        (false, false) => own,
        (false, true) if counted => String::new(),
        (true, true) if !wanted(&title) => String::new(),
        (_, true) if title.is_empty() => stem(path),
        (_, true) => title,
        (true, false) => format!("{} ({})", title, own),
    };
    shortened(&name, MESSAGE)
}

/// The name of the disc at `path` in a list of `among`, in `width` columns:
/// the title and what tells it apart from the others of that title.
pub fn in_list(path: &Path, among: &[PathBuf], width: usize) -> String {
    let name = stem(path);
    // One of two files that differ in the extension or the folder.
    let alike: Vec<&PathBuf> = among
        .iter()
        .filter(|p| *p != path && same(&stem(p), &name))
        .collect();
    if alike.iter().any(|p| p.parent() == path.parent()) {
        let file = path.file_name().map(|n| n.to_string_lossy().into_owned());
        return shortened(&file.unwrap_or(name), width);
    }
    if !alike.is_empty() {
        let folder = path.parent().map(stem_of_folder).unwrap_or_default();
        return with_own(&name, &format!(" [{}]", folder), width);
    }
    let (title, _, own) = told_apart(path, among);
    match own.is_empty() {
        true if title.is_empty() => shortened(&name, width),
        true => shortened(&title, width),
        false => with_own(&title, &format!(" ({})", own.join(", ")), width),
    }
}

fn stem_of_folder(folder: &Path) -> String {
    folder
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default()
}

/// `title` and `own` in `width` columns: the title is shortened first.
fn with_own(title: &str, own: &str, width: usize) -> String {
    let room = width.saturating_sub(own.chars().count());
    if room < 8 {
        return shortened(&format!("{}{}", title, own), width);
    }
    format!("{}{}", shortened(title, room), own)
}

/// `text` in at most `width` columns, with "..." in the middle.
fn shortened(text: &str, width: usize) -> String {
    let chars: Vec<char> = text.chars().collect();
    if chars.len() <= width || width < 8 {
        return chars.into_iter().take(width).collect();
    }
    let tail = (width - 3) / 3;
    let head: String = chars[..width - 3 - tail].iter().collect();
    let tail: String = chars[chars.len() - tail..].iter().collect();
    format!("{}...{}", head.trim_end(), tail.trim_start())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn messages(names: &[&str], counted: bool) -> Vec<String> {
        let paths: Vec<PathBuf> = names.iter().map(PathBuf::from).collect();
        paths
            .iter()
            .map(|p| in_message(p, &paths, counted))
            .collect()
    }

    const SWAT: [&str; 2] = [
        "SWAT 3 - Close Quarters Battle (USA) (Play CD) (Tactical Game of the Year Edition).cue",
        "SWAT 3 - Close Quarters Battle (USA) (Tactics CD) (Tactical Game of the Year Edition).cue",
    ];

    /// A message has only what tells the disc apart, and no number twice.
    #[test]
    fn a_message_names_what_tells_the_discs_apart() {
        assert_eq!(messages(&SWAT, true), ["Play CD", "Tactics CD"]);
        assert_eq!(
            messages(&["X (Disc 1).cue", "X (Disc 2).cue"], true),
            ["", ""]
        );
        assert_eq!(
            messages(&["X (Disc 1).cue", "X (Disc 3).cue"], false),
            ["Disc 1", "Disc 3"]
        );
        let named = ["X (Disc 1) (Install).iso", "X (Disc 2) (Play).iso"];
        assert_eq!(messages(&named, true), ["Install", "Play"]);
        assert_eq!(messages(&["disk1.img", "disk2.img"], true), ["", ""]);
        assert_eq!(
            messages(&["Program.img", "Data disk.img"], true),
            ["Program", "Data disk"]
        );
        assert_eq!(
            messages(&["X (USA).iso", "Y.iso", "X (UK).iso"], true)[0],
            "X (USA)"
        );
        assert_eq!(messages(&["Myst (USA).iso"], false), ["Myst"]);
        assert_eq!(messages(&["(Play).iso"], false), ["(Play)"]);
    }

    /// The chooser shortens the title and never what tells the discs apart.
    #[test]
    fn a_list_keeps_what_tells_the_discs_apart_whole() {
        let paths = SWAT.map(PathBuf::from);
        let short = "SWAT 3 - Close Q...s Battle (Tactics CD)";
        assert_eq!(in_list(&paths[1], &paths, 40), short);
        let whole =
            ["Play CD", "Tactics CD"].map(|n| format!("SWAT 3 - Close Quarters Battle ({n})"));
        assert_eq!([0, 1].map(|i| in_list(&paths[i], &paths, 90)), whole);
        let others =
            ["Myst (USA).iso", "Riven (Disc 1).iso", "Riven (Disc 2).iso"].map(PathBuf::from);
        let names = [0, 1, 2].map(|i| in_list(&others[i], &others, 40));
        assert_eq!(names, ["Myst", "Riven (Disc 1)", "Riven (Disc 2)"]);
        let folders = ["1/Game.cue", "2/Game.cue"].map(PathBuf::from);
        assert_eq!(in_list(&folders[1], &folders, 40), "Game [2]");
        let kinds = ["Game.img", "Game.ima"].map(PathBuf::from);
        assert_eq!(in_list(&kinds[1], &kinds, 40), "Game.ima");
    }
}
