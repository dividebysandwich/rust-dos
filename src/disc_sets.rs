//! The discs that belong with the one in a drive, for the player who
//! mounted only that one: the other images of its folder, and which of
//! them are the set it is of, by their names.
//!
//! A set's names differ in the disc's number: `Game (Disc 1).cue` and
//! `Game (Disc 2).cue`, `SETUP CD1.iso` and `SETUP CD2.iso`, `disk01.img`
//! to `disk12.img`. A number no such word goes before may as well be the
//! game's (`Quake 1.iso`, `Quake 2.iso`), so it counts only for CDs whose
//! volume labels carry the same numbers. In doubt images aren't a set:
//! the chooser (`config_ui::insert_disc`) has them all.

use crate::beside::Opening;
use crate::bus::Bus;
use crate::disk::DriveKind;
use crate::host_guard::HostGuard;
use crate::hostfs;
use std::path::{Path, PathBuf};

/// The words that number a disc.
const WORDS: [&str; 7] = ["diskette", "floppy", "disc", "disk", "side", "cd", "dvd"];

/// The most images a set has: Windows 95 came on 13 floppies, and other
/// software of the time on more.
const MOST: usize = 40;

/// The most images looked at beside a disc.
const MOST_BESIDE: usize = 200;

/// The number a name gives a disc, and what else is in the name.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Numbered {
    /// What the names of a set share: with a word such as "disc", all in
    /// front of the number, since what follows may be the disc's own
    /// ("(Disc 1) (Install)", "(Disc 2) (Play)"); without one, the whole
    /// name around the number.
    rest: (String, String),
    number: u32,
    /// Whether one of `WORDS` is in front of the number.
    worded: bool,
}

/// The number in `name`, a file's without its extension.
fn numbered(name: &str) -> Option<Numbered> {
    let chars: Vec<char> = name.chars().collect();
    let lower: Vec<char> = chars.iter().map(|c| c.to_ascii_lowercase()).collect();
    let text = |range: std::ops::Range<usize>| lower[range].iter().collect::<String>();
    let digits = |from: usize| lower[from..].iter().take_while(|c| c.is_ascii_digit()).count();
    // The last word with a number or a letter after it.
    for at in (0..lower.len()).rev() {
        let here = |w: &&&str| lower[at..].iter().copied().take(w.len()).eq(w.chars());
        let Some(word) = WORDS.iter().find(here) else {
            continue;
        };
        // Not the end of another word: "ABCD1" has no CD. "GameCD1" has.
        let starts = at == 0
            || !chars[at - 1].is_alphabetic()
            || (chars[at].is_uppercase() && chars[at - 1].is_lowercase());
        if !starts {
            continue;
        }
        let mut from = at + word.len();
        while lower.get(from).is_some_and(|c| " _-.#".contains(*c)) {
            from += 1;
        }
        let spaced = from > at + word.len();
        let count = digits(from);
        let number = match lower.get(from) {
            Some(_) if count > 0 => text(from..from + count).parse().ok(),
            // "Disc A": the letter alone, and not the start of a word.
            Some(c @ 'a'..='i')
                if spaced && lower.get(from + 1).is_none_or(|next| !next.is_alphanumeric()) =>
            {
                Some(*c as u32 - 'a' as u32 + 1)
            }
            _ => None,
        };
        if let Some(number) = number {
            return Some(Numbered { rest: (text(0..from), String::new()), number, worded: true });
        }
    }
    let end = lower.iter().rposition(|c| c.is_ascii_digit())? + 1;
    let from = end - lower[..end].iter().rev().take_while(|c| c.is_ascii_digit()).count();
    let number = text(from..end).parse().ok()?;
    let rest = (text(0..from), text(end..lower.len()));
    Some(Numbered { rest, number, worded: false })
}

/// Whether all of `name` is a disc's number, such as "Disc 2" or "disk2".
pub fn only_number(name: &str) -> bool {
    let end = numbered(name).filter(|n| n.worded).map(|n| n.rest.0.chars().count());
    let rest: String = name.chars().skip(end.unwrap_or(0)).collect();
    end.is_some() && (rest.chars().count() == 1 || rest.chars().all(|c| c.is_ascii_digit()))
}

fn stem(path: &Path) -> String {
    path.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default()
}

fn extension(path: &Path) -> String {
    path.extension().map(|e| e.to_string_lossy().to_ascii_lowercase()).unwrap_or_default()
}

/// The images for a drive of `kind` in the folder of `image`, itself
/// included, by name: a disc's descriptor and not the tracks it names.
pub fn beside(image: &Path, kind: DriveKind) -> Vec<PathBuf> {
    match image.parent() {
        Some(folder) => in_folder(folder, image, kind, |_| true),
        None => vec![image.to_path_buf()],
    }
}

/// The images for a drive of `kind` in `folder`, for one that has or had
/// `image`: those that `named` takes, by their names without the
/// extension.
fn in_folder(
    folder: &Path,
    image: &Path,
    kind: DriveKind,
    named: impl Fn(&str) -> bool,
) -> Vec<PathBuf> {
    let ext = extension(image);
    let described = crate::make_config::DISC_EXTENSIONS.contains(&ext.as_str());
    let mut found = match kind {
        DriveKind::CdRom if described => crate::make_config::discs_in(folder),
        _ => files_of(folder, |e| match kind {
            DriveKind::CdRom => e == ext,
            _ => crate::mount::IMAGE_EXTENSIONS.contains(&e),
        }),
    };
    // By name first, since what follows looks up or opens every file, and
    // this runs as a game starts.
    found.retain(|p| named(&stem(p)));
    if found.len() > MOST_BESIDE {
        // Those of the image's set and title first.
        let near = Nearness::to(&stem(image));
        found.sort_by_cached_key(|p| (near.key(&stem(p)), p.clone()));
        found.truncate(MOST_BESIDE);
        found.sort();
    }
    // A link that leads out of the folder isn't one of its images: what
    // came with a game could name any file of the player's that way, which
    // `config::confine` keeps out of its drives.
    let real = hostfs::canonicalize(folder).ok();
    let of_folder = |p: &PathBuf| {
        hostfs::canonicalize(p).is_ok_and(|p| p.parent().is_some() && p.parent() == real.as_deref())
    };
    found.retain(of_folder);
    if kind == DriveKind::Floppy {
        // By what they hold: `.img` is every kind's. One is opened with
        // what lies in the folder alone, as nobody has picked it.
        let _opening = Opening::of_given(&HostGuard::default().with_folder(folder));
        let floppy = |path: &PathBuf| {
            let found = crate::diskimage::detect(path, DriveKind::HardDisk);
            matches!(found, Ok(crate::diskimage::ImageKind::Floppy))
        };
        found.retain(floppy);
    }
    if image.parent() == Some(folder) && !found.iter().any(|p| p == image) {
        found.push(image.to_path_buf());
        found.sort();
    }
    found
}

fn files_of(folder: &Path, wanted: impl Fn(&str) -> bool) -> Vec<PathBuf> {
    let Ok(entries) = hostfs::read_dir(folder) else {
        return Vec::new();
    };
    let mut files: Vec<PathBuf> = entries
        .into_iter()
        .filter(|e| !e.is_dir)
        .map(|e| e.path)
        .filter(|p| wanted(&extension(p)) && !crate::host_guard::leads_to_other_share(p))
        .collect();
    files.sort();
    files
}

/// The images of `beside` that are one set with `image`, in order and
/// `image` among them: empty for an image on its own. `label` gives a
/// CD's volume label.
pub fn set_of(
    image: &Path,
    beside: &[PathBuf],
    label: impl Fn(&Path) -> Option<String>,
) -> Vec<PathBuf> {
    let Some(own) = numbered(&stem(image)) else {
        return Vec::new();
    };
    let mut set: Vec<(u32, &PathBuf)> = beside
        .iter()
        .filter(|p| extension(p) == extension(image))
        .filter_map(|p| Some((numbered(&stem(p))?, p)))
        .filter(|(other, _)| other.rest == own.rest && other.worded == own.worded)
        .map(|(other, p)| (other.number, p))
        .collect();
    set.sort();
    // One of each number, from the first on.
    let first = set.first().map_or(0, |(number, _)| *number);
    let runs = set.iter().zip(first..).all(|((number, _), wanted)| *number == wanted);
    if set.len() < 2 || set.len() > MOST || first > 1 || !runs {
        return Vec::new();
    }
    if !own.worded {
        let mut rest = None;
        for (number, path) in &set {
            let named = label(path).and_then(|label| numbered(&label));
            let Some(named) = named.filter(|n| n.number == *number) else {
                return Vec::new();
            };
            if *rest.get_or_insert_with(|| named.rest.clone()) != named.rest {
                return Vec::new();
            }
        }
    }
    set.into_iter().map(|(_, path)| path.clone()).collect()
}

/// The volume label of the CD image at `path`.
pub fn cd_label(path: &Path) -> Option<String> {
    let image = crate::cdrom::image::CdImage::open(path).ok()?;
    image.data_track()?;
    Some(crate::cdrom::iso9660::read_volume(&image).ok()?.label)
}

/// `set_of` the image in a drive of `kind`, as its folder is now.
pub fn set_beside(image: &Path, kind: DriveKind) -> Vec<PathBuf> {
    // An image in an archive has no files of the player's beside it.
    if hostfs::is_layer(image) || numbered(&stem(image)).is_none() {
        return Vec::new();
    }
    set_of(image, &beside(image, kind), |path| match kind {
        DriveKind::CdRom => cd_label(path),
        _ => None,
    })
}

/// The images to offer in place of `image`, in a drive of `kind`: those of
/// its folder, or if there are none those of the folders beside it, as
/// rips with a folder for each disc have them. The one with the next
/// number is first, then the others its name goes with, those of its title
/// and the rest. Folders beside it count when they are numbered as its own
/// is, or for images of the same title with another name, so that no other
/// games' discs show up: many games have a `cd.iso`. They count only inside
/// `within`, a game's own folder, if it is given.
pub fn choices(image: &Path, kind: DriveKind, within: Option<&Path>) -> Vec<PathBuf> {
    if hostfs::is_layer(image) {
        return Vec::new();
    }
    let mut found = beside(image, kind);
    found.retain(|p| p != image);
    let own_name = stem(image);
    if !found.is_empty() {
        let near = Nearness::to(&own_name);
        found.sort_by_cached_key(|p| (near.key(&stem(p)), p.clone()));
        return found;
    }
    let Some((folder, above)) = image.parent().and_then(|folder| Some((folder, folder.parent()?)))
    else {
        return found;
    };
    let plain = hostfs::without_verbatim;
    if within.is_some_and(|root| !plain(above).starts_with(plain(root))) {
        return found;
    }
    let entries = hostfs::read_dir(above).unwrap_or_default();
    let mut folders: Vec<PathBuf> =
        entries.into_iter().filter(|e| e.is_dir).map(|e| e.path).filter(|p| p != folder).collect();
    let name = |p: &Path| p.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    let near = Nearness::to(&name(folder));
    folders.sort_by_cached_key(|p| (near.key(&name(p)), p.clone()));
    folders.truncate(MOST);
    let title_here = title(&own_name);
    let same_title =
        |other: &str| title(other) == title_here && !other.eq_ignore_ascii_case(&own_name);
    let mut found = Vec::new();
    for folder in &folders {
        let numbered = !near.key(&name(folder)).0;
        // Without a title, no name in another game's folder counts.
        if numbered || !title_here.is_empty() {
            let wanted = |other: &str| numbered || same_title(other);
            found.extend(in_folder(folder, image, kind, wanted));
        }
    }
    found.truncate(MOST_BESIDE);
    found
}

/// Those of `choices` that are clearly discs of the same game as `image`:
/// with its title, or with another number after the same word.
pub fn same_game(image: &Path, mut choices: Vec<PathBuf>) -> Vec<PathBuf> {
    let own_name = stem(image);
    let title_here = title(&own_name);
    let own = numbered(&own_name).filter(|n| n.worded);
    choices.retain(|p| {
        let other = stem(p);
        // The last distance is the disc's own number.
        let numbered = matches!(distance(own.as_ref(), &other), (false, n) if n != u32::MAX);
        numbered || (!title_here.is_empty() && title(&other) == title_here)
    });
    choices
}

/// A game's title in the name of its disc: up to the first bracket, and
/// without the disc's number. Empty for a name that is only the disc's,
/// such as `disk1.img` or `cd.iso`.
fn title(name: &str) -> String {
    let title = name.split(['(', '[']).next().unwrap_or_default();
    let title = match numbered(title) {
        Some(numbered) if numbered.worded => numbered.rest.0,
        _ => title.to_lowercase(),
    };
    let title = title.trim_end_matches([' ', '_', '-', '.', '#']);
    if WORDS.contains(&title) { String::new() } else { title.to_string() }
}

/// The order of the names of discs, or of their folders, as they go with
/// one's.
struct Nearness {
    own: Option<Numbered>,
    title: String,
}

impl Nearness {
    fn to(name: &str) -> Self {
        Self { own: numbered(name), title: title(name) }
    }

    /// Lower is nearer: the names numbered as this one is, the next number
    /// first (`distance`), and then those of the same title. The first part
    /// is false for the numbered ones.
    fn key(&self, name: &str) -> (bool, u32, bool) {
        let (other, after) = distance(self.own.as_ref(), name);
        (other, after, self.title.is_empty() || title(name) != self.title)
    }
}

/// A drive in the messages: `D:`, or `Disk 0:` for one mounted by number.
pub fn drive_title(drive: u8) -> String {
    match crate::disk::drive_number(drive) {
        Some(number) => format!("Disk {}:", number),
        None => crate::disk::drive_name(drive),
    }
}

/// How far the disc `name` is from the one numbered `own`: 0 is the next.
fn distance(own: Option<&Numbered>, name: &str) -> (bool, u32) {
    match (own, numbered(name)) {
        (Some(own), Some(other)) if own.rest == other.rest => {
            // After the last one comes the first again.
            (false, other.number.wrapping_sub(own.number).wrapping_sub(1))
        }
        _ => (true, 0),
    }
}

/// What the player is told of the discs that go in, and what they were
/// told before.
#[derive(Default)]
pub struct Notices {
    /// The player changed a disc in this session.
    changed: bool,
    /// The images told of without that.
    told: Vec<PathBuf>,
}

impl Notices {
    /// The message once the player changed the disc in `drive`: which it is
    /// now, and the first time also what `key` does. `within` is as
    /// `choices` has it.
    pub fn changed(
        &mut self,
        bus: &mut Bus,
        drive: u8,
        key: Option<&str>,
        within: Option<&Path>,
    ) -> String {
        bus.disks_in &= !(1 << drive);
        let (mut text, others) = bus.disc_text(drive);
        // While there are others to pick, how many were in says nothing.
        let chooses = bus.disc_is_chosen(drive, within);
        if let Some((images, at)) = bus.disk.images(drive).filter(|_| chooses) {
            let mut among = bus.disc_choices(drive, within);
            among.extend(images.iter().cloned());
            let name = crate::disc_names::in_message(&images[at], &among, false);
            text = format!("{} {}", drive_title(drive), name);
        }
        let first = !std::mem::replace(&mut self.changed, true);
        match key.filter(|_| first && others && bus.key_changes(drive)) {
            Some(key) => with_key(text, key, kind(bus, drive), chooses),
            None => text,
        }
    }

    /// The messages for what Ctrl+F4 changed (`Bus::next_disc`): that of
    /// `changed` for each drive that got another disc, and its own line for
    /// one that couldn't, or for a booted system's disc of a folder.
    pub fn key_changed(
        &mut self,
        bus: &mut Bus,
        lines: Vec<(u8, String)>,
        key: Option<&str>,
        within: Option<&Path>,
    ) -> Vec<String> {
        let went_in = bus.disks_in;
        let drives = bus.disc_drives();
        lines
            .into_iter()
            .map(
                |(drive, line)| match went_in & (1 << drive) != 0 && drives.contains(&drive) {
                    true => self.changed(bus, drive, key, within),
                    false => line,
                },
            )
            .collect()
    }

    /// The messages for the drives that got a disc otherwise since the last
    /// call, such as at a game's start: one for each disc that has others
    /// to change to, or others of the same game to pick from, and none for
    /// a player who changed one already, or for a drive that the key doesn't
    /// get to (`Bus::key_changes`). `within` is as `choices` has it.
    pub fn went_in(
        &mut self,
        bus: &mut Bus,
        key: Option<&str>,
        within: Option<&Path>,
    ) -> Vec<String> {
        let drives = std::mem::take(&mut bus.disks_in);
        let Some(key) = key.filter(|_| drives != 0 && !self.changed) else {
            return Vec::new();
        };
        let mut messages = Vec::new();
        let mut told_of = bus.disc_drives();
        told_of.retain(|&d| drives & 1 << d != 0 && bus.key_changes(d));
        for drive in told_of {
            let image = bus.disk.images(drive).map(|(images, at)| images[at].clone());
            let Some(image) = image.filter(|image| !self.told.contains(image)) else {
                continue;
            };
            let kind = kind(bus, drive);
            let (text, others) = bus.disc_text(drive);
            if others {
                messages.push(with_key(text, key, kind, false));
                self.told.push(image);
                continue;
            }
            let others = same_game(&image, bus.disc_choices(drive, within));
            if !others.is_empty() {
                let name = crate::disc_names::in_message(&image, &others, false);
                let text = format!("{} {}", drive_title(drive), name);
                messages.push(with_key(text, key, kind, true));
                self.told.push(image);
            }
        }
        messages
    }
}

fn kind(bus: &Bus, drive: u8) -> DriveKind {
    bus.disk.drive_kind(drive).unwrap_or(DriveKind::CdRom)
}

/// `text` and what `key` does: it changes the discs, or offers them to
/// choose from.
fn with_key(text: String, key: &str, kind: DriveKind, chooses: bool) -> String {
    let does = match (kind, chooses) {
        (DriveKind::CdRom, false) => "changes discs",
        (DriveKind::CdRom, true) => "chooses a disc",
        (_, false) => "changes disks",
        (_, true) => "chooses a disk",
    };
    format!("{}. {} {}", text, key, does)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::bus::NextDisc;
    use crate::disk::Picked;

    fn set(image: &str, others: &[&str], labels: &[(&str, &str)]) -> Vec<String> {
        let mut paths: Vec<PathBuf> = others.iter().map(PathBuf::from).collect();
        paths.push(PathBuf::from(image));
        let label = |path: &Path| {
            let found = labels.iter().find(|(name, _)| Path::new(name) == path)?;
            Some(found.1.to_string())
        };
        set_of(Path::new(image), &paths, label)
            .iter()
            .map(|p| p.to_string_lossy().into_owned())
            .collect()
    }

    /// Ctrl+F4 goes through a set in the order of its numbers, whatever
    /// follows them, and disc 10 comes after disc 9.
    #[test]
    fn names_that_differ_in_the_discs_number_are_a_set() {
        let game = ["Riven (USA) (Disc 1).cue", "Riven (USA) (Disc 2).cue", "Riven (USA) (Disc 3).cue"];
        assert_eq!(set(game[1], &[game[2], game[0], "Myst (USA).cue"], &[]), game);
        let named = ["Fallout 2 (Disc 1) (Install).iso", "Fallout 2 (Disc 2) (Play).iso"];
        assert_eq!(set(named[0], &[named[1]], &[]), named);
        assert_eq!(set("GameCD1.iso", &["GameCD2.iso"], &[]), ["GameCD1.iso", "GameCD2.iso"]);
        assert_eq!(set("Side A.img", &["Side B.img"], &[]), ["Side A.img", "Side B.img"]);
        let floppies: Vec<String> = (1..=12).map(|n| format!("disk{n}.img")).collect();
        let others: Vec<&str> = floppies[1..].iter().map(String::as_str).collect();
        assert_eq!(set(&floppies[0], &others, &[]), floppies);
    }

    /// A wrong disc after Ctrl+F4 is worse than one more key in the
    /// chooser: a gap, two images of one number, another kind of file and
    /// a set without its first disc are no sets.
    #[test]
    fn names_in_doubt_are_no_set() {
        assert!(set("X (Disc 1).cue", &["X (Disc 3).cue"], &[]).is_empty());
        assert!(set("X (Disc 2).cue", &["X (Disc 3).cue"], &[]).is_empty());
        let twice = ["X (Disc 2).cue", "X (Disc 2) (Alt).cue"];
        assert!(set("X (Disc 1).cue", &twice, &[]).is_empty());
        assert!(set("X (Disc 1).cue", &["X (Disc 2).iso"], &[]).is_empty());
        assert!(set("X (Disc 1).cue", &["Y (Disc 2).cue"], &[]).is_empty());
        assert!(set("ABCD1.iso", &["ABCD2.iso"], &[]).is_empty());
        assert!(set("SWAT 3 (Play CD).cue", &["SWAT 3 (Tactics CD).cue"], &[]).is_empty());
    }

    /// "Quake 1" and "Quake 2" are two games. A number without a word
    /// needs the discs' labels to carry it too.
    #[test]
    fn a_number_alone_needs_the_labels() {
        let (a, b) = ("quake 1.iso", "quake 2.iso");
        assert!(set(a, &[b], &[]).is_empty());
        assert!(set(a, &[b], &[(a, "QUAKE"), (b, "QUAKE2")]).is_empty());
        assert!(set(a, &[b], &[(a, "GAME_2"), (b, "GAME_1")]).is_empty());
        let (a, b) = ("gk2-1.iso", "gk2-2.iso");
        assert_eq!(set(a, &[b], &[(a, "GK2_1"), (b, "GK2_2")]), [a, b]);
    }

    /// The chooser has the next disc first, then the others of its name,
    /// then the rest, and looks into the folders beside a folder with one
    /// disc alone, for the same game's.
    #[test]
    fn the_next_disc_is_offered_first() {
        let base = crate::test_dir::path("disc_sets").join("next");
        let _ = std::fs::remove_dir_all(&base);
        let put = |path: &str| {
            let path = base.join(path);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(&path, b"").unwrap();
            path
        };
        let discs: Vec<PathBuf> =
            (1..=3).map(|n| put(&format!("one/Game (Disc {n}).cue"))).collect();
        let other = put("one/Another.iso");
        put("one/Game (Disc 1).bin");
        let wanted = [&discs[2], &discs[0], &other].map(Clone::clone);
        assert_eq!(choices(&discs[1], DriveKind::CdRom, None), wanted);

        let play = put("each/play/Game (Play CD).cue");
        put("each/play/Game (Play CD).bin");
        let tactics = put("each/tactics/Game (Tactics CD).cue");
        put("each/tactics/Game (Tactics CD).bin");
        put("each/other/Another Game.cue");
        let within = |root: &Path| choices(&play, DriveKind::CdRom, Some(root));
        assert_eq!(choices(&play, DriveKind::CdRom, None), std::slice::from_ref(&tactics));
        assert_eq!(within(&base.join("each")), [tactics]);
        assert!(within(&base.join("each/play")).is_empty(), "a package's folder isn't left");
    }

    /// Among more folders than are looked into, the one of the next disc is
    /// found by its name. A name that many games' images have doesn't make
    /// them one game's, and a title beside the disc comes before the rest.
    #[test]
    fn other_games_do_not_crowd_out_the_discs_of_one() {
        let base = crate::test_dir::path("disc_sets").join("crowd");
        let _ = std::fs::remove_dir_all(&base);
        let put = |path: String| {
            let path = base.join(path);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(&path, b"").unwrap();
            path
        };
        for n in 0..=MOST {
            put(format!("games/Another {n:02} (USA)/cd.iso"));
        }
        let first = put("games/Zork (Disc 1)/cd.iso".into());
        let second = put("games/Zork (Disc 2)/cd.iso".into());
        assert_eq!(choices(&first, DriveKind::CdRom, None), [second]);
        let alone = put("games/Myst/cd.iso".into());
        assert!(choices(&alone, DriveKind::CdRom, None).is_empty());

        let play = put("flat/Game (Play CD).iso".into());
        let another = put("flat/Another.iso".into());
        let tactics = put("flat/Game (Tactics CD).iso".into());
        let found = choices(&play, DriveKind::CdRom, None);
        assert_eq!(found, [tactics.clone(), another]);
        assert_eq!(same_game(&play, found), [tactics]);
        for name in ["disk1", "cd", "Side A", "(Play)"] {
            assert_eq!(title(name), "", "{name}");
        }
    }

    /// A bus with D: mounted from the first of the CD images `names`, all
    /// in one folder.
    fn with_discs(test: &str, names: &[&str]) -> (Bus, Vec<PathBuf>) {
        let base = crate::test_dir::path("disc_sets").join(test);
        let _ = std::fs::remove_dir_all(&base);
        std::fs::create_dir_all(base.join("c")).unwrap();
        let mut discs = Vec::new();
        for name in names {
            std::fs::write(base.join(name), crate::cdrom::iso9660::primary_iso_disc()).unwrap();
            discs.push(base.join(name));
        }
        let mut bus = Bus::new(base.join("c"));
        let opts = crate::disk::MountOptions { kind: DriveKind::CdRom, ..Default::default() };
        bus.mount_drive(3, &discs[0], opts, true).unwrap();
        (bus, discs)
    }

    /// Ctrl+F4 on a drive with one disc of a set puts the next in and goes
    /// round, and the configuration keeps the mount the player made. The
    /// message at the start names the key, and one after a change doesn't
    /// come again.
    #[test]
    fn ctrl_f4_goes_through_the_set_of_the_one_disc_mounted() {
        let names = ["Game (Disc 1).iso", "Game (Disc 2).iso", "Game (Disc 3).iso"];
        let (mut bus, discs) = with_discs("set", &names);
        let asked = |bus: &Bus| bus.disk.drive_info(3).unwrap().mount.unwrap();
        let mounted = asked(&bus);
        let mut notices = Notices::default();
        let key = Some("Ctrl+F4");
        let start = "D: disc 1 of 3. Ctrl+F4 changes discs";
        assert_eq!(notices.went_in(&mut bus, key, None), [start]);
        for wanted in [2, 3, 1] {
            assert!(matches!(bus.next_disc(None), NextDisc::Changed(_)));
            let text = format!("D: disc {wanted} of 3");
            assert_eq!(bus.disc_text(3), (text, true));
            assert_eq!(asked(&bus).path, mounted.path);
            assert_eq!(asked(&bus).opts.more_images, mounted.opts.more_images);
        }
        let first = notices.changed(&mut bus, 3, key, None);
        assert_eq!(first, start);
        assert_eq!(notices.changed(&mut bus, 3, key, None), "D: disc 1 of 3");
        bus.mount_drive(3, &discs[1], mounted.opts, true).unwrap();
        assert!(notices.went_in(&mut bus, key, None).is_empty());
    }

    /// Discs without numbers are picked, and then changed back with
    /// Ctrl+F4 alone, unless there is a third to pick.
    #[test]
    fn a_disc_picked_leaves_the_one_before_to_go_back_to() {
        let (mut bus, discs) = with_discs("picked", &["Game (Play CD).iso", "Game (Tactics CD).iso"]);
        assert_eq!(bus.next_disc(None), NextDisc::Choose(3));
        let tactics = bus.insert_disc(3, &discs[1], Picked::Offered).unwrap();
        assert_eq!(tactics, "D: Tactics CD, disc 2 of 2");
        assert!(matches!(bus.next_disc(None), NextDisc::Changed(_)));
        assert_eq!(bus.disc_text(3).0, "D: Play CD, disc 1 of 2");
        std::fs::copy(&discs[0], discs[0].with_file_name("Game (Extras).iso")).unwrap();
        let told = Notices::default().changed(&mut bus, 3, Some("Ctrl+F4"), None);
        assert_eq!(told, "D: Play CD. Ctrl+F4 chooses a disc");
        assert_eq!(bus.next_disc(None), NextDisc::Choose(3));

        // A file that is no disc stays out, and the disc stays in.
        let broken = discs[0].with_file_name("broken.iso");
        std::fs::write(&broken, b"no disc").unwrap();
        assert!(bus.insert_disc(3, &broken, Picked::Named).is_err());
        assert_eq!(bus.disc_text(3).0, "D: Play CD, disc 1 of 2");
    }

    /// The message at a game's start says that Ctrl+F4 chooses a disc if
    /// other images have the game's title, and nothing for the only disc of
    /// a game in a folder of others.
    #[test]
    fn the_start_tells_of_other_discs_of_the_same_game() {
        let key = Some("Ctrl+F4");
        let names = ["Game (Play CD).iso", "Game (Tactics CD).iso", "Other.iso"];
        let (mut bus, _) = with_discs("start", &names);
        let told = Notices::default().went_in(&mut bus, key, None);
        assert_eq!(told, ["D: Play CD. Ctrl+F4 chooses a disc"]);
        let (mut bus, _) = with_discs("start_alone", &["Game.iso", "Other.iso", "Game 2.iso"]);
        assert!(Notices::default().went_in(&mut bus, key, None).is_empty());
    }

    /// The other disc of a set that is in a drive of its own can't go in
    /// this one: the message at the start doesn't offer it, and Ctrl+F4 has
    /// the player pick one. A disc that only joined a drive's leaves it for
    /// the drive that is mounted from it.
    #[test]
    fn a_disc_in_another_drive_is_none_to_change_to() {
        let key = Some("Ctrl+F4");
        let names = ["Game (Disc 1).iso", "Game (Disc 2).iso"];
        let (mut bus, discs) = with_discs("two_drives", &names);
        let opts = crate::disk::MountOptions { kind: DriveKind::CdRom, ..Default::default() };
        bus.mount_drive(4, &discs[1], opts.clone(), true).unwrap();
        assert!(Notices::default().went_in(&mut bus, key, None).is_empty());
        bus.last_disc_drive = Some(3);
        assert_eq!(bus.next_disc(None), NextDisc::Choose(3));
        let why = bus.insert_disc(3, &discs[1], Picked::Offered).unwrap_err();
        assert!(why.ends_with("it is in drive E:"), "{why}");

        bus.unmount_drive(4).unwrap();
        assert!(matches!(bus.next_disc(None), NextDisc::Changed(_)));
        assert!(matches!(bus.next_disc(None), NextDisc::Changed(_)));
        assert_eq!(bus.disc_text(3).0, "D: disc 1 of 2");
        bus.mount_drive(4, &discs[1], opts, true).unwrap();
        assert_eq!(bus.disk.images(3).unwrap().0.len(), 1);
    }

    /// REMOUNT, COMMIT and the end of a game mount a drive again: the discs
    /// that joined its own are there again, with the same one in.
    #[test]
    fn a_drive_mounted_again_keeps_the_discs_that_joined() {
        let names = ["Game (Disc 1).iso", "Game (Disc 2).iso"];
        let (mut bus, discs) = with_discs("remount", &names);
        let mount = |bus: &Bus, drive: u8| bus.disk.drive_info(drive).unwrap().mount.unwrap();
        let asked = mount(&bus, 3);
        assert!(matches!(bus.next_disc(None), NextDisc::Changed(_)));
        bus.remount_drive(3, 5).unwrap();
        assert!(bus.disk.images(3).is_none());
        assert_eq!(bus.disc_text(5).0, "F: disc 2 of 2");
        assert_eq!((mount(&bus, 5).path, mount(&bus, 5).opts), (asked.path, asked.opts));

        // One that is gone can't go back in, which leaves the drive's own.
        let joined = bus.disk.joined(5).unwrap();
        let opts = mount(&bus, 5).opts;
        bus.mount_drive(5, &discs[0], opts, true).unwrap();
        std::fs::remove_file(&discs[1]).unwrap();
        assert!(bus.rejoin_discs(5, joined).is_err());
        assert_eq!(bus.disk.images(5).unwrap().0.len(), 1);
    }

    /// Ctrl+F4 changes the drive read last, also when the program reads its
    /// sectors through MSCDEX and no file.
    #[test]
    fn the_drive_whose_sectors_were_read_last_is_changed() {
        let (mut bus, discs) = with_discs("read_last", &["Myst.iso", "Riven.iso"]);
        let opts = crate::disk::MountOptions { kind: DriveKind::CdRom, ..Default::default() };
        bus.mount_drive(4, &discs[1], opts, true).unwrap();
        assert_eq!(bus.next_disc(None), NextDisc::Choose(4));
        bus.cd_read(3, 16, 1);
        assert_eq!(bus.next_disc(None), NextDisc::Choose(3));
    }

    /// A booter's floppies have no DOS file system, so BOOT mounts them by
    /// number: Ctrl+F4 changes those too.
    #[test]
    fn a_booters_floppies_are_changed_by_number() {
        let base = crate::test_dir::path("disc_sets").join("booter");
        std::fs::create_dir_all(&base).unwrap();
        for name in ["disk1.img", "disk2.img"] {
            std::fs::write(base.join(name), vec![0u8; 368_640]).unwrap();
        }
        let mut bus = Bus::new(base.clone());
        let first = crate::disk::numbered_drive(0);
        let opts = crate::disk::MountOptions { kind: DriveKind::Floppy, ..Default::default() };
        bus.mount_drive(first, &base.join("disk1.img"), opts, true).unwrap();
        assert!(matches!(bus.next_disc(None), NextDisc::Changed(_)));
        assert_eq!(bus.disc_text(first).0, "Disk 0: disk 2 of 2");
    }

    /// The images beside a floppy are opened to see what they are, a CD's
    /// with its subchannel file: it isn't offered for the floppy's drive.
    #[test]
    fn a_cds_files_beside_a_floppy_are_no_floppies() {
        let base = crate::test_dir::path("disc_sets").join("mixed");
        std::fs::create_dir_all(&base).unwrap();
        let disc = crate::cdrom::iso9660::primary_iso_disc();
        std::fs::write(base.join("Game.sub"), vec![0u8; disc.len() / 2048 * 96]).unwrap();
        std::fs::write(base.join("Game.img"), disc).unwrap();
        for name in ["Boot.img", "Save.img"] {
            std::fs::write(base.join(name), vec![0u8; 368_640]).unwrap();
        }
        let mut bus = Bus::new(base.clone());
        let first = crate::disk::numbered_drive(0);
        let opts = crate::disk::MountOptions {
            kind: DriveKind::Floppy,
            ..Default::default()
        };
        bus.mount_drive(first, &base.join("Boot.img"), opts, true)
            .unwrap();
        assert_eq!(bus.next_disc(None), NextDisc::Choose(first));
        let names: Vec<String> = bus
            .disc_choices(first, None)
            .iter()
            .map(|p| stem(p))
            .collect();
        assert_eq!(names, ["Save"]);
    }

    /// While a drive has a list, Ctrl+F4 changes no other, and no message
    /// says that it does.
    #[test]
    fn a_list_keeps_the_key_from_the_other_drives() {
        let names = ["Game (Disc 1).iso", "Game (Disc 2).iso", "A.iso", "B.iso"];
        let (mut bus, discs) = with_discs("list", &names);
        let opts = crate::disk::MountOptions {
            kind: DriveKind::CdRom,
            more_images: vec![discs[3].clone()],
            ..Default::default()
        };
        bus.mount_drive(4, &discs[2], opts, true).unwrap();
        let told = Notices::default().went_in(&mut bus, Some("Ctrl+F4"), None);
        assert_eq!(told, ["E: A, disc 1 of 2. Ctrl+F4 changes discs"]);
        assert!(matches!(bus.next_disc(None), NextDisc::Changed(_)));
        assert_eq!(bus.disk.images(3).unwrap().1, 0);
        assert_eq!(bus.disk.images(4).unwrap().1, 1);
    }

    /// Two drives have lists, and the next disc of one is gone: the player
    /// hears of that too, beside the disc that went in the other.
    #[test]
    fn a_disc_that_cannot_go_in_is_told_beside_one_that_did() {
        let names = ["A.iso", "B.iso", "C.iso", "D.iso"];
        let (mut bus, discs) = with_discs("one_fails", &names);
        for (drive, at) in [(3, 0), (4, 2)] {
            let opts = crate::disk::MountOptions {
                kind: DriveKind::CdRom,
                more_images: vec![discs[at + 1].clone()],
                ..Default::default()
            };
            bus.mount_drive(drive, &discs[at], opts, true).unwrap();
        }
        std::fs::remove_file(&discs[1]).unwrap();
        let NextDisc::Changed(lines) = bus.next_disc(None) else {
            panic!("both have lists");
        };
        let told = Notices::default().key_changed(&mut bus, lines, None, None);
        assert_eq!(told.len(), 2, "{told:?}");
        assert!(told[0].contains("B.iso"), "{told:?}");
        assert_eq!(told[1], "E: D, disc 2 of 2");
    }

    /// The settings window's Drives page can put a CD in the place of a
    /// floppy or hard disk image: that is no disc for the drive any more,
    /// and Ctrl+F4 goes round the CDs without it.
    #[test]
    fn a_drive_of_another_kind_keeps_no_discs() {
        let names = ["Game (Disc 1).iso", "Game (Disc 2).iso"];
        let (mut bus, discs) = with_discs("other_kind", &names);
        let spec = crate::makeimg::ImageSpec {
            preset: crate::makeimg::preset("fd_360kb"),
            ..Default::default()
        };
        let floppy = discs[0].with_file_name("data.img");
        let plan = crate::makeimg::plan(&spec).unwrap();
        crate::makeimg::write(&floppy, &plan, false).unwrap();
        let opts = |kind| crate::disk::MountOptions {
            kind,
            ..Default::default()
        };
        bus.mount_drive(3, &floppy, opts(DriveKind::Floppy), true)
            .unwrap();
        let before = bus.disk.discs(3).unwrap();
        bus.mount_drive(3, &discs[0], opts(DriveKind::CdRom), true)
            .unwrap();
        bus.keep_discs(3, &before);
        for wanted in [2, 1, 2] {
            assert!(matches!(bus.next_disc(None), NextDisc::Changed(_)));
            assert_eq!(bus.disc_text(3).0, format!("D: disc {wanted} of 2"));
        }
    }

    /// Without a disc image that could be changed, Ctrl+F4 says so.
    #[test]
    fn ctrl_f4_says_when_there_is_no_disc_to_change() {
        let (mut bus, _) = with_discs("folder", &["c/A.TXT"]);
        bus.unmount_drive(3).unwrap();
        assert_eq!(bus.next_disc(None), NextDisc::Nothing);
        assert_eq!(bus.no_disc_text(), "There is no CD or floppy image to change");
        let folder = crate::test_dir::path("disc_sets").join("folder/c");
        let opts = crate::disk::MountOptions { kind: DriveKind::CdRom, ..Default::default() };
        bus.mount_drive(3, &folder, opts, true).unwrap();
        assert_eq!(bus.next_disc(None), NextDisc::Nothing);
        let text = "D: is a folder or a real drive, and Ctrl+F4 only changes images";
        assert_eq!(bus.no_disc_text(), text);
    }
}
