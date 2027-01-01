//! `rust-dos make-config`: a configuration for a game, written where a
//! way of keeping games (a profile) wants it, from the game's folder and
//! what almanac.rust-dos.com says of the game.
//!
//! This module holds what needs no network: reading the game's folder
//! (its name and year from the folder's name, its disc images, the
//! installer on the first disc) and writing the files of each profile.
//! main_make_config.rs asks the almanac and puts the two together.
//!
//! The profiles:
//!
//! - `exo-layout` (also `exo`): a collection that follows the eXo
//!   layout, a popular convention for game collections. The game's files
//!   are in `<collection>/<year>/<Name (Year)>/`, with the disc images
//!   and `Game`, the folder that is C:; the configuration and a batch
//!   file that starts `Emulators/Rust-DOS/rust-dos.exe` with it go in
//!   `<collection>/!<name>/<year>/<Name (Year)>/`, with paths from there
//!   (`eXoWin9x/!win9x/1998/...` in the eXoWin9x collection).
//!   `exo_launchers_dir` says how a folder is recognised as the layout.
//! - `rust-dos`: a game profile in the `games` folder beside rust-dos's
//!   configuration file, with the game's disc images in a folder of their
//!   own and its `installed` folder there as C: (TUTORIALS.md's "Where the
//!   files go").
//! - `package`: `rust-dos.conf` in the game's folder, which makes the
//!   folder a game package (GAME-PACKAGES.md): it is C:, and what the
//!   installer writes goes to the saves folder. The libretro core loads
//!   such a folder, so this is the one for RetroArch, and for systems
//!   built on it (Batocera, ROCKNIX), whose DOS games are folders.

use crate::cdrom::image::CdImage;
use crate::cdrom::iso9660;
use crate::launch::{self, Launch};
use crate::memfs::Node;
use std::path::{Component, Path, PathBuf};

/// Where the configuration goes and how it names the game's files.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Profile {
    /// `exo-layout`, or `exo`: a collection that follows the eXo layout.
    Exo,
    RustDos,
    Package,
}

impl Profile {
    pub fn parse(name: &str) -> Option<Profile> {
        match name.to_ascii_lowercase().as_str() {
            "exo-layout" | "exo" => Some(Profile::Exo),
            "rust-dos" | "rustdos" => Some(Profile::RustDos),
            "package" | "retroarch" | "libretro" | "batocera" | "rocknix" => Some(Profile::Package),
            _ => None,
        }
    }

    /// The folder that is C: for the game whose folder is `game_dir`:
    /// `installed` if given, else `Game` in it for `exo` and `installed`
    /// for `rust-dos`. None for `package`, whose folder is C:.
    pub fn c_folder(self, game_dir: &Path, installed: Option<&Path>) -> Option<PathBuf> {
        match (installed, self) {
            (Some(installed), _) => Some(installed.to_path_buf()),
            (None, Profile::Exo) => Some(game_dir.join("Game")),
            (None, Profile::RustDos) => Some(game_dir.join("installed")),
            (None, Profile::Package) => None,
        }
    }

    /// The settings every game of the profile starts from, before the
    /// almanac's, for a game of `platform` (`dos`, `win16`, `win32`).
    pub fn base_settings(self, platform: &str) -> Vec<Setting> {
        let mut out = Vec::new();
        if self == Profile::Exo {
            // As the configurations of collections in this layout have
            // them: the collection's menu starts the game, so it
            // asks neither about updates nor about settings, and doesn't
            // take the screen.
            out.push(Setting::new("emulator", "version_check", "never"));
            out.push(Setting::new("emulator", "almanac_auto_lookup", "never"));
            out.push(Setting::new("emulator", "fullscreen", "false"));
        }
        if platform.starts_with("win") {
            let machine = (self == Profile::Exo).then_some("svga_toadforce");
            out.extend(
                crate::config::windows_profile_settings(machine)
                    .into_iter()
                    .map(|(key, value)| Setting::new("emulator", key, value)),
            );
            out.push(Setting::new("emulator", "builtin_windows", "true"));
        }
        out
    }
}

/// A setting of the configuration.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Setting {
    pub section: String,
    pub key: String,
    pub value: String,
}

impl Setting {
    pub fn new(section: &str, key: &str, value: &str) -> Setting {
        Setting { section: section.to_string(), key: key.to_string(), value: value.to_string() }
    }
}

/// `over` set over `base`: a key both have takes `over`'s value, in
/// `base`'s place. A setting under an old name (`config::OLD_NAMES`), as
/// the almanac gives it to a rust-dos before 1.11.0 and a configuration
/// made before the rename has it, is the setting of its current name, and
/// is written under that name: the profile has one line for it, which
/// sets it whichever layer named it how.
pub fn layer(base: Vec<Setting>, over: &[Setting]) -> Vec<Setting> {
    let mut out = base;
    for s in over {
        let key = crate::config::renamed(&s.section, &s.key);
        let same = |t: &Setting| {
            t.section.eq_ignore_ascii_case(&s.section)
                && crate::config::renamed(&t.section, &t.key).eq_ignore_ascii_case(key)
        };
        match out.iter_mut().find(|t| same(t)) {
            Some(t) => {
                t.key = key.to_string();
                t.value = s.value.clone();
            }
            None => out.push(Setting::new(&s.section, key, &s.value)),
        }
    }
    out
}

/// A game's name and year from its folder's name, as collections write
/// them: `Monster Truck Madness 2 (1998)`, `Fork in The Tale, A (1997)`.
/// The name keeps what is in other brackets (`(DVD)`); the year is that
/// of the last bracket, if it holds one.
pub fn name_and_year(folder: &str) -> (String, Option<i32>) {
    let folder = folder.trim();
    if let Some(open) = folder.rfind('(')
        && let Some(year) = folder[open + 1..].strip_suffix(')')
        && year.len() == 4
        && let Ok(year) = year.parse::<i32>()
        && (1970..=2100).contains(&year)
    {
        return (folder[..open].trim().to_string(), Some(year));
    }
    (folder.to_string(), None)
}

/// `name` as the almanac's search should get it: an article that a
/// collection moved to the end (`Fork in The Tale, A`) back in front, and
/// what is in brackets left out.
pub fn search_name(name: &str) -> String {
    let mut text = String::new();
    let mut depth = 0;
    for c in name.chars() {
        match c {
            '(' | '[' => depth += 1,
            ')' | ']' => depth -= 1,
            c if depth == 0 => text.push(c),
            _ => {}
        }
    }
    let text = text.split_whitespace().collect::<Vec<_>>().join(" ");
    for article in ["A", "An", "The"] {
        if let Some(rest) = text.strip_suffix(&format!(", {}", article)) {
            return format!("{} {}", article, rest);
        }
    }
    text
}

/// A name in the shape names are compared in: lower case, words of
/// letters and digits, as `search_name` gives it.
pub fn name_key(name: &str) -> String {
    search_name(name)
        .to_ascii_lowercase()
        .split(|c: char| !c.is_ascii_alphanumeric())
        .filter(|w| !w.is_empty())
        .collect::<Vec<_>>()
        .join(" ")
}

/// The extensions of the disc images a game's folder can have, the
/// descriptor's where a disc has several files, as `CdImage::open` reads
/// them. Where a disc has several of these by one name, the first in this
/// order is taken: the CUE sheet, as Redump's dumps have it, then the
/// other descriptors, the CHD, and the ISO, which holds the data track
/// alone.
pub const DISC_EXTENSIONS: &[&str] = &["cue", "ccd", "mds", "b6t", "b5t", "chd", "iso"];

/// The disc images in `dir`, by name: a CUE sheet, ISO, CHD or the
/// descriptor of another format, not the track files a descriptor names,
/// and one image of each disc.
pub fn discs_in(dir: &Path) -> Vec<PathBuf> {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return Vec::new();
    };
    let rank = |p: &Path| {
        let extension = p.extension()?.to_str()?;
        DISC_EXTENSIONS.iter().position(|d| d.eq_ignore_ascii_case(extension))
    };
    let mut found: Vec<(String, usize, PathBuf)> = entries
        .flatten()
        .map(|e| e.path())
        .filter_map(|p| {
            // By name first: only a disc image's file is looked up.
            let rank = rank(&p)?;
            if crate::host_guard::leads_to_other_share(&p) || !p.is_file() {
                return None;
            }
            let stem = p.file_stem()?.to_string_lossy().to_ascii_lowercase();
            Some((stem, rank, p))
        })
        .collect();
    // `Game.cue` beside `Game.ccd` or `Game.iso` is one disc written
    // twice: the first of its images in DISC_EXTENSIONS' order.
    found.sort_by(|a, b| (&a.0, a.1).cmp(&(&b.0, b.1)));
    found.dedup_by(|later, first| later.0 == first.0);
    let mut discs: Vec<PathBuf> = found.into_iter().map(|(_, _, p)| p).collect();
    discs.sort();
    discs
}

/// A disc image's files, as MSCDEX shows them.
struct DiscFiles {
    image: CdImage,
    volume: iso9660::IsoVolume,
}

impl DiscFiles {
    fn open(disc: &Path) -> Result<DiscFiles, String> {
        let _opening = crate::beside::Opening::as_around();
        let image = CdImage::open(disc)?;
        let volume = iso9660::read_volume(&image)?;
        Ok(DiscFiles { image, volume })
    }

    /// The file at `path`, from the disc's root, in any case or by its
    /// Joliet long names, as the path of DOS names the tree keeps.
    fn find(&self, path: &str) -> Option<String> {
        let parts: Vec<&str> = path.split('\\').filter(|p| !p.is_empty()).collect();
        let found = self.volume.files.resolve(&parts);
        matches!(self.volume.files.file(&found), Some(Node::Extent(_))).then_some(found)
    }

    /// The bytes of the file at the path `find` gave.
    fn read(&self, path: &str) -> Option<Vec<u8>> {
        let Some(Node::Extent(extent)) = self.volume.files.file(path) else {
            return None;
        };
        let mut bytes = vec![0; extent.size as usize];
        let n = self.image.read_extent(extent, 0, &mut bytes).ok()?;
        bytes.truncate(n);
        Some(bytes)
    }

    /// `almanac::platform_of` the program at the path `find` gave.
    fn platform(&self, path: &str) -> String {
        let platform = self.read(path).map_or("dos", |bytes| crate::almanac::platform_of(&bytes));
        platform.to_string()
    }
}

/// The installer on a disc, as a DOS path on the drive `letter`: the
/// first of [`disc_installers`]. With the program's platform
/// (`almanac::platform_of`).
pub fn disc_installer(disc: &Path, letter: char) -> Result<Option<(String, String)>, String> {
    Ok(disc_installers(disc, letter)?.into_iter().next())
}

/// The programs on a disc that may be its installer, as DOS paths on the
/// drive `letter`, each with its platform (`almanac::platform_of`): the
/// program its `AUTORUN.INF` opens, then `SETUP.EXE`, `INSTALL.EXE` and
/// the other installers at its root (`almanac::is_installer`), each once.
/// The program `AUTORUN.INF` opens is often a menu that starts the setup
/// (Enemy Infestation's `AUTO.EXE`), so the others are there to pick
/// from. The paths are in the DOS names that MSCDEX shows, whatever case
/// or long names `AUTORUN.INF` writes.
pub fn disc_installers(disc: &Path, letter: char) -> Result<Vec<(String, String)>, String> {
    let files = DiscFiles::open(disc)?;
    let autorun = files
        .find("AUTORUN.INF")
        .and_then(|inf| files.read(&inf))
        .and_then(|inf| autorun_open(&String::from_utf8_lossy(&inf)))
        .and_then(|path| files.find(&path));
    let root: Vec<String> = files
        .volume
        .files
        .list("")
        .into_iter()
        .filter(|(_, node)| node.is_some())
        .map(|(name, _)| name.to_string())
        .collect();
    let pick = |wanted: &str| root.iter().find(|n| n.eq_ignore_ascii_case(wanted)).cloned();
    let others = root.iter().filter(|n| {
        let lower = n.to_ascii_lowercase();
        lower.ends_with(".exe") && crate::almanac::is_installer(&lower)
    });
    let mut programs: Vec<String> = Vec::new();
    let candidates = autorun
        .into_iter()
        .chain(pick("SETUP.EXE"))
        .chain(pick("INSTALL.EXE"))
        .chain(others.cloned());
    for program in candidates {
        if !programs.iter().any(|p| p.eq_ignore_ascii_case(&program)) {
            programs.push(program);
        }
    }
    Ok(programs
        .into_iter()
        .map(|path| {
            let platform = files.platform(&path);
            let path = format!("{}:\\{}", letter.to_ascii_uppercase(), path.to_ascii_uppercase());
            (path, platform)
        })
        .collect())
}

/// The platform (`almanac::platform_of`) of the program `path` names on
/// a disc that is the drive `letter`, as `disc_installer` gives an
/// installer's. None when `path` is on another drive or the disc doesn't
/// have it.
pub fn disc_program_platform(
    disc: &Path,
    letter: char,
    path: &str,
) -> Result<Option<String>, String> {
    let Some((drive, rest)) = path.split_once(':') else {
        return Ok(None);
    };
    if !drive.eq_ignore_ascii_case(&letter.to_string()) {
        return Ok(None);
    }
    let files = DiscFiles::open(disc)?;
    Ok(files.find(rest).map(|found| files.platform(&found)))
}

/// The program `[autorun]`'s `open=` names, as a path from the disc's
/// root without its arguments.
pub fn autorun_open(inf: &str) -> Option<String> {
    let mut in_autorun = false;
    for line in inf.lines() {
        let line = line.trim();
        if let Some(name) = line.strip_prefix('[').and_then(|l| l.strip_suffix(']')) {
            in_autorun = name.trim().eq_ignore_ascii_case("autorun");
            continue;
        }
        let Some((key, value)) = line.split_once('=') else { continue };
        if !in_autorun || !key.trim().eq_ignore_ascii_case("open") {
            continue;
        }
        let value = value.trim();
        let program = match value.strip_prefix('"') {
            Some(rest) => rest.split('"').next().unwrap_or(""),
            None => value.split_whitespace().next().unwrap_or(""),
        };
        let program = program.trim_start_matches(['\\', '/']).replace('/', "\\");
        if !program.is_empty() {
            return Some(program.to_ascii_uppercase());
        }
    }
    None
}

/// What the configuration says: everything found of the game.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Game {
    pub name: String,
    pub year: Option<i32>,
    pub publisher: Option<String>,
    /// The disc images, host paths, in drive D:'s order.
    pub discs: Vec<PathBuf>,
    /// The folder that is C:; None where the profile makes the game's
    /// folder C: (a package).
    pub installed: Option<PathBuf>,
    pub settings: Vec<Setting>,
    /// `[game]` lines of the configuration that was there, which the
    /// profile doesn't write itself: its uuid, notes, manuals, `os=`.
    pub game_extra: Vec<Setting>,
    /// `[autoexec]` lines that run before what starts the game.
    pub setup: Vec<String>,
    /// What starts the game.
    pub start: Start,
    /// Comment lines for the top of the file, without their `#`.
    pub comments: Vec<String>,
}

/// How the game starts.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum Start {
    /// A `[launch]` section.
    Launch(Launch),
    /// Only the installer, a DOS path: the game's program isn't known.
    Installer(String),
    /// `[autoexec]` lines as a configuration had them, for a game that
    /// starts in a way `[launch]` can't say.
    Autoexec(Vec<String>),
    /// Nothing known: the prompt at C:.
    #[default]
    Prompt,
}

/// A file to write: its path and its text.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct File {
    pub path: PathBuf,
    pub text: String,
}

/// Write `files`, and make the folder that is C: (`c_folder`), calling
/// `each` with each file written. A file that is there already is an
/// error unless `force`, and then nothing is written.
pub fn write(
    files: &[File],
    c_folder: Option<&Path>,
    force: bool,
    mut each: impl FnMut(&Path),
) -> Result<(), String> {
    for file in files {
        if file.path.exists() && !force {
            return Err(format!("{} is there already: --force replaces it", file.path.display()));
        }
    }
    if let Some(folder) = c_folder {
        std::fs::create_dir_all(folder).map_err(|e| format!("{}: {}", folder.display(), e))?;
    }
    for file in files {
        if let Some(parent) = file.path.parent() {
            std::fs::create_dir_all(parent).map_err(|e| format!("{}: {}", parent.display(), e))?;
        }
        std::fs::write(&file.path, &file.text)
            .map_err(|e| format!("{}: {}", file.path.display(), e))?;
        each(&file.path);
    }
    Ok(())
}

/// The collections of the eXo layout's best-known tree, by their names,
/// with the `!` folder that holds each one's launchers. A collection of
/// one of these names is taken as the layout without looking inside it;
/// any other is recognised by its structure ([`exo_launchers_dir`]).
const EXO_COLLECTIONS: [(&str, &str); 3] =
    [("eXoDOS", "!dos"), ("eXoWin3x", "!win3x"), ("eXoWin9x", "!win9x")];

/// The `!` folder of the collection named `collection`, when the name is
/// one of [`EXO_COLLECTIONS`] (in any case).
fn exo_collection_launchers(collection: &str) -> Option<&'static str> {
    EXO_COLLECTIONS
        .iter()
        .find(|(name, _)| name.eq_ignore_ascii_case(collection))
        .map(|&(_, launchers)| launchers)
}

/// Whether `name` is one of [`EXO_COLLECTIONS`].
pub(crate) fn is_exo_collection(name: &str) -> bool {
    exo_collection_launchers(name).is_some()
}

/// The name of the folder or file `path`.
fn file_name_of(path: &Path) -> Option<String> {
    Some(path.file_name()?.to_string_lossy().to_string())
}

/// The folder that has the configuration and batch file of the game whose
/// folder is `game_dir` in a collection that follows the eXo layout, and
/// the name of that game folder. The layout keeps a game's files in
/// `<collection>\<year>\<game>`, with `<year>` four digits, and its
/// launchers in `<collection>\!<name>\<year>\<game>`, a folder that holds
/// `<game>.conf` or `<game>.bat`.
///
/// A collection named as one of [`EXO_COLLECTIONS`] gives that path for
/// its own `!` folder, whether the folder is there yet or not. Any other
/// collection is in the layout when exactly one of its folders whose name
/// starts with `!` has the game's launcher folder, holding one of those
/// files under the exact names that make-config reads and writes. Else
/// the error says why `game_dir` isn't taken: it isn't in a year folder,
/// or no `!` folder, or several, have its launchers.
fn exo_launchers_dir(game_dir: &Path) -> Result<(PathBuf, String), String> {
    let shape = || {
        format!(
            "{} isn't a game's folder in a collection that follows the eXo layout: \
             <collection>\\<year>\\<game>, with <game>.conf or <game>.bat in \
             <collection>\\!<name>\\<year>\\<game>, or a folder in a collection's \
             ! folder with a dosbox.conf and the batch file that starts it",
            game_dir.display()
        )
    };
    let folder = file_name_of(game_dir).ok_or_else(shape)?;
    let year_dir = game_dir.parent().ok_or_else(shape)?;
    let year = file_name_of(year_dir).ok_or_else(shape)?;
    if year.len() != 4 || !year.bytes().all(|b| b.is_ascii_digit()) {
        return Err(shape());
    }
    let collection_dir = year_dir.parent().ok_or_else(shape)?;
    // The tree's root, where the batch file finds Rust-DOS.
    collection_dir.parent().ok_or_else(shape)?;
    let collection = file_name_of(collection_dir).ok_or_else(shape)?;
    if let Some(launchers) = exo_collection_launchers(&collection) {
        return Ok((collection_dir.join(launchers).join(&year).join(&folder), folder));
    }
    // The names `exo_conf_path` and `exo_files` read and replace. Where
    // the file system keeps case apart, a `g.CONF` beside them isn't
    // the `G.conf` they would read, so it doesn't count.
    let launcher_files = [format!("{}.conf", folder), format!("{}.bat", folder)];
    let found: Vec<PathBuf> = std::fs::read_dir(collection_dir)
        .map_err(|e| format!("{}: {}", collection_dir.display(), e))?
        .flatten()
        .map(|e| e.path())
        .filter(|p| file_name_of(p).is_some_and(|n| n.starts_with('!')) && p.is_dir())
        .map(|p| p.join(&year).join(&folder))
        .filter(|l| launcher_files.iter().any(|f| l.join(f).is_file()))
        .collect();
    match found.as_slice() {
        [launchers] => Ok((launchers.clone(), folder)),
        [] => Err(shape()),
        several => {
            let list: Vec<String> = several.iter().map(|l| l.display().to_string()).collect();
            Err(format!(
                "{}: more than one folder of {} has the game's launchers, so which to \
                 replace isn't known: {}",
                game_dir.display(),
                collection_dir.display(),
                list.join(", ")
            ))
        }
    }
}

/// `to` as a path from the folder `from`, with forward slashes: both
/// absolute, on the same drive.
pub fn relative(from: &Path, to: &Path) -> Option<String> {
    let from: Vec<Component> = from.components().collect();
    let to: Vec<Component> = to.components().collect();
    if from.first() != to.first() {
        return None;
    }
    let common = from.iter().zip(&to).take_while(|(a, b)| a == b).count();
    let mut parts: Vec<String> = vec!["..".to_string(); from.len() - common];
    parts.extend(to[common..].iter().map(|c| c.as_os_str().to_string_lossy().to_string()));
    Some(parts.join("/"))
}

/// A path as a `[drives]` line writes it: in quotes when it has a space.
fn quoted(path: &str) -> String {
    if path.contains(' ') { format!("\"{}\"", path) } else { path.to_string() }
}

/// `text` on one line, each run of white space one space: what the
/// almanac's players wrote can hold line breaks, which would start new
/// lines, and sections, in the configuration.
fn one_line(text: &str) -> String {
    crate::games::one_line(text).unwrap_or_default()
}

/// The configuration's text: the comments, `[game]` with `game_lines`,
/// the settings by section, `[drives]` with `drives`, and what starts the
/// game.
pub fn text(game: &Game, game_lines: &[String], drives: &[(String, String)]) -> String {
    let mut out = String::new();
    for line in &game.comments {
        out.push_str(&format!("# {}\n", one_line(line)));
    }
    if !game.comments.is_empty() {
        out.push('\n');
    }
    if !game_lines.is_empty() {
        out.push_str("[game]\n");
        for line in game_lines {
            out.push_str(&one_line(line));
            out.push('\n');
        }
        out.push('\n');
    }
    let mut sections: Vec<&str> = Vec::new();
    for s in &game.settings {
        if !sections.iter().any(|t| t.eq_ignore_ascii_case(&s.section)) {
            sections.push(&s.section);
        }
    }
    for section in sections {
        out.push_str(&format!("[{}]\n", one_line(section)));
        for s in game.settings.iter().filter(|s| s.section.eq_ignore_ascii_case(section)) {
            out.push_str(&format!("{}={}\n", one_line(&s.key), one_line(&s.value)));
        }
        out.push('\n');
    }
    if !drives.is_empty() {
        out.push_str("[drives]\n");
        for (letter, line) in drives {
            let line = crate::config::on_its_line(line);
            out.push_str(&format!("{}={}\n", letter, line));
        }
        out.push('\n');
    }
    if !game.setup.is_empty() {
        out.push_str("[autoexec]\n");
        for line in &game.setup {
            out.push_str(line);
            out.push('\n');
        }
        out.push('\n');
    }
    match &game.start {
        Start::Launch(launch) => out.push_str(&launch.to_section()),
        Start::Installer(installer) => {
            for line in INSTALLER_ONLY_NOTE {
                out.push_str(line);
                out.push('\n');
            }
            out.push_str("[autoexec]\n");
            for line in installer_commands(&crate::config::on_its_line(installer)) {
                out.push_str(&line);
                out.push('\n');
            }
            out.push('\n');
        }
        Start::Autoexec(lines) => {
            out.push_str("[autoexec]\n");
            for line in lines {
                out.push_str(line);
                out.push('\n');
            }
            out.push('\n');
        }
        Start::Prompt => {}
    }
    while out.ends_with("\n\n") {
        out.pop();
    }
    out
}

/// The commands that run the installer at `installer`, a DOS path, from
/// its folder.
fn installer_commands(installer: &str) -> Vec<String> {
    let probe = Launch { game: installer.to_string(), ..Launch::default() };
    probe.commands()
}

/// The comment a profile that only runs the installer has before its
/// `[autoexec]`, which `with_launch` takes out with those lines.
const INSTALLER_ONLY_NOTE: [&str; 3] = [
    "# The game's program isn't known yet: after the install, put it in",
    "# a [launch] section, with installer= this one, in place of these",
    "# lines.",
];

/// What a profile `text` runs while the game's program isn't known: the
/// `[autoexec]` lines that set the machine up, as they are written, and
/// the installer, a DOS path. That is a profile with a `[launch]` that has
/// an installer and no game, or one that make-config wrote
/// (`Start::Installer`), with the comment that says so. None for any other
/// profile, as lines that start a game look the same as those that start
/// an installer.
pub fn installer_only(text: &str) -> Option<(Vec<String>, String)> {
    if let Some(launch) = launch_without_game(text) {
        return Some((crate::config::autoexec_lines(text), launch.installer?));
    }
    let noted: Vec<&str> = text.lines().map(str::trim_end).collect();
    if !noted.windows(INSTALLER_ONLY_NOTE.len()).any(|w| w == INSTALLER_ONLY_NOTE.as_slice()) {
        return None;
    }
    let lines = crate::config::autoexec_lines(text);
    let written: Vec<usize> = (0..lines.len()).filter(|&i| !lines[i].trim().is_empty()).collect();
    let [.., drive, cd, program] = written[..] else {
        return None;
    };
    // Undo the batch escaping in Launch::commands before checking
    // that the reconstructed path produces the same commands.
    let unquoted = |s: &str| s.trim().trim_matches('"').replace("%%", "%");
    let folder = unquoted(lines[cd].trim().get(3..).filter(|_| first_word(&lines[cd]) == "CD")?);
    let name = lines[program].trim();
    let name = match first_word(name).as_str() {
        "CALL" => unquoted(after_first_word(name)),
        _ => unquoted(name),
    };
    let folder = folder.trim_end_matches('\\');
    let path = launch::dos_path(&format!("{}{}\\{}", lines[drive].trim(), folder, name)).ok()?;
    // Older versions wrote a program named after a built-in (`MORE.EXE`)
    // without the quotes it needs.
    let bare = |s: &str| s.trim().replace('"', "");
    let same = installer_commands(&path)
        .iter()
        .zip([drive, cd, program])
        .all(|(made, i)| bare(made).eq_ignore_ascii_case(&bare(&lines[i])));
    // Lines before them that start something else are commands of the
    // player's own.
    if !same || !lines[..drive].iter().all(|l| is_setup_line(l)) {
        return None;
    }
    // With setup lines, `text` writes the comment between them and the
    // installer's, in the [autoexec] section they are in.
    let mut setup = lines[..drive].to_vec();
    let note = INSTALLER_ONLY_NOTE.len();
    if let Some(at) = setup.windows(note).position(|w| {
        w.iter().zip(INSTALLER_ONLY_NOTE).all(|(line, said)| line.trim_end() == said)
    }) {
        setup.drain(at..at + note);
    }
    while setup.last().is_some_and(|l| l.trim().is_empty()) {
        setup.pop();
    }
    Some((setup, path))
}

/// The `[launch]` of `text` if it reads and names an installer and no game.
fn launch_without_game(text: &str) -> Option<Launch> {
    let (launch, _, errors) = launch::parse(&launch_lines(text));
    launch.filter(|l| l.game.is_empty() && errors.is_empty())
}

/// The lines of the `[launch]` of `text`, as `launch::parse` takes them.
fn launch_lines(text: &str) -> Vec<(String, String)> {
    entries(text)
        .into_iter()
        .filter(|s| s.section == "launch")
        .map(|s| (s.key.to_ascii_lowercase(), s.value))
        .collect()
}

/// `text`, whose `[launch]` is `had`, which names no game
/// (`launch_without_game`), with the program of `launch` in it, and its
/// folder and arguments where the section gives none. Its other lines, the
/// installer and the patches among them, stay as the player wrote them. A
/// program from the almanac gets `GAME_FROM_ALMANAC` above it.
fn with_game(text: &str, had: &Launch, launch: &Launch, from_almanac: bool) -> LaunchFit {
    let mut given = vec![("game", launch.game.as_str())];
    for (key, has, value) in [
        ("folder", &had.folder, &launch.folder),
        ("args", &had.args, &launch.args),
    ] {
        if let (None, Some(value)) = (has, value) {
            given.push((key, value));
        }
    }
    let mut lines: Vec<String> = Vec::new();
    let (mut inside, mut put) = (false, false);
    for line in text.lines() {
        let trimmed = line.trim();
        if trimmed.starts_with('[') && trimmed.ends_with(']') {
            inside = trimmed.eq_ignore_ascii_case("[launch]");
            lines.push(line.to_string());
            if inside && !put {
                put = true;
                if from_almanac {
                    lines.push(GAME_FROM_ALMANAC.to_string());
                }
                let own = |(key, value): &(&str, &str)| {
                    format!("{}={}", key, crate::config::on_its_line(value))
                };
                lines.extend(given.iter().map(own));
            }
            continue;
        }
        // The empty lines of what is given now.
        let key = line.split_once('=').map_or("", |(key, _)| key.trim());
        if !inside || !given.iter().any(|(k, _)| key.eq_ignore_ascii_case(k)) {
            lines.push(line.to_string());
        }
    }
    let mut out = lines.join("\n");
    out.push('\n');
    let (_, _, errors) = launch::parse(&launch_lines(&out));
    if errors.is_empty() {
        LaunchFit::Added(out)
    } else {
        LaunchFit::Unreadable(errors.join("; "))
    }
}

/// How `with_launch` left a profile.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum LaunchFit {
    /// The profile's text with the `[launch]` in it.
    Added(String),
    /// It has a `[launch]` of its own, which stays.
    HasLaunch,
    /// Its `[autoexec]` starts the game, or does something else that a
    /// `[launch]` after it would run into.
    OwnCommands,
    /// The launch, with the installer the profile gives it, wouldn't read
    /// as a `[launch]` (`launch_problem`), or a `patch=` line that it
    /// would keep doesn't: why. The profile stays as it is.
    Unreadable(String),
}

/// The comment line in the `[launch]` that `with_launch` writes, by which
/// it knows that section for its own: the next almanac launch takes its
/// place, so that fetching another game mends a wrong pick. A player who
/// takes the line out keeps the section as theirs.
const FROM_ALMANAC: &str =
    "# From the almanac: the next fetch replaces this section while this line is here";

/// The comment line above the `game=` that `with_launch` puts into a
/// `[launch]` of the player's that had none. The next almanac launch takes
/// the place of these two lines, and the rest of the section stays.
const GAME_FROM_ALMANAC: &str =
    "# From the almanac: the next fetch replaces this game= while this line is here";

/// The profile `text` with `launch` as its `[launch]`: added when its
/// `[autoexec]` has nothing that starts a program, and in place of the
/// lines that only run the installer (`installer_only`), or of a
/// `[launch]` that `with_launch` wrote, whose installer it takes when
/// `launch` has none, and whose patches, which the player may have added,
/// it keeps. A `[launch]` that has an installer and no game yet, or one
/// that `with_launch` gave its game, gets the game's program (`with_game`).
/// Another `[launch]` there already, even one with a mistake, stays, and so
/// do commands that start the game in a way of their own.
pub fn with_launch(text: &str, launch: &Launch) -> LaunchFit {
    put_launch(text, launch, true)
}

/// The profile `text`, which only runs the installer (`installer_only`),
/// with `launch`, the program the player picked after the install, as
/// `with_launch` puts it there. The section is the player's: no fetch
/// from the almanac replaces it.
pub fn finish_install(text: &str, launch: &Launch) -> LaunchFit {
    put_launch(text, launch, false)
}

fn put_launch(text: &str, launch: &Launch, from_almanac: bool) -> LaunchFit {
    // A byte order mark would hide a header on the first line.
    let text = text.strip_prefix('\u{FEFF}').unwrap_or(text);
    let mut launch = launch.clone();
    let fetched = without_fetched_launch(text);
    let text = match &fetched {
        Some(rest) => {
            let had = match launch_setup(text) {
                Ok(had) => had,
                Err(problem) => return LaunchFit::Unreadable(problem),
            };
            launch.installer = launch.installer.or(had.installer.clone());
            launch.keep_setup(&had);
            rest.as_str()
        }
        None if text
            .lines()
            .any(|l| l.trim().eq_ignore_ascii_case("[launch]")) =>
        {
            let earlier = without_fetched_game(text).filter(|_| from_almanac);
            let text = earlier.as_deref().unwrap_or(text);
            return match launch_without_game(text) {
                Some(had) => with_game(text, &had, &launch, from_almanac),
                None => LaunchFit::HasLaunch,
            };
        }
        None => text,
    };
    let lines = crate::config::autoexec_lines(text);
    let setup = match installer_only(text) {
        Some((setup, installer)) => {
            launch.installer = launch.installer.or(Some(installer));
            setup
        }
        None if lines.iter().all(|l| is_setup_line(l)) => lines.clone(),
        None => return LaunchFit::OwnCommands,
    };
    // A program without its extension can't take the installer the
    // profile gives it: its install test would never find it.
    if let Some(problem) = launch_problem(&launch) {
        return LaunchFit::Unreadable(problem);
    }
    let mut out = crate::config::with_autoexec(text, &setup);
    if setup.iter().all(|l| l.trim().is_empty()) {
        out = crate::games::without_sections(&out, &["autoexec"]);
    }
    // The comment that said the game's program wasn't known.
    let mut kept: Vec<&str> = out.lines().collect();
    let note = INSTALLER_ONLY_NOTE.len();
    if let Some(at) = kept.windows(note).position(|w| {
        w.iter().zip(INSTALLER_ONLY_NOTE).all(|(line, said)| line.trim_end() == said)
    }) {
        kept.drain(at..at + note);
    }
    let mut out = kept.join("\n");
    while out.ends_with('\n') {
        out.pop();
    }
    if !out.is_empty() {
        out.push_str("\n\n");
    }
    let section = launch.to_section();
    let (header, rest) = section.split_once('\n').unwrap_or((&section, ""));
    match from_almanac {
        true => out.push_str(&format!("{}\n{}\n{}", header, FROM_ALMANAC, rest)),
        false => out.push_str(&section),
    }
    LaunchFit::Added(out)
}

/// `text` without the `[launch]` that `with_launch` wrote into it, which
/// holds `FROM_ALMANAC`. None when `text` has no such section, or has
/// another `[launch]` too.
fn without_fetched_launch(text: &str) -> Option<String> {
    let lines: Vec<&str> = text.lines().collect();
    let is_header = |l: &str| l.trim().starts_with('[') && l.trim().ends_with(']');
    let launches: Vec<usize> = (0..lines.len())
        .filter(|&i| lines[i].trim().eq_ignore_ascii_case("[launch]"))
        .collect();
    let [at] = launches[..] else {
        return None;
    };
    let end = (at + 1..lines.len())
        .find(|&i| is_header(lines[i]))
        .unwrap_or(lines.len());
    let section = &lines[at + 1..end];
    if !section.iter().any(|l| l.trim() == FROM_ALMANAC) {
        return None;
    }
    let mut kept = lines[..at].to_vec();
    kept.extend(&lines[end..]);
    Some(kept.join("\n"))
}

/// `text` without the `game=` that `with_launch` put into the player's
/// `[launch]`, and the comment above it (`GAME_FROM_ALMANAC`). None when it
/// has no such comment.
fn without_fetched_game(text: &str) -> Option<String> {
    let mut lines: Vec<&str> = text.lines().collect();
    let at = lines.iter().position(|l| l.trim() == GAME_FROM_ALMANAC)?;
    lines.remove(at);
    let next = lines.get(at).and_then(|line| line.split_once('='));
    if next.is_some_and(|(key, _)| key.trim().eq_ignore_ascii_case("game")) {
        lines.remove(at);
    }
    Some(lines.join("\n"))
}

/// What the `[launch]` of `text` has of the installer and the patches, for
/// the section that takes its place, whatever else is wrong with it. An
/// error for a `patch=` line that doesn't read (`launch::setup_of`).
pub fn launch_setup(text: &str) -> Result<Launch, String> {
    launch::setup_of(&launch_lines(text))
}

/// What keeps `launch` from reading back as a `[launch]` section, as
/// `launch::parse` says it: a program without its extension, given an
/// installer or a patch, whose commands can't find the file. None when it
/// reads.
pub fn launch_problem(launch: &Launch) -> Option<String> {
    let lines: Vec<(String, String)> = launch
        .to_section()
        .lines()
        .filter_map(|l| l.split_once('='))
        .map(|(key, value)| (key.to_string(), value.to_string()))
        .collect();
    let (_, _, errors) = launch::parse(&lines);
    (!errors.is_empty()).then(|| errors.join("; "))
}

/// Whether the `[autoexec]` line `line` only sets the machine up, with
/// nothing that starts a program: a blank line, a comment, or one of
/// DOS's own commands that `split_autoexec` keeps before a start.
fn is_setup_line(line: &str) -> bool {
    let t = line.trim();
    t.is_empty()
        || t.starts_with('#')
        || t.starts_with(';')
        || matches!(
            first_word(t).as_str(),
            "REM" | "SET" | "PATH" | "MOUNT" | "IMGMOUNT" | "CLS" | "ECHO" | "PROMPT"
        )
}

/// The drive line of the disc images `discs`, paths as `path` writes them.
fn disc_line(discs: &[PathBuf], path: impl Fn(&Path) -> String) -> Option<String> {
    if discs.is_empty() {
        return None;
    }
    let images: Vec<String> = discs.iter().map(|d| quoted(&path(d))).collect();
    Some(format!("{} cdrom", images.join(" ")))
}

/// The `key=value` lines of a configuration's text, in its order, but
/// those of `[autoexec]`, with their sections in lower case.
fn entries(text: &str) -> Vec<Setting> {
    let text = text.strip_prefix('\u{FEFF}').unwrap_or(text);
    let mut section = String::new();
    let mut out = Vec::new();
    for line in text.lines() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') || line.starts_with(';') {
            continue;
        }
        if let Some(name) = line.strip_prefix('[').and_then(|l| l.strip_suffix(']')) {
            section = name.trim().to_ascii_lowercase();
            continue;
        }
        if matches!(section.as_str(), "" | "autoexec") {
            continue;
        }
        if let Some((key, value)) = line.split_once('=') {
            out.push(Setting::new(&section, key.trim(), value.trim()));
        }
    }
    out
}

/// The settings of a configuration's text, in its order: every
/// `key=value` line but those of `[game]`, `[drives]`, `[autoexec]` and
/// `[launch]`, which say what game it is and how it starts.
pub fn settings_of(text: &str) -> Vec<Setting> {
    let mut out = entries(text);
    out.retain(|s| !matches!(s.section.as_str(), "game" | "drives" | "launch"));
    out
}

/// The `[game]` lines of a configuration's text that a profile doesn't
/// write itself: all but `name`, `year` and `publisher`, which
/// make-config takes from the folder and the almanac.
pub fn game_settings_of(text: &str) -> Vec<Setting> {
    let mut out = entries(text);
    out.retain(|s| {
        s.section == "game"
            && !["name", "year", "publisher"].iter().any(|k| s.key.eq_ignore_ascii_case(k))
    });
    out
}

/// `[autoexec]` lines split into what sets the machine up and what starts
/// the game, which a `[launch]` says.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Split {
    /// The lines before the start, as they were written: `SET`, `PATH`,
    /// `MOUNT`, a memory manager.
    pub setup: Vec<String>,
    pub launch: Launch,
}

/// The first word of a command line, in upper case, without the `@` that
/// hides it.
fn first_word(line: &str) -> String {
    line.trim().trim_start_matches('@').split_whitespace().next().unwrap_or("").to_ascii_uppercase()
}

/// The words of `line`, split at white space outside double quotes,
/// without their quotes: `"C:\Program Files\A.EXE" -x` is
/// `C:\Program Files\A.EXE` and `-x`.
fn quoted_words(line: &str) -> Vec<String> {
    let mut words = Vec::new();
    let mut word: Option<String> = None;
    let mut quoted = false;
    for c in line.chars() {
        match c {
            '"' => {
                quoted = !quoted;
                word.get_or_insert_default();
            }
            c if c.is_whitespace() && !quoted => words.extend(word.take()),
            c => word.get_or_insert_default().push(c),
        }
    }
    words.extend(word);
    words
}

/// The rest of `line` after its first word, as `quoted_words` finds that
/// word, and as it is written: quotes and the spaces between them kept.
/// `"Run Me.exe" -name "A  B"` is `-name "A  B"`.
fn after_first_word(line: &str) -> &str {
    let line = line.trim_start();
    let mut quoted = false;
    for (i, c) in line.char_indices() {
        match c {
            '"' => quoted = !quoted,
            c if c.is_whitespace() && !quoted => return line[i..].trim(),
            _ => {}
        }
    }
    ""
}

/// The program that the command `line` starts, as `quoted_words` gives a
/// word, and its arguments as they are written. The program's name ends
/// at a `/` after its extension too, as DOS reads `SETUP.EXE/S`.
fn program_and_args(line: &str) -> (String, &str) {
    let line = line.trim_start();
    let upper = line.to_ascii_uppercase();
    let word = line.len() - line.trim_start_matches(|c: char| !c.is_whitespace()).len();
    let switch = [".EXE/", ".COM/", ".BAT/"].iter().filter_map(|e| upper.find(e)).min();
    match switch.map(|at| at + ".EXE".len()).filter(|&at| at < word && !line.starts_with('"')) {
        Some(at) => (line[..at].to_string(), line[at..].trim()),
        None => {
            let name = quoted_words(line).into_iter().next().unwrap_or_default();
            (name, after_first_word(line))
        }
    }
}

/// Whether the argument `word` looks like a file named from the current
/// drive or folder: `ANSWERS.INI` or `\SETUP\A.INI`, and no switch or full
/// path.
fn names_from_here(word: &str) -> bool {
    !word.starts_with(['/', '-'])
        && word.as_bytes().get(1) != Some(&b':')
        && word.contains(['.', '\\'])
}

/// Whether `line` only changes the drive or folder, or the screen: the
/// lines between an install test and the program, or before the test.
fn positions(line: &str) -> bool {
    let word = first_word(line);
    let drive = word.len() == 2 && word.ends_with(':') && word.as_bytes()[0].is_ascii_alphabetic();
    let line = line.trim().trim_start_matches('@');
    (drive && line.split_whitespace().count() == 1)
        || matches!(word.as_str(), "CD" | "CHDIR" | "CLS")
        || word.starts_with("CD\\")
        || line.eq_ignore_ascii_case("echo off")
}

/// The current drive and each drive's folder (from its root, no
/// backslash first) as commands change them.
#[derive(Clone)]
struct Place {
    drive: char,
    folders: std::collections::HashMap<char, String>,
}

impl Place {
    fn new() -> Place {
        Place { drive: 'Z', folders: std::collections::HashMap::new() }
    }

    /// The place after `line`.
    fn after(&mut self, line: &str) {
        let line = line.trim().trim_start_matches('@');
        let word = first_word(line);
        // A folder may be in quotes, whole or in part, as COMMAND.COM in
        // Windows 95 and 98 takes it (`CD "\Program Files\Game"`), and
        // keeps the spaces between them as they are.
        let rest = after_first_word(line).replace('"', "");
        if word.len() == 2 && word.ends_with(':') && rest.is_empty() {
            self.drive = word.as_bytes()[0] as char;
        } else if word == "MOUNT" || word == "IMGMOUNT" {
            if let Some(letter) = rest.chars().next().filter(char::is_ascii_alphabetic) {
                self.folders.remove(&letter.to_ascii_uppercase());
            }
        } else if word == "CD" || word == "CHDIR" || word.starts_with("CD\\") {
            let target = match word.strip_prefix("CD") {
                Some(t) if !t.is_empty() => t.to_string(),
                _ => rest,
            };
            let target = target.trim().replace('/', "\\").to_ascii_uppercase();
            let (drive, target) = match target.as_bytes() {
                [d, b':', ..] => ((*d as char).to_ascii_uppercase(), target[2..].to_string()),
                _ => (self.drive, target),
            };
            // `CD` and `CD C:` only show the folder: they don't move.
            if target.is_empty() {
                return;
            }
            let folder = self.folders.entry(drive).or_default();
            *folder = match target.strip_prefix('\\') {
                Some(absolute) => walk("", absolute),
                None => walk(folder, &target),
            };
        }
    }

    /// The full path of the program `name` from here, with its `.` and
    /// `..` folders followed: `..\CDRUN` from `C:\PREH` is `C:\CDRUN`,
    /// and so is `C:\PREH\..\CDRUN`.
    fn path(&self, name: &str) -> String {
        let name = name.to_ascii_uppercase().replace('/', "\\");
        let (drive, name) = match name.as_bytes() {
            [d, b':', ..] => (*d as char, &name[2..]),
            _ => (self.drive, name.as_str()),
        };
        let (folder, name) = match name.strip_prefix('\\') {
            Some(absolute) => ("", absolute),
            None => (self.folders.get(&drive).map_or("", String::as_str), name),
        };
        let (up, name) = name.rsplit_once('\\').unwrap_or(("", name));
        full_path(drive, &walk(folder, up), name)
    }

    /// Whether a CD changed the current drive's folder.
    fn moved(&self) -> bool {
        self.folders.contains_key(&self.drive)
    }

    /// The current folder, a full DOS path: `C:\PREH`, or `C:\` for the
    /// root.
    fn folder(&self) -> String {
        let folder = self.folders.get(&self.drive).map_or("", String::as_str);
        format!("{}:\\{}", self.drive, folder)
    }
}

/// The folder (from the root, no backslash first) that `path`, relative
/// to `folder`, names, with its `.` and `..` folders followed.
fn walk(folder: &str, path: &str) -> String {
    let mut parts: Vec<&str> = folder.split('\\').filter(|p| !p.is_empty()).collect();
    for part in path.split('\\') {
        match part {
            "" | "." => {}
            ".." => {
                parts.pop();
            }
            part => parts.push(part),
        }
    }
    parts.join("\\")
}

/// `[autoexec]` lines split into the setup and a [`Launch`], when they end
/// with the collections' pattern: maybe `IF NOT EXIST <program>
/// <installer>` with the installer's arguments, the changes of drive and
/// folder to the program (or to the folder it runs in, `[launch]`'s
/// `folder`), the program (or `CALL` of a batch file) with its arguments,
/// and maybe `EXIT`. None for lines that start the game another way: a
/// menu (`GOTO`, `CHOICE`, labels), `BOOT`, a CD's own menu program run in
/// place of the program the install test looks for, or an installer whose
/// arguments name files of another folder than its own. An error when the
/// program the lines start isn't the one they test for, on the same drive,
/// which is a mistake in them.
pub fn split_autoexec(lines: &[String]) -> Result<Option<Split>, Mismatch> {
    let meaningful: Vec<&String> = lines
        .iter()
        .filter(|l| {
            let t = l.trim();
            !t.is_empty() && !t.starts_with('#') && first_word(t) != "REM"
        })
        .collect();
    let flow = |l: &&String| {
        let word = first_word(l);
        l.trim().starts_with(':')
            || matches!(word.as_str(), "GOTO" | "CHOICE" | "BOOT" | "FOR" | "SHIFT")
            || (word == "IF" && !l.trim().to_ascii_uppercase().contains("NOT EXIST"))
    };
    if meaningful.iter().any(flow) {
        return Ok(None);
    }
    let mut end = meaningful.len();
    let exit = end > 0 && first_word(meaningful[end - 1]) == "EXIT";
    if exit {
        end -= 1;
    }
    if end == 0 {
        return Ok(None);
    }
    let program_line = meaningful[end - 1].trim().trim_start_matches('@');
    let program_line = match first_word(program_line).as_str() {
        "CALL" => program_line[4..].trim(),
        _ => program_line,
    };
    let (name, args) = program_and_args(program_line);
    let name = name.as_str();
    // A name with a space was in quotes, which make it a program's: `"Set
    // Up.exe"` isn't SET.
    let builtin = |word: &str| {
        // Those that stand for programs come last (`Z_PROGRAMS`).
        let first = first_word(word);
        let named = !word.contains(char::is_whitespace)
            && (crate::command::is_builtin(&first)
                || matches!(first.as_str(), "LOADFIX" | "CONFIG"));
        named || word.contains('%')
    };
    // A name in quotes is a program's.
    if positions(program_line) || (!program_line.starts_with('"') && builtin(name)) {
        return Ok(None);
    }
    // The arguments as written, so that one in quotes stays one.
    let args = args.to_string();

    // Back over the lines that move to the program, then an install test
    // and the lines that move to its installer.
    let mut start = end - 1;
    while start > 0 && positions(meaningful[start - 1]) {
        start -= 1;
    }
    let mut test_at = None;
    if start > 0 {
        let line = meaningful[start - 1].trim().trim_start_matches('@');
        if line.to_ascii_uppercase().starts_with("IF NOT EXIST ") {
            test_at = Some(start - 1);
            start -= 1;
            while start > 0 && positions(meaningful[start - 1]) {
                start -= 1;
            }
        }
    }
    if meaningful[..start].iter().any(|l| first_word(l) == "IF" || first_word(l) == "EXIT") {
        return Ok(None);
    }
    let setup: Vec<String> = meaningful[..start].iter().map(|l| l.trim().to_string()).collect();

    let mut place = Place::new();
    let mut tested = None;
    // The installer's arguments.
    let mut given = None;
    for (at, line) in meaningful[..end - 1].iter().enumerate() {
        if Some(at) == test_at {
            let line = line.trim().trim_start_matches('@');
            // `IF NOT EXIST <program> <installer> <arguments>`. A CALL or
            // GOTO in the installer's place is more than `[launch]`'s
            // installer= says.
            let test = after_first_word(after_first_word(after_first_word(line)));
            let run = after_first_word(test);
            let Some(path) = quoted_words(test).into_iter().next() else { return Ok(None) };
            let (installer, installer_args) = program_and_args(run);
            if installer.is_empty() || (!run.starts_with('"') && builtin(&installer)) {
                return Ok(None);
            }
            let installer = place.path(&installer);
            // `[launch]` runs the installer from its own folder, where a
            // file that its arguments name from another one isn't.
            let own = installer.rsplit_once('\\').map_or("", |(own, _)| own);
            if own != place.folder().trim_end_matches('\\')
                && quoted_words(installer_args).iter().any(|word| names_from_here(word))
            {
                return Ok(None);
            }
            tested = Some((place.path(&path), installer));
            given = (!installer_args.is_empty()).then(|| installer_args.to_string());
            continue;
        }
        place.after(line);
    }
    let mut program = place.path(name);
    let installer = match tested {
        Some((path, installer)) => {
            if !same_program(&path, &program) {
                // A CD's menu program, or one on another drive, started
                // in place of the program installed: a start of its own.
                let other_drive = path.as_bytes()[0] != program.as_bytes()[0];
                if same_program(&installer, &program) || other_drive {
                    return Ok(None);
                }
                return Err(Mismatch { setup, tested: path, started: program });
            }
            // The program as the test names it, with the extension that
            // `[launch]`'s install test needs where the command leaves it
            // out (`GAME` for `GAME.EXE`).
            let (_, file) = program.rsplit_once('\\').unwrap_or(("", program.as_str()));
            if !file.contains('.') {
                program = path;
            }
            match launch::dos_path(&installer) {
                Ok(installer) => Some(installer),
                Err(_) => return Ok(None),
            }
        }
        None => None,
    };
    // A `%` in a path came from a variable (`CD %GAMEDIR%`), which the
    // lines expand. `[launch]` writes `%` as `%%`, a `%` itself, so these
    // lines stay as they are.
    // A program outside the folder that a CD went to (`..\CDRUN` after
    // `CD PREH`) runs in that folder, where the game reads its files.
    // Without a CD on its drive, the program runs in its own folder, as
    // `[launch]` starts it.
    let here = place.folder();
    let own = program.rsplit_once('\\').map_or("", |(own, _)| own);
    let elsewhere = own.trim_end_matches('\\') != here.trim_end_matches('\\');
    let folder = (place.moved() && elsewhere).then_some(here);
    let variable = program.contains('%')
        || installer.as_ref().is_some_and(|i| i.contains('%'))
        || folder.as_ref().is_some_and(|f| f.contains('%'));
    let Some(game) = launch::dos_path(&program).ok().filter(|_| !variable) else {
        return Ok(None);
    };
    let folder = match folder.map(|f| launch::dos_folder(&f)).transpose() {
        Ok(folder) => folder,
        Err(_) => return Ok(None),
    };
    let args = (!args.is_empty()).then_some(args);
    let launch =
        Launch { game, folder, installer, installer_args: given, patches: Vec::new(), args, exit };
    Ok(Some(Split { setup, launch }))
}

/// Lines that look like the collections' pattern but test for one
/// program and start another on the same drive, so that the installer
/// runs at every start or the game never does.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Mismatch {
    /// The lines before the start, as [`Split::setup`] has them.
    pub setup: Vec<String>,
    /// The program the install test looks for.
    pub tested: String,
    /// The program the lines start.
    pub started: String,
}

impl std::fmt::Display for Mismatch {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "the commands test for {} but start {}", self.tested, self.started)
    }
}

/// The full path of `name` in `folder` (from the root, without its
/// first backslash) of `drive`.
fn full_path(drive: char, folder: &str, name: &str) -> String {
    let name = name.to_ascii_uppercase();
    match folder.is_empty() {
        true => format!("{}:\\{}", drive.to_ascii_uppercase(), name),
        false => format!("{}:\\{}\\{}", drive.to_ascii_uppercase(), folder, name),
    }
}

/// Whether two DOS paths name one program: the same in any case, one
/// maybe without the `.EXE`, `.COM` or `.BAT` the other has.
fn same_program(a: &str, b: &str) -> bool {
    let strip = |p: &str| {
        let p = p.to_ascii_uppercase();
        for ext in [".EXE", ".COM", ".BAT"] {
            if let Some(stem) = p.strip_suffix(ext) {
                return stem.to_string();
            }
        }
        p
    };
    strip(a) == strip(b)
}

/// Where the `exo-layout` profile writes the configuration of the game
/// whose folder is `game_dir`.
pub fn exo_conf_path(game_dir: &Path) -> Option<PathBuf> {
    let (launchers, folder) = exo_launchers_dir(game_dir).ok()?;
    Some(launchers.join(format!("{}.conf", folder)))
}

/// The files of the `exo-layout` profile for the game whose folder is
/// `game_dir`.
pub fn exo_files(game: &Game, game_dir: &Path) -> Result<Vec<File>, String> {
    let (launchers, folder) = exo_launchers_dir(game_dir)?;
    let from = |p: &Path| relative(&launchers, p).unwrap_or_else(|| p.display().to_string());
    let mut drives = Vec::new();
    if let Some(installed) = Profile::Exo.c_folder(game_dir, game.installed.as_deref()) {
        drives.push(("C".to_string(), quoted(&from(&installed))));
    }
    if let Some(line) = disc_line(&game.discs, from) {
        drives.push(("D".to_string(), line));
    }
    let conf = File {
        path: launchers.join(format!("{}.conf", folder)),
        text: text(game, &game_section(game, Vec::new()), &drives),
    };
    // Its own name finds the configuration (`exo_bat`), so another
    // `.conf` in the folder, such as a `dosbox.conf`, isn't started.
    let bat = File {
        path: launchers.join(format!("{}.bat", folder)),
        text: exo_bat(4),
    };
    Ok(vec![conf, bat])
}

/// The batch file that starts Rust-DOS on the configuration of its own
/// name beside it (`Name (Year).conf` for `Name (Year).bat`), from a
/// folder `levels` below the root of a tree in the eXo layout, which has
/// Rust-DOS in `Emulators\Rust-DOS`. It names that one, as a DOSBox
/// game's folder holds `dosbox.conf` beside it. It takes the name from its
/// own path (`%~dpn0`) rather than from its text: cmd reads a batch file's
/// text in the console's code page, which would turn a name's letters
/// outside ASCII, written in UTF-8, into others, and its own path has no
/// `%` to escape.
pub fn exo_bat(levels: usize) -> String {
    let up = "..\\".repeat(levels);
    [
        "@echo off".to_string(),
        format!("set \"RUSTDOS=%~dp0{}Emulators\\Rust-DOS\\rust-dos.exe\"", up),
        "\"%RUSTDOS%\" --config \"%~dpn0.conf\"".to_string(),
        String::new(),
    ]
    .join("\r\n")
}

/// A DOS or Windows 3.x game of a collection in the eXo layout, from its
/// DOSBox configuration, `<collection>\!<name>\<folder>\dosbox.conf`
/// (`eXoDOS\!dos\<folder>` in eXoDOS), which the collection's batch file
/// runs DOSBox on from the tree's root, three folders up. Its name and
/// year are the batch file's beside it, `Name (Year).bat`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct DosboxGame {
    pub name: String,
    pub year: Option<i32>,
    /// The name of the batch file that starts DOSBox, without `.bat`,
    /// which the files written take, so the new batch file replaces it:
    /// the folder's name where there is none.
    pub stem: String,
    /// The settings the import makes of DOSBox's.
    pub settings: Vec<Setting>,
    /// The drives, as `[drives]` lines with paths from the folder.
    pub drives: Vec<(String, String)>,
    pub autoexec: Vec<String>,
    /// Whether DOSBox's commands end with `EXIT`, which the import leaves
    /// out.
    pub exits: bool,
    /// What didn't come across.
    pub warnings: Vec<String>,
}

/// Whether `dir` is a DOSBox game's folder in a collection that follows
/// the eXo layout: `<collection>\!<name>\<folder>`, three folders below
/// the tree's root that the collection's batch files run DOSBox from.
///
/// In a collection named as one of [`EXO_DOSBOX_COLLECTIONS`], in that
/// collection's own `!` folder (`eXoDOS\!dos`, `eXoWin3x\!win3x`), `dir`
/// is such a folder when it holds a `dosbox.conf`. Elsewhere the folder
/// has to show the layout's structure: it is in a folder whose name starts
/// with `!`, and holds both what [`exo_dosbox`] reads, a `dosbox.conf`
/// that is a DOSBox configuration, and the launcher that starts DOSBox on
/// it, a batch file named `Name (Year)`, or the only one besides
/// `install.bat`.
pub fn is_exo_dosbox(dir: &Path) -> bool {
    let Some(launchers) = dir.parent() else {
        return false;
    };
    let (Some(bang), Some(collection)) =
        (file_name_of(launchers), launchers.parent().and_then(file_name_of))
    else {
        return false;
    };
    if dir.ancestors().nth(DOSBOX_LEVELS).is_none() {
        return false;
    }
    let conf = dir.join("dosbox.conf");
    let named = EXO_DOSBOX_COLLECTIONS.iter().any(|c| c.eq_ignore_ascii_case(&collection))
        && exo_collection_launchers(&collection).is_some_and(|l| l.eq_ignore_ascii_case(&bang));
    if named {
        return conf.is_file();
    }
    let is_dosbox = |bytes: Vec<u8>| {
        crate::import::dosbox::is_dosbox_conf(&crate::dosstr::decode_cp437(&bytes))
    };
    bang.starts_with('!')
        && bat_stems(dir).is_ok_and(|stems| exo_bat_stem(stems).is_some())
        && std::fs::read(&conf).is_ok_and(is_dosbox)
}

/// The names of the batch files in `dir`, without `.bat`.
fn bat_stems(dir: &Path) -> std::io::Result<Vec<String>> {
    Ok(std::fs::read_dir(dir)?
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.extension().is_some_and(|e| e.eq_ignore_ascii_case("bat")))
        .filter_map(|p| p.file_stem().map(|s| s.to_string_lossy().to_string()))
        .collect())
}

/// The collection's batch file that starts the game whose folder holds
/// `stems` (without `.bat`): the one named `Name (Year)`, else the only
/// one but `install`.
fn exo_bat_stem(mut stems: Vec<String>) -> Option<String> {
    stems.retain(|s| !s.eq_ignore_ascii_case("install"));
    stems.sort();
    match stems.iter().find(|s| name_and_year(s).1.is_some()) {
        Some(stem) => Some(stem.clone()),
        None if stems.len() == 1 => stems.pop(),
        None => None,
    }
}

/// Whether the last of the `[autoexec]` lines of the DOSBox configuration
/// `text` that runs is `EXIT`.
fn ends_with_exit(text: &str) -> bool {
    crate::config::autoexec_lines(text)
        .iter()
        .map(|l| l.trim())
        .rfind(|l| !l.is_empty() && !l.starts_with('#') && first_word(l) != "REM")
        .is_some_and(|l| first_word(l) == "EXIT")
}

/// How many folders a DOSBox game's folder is below the tree's root its
/// batch file runs DOSBox from: three for `eXo\eXoDOS\!dos\<folder>`.
const DOSBOX_LEVELS: usize = 3;

/// The collections of [`EXO_COLLECTIONS`] whose `!` folder holds DOSBox
/// games' folders, which [`is_exo_dosbox`] takes by these names.
/// eXoWin9x's holds `<year>` folders instead.
const EXO_DOSBOX_COLLECTIONS: [&str; 2] = ["eXoDOS", "eXoWin3x"];

/// The game whose DOSBox configuration is in `dir` (see [`DosboxGame`]).
pub fn exo_dosbox(dir: &Path) -> Result<DosboxGame, String> {
    let conf = dir.join("dosbox.conf");
    let bytes = std::fs::read(&conf).map_err(|e| format!("{}: {}", conf.display(), e))?;
    // In its own encoding, as the configuration loader reads a DOSBox
    // configuration (UTF-8, else code page 437): the commands and paths
    // keep their characters in the UTF-8 file written.
    let text = crate::dosstr::decode_cp437(&bytes);
    if !crate::import::dosbox::is_dosbox_conf(&text) {
        return Err(format!("{} isn't a DOSBox configuration", conf.display()));
    }
    let root = dir
        .ancestors()
        .nth(DOSBOX_LEVELS)
        .ok_or_else(|| format!("{} isn't three folders below a tree's root", dir.display()))?;
    let folder = dir.file_name().unwrap_or_default().to_string_lossy().to_string();
    let bats = bat_stems(dir).map_err(|e| format!("{}: {}", dir.display(), e))?;
    let stem = exo_bat_stem(bats).unwrap_or(folder);
    let (name, year) = name_and_year(&stem);
    let imported = crate::import::dosbox::import(&[&text], &[root.to_path_buf()], &name, None);
    let settings =
        imported.settings.iter().map(|(s, k, v)| Setting::new(s, k, v)).collect();
    let mut drives = Vec::new();
    for spec in &imported.drives {
        let mut spec = spec.clone();
        let from = |p: &Path| {
            PathBuf::from(relative(dir, p).unwrap_or_else(|| p.display().to_string()))
        };
        spec.path = from(&spec.path);
        spec.opts.more_images = spec.opts.more_images.iter().map(|p| from(p)).collect();
        spec.opts.overlay = spec.opts.overlay.as_deref().map(from);
        let letter = crate::disk::drive_key(spec.drive);
        drives.push((letter, crate::mount::mount_spec_value(&spec, None)));
    }
    Ok(DosboxGame {
        name,
        year,
        stem,
        settings,
        drives,
        autoexec: imported.autoexec,
        exits: ends_with_exit(&text),
        warnings: imported.warnings,
    })
}

/// The files of the `exo` profile for the game whose DOSBox configuration
/// is in `dir`: `Name (Year).conf` beside `dosbox.conf`, which stays, and
/// `Name (Year).bat` in place of the one that starts DOSBox, both named
/// as that one is (`dosbox.stem`), whatever `--name` and `--year` say.
pub fn exo_dosbox_files(game: &Game, dir: &Path, dosbox: &DosboxGame) -> Vec<File> {
    let conf = File {
        path: dir.join(format!("{}.conf", dosbox.stem)),
        text: text(game, &[], &dosbox.drives),
    };
    let bat = File {
        path: dir.join(format!("{}.bat", dosbox.stem)),
        text: exo_bat(DOSBOX_LEVELS),
    };
    vec![conf, bat]
}

/// The games of a collection's `!` folder, as `make-config exo-layout`
/// takes each: its folders that [`is_exo_dosbox`] takes (`eXoDOS\!dos`),
/// or else each `<year>\<game>` there with a configuration, as the game's
/// folder in the collection's `<year>` (`eXoWin9x\!win9x\1998\<game>`
/// gives `eXoWin9x\1998\<game>`).
pub fn collection_games(dir: &Path) -> Result<Vec<PathBuf>, String> {
    let subfolders = |d: &Path| -> Vec<PathBuf> {
        let mut out: Vec<PathBuf> = std::fs::read_dir(d)
            .map(|entries| entries.flatten().map(|e| e.path()).filter(|p| p.is_dir()).collect())
            .unwrap_or_default();
        out.sort();
        out
    };
    let dosbox: Vec<PathBuf> = subfolders(dir).into_iter().filter(|d| is_exo_dosbox(d)).collect();
    if !dosbox.is_empty() {
        return Ok(dosbox);
    }
    let collection = dir.parent().ok_or_else(|| format!("{} has no games", dir.display()))?;
    let mut games = Vec::new();
    for year in subfolders(dir) {
        let year_name = year.file_name().unwrap_or_default().to_os_string();
        // Only `<year>` folders, four digits, as exo_launchers_dir takes
        // them: a game in another would only fail there.
        let digits = year_name.to_string_lossy().bytes().all(|b| b.is_ascii_digit());
        if year_name.len() != 4 || !digits {
            continue;
        }
        for launcher in subfolders(&year) {
            let folder = launcher.file_name().unwrap_or_default().to_os_string();
            let conf = launcher.join(format!("{}.conf", folder.to_string_lossy()));
            if conf.is_file() {
                games.push(collection.join(&year_name).join(&folder));
            }
        }
    }
    if games.is_empty() {
        return Err(format!(
            "{} has no games: give a collection's ! folder, which holds DOSBox \
             games' folders, or <year>\\<game> folders with <game>.conf",
            dir.display()
        ));
    }
    Ok(games)
}

/// The `[game]` lines that say what the game is: its name, year and
/// publisher.
fn about(game: &Game) -> Vec<String> {
    let mut lines = vec![format!("name={}", game.name)];
    if let Some(year) = game.year {
        lines.push(format!("year={}", year));
    }
    if let Some(publisher) = &game.publisher {
        lines.push(format!("publisher={}", publisher));
    }
    lines
}

/// The `[game]` lines of a profile: `own`, the profile's, then those of
/// the configuration that was there (`Game::game_extra`) whose keys
/// `own` doesn't have.
fn game_section(game: &Game, own: Vec<String>) -> Vec<String> {
    let keys: Vec<String> = own
        .iter()
        .filter_map(|l| l.split_once('=').map(|(k, _)| k.trim().to_ascii_lowercase()))
        .collect();
    let mut lines = own;
    for s in &game.game_extra {
        if !keys.iter().any(|k| k.eq_ignore_ascii_case(&s.key)) {
            lines.push(format!("{}={}", s.key, s.value));
        }
    }
    lines
}

/// Whether two host paths name one folder: in any case on Windows, whose
/// file systems ignore it.
fn same_folder(a: &Path, b: &Path) -> bool {
    let text = |p: &Path| {
        let text = p.to_string_lossy().trim_end_matches(['\\', '/']).to_string();
        if cfg!(windows) { text.to_ascii_lowercase() } else { text }
    };
    // On Unix absolute() keeps ".." in a command-line path. A drive
    // read back from a relative profile has already resolved it.
    text(a) == text(b)
        || matches!((a.canonicalize(), b.canonicalize()), (Ok(a), Ok(b)) if a == b)
}

/// Where the `rust-dos` profile writes the profile of the game named
/// `name` whose C: is `installed`, in `config_dir`'s `games` folder: the
/// profile there already whose C: is that folder, so that making it again
/// replaces it, else `<id>.conf` with an id from the name that no file
/// there has.
pub fn rust_dos_path(name: &str, installed: &Path, config_dir: &Path) -> PathBuf {
    let mut taken = Vec::new();
    find_profile(installed, config_dir, |stem| taken.push(stem)).unwrap_or_else(|| {
        config_dir.join("games").join(format!("{}.conf", crate::games::slug(name, &taken)))
    })
}

/// The profile already using this C: folder. Finding it needs no
/// game name or almanac lookup.
pub fn existing_profile(installed: &Path, config_dir: &Path) -> Option<PathBuf> {
    find_profile(installed, config_dir, |_| {})
}

fn find_profile(
    installed: &Path,
    config_dir: &Path,
    mut taken: impl FnMut(String),
) -> Option<PathBuf> {
    let games = config_dir.join("games");
    if let Ok(entries) = std::fs::read_dir(&games) {
        for path in entries.flatten().map(|e| e.path()) {
            if let Some(stem) = path.file_stem() {
                taken(stem.to_string_lossy().to_string());
            }
            if !path.extension().is_some_and(|e| e.eq_ignore_ascii_case("conf")) {
                continue;
            }
            let Ok(bytes) = std::fs::read(&path) else { continue };
            let config = crate::config::parse(&crate::dosstr::decode_cp437(&bytes), &games, None);
            if config.drive(2).is_some_and(|c| same_folder(&c.path, installed)) {
                return Some(path);
            }
        }
    }
    None
}

/// The file of the `rust-dos` profile, at `path` (`rust_dos_path`).
pub fn rust_dos_file(game: &Game, game_dir: &Path, path: PathBuf) -> File {
    let absolute = |p: &Path| p.display().to_string();
    let mut drives = Vec::new();
    if let Some(installed) = Profile::RustDos.c_folder(game_dir, game.installed.as_deref()) {
        drives.push(("C".to_string(), quoted(&absolute(&installed))));
    }
    if let Some(line) = disc_line(&game.discs, absolute) {
        drives.push(("D".to_string(), line));
    }
    // The overlay keeps the installed folder as the installer left it.
    let mut own = about(game);
    own.push("overlay=true".to_string());
    let text = crate::games::with_uuid(&text(game, &game_section(game, own), &drives));
    let text = crate::config::output_text(path.parent().unwrap_or(Path::new(".")), text);
    File { path, text }
}

/// The text of a profile that installs from a file (installer_game.rs):
/// C: is `folder`, D: the installer's folder `beside`, whose changes go to
/// `changes`. C: has no overlay: the player chose where the game goes.
pub fn installer_file_text(game: &Game, folder: &Path, beside: &Path, changes: &Path) -> String {
    let path = |p: &Path| crate::mount::quote(&p.display().to_string());
    let drives = [
        ("C".to_string(), path(folder)),
        ("D".to_string(), format!("{} -overlay {}", path(beside), path(changes))),
    ];
    text(game, &game_section(game, about(game)), &drives)
}

/// The file of the `package` profile: `rust-dos.conf` in `game_dir`,
/// which is C:.
pub fn package_file(game: &Game, game_dir: &Path) -> File {
    let from = |p: &Path| relative(game_dir, p).unwrap_or_else(|| p.display().to_string());
    let mut drives = Vec::new();
    if let Some(installed) = Profile::Package.c_folder(game_dir, game.installed.as_deref()) {
        drives.push(("C".to_string(), quoted(&from(&installed))));
    }
    if let Some(line) = disc_line(&game.discs, from) {
        drives.push(("D".to_string(), line));
    }
    let text = text(game, &game_section(game, about(game)), &drives);
    File { path: game_dir.join("rust-dos.conf"), text }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The smallest file `almanac::platform_of` takes for a Windows
    /// program: an MZ header that points to a PE signature.
    pub(crate) fn pe_stub() -> Vec<u8> {
        let mut pe = vec![0u8; 0x44];
        pe[..2].copy_from_slice(b"MZ");
        pe[0x3C] = 0x40;
        pe[0x40..0x44].copy_from_slice(b"PE\0\0");
        pe
    }

    /// An ISO in a new folder `name` under the temporary folder, with
    /// `files` at its root, as `disc.iso`.
    pub(crate) fn disc_with(name: &str, files: &[(&[u8], &[u8])]) -> PathBuf {
        let dir = std::env::temp_dir()
            .join(format!("rust-dos-make-config-{}-{}", name, std::process::id()))
            .join("Game (1998)");
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let pvd = crate::cdrom::protection::safedisc::pvd_with(b"");
        let iso = crate::cdrom::image::iso_with_root_files(pvd, files);
        std::fs::write(dir.join("disc.iso"), iso).unwrap();
        dir
    }

    #[test]
    fn a_disc_lists_its_autorun_program_then_its_setups_once_each() {
        let pe = pe_stub();
        // The autorun opens a menu, in another case than the disc's name;
        // SETUP.EXE is the setup itself, a Windows program.
        let autorun: &[u8] = b"[autorun]\r\nopen=auto.exe /menu\r\nicon=ei.ico\r\n";
        let dir = disc_with(
            "installers",
            &[
                (b"AUTORUN.INF", autorun),
                (b"AUTO.EXE", b"MZ menu"),
                (b"INSTALL.EXE", b"MZ"),
                (b"README.TXT", b"text"),
                (b"SETUP.EXE", &pe),
            ],
        );
        let disc = dir.join("disc.iso");
        assert_eq!(
            disc_installers(&disc, 'd').unwrap(),
            [
                ("D:\\AUTO.EXE".to_string(), "dos".to_string()),
                ("D:\\SETUP.EXE".to_string(), "win32".to_string()),
                ("D:\\INSTALL.EXE".to_string(), "dos".to_string()),
            ]
        );
        // make-config's installer is the first of them.
        assert_eq!(
            disc_installer(&disc, 'D').unwrap(),
            Some(("D:\\AUTO.EXE".to_string(), "dos".to_string()))
        );
        let _ = std::fs::remove_dir_all(dir.parent().unwrap());

        // An autorun that opens the setup lists it once; a disc without
        // an autorun lists its setups.
        let dir = disc_with(
            "autorun-setup",
            &[(b"AUTORUN.INF", b"[autorun]\nopen=SETUP.EXE\n"), (b"SETUP.EXE", &pe)],
        );
        let found = disc_installers(&dir.join("disc.iso"), 'D').unwrap();
        assert_eq!(found, [("D:\\SETUP.EXE".to_string(), "win32".to_string())]);
        let _ = std::fs::remove_dir_all(dir.parent().unwrap());
        let dir = disc_with("no-setup", &[(b"GAME.EXE", b"MZ")]);
        assert_eq!(disc_installers(&dir.join("disc.iso"), 'D').unwrap(), []);
        let _ = std::fs::remove_dir_all(dir.parent().unwrap());
    }

    #[test]
    fn folder_names() {
        assert_eq!(
            name_and_year("Monster Truck Madness 2 (1998)"),
            ("Monster Truck Madness 2".into(), Some(1998))
        );
        assert_eq!(
            name_and_year("Tex Murphy - Overseer (DVD) (1998)"),
            ("Tex Murphy - Overseer (DVD)".into(), Some(1998))
        );
        assert_eq!(name_and_year("Doom"), ("Doom".into(), None));
        assert_eq!(search_name("Fork in The Tale, A"), "A Fork in The Tale");
        assert_eq!(search_name("Tex Murphy - Overseer (DVD)"), "Tex Murphy - Overseer");
        assert_eq!(name_key("Half-Life - Counter-Strike"), "half life counter strike");
    }

    #[test]
    fn autorun_inf() {
        assert_eq!(
            autorun_open("[autorun]\r\nopen=setup.exe /autorun\r\nicon=a.ico"),
            Some("SETUP.EXE".into())
        );
        assert_eq!(
            autorun_open("[AutoRun]\nOPEN=\"\\Win95\\Auto Play.exe\" -x"),
            Some("WIN95\\AUTO PLAY.EXE".into())
        );
        assert_eq!(autorun_open("[other]\nopen=x.exe"), None);
    }

    #[test]
    fn relative_paths() {
        let from = Path::new("/exo/eXoWin9x/!win9x/1998/G (1998)");
        let to = Path::new("/exo/eXoWin9x/1998/G (1998)/Game");
        assert_eq!(relative(from, to).unwrap(), "../../../1998/G (1998)/Game");
    }

    #[test]
    fn settings_layer() {
        let base = Profile::Exo.base_settings("win32");
        let over = [
            Setting::new("emulator", "machine", "svga_voodoo3"),
            Setting::new("sound", "sbtype", "sb16"),
        ];
        let out = layer(base, &over);
        assert!(out.contains(&Setting::new("emulator", "machine", "svga_voodoo3")));
        assert_eq!(out.last(), Some(&Setting::new("sound", "sbtype", "sb16")));
        assert!(Profile::RustDos.base_settings("dos").is_empty());
    }

    /// The almanac answers a rust-dos before 1.11.0 with the Windows
    /// settings' old names, and a profile made before then has them too.
    /// A setting under its old name takes the place of the one under its
    /// current name, in either layer, so the profile's own value stays
    /// over the almanac's, and the profile gets one line, under the
    /// current name.
    #[test]
    fn settings_layer_under_old_names() {
        let almanac = [Setting::new("emulator", "win32_version", "98")];
        let profile = [Setting::new("emulator", "windows_version", "95")];
        let over = layer(layer(Vec::new(), &almanac), &profile);
        let out = layer(Profile::RustDos.base_settings("win32"), &over);
        let versions: Vec<&Setting> = out.iter().filter(|s| s.key.contains("version")).collect();
        assert_eq!(
            versions,
            [&Setting::new("emulator", "windows_version", "95")]
        );
        // In any case, as a file may have it.
        let base = Profile::RustDos.base_settings("win32");
        let out = layer(base.clone(), &[Setting::new("Emulator", "WIN32", "false")]);
        assert_eq!(out.len(), base.len(), "{out:?}");
        assert!(
            out.contains(&Setting::new("emulator", "builtin_windows", "false")),
            "{out:?}"
        );
    }

    fn monster_truck(dir: &Path) -> Game {
        Game {
            name: "Monster Truck Madness 2".into(),
            year: Some(1998),
            discs: vec![dir.join("Monster Truck Madness 2 (1998).cue")],
            settings: Profile::Exo.base_settings("win32"),
            start: Start::Launch(Launch {
                game: r"C:\PROGRA~1\MICROS~1\MONSTE~1\MONSTER.EXE".into(),
                installer: Some(r"D:\SETUP.EXE".into()),
                exit: true,
                ..Launch::default()
            }),
            ..Game::default()
        }
    }

    #[test]
    fn exo_tree() {
        let dir = Path::new("/exo/eXoWin9x/1998/Monster Truck Madness 2 (1998)");
        let files = exo_files(&monster_truck(dir), dir).unwrap();
        let launchers = Path::new("/exo/eXoWin9x/!win9x/1998/Monster Truck Madness 2 (1998)");
        assert_eq!(files[0].path, launchers.join("Monster Truck Madness 2 (1998).conf"));
        assert_eq!(files[1].path, launchers.join("Monster Truck Madness 2 (1998).bat"));
        // The batch file starts the configuration of its own name, not
        // whichever `.conf` the folder lists first.
        assert!(files[1].text.contains("--config \"%~dpn0.conf\""), "{}", files[1].text);
        let text = &files[0].text;
        let c = "C=\"../../../1998/Monster Truck Madness 2 (1998)/Game\"\n";
        assert!(text.contains(c), "{text}");
        let d = "D=\"../../../1998/Monster Truck Madness 2 (1998)/\
                 Monster Truck Madness 2 (1998).cue\" cdrom\n";
        assert!(text.contains(d), "{text}");
        assert!(!text.contains("[game]"), "{text}");
        let config = crate::config::parse(text, launchers, None);
        let (errors, warnings) = (&config.errors, &config.warnings);
        assert!(errors.is_empty() && warnings.is_empty(), "{errors:?} {warnings:?}");
        assert_eq!(config.autoexec.last().map(String::as_str), Some("EXIT"));
        assert!(config.drive(2).is_some() && config.drive(3).is_some());
        assert!(exo_files(&monster_truck(dir), Path::new("/games/x")).is_err());
    }

    #[test]
    fn exo_layout_profile_names() {
        assert_eq!(Profile::parse("exo-layout"), Some(Profile::Exo));
        assert_eq!(Profile::parse("exo"), Some(Profile::Exo));
        assert_eq!(Profile::parse("EXO-Layout"), Some(Profile::Exo));
        // A collection's name isn't a profile's: the layout is found by
        // the folders.
        assert_eq!(Profile::parse("exowin9x"), None);
    }

    /// A scratch tree for one test, made of empty folders and files.
    fn layout_tree(test: &str, files: &[&str], dirs: &[&str]) -> PathBuf {
        let root = std::env::temp_dir()
            .join(format!("rust-dos-make-config-{}-{}", test, std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        for dir in dirs {
            std::fs::create_dir_all(root.join(dir)).unwrap();
        }
        for file in files {
            let path = root.join(file);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, b"").unwrap();
        }
        root
    }

    #[test]
    fn exo_layout_by_structure() {
        let g = "G (1998)";
        let root = layout_tree(
            "layout",
            &[
                // The layout under names of its own: launchers in `!pc`.
                "Games95/!pc/1998/G (1998)/G (1998).bat",
                // A `.conf` alone is a launcher folder too.
                "Other95/!x/1998/G (1998)/G (1998).conf",
                // Near misses: a launcher folder with other files only, a
                // year that isn't four digits, and two `!` folders that
                // both have the game.
                "Near/!pc/1998/G (1998)/readme.txt",
                "Near2/!pc/98/G (1998)/G (1998).bat",
                "Two/!a/1998/G (1998)/G (1998).bat",
                "Two/!b/1998/G (1998)/G (1998).bat",
                // A launcher, but in a folder whose name isn't a `!` one.
                "Plain/launchers/1998/G (1998)/G (1998).bat",
            ],
            &[
                "Games95/1998/G (1998)",
                "Other95/1998/G (1998)",
                "Near/1998/G (1998)",
                "Near2/98/G (1998)",
                "Two/1998/G (1998)",
                "Plain/1998/G (1998)",
                // Named as eXo's collection, with no `!` folder yet, and
                // named as one only by its start.
                "EXOWIN9X/1998/G (1998)",
                "eXoMine/1998/G (1998)",
            ],
        );
        let launchers = |collection: &str| {
            exo_launchers_dir(&root.join(collection).join("1998").join(g)).ok().map(|(dir, _)| dir)
        };
        assert_eq!(launchers("Games95"), Some(root.join("Games95/!pc/1998").join(g)));
        assert_eq!(launchers("Other95"), Some(root.join("Other95/!x/1998").join(g)));
        let dir = root.join("Games95/1998").join(g);
        let files = exo_files(&monster_truck(&dir), &dir).unwrap();
        assert_eq!(files[0].path, root.join("Games95/!pc/1998").join(g).join("G (1998).conf"));
        assert_eq!(exo_conf_path(&dir), Some(files[0].path.clone()));
        // The eXo names: taken by name, `!` folder and all.
        assert_eq!(launchers("EXOWIN9X"), Some(root.join("EXOWIN9X/!win9x/1998").join(g)));
        for near in ["Near", "Two", "Plain", "eXoMine"] {
            assert_eq!(launchers(near), None, "{near}");
        }
        assert!(exo_launchers_dir(&root.join("Near2/98").join(g)).is_err());
        let near = root.join("Near/1998").join(g);
        assert!(exo_files(&monster_truck(&near), &near).is_err());
        // Two `!` folders with the game: the error says so, as the
        // layout's description alone would read as met.
        let two = root.join("Two/1998").join(g);
        let error = exo_files(&monster_truck(&two), &two).unwrap_err();
        assert!(error.contains("more than one folder"), "{error}");
        std::fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn package_and_profile() {
        let dir = Path::new("/roms/dos/Monster Truck Madness 2 (1998)");
        let mut game = monster_truck(dir);
        game.settings = Profile::Package.base_settings("win32");
        let file = package_file(&game, dir);
        assert_eq!(file.path, dir.join("rust-dos.conf"));
        let d = "D=\"Monster Truck Madness 2 (1998).cue\" cdrom";
        assert!(file.text.contains(d), "{}", file.text);
        let config = crate::config::parse(&file.text, dir, None);
        assert!(config.errors.is_empty() && config.warnings.is_empty(), "{:?}", config.warnings);
        assert_eq!(config.game_name.as_deref(), Some("Monster Truck Madness 2"));

        let path = rust_dos_path(&game.name, &dir.join("installed"), Path::new("/cfg"));
        assert_eq!(path, Path::new("/cfg/games/monster-truck-madness-2.conf"));
        let file = rust_dos_file(&game, dir, path);
        let config = crate::config::parse(&file.text, dir, None);
        assert!(config.errors.is_empty() && config.warnings.is_empty(), "{:?}", config.warnings);
        assert!(config.game_overlay && config.game_year == Some(1998));
    }

    #[test]
    fn profile_made_again_replaces_its_file() {
        let name = format!("rust-dos-make-config-profile-{}", std::process::id());
        let root = std::env::temp_dir().join(name);
        let (games, dir) = (root.join("cfg").join("games"), root.join("Game"));
        std::fs::create_dir_all(&games).unwrap();
        let game = monster_truck(&dir);
        let path = rust_dos_path(&game.name, &dir.join("installed"), &root.join("cfg"));
        let file = rust_dos_file(&game, &dir, path.clone());
        std::fs::write(&file.path, &file.text).unwrap();
        // The same game's folder finds its profile, another game's a new id.
        assert_eq!(rust_dos_path("Other name", &dir.join("installed"), &root.join("cfg")), path);
        let other = rust_dos_path(&game.name, &root.join("x"), &root.join("cfg"));
        assert_eq!(other, games.join("monster-truck-madness-2-2.conf"));
        std::fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn existing_game_lines_stay() {
        let text = "[game]\nname=Old\nuuid=x\nos=win98\nmanual=a.pdf\nmanual=b.pdf\n\
                    overlay=false\n[emulator]\nmemsize=64\n[launch]\ngame=C:\\A.EXE\n";
        assert_eq!(settings_of(text), [Setting::new("emulator", "memsize", "64")]);
        let mut game = monster_truck(Path::new("/g"));
        game.game_extra = game_settings_of(text);
        let mut own = about(&game);
        own.push("overlay=true".to_string());
        let lines = game_section(&game, own);
        assert_eq!(
            lines,
            [
                "name=Monster Truck Madness 2",
                "year=1998",
                "overlay=true",
                "uuid=x",
                "os=win98",
                "manual=a.pdf",
                "manual=b.pdf",
            ]
        );
    }

    #[test]
    fn almanac_text_stays_on_its_line() {
        let mut game = monster_truck(Path::new("/g"));
        game.comments = vec!["Players' notes: fine\n[autoexec]\ndel x".into()];
        game.settings = vec![Setting::new("emulator", "cycles", "auto\n[autoexec]\ndel x")];
        game.publisher = Some("A\nB".into());
        // A folder or an installer on a disc, by a name that Linux takes.
        game.start = Start::Installer("D:\\A\ndel x\\SETUP.EXE".into());
        let drives = [("C".to_string(), "\"/games/A\n[autoexec]\ndel x\"".to_string())];
        let text = text(&game, &about(&game), &drives);
        let config = crate::config::parse(&text, Path::new("/"), None);
        assert!(!config.autoexec.iter().any(|l| l.starts_with("del")), "{text}");
        assert_eq!(config.drives[0].path, Path::new("/games/A [autoexec] del x"));
        assert!(text.contains("publisher=A B\n"), "{text}");
    }

    #[test]
    fn installer_alone() {
        let game = Game {
            name: "X".into(),
            start: Start::Installer(r"D:\INSTALL\SETUP.EXE".into()),
            ..Game::default()
        };
        let text = text(&game, &[], &[]);
        let config = crate::config::parse(&text, Path::new("/"), None);
        assert_eq!(config.autoexec, ["D:", r"CD \INSTALL", "SETUP.EXE"]);
    }

    fn autoexec(text: &str) -> Vec<String> {
        text.lines().map(str::to_string).collect()
    }

    fn split(text: &str) -> Split {
        split_autoexec(&autoexec(text)).unwrap().unwrap()
    }

    #[test]
    fn exo_win9x_autoexec_becomes_launch() {
        let s = split(
            "SET TEMP=C:\\\nC:\n\
             IF NOT EXIST C:\\Progra~1\\Micros~1\\Monste~1\\Monster.EXE D:\\SETUP.EXE\nC:\n\
             cd Progra~1\\Micros~1\\Monste~1\nMonster.EXE\n#exit",
        );
        assert_eq!(s.setup, ["SET TEMP=C:\\"]);
        assert_eq!(s.launch.game, "C:\\PROGRA~1\\MICROS~1\\MONSTE~1\\MONSTER.EXE");
        assert_eq!(s.launch.installer.as_deref(), Some("D:\\SETUP.EXE"));
        assert!(!s.launch.exit && s.launch.args.is_none());

        let s = split(
            "SET TEMP=C:\\\nC:\nIF NOT EXIST C:\\Rally95.EXE D:\\SETUP.EXE\nC:\nRally95.EXE\nexit",
        );
        assert_eq!((s.launch.game.as_str(), s.launch.exit), ("C:\\RALLY95.EXE", true));
        let s = split(
            "C:\nIF NOT EXIST C:\\Sierra\\Counte~1\\cstrike.EXE D:\\SETUP.EXE\nC:\n\
             cd Sierra\\Counte~1\\\ncstrike.EXE -game cstrike\nexit",
        );
        assert_eq!(s.launch.args.as_deref(), Some("-game cstrike"));
    }

    #[test]
    fn launch_takes_the_tested_extension() {
        // `[launch]` with an installer wants the game's extension, which
        // the command line may leave out.
        let s = split("C:\nIF NOT EXIST C:\\GAME\\GAME.EXE D:\\SETUP.EXE\nC:\ncd GAME\nGAME\nexit");
        assert_eq!(s.launch.game, "C:\\GAME\\GAME.EXE");
        let text = s.launch.to_section();
        let config = crate::config::parse(&text, Path::new("/"), None);
        assert!(config.errors.is_empty(), "{:?}", config.errors);
        assert_eq!(config.launch, Some(s.launch));
    }

    #[test]
    fn long_names_in_quotes_become_launch() {
        let s = split(
            "C:\nIF NOT EXIST \"C:\\Program Files\\Maxis\\The Sims\\Sims.exe\" D:\\SETUP.EXE\n\
             C:\ncd \"\\Program Files\\Maxis\\The Sims\"\nSims.exe -w\nexit",
        );
        assert_eq!(s.launch.game, "C:\\PROGRAM FILES\\MAXIS\\THE SIMS\\SIMS.EXE");
        assert_eq!(s.launch.installer.as_deref(), Some("D:\\SETUP.EXE"));
        assert_eq!(s.launch.args.as_deref(), Some("-w"));
        let s = split("C:\ncd \"\\My Game\"\n\"Run Me.exe\"\nexit");
        assert_eq!(s.launch.game, "C:\\MY GAME\\RUN ME.EXE");
        assert!(s.launch.args.is_none());
        // Spaces in quotes stay as they are, in a folder and in an
        // argument, and the argument keeps its quotes.
        let s = split("C:\ncd \"\\My  Game\"\nGAME.EXE -name \"A  B\"\nexit");
        assert_eq!(s.launch.game, "C:\\MY  GAME\\GAME.EXE");
        assert_eq!(s.launch.args.as_deref(), Some("-name \"A  B\""));
        // A program whose name starts with a command's is a program.
        let s = split("C:\ncd \\GAME\n\"Set Up.exe\"\nexit");
        assert_eq!(s.launch.game, "C:\\GAME\\SET UP.EXE");
    }

    #[test]
    fn a_program_named_from_the_folder_runs_there() {
        // Prehistorik's TITUS.BAT, from GOG: CDRUN.COM is in C:\, and the
        // game reads its files from C:\PREH.
        let s = split("C:\nCD PREH\n..\\CDRUN PREH.SQZ\nEXIT");
        assert_eq!(s.launch.game, "C:\\CDRUN");
        assert_eq!(s.launch.folder.as_deref(), Some("C:\\PREH"));
        assert_eq!(s.launch.args.as_deref(), Some("PREH.SQZ"));
        assert_eq!(s.launch.commands(), ["C:", "CD \\PREH", "CALL C:\\CDRUN PREH.SQZ", "EXIT"]);
        let text = s.launch.to_section();
        let config = crate::config::parse(&text, Path::new("/"), None);
        assert!(config.errors.is_empty(), "{:?}", config.errors);
        assert_eq!(config.launch, Some(s.launch));
        // The install test names the program by its own path, and the
        // `..` of a CD is followed.
        let s = split(
            "C:\nIF NOT EXIST C:\\TOOLS\\RUN.EXE D:\\SETUP.EXE\nCD \\GAME\\DATA\\..\\LEVELS\n\
             ..\\..\\TOOLS\\RUN.EXE\n",
        );
        assert_eq!(s.launch.game, "C:\\TOOLS\\RUN.EXE");
        assert_eq!(s.launch.folder.as_deref(), Some("C:\\GAME\\LEVELS"));
        assert_eq!(s.launch.installer.as_deref(), Some("D:\\SETUP.EXE"));
        // A full path after a CD runs there too, and a path that ends
        // where the lines are runs by its name.
        let s = split("C:\nCD PREH\nC:\\CDRUN.COM PREH.SQZ\n");
        assert_eq!(s.launch.folder.as_deref(), Some("C:\\PREH"));
        let s = split("C:\nCD \\\nSUB\\GAME.EXE\n");
        assert_eq!(s.launch.folder.as_deref(), Some("C:\\"));
        let s = split("C:\nCD GAME\n.\\GAME.EXE\n");
        assert_eq!((s.launch.game.as_str(), s.launch.folder), ("C:\\GAME\\GAME.EXE", None));
        // Without a CD, the program runs in its own folder, as before.
        let s = split("C:\nSUB\\GAME.EXE\n");
        assert_eq!((s.launch.game.as_str(), s.launch.folder), ("C:\\SUB\\GAME.EXE", None));
        // A CD that names no folder shows the folder and goes nowhere.
        let s = split("C:\nCD\nCD C:\nSUB\\GAME.EXE\n");
        assert_eq!((s.launch.game.as_str(), s.launch.folder), ("C:\\SUB\\GAME.EXE", None));
    }

    #[test]
    fn full_paths_follow_their_dots_too() {
        // The `..` of a full path is followed as a relative one's is, so
        // the install test and the program that `..` names match.
        let s = split(
            "C:\nCD PREH\nIF NOT EXIST C:\\PREH\\..\\CDRUN.COM D:\\SETUP.EXE\n..\\CDRUN PREH.SQZ\n",
        );
        assert_eq!(s.launch.game, "C:\\CDRUN.COM");
        assert_eq!(s.launch.folder.as_deref(), Some("C:\\PREH"));
        let s = split("C:\nCD PREH\nC:\\PREH\\..\\CDRUN.COM PREH.SQZ\n");
        assert_eq!(s.launch.game, "C:\\CDRUN.COM");
        assert_eq!(s.launch.folder.as_deref(), Some("C:\\PREH"));
        // A path with a drive and no backslash starts at that drive's
        // folder.
        let s = split("D:\nCD \\SETUP\nC:\nCD GAME\nD:\nC:GAME.EXE\n");
        assert_eq!(s.launch.game, "C:\\GAME\\GAME.EXE");
        assert_eq!(s.launch.folder.as_deref(), Some("D:\\SETUP"));
    }

    #[test]
    fn cd_to_the_root_goes_there() {
        let s = split("C:\nCD PREH\nCD \\\nGAME\\GAME.EXE\n");
        assert_eq!(s.launch.game, "C:\\GAME\\GAME.EXE");
        assert_eq!(s.launch.folder.as_deref(), Some("C:\\"));
        let s = split("C:\nCD PREH\nCD C:\\\nCD GAME\\\nGAME.EXE\n");
        assert_eq!((s.launch.game.as_str(), s.launch.folder), ("C:\\GAME\\GAME.EXE", None));
    }

    #[test]
    fn a_variable_in_a_path_stays_in_autoexec() {
        // [launch] would write the % as %%, which the lines don't expand.
        let lines =
            autoexec("C:\nIF NOT EXIST %G%\\GAME.EXE D:\\SETUP.EXE\ncd %G%\nGAME.EXE\nexit");
        assert_eq!(split_autoexec(&lines), Ok(None));
    }

    #[test]
    fn installer_lines_launch_cannot_say() {
        // A CALL or a GOTO in the install test, or no installer.
        for test in [
            "IF NOT EXIST C:\\GAME\\GAME.EXE",
            "IF NOT EXIST C:\\GAME\\GAME.EXE CALL D:\\INSTALL.BAT",
            "IF NOT EXIST C:\\GAME\\GAME.EXE GOTO INSTALL",
        ] {
            let lines = autoexec(&format!("C:\n{test}\nC:\ncd GAME\nGAME.EXE\nexit"));
            assert_eq!(split_autoexec(&lines), Ok(None), "{test}");
        }
    }

    /// An installer's arguments, as they are written, and make the same
    /// line again.
    #[test]
    fn installer_arguments_become_installer_args() {
        for (run, installer, args) in [
            ("D:\\SETUP.EXE /S", "D:\\SETUP.EXE", "/S"),
            ("D:\\SETUP.EXE/S", "D:\\SETUP.EXE", "/S"),
            ("\"D:\\Set Up.exe\" -d \"C:\\A  B\" %SND%", "D:\\SET UP.EXE", "-d \"C:\\A  B\" %SND%"),
        ] {
            let test = format!("IF NOT EXIST C:\\GAME\\GAME.EXE {run}");
            let lines = autoexec(&format!("D:\n{test}\nC:\ncd GAME\nGAME.EXE\nexit"));
            let launch = split_autoexec(&lines).unwrap().expect(run).launch;
            assert_eq!(launch.installer.as_deref(), Some(installer), "{run}");
            assert_eq!(launch.installer_args.as_deref(), Some(args), "{run}");
            assert!(launch.commands()[2].ends_with(&format!(" {args}")), "{:?}", launch.commands());
        }
    }

    /// What the player added to a fetched `[launch]`, its patches and the
    /// installer's arguments, stays through the next fetch. Another
    /// installer doesn't get the arguments of the one before.
    #[test]
    fn a_fetch_keeps_the_patches() {
        let added = |text: &str, launch: &Launch| match with_launch(text, launch) {
            LaunchFit::Added(text) => text,
            other => panic!("{other:?}"),
        };
        let own = "installer_args=/S\npatch=D:\\P1.EXE\npatch=D:\\P2.EXE /x\n";
        let first = added("", &ei(Some(r"D:\SETUP.EXE"))).trim_end().to_string() + "\n" + own;
        for (installer, args) in [(r"D:\SETUP.EXE", Some("/S")), (r"D:\AUTO.EXE", None)] {
            let text = added(&first, &ei(Some(installer)));
            let config = crate::config::parse(&text, Path::new("/"), None);
            let launch = config.launch.expect("a [launch]");
            assert_eq!(launch.patches.len(), 2, "{text}");
            assert_eq!(launch.installer_args.as_deref(), args, "{text}");
        }
    }

    /// A `patch=` line with a mistake isn't lost to a fetch: the profile
    /// stays as it is, and the fetch says what to mend.
    #[test]
    fn a_fetch_leaves_a_patch_that_does_not_read() {
        let LaunchFit::Added(first) = with_launch("", &ei(None)) else {
            panic!("no launch");
        };
        let text = first.trim_end().to_string() + "\npatch=D:\\P1\n";
        match with_launch(&text, &ei(None)) {
            LaunchFit::Unreadable(problem) => assert!(problem.contains("D:\\P1"), "{problem}"),
            other => panic!("{other:?}"),
        }
    }

    /// An installer started from another folder than its own reads its
    /// files there, which `[launch]`, running it from its own, can't say.
    #[test]
    fn an_installer_with_files_of_another_folder_stays_in_autoexec() {
        for (args, stays) in [
            ("ANSWERS.INI", true),
            ("/S \\SETUP\\A.INI", true),
            ("/S -q C:\\GAME SB16", false),
        ] {
            let test = format!("IF NOT EXIST C:\\GAME\\GAME.EXE D:\\SETUP.EXE {args}");
            let split = |at: &str| {
                let lines = autoexec(&format!("{at}\n{test}\nC:\ncd GAME\nGAME.EXE\nexit"));
                split_autoexec(&lines).unwrap()
            };
            assert_eq!(split("C:").is_none(), stays, "{args}");
            assert!(split("D:").is_some(), "{args}");
        }
    }

    #[test]
    fn exo_win9x_autoexec_of_its_own() {
        // A Fork in the Tale starts its CD's menu, not the program tested.
        let lines = autoexec(
            "C:\nIF NOT EXIST C:\\Progra~1\\Aforki~1\\Aforki~1.EXE D:\\AUTOPLAY.EXE\nD:\n\
             AUTOPLAY.EXE\nexit",
        );
        assert_eq!(split_autoexec(&lines), Ok(None));
        // Need for Speed Underground 2's lines test one program and start
        // another.
        let lines = autoexec(
            "SET TEMP=C:\\\nC:\nIF NOT EXIST C:\\NFSU2\\NFSU2.EXE D:\\SETUP.EXE\nC:\ncd NFS2U\n\
             NFS2U.EXE\n#exit",
        );
        let mismatch = split_autoexec(&lines).unwrap_err();
        assert!(mismatch.to_string().contains("NFS2U"), "{mismatch}");
        assert_eq!(mismatch.setup, ["SET TEMP=C:\\"]);
    }

    #[test]
    fn dosbox_autoexecs() {
        // eXoDOS: the collection's folder as C:, the game in its folder.
        let s = split("mount c .\\eXoDOS\\\nc:\ncd 007Licen\ncls\n@BONDE\nexit");
        assert_eq!(s.setup, ["mount c .\\eXoDOS\\"]);
        assert_eq!((s.launch.game.as_str(), s.launch.exit), ("C:\\007LICEN\\BONDE", true));
        // A batch file of the game's, a memory manager first.
        let s = split(
            "mount c .\\eXoDOS\\1942PAW\nc:\necho off\ncls\nJEMMEX FRAME=E000 LOAD\n\
             @call run\nexit",
        );
        assert_eq!(
            s.setup,
            ["mount c .\\eXoDOS\\1942PAW", "c:", "echo off", "cls", "JEMMEX FRAME=E000 LOAD"]
        );
        assert_eq!(s.launch.game, "C:\\RUN");
        assert_eq!(s.launch.commands(), ["C:", "CD \\", "CALL RUN", "EXIT"]);
        // eXoWin3x: a PATH and a CD folder first.
        let s = split(
            "mount c .\\eXoWin3x\\1942-The -freesize 500\n\
             mount d .\\eXoWin3x\\1942-The\\cd\\ -t cdrom\nc:\n\
             path=C:\\;z:\\;c:\\windows\\;d:\\\n#@cd gold\n@cls\n@call run\nexit",
        );
        assert_eq!(s.setup.len(), 4, "{:?}", s.setup);
        assert_eq!(s.launch.game, "C:\\RUN");
        // Menus and boots start the game their own way.
        for text in [
            "c:\n:menu\nchoice /c12\nif errorlevel 2 goto two\ngame",
            "imgmount 2 win.img -t hdd\nboot -l c",
            "c:\ncd game\nSET BLASTER=A220",
            // A built-in after the game isn't the game.
            "c:\ncd game\ngame.exe\npause\nexit",
        ] {
            assert_eq!(split_autoexec(&autoexec(text)), Ok(None), "{text}");
        }
    }

    #[test]
    fn exo_dos_batch_files() {
        let stems = |names: &[&str]| names.iter().map(|n| n.to_string()).collect::<Vec<_>>();
        // The one named for the game, whatever else the folder holds.
        let names = ["install", "exception", "Bond (1989)", "Bond (1989) (Alt)"];
        assert_eq!(exo_bat_stem(stems(&names)).as_deref(), Some("Bond (1989)"));
        assert_eq!(exo_bat_stem(stems(&["Install", "Bond"])).as_deref(), Some("Bond"));
        assert_eq!(exo_bat_stem(stems(&["install", "one", "two"])), None);
        assert!(ends_with_exit("[dosbox]\nmemsize=16\n[autoexec]\nc:\n@BONDE\nexit\n\n# done\n"));
        assert!(!ends_with_exit("[autoexec]\nc:\nBONDE\n"));
        // The configuration by the batch file's own name, which a name
        // outside ASCII or with a `%` reaches as it is.
        let bat = exo_bat(3);
        assert!(bat.contains("%~dp0..\\..\\..\\Emulators\\Rust-DOS\\rust-dos.exe\""), "{bat}");
        assert!(bat.contains("--config \"%~dpn0.conf\""), "{bat}");
    }

    #[test]
    fn exo_dos_game() {
        let scratch =
            std::env::temp_dir().join(format!("rust-dos-make-config-exo-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&scratch);
        let game_files = scratch.join("eXoDOS").join("007Licen");
        std::fs::create_dir_all(&game_files).unwrap();
        let root = crate::hostfs::canonicalize_plain(&scratch).unwrap();
        let launchers = root.join("eXoDOS").join("!dos");
        let dir = launchers.join("007Licen");
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::create_dir_all(launchers.join("Not a game")).unwrap();
        let conf = "[dosbox]\nmemsize=16\n\n[autoexec]\nmount c .\\eXoDOS\\\n\
                    c:\ncd 007Licen\ncls\n@BONDE\nexit\n";
        std::fs::write(dir.join("dosbox.conf"), conf).unwrap();
        for bat in ["install.bat", "007 - Licence to Kill (1989).bat"] {
            std::fs::write(dir.join(bat), b"").unwrap();
        }
        assert!(is_exo_dosbox(&dir));
        // A dosbox.conf outside a collection's `!` folder isn't the layout's.
        std::fs::write(game_files.join("dosbox.conf"), "[dosbox]\n").unwrap();
        assert!(!is_exo_dosbox(&game_files));
        assert_eq!(collection_games(&launchers).unwrap(), std::slice::from_ref(&dir));

        let found = exo_dosbox(&dir).unwrap();
        assert_eq!(found.stem, "007 - Licence to Kill (1989)");
        assert_eq!((found.name.as_str(), found.year), ("007 - Licence to Kill", Some(1989)));
        assert!(found.exits);
        assert_eq!(found.autoexec, ["c:", "cd 007Licen", "cls", "@BONDE"]);
        assert_eq!(found.drives.len(), 1);
        assert_eq!(found.drives[0].0, "C");
        assert!(found.drives[0].1.starts_with("../.."), "{:?}", found.drives);

        // Named as eXo's batch file, whatever the game is called.
        let split = split_autoexec(&found.autoexec).unwrap().unwrap();
        let game = Game {
            name: "Another Name".into(),
            settings: found.settings.clone(),
            setup: split.setup,
            start: Start::Launch(Launch { exit: true, ..split.launch }),
            ..Game::default()
        };
        let files = exo_dosbox_files(&game, &dir, &found);
        assert_eq!(files[0].path, dir.join("007 - Licence to Kill (1989).conf"));
        assert_eq!(files[1].path, dir.join("007 - Licence to Kill (1989).bat"));
        let config = crate::config::parse(&files[0].text, &dir, None);
        let problems = (&config.errors, &config.warnings);
        let clean = problems.0.is_empty() && problems.1.is_empty();
        assert!(clean, "{:?}\n{}", problems, files[0].text);
        assert_eq!(config.launch.as_ref().map(|l| l.game.as_str()), Some("C:\\007LICEN\\BONDE"));
        assert!(config.drive(2).is_some());
        std::fs::remove_dir_all(&scratch).unwrap();
    }

    #[test]
    fn exo_dosbox_by_structure() {
        let conf = "[dosbox]\nmemsize=16\n\n[autoexec]\nmount c .\\Games\\\nc:\nBOND\nexit\n";
        let root = layout_tree(
            "dosbox-layout",
            &[
                // The layout under names of its own.
                "Games/!pc/Bond/Bond (1989).bat",
                "Games/!pc/Bond/install.bat",
                // Near misses: no launcher, a dosbox.conf that isn't
                // DOSBox's, launchers none of which is the game's, and a
                // folder whose name doesn't start with `!`.
                "Games/!pc/NoBat/readme.txt",
                "Games/!pc/NotDosbox/Not (1990).bat",
                "Games/!pc/TwoBats/one.bat",
                "Games/!pc/TwoBats/two.bat",
                "Games/pc/Bond/Bond (1989).bat",
            ],
            &["EXODOS/!DOS/Bare", "eXoMine/!mine/Bare", "eXoWin9x/!win9x/Bare"],
        );
        for dir in ["Games/!pc/Bond", "Games/!pc/NoBat", "Games/!pc/TwoBats", "Games/pc/Bond"] {
            std::fs::write(root.join(dir).join("dosbox.conf"), conf).unwrap();
        }
        std::fs::write(root.join("Games/!pc/NotDosbox/dosbox.conf"), "hello\n").unwrap();
        // eXo's DOSBox collections are taken by name: a dosbox.conf is
        // enough there. A name that only starts as theirs is not, and nor
        // is eXoWin9x, whose `!` folder holds years.
        for dir in ["EXODOS/!DOS/Bare", "eXoMine/!mine/Bare", "eXoWin9x/!win9x/Bare"] {
            std::fs::write(root.join(dir).join("dosbox.conf"), conf).unwrap();
        }

        let bond = root.join("Games/!pc/Bond");
        assert!(is_exo_dosbox(&bond));
        assert!(is_exo_dosbox(&root.join("EXODOS/!DOS/Bare")));
        for near in [
            "Games/!pc/NoBat",
            "Games/!pc/NotDosbox",
            "Games/!pc/TwoBats",
            "Games/pc/Bond",
            "eXoMine/!mine/Bare",
            "eXoWin9x/!win9x/Bare",
        ] {
            assert!(!is_exo_dosbox(&root.join(near)), "{near}");
        }
        let games = collection_games(&root.join("Games/!pc")).unwrap();
        assert_eq!(games, std::slice::from_ref(&bond));
        assert_eq!(exo_dosbox(&bond).unwrap().stem, "Bond (1989)");
        std::fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn discs_in_a_folder() {
        let dir = std::env::temp_dir().join(format!("rust-dos-make-config-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        for name in [
            "CD2.cue", "CD2.bin", "CD1.cue", "CD1.bin", "CD1.ccd", "CD1.img", "CD1.toc",
            "readme.txt", "other.iso",
        ] {
            std::fs::write(dir.join(name), b"").unwrap();
        }
        let discs = discs_in(&dir);
        let names: Vec<String> =
            discs.iter().map(|d| d.file_name().unwrap().to_string_lossy().to_string()).collect();
        assert_eq!(names, ["CD1.cue", "CD2.cue", "other.iso"]);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    /// The profile that make-config writes while the game's program isn't
    /// known, as `text` writes it, read back: the installer and the lines
    /// before it, for an installer in a folder, one whose folder has a
    /// space, and a batch file, which runs with CALL.
    #[test]
    fn make_config_s_installer_lines_are_found_again() {
        for (installer, call) in [
            (r"D:\SETUP.EXE", "SETUP.EXE"),
            (r"D:\INSTALL\SETUP.EXE", "SETUP.EXE"),
            (r"D:\MY SETUP\SETUP.EXE", "SETUP.EXE"),
            (r"D:\INSTALL.BAT", "CALL INSTALL.BAT"),
            (r"D:\MORE.EXE", "\"MORE.EXE\""),
            (r"D:\COPY.BAT", "CALL \"COPY.BAT\""),
            (r"D:\100% FULL\SET%UP.EXE", "SET%%UP.EXE"),
        ] {
            let game = Game {
                name: "Game".into(),
                setup: vec![r"SET TEMP=C:\".into()],
                start: Start::Installer(installer.into()),
                ..Game::default()
            };
            let text = text(&game, &[], &[]);
            assert!(text.contains(call), "{installer}: {text}");
            let found = installer_only(&text);
            assert_eq!(
                found,
                Some((vec![r"SET TEMP=C:\".to_string()], installer.to_string())),
                "{installer}: {text}"
            );
            // And the almanac's launch takes their place, after the SET.
            let LaunchFit::Added(added) = with_launch(&text, &ei(None)) else {
                panic!("{installer}: no launch in {text}");
            };
            let parsed = crate::config::parse(&added, Path::new("."), None);
            assert_eq!(parsed.launch, Some(ei(Some(installer))), "{installer}: {added}");
            assert_eq!(
                crate::config::autoexec_lines(&added),
                [r"SET TEMP=C:\"],
                "{installer}: {added}"
            );
            assert!(!added.contains("isn't known yet"), "{installer}: {added}");
        }
        // As a version without those quotes wrote it.
        let old = NOTED.replace("AUTO.EXE", "MORE.EXE");
        let (_, installer) = installer_only(&old).expect("an installer");
        assert_eq!(installer, r"D:\MORE.EXE");
    }

    const NOTED: &str = "[game]\nname=Enemy Infestation\noverlay=true\n\n\
        [drives]\nD=EI.iso cdrom\n\n\
        # The game's program isn't known yet: after the install, put it in\n\
        # a [launch] section, with installer= this one, in place of these\n\
        # lines.\n\
        [autoexec]\nSET TEMP=C:\\\nD:\nCD \\\nAUTO.EXE\n";

    fn ei(installer: Option<&str>) -> Launch {
        Launch {
            game: r"C:\PROGRA~1\ENEMYI~1\EI.EXE".into(),
            installer: installer.map(str::to_string),
            ..Launch::default()
        }
    }

    /// The almanac's launch in a profile that only runs the installer:
    /// the lines that did take its place, with the comment about them,
    /// and the lines before them stay. The almanac's installer wins over
    /// the one the lines ran, which the launch keeps when the almanac
    /// names none.
    #[test]
    fn the_almanac_s_launch_takes_the_place_of_the_installer_lines() {
        let rest = "[game]\nname=Enemy Infestation\noverlay=true\n\n\
            [drives]\nD=EI.iso cdrom\n\n[autoexec]\nSET TEMP=C:\\\n\n";
        let mark = FROM_ALMANAC;
        assert_eq!(
            with_launch(NOTED, &ei(Some(r"D:\SETUP.EXE"))),
            LaunchFit::Added(format!(
                "{rest}[launch]\n{mark}\n\
                 game=C:\\PROGRA~1\\ENEMYI~1\\EI.EXE\ninstaller=D:\\SETUP.EXE\n\n"
            ))
        );
        assert_eq!(
            with_launch(NOTED, &ei(None)),
            LaunchFit::Added(format!(
                "{rest}[launch]\n{mark}\n\
                 game=C:\\PROGRA~1\\ENEMYI~1\\EI.EXE\ninstaller=D:\\AUTO.EXE\n\n"
            ))
        );
        // Without the SET line, no [autoexec] is left.
        let bare = NOTED.replace("SET TEMP=C:\\\n", "");
        let LaunchFit::Added(added) = with_launch(&bare, &ei(None)) else {
            panic!("no launch in {bare}");
        };
        assert!(!added.contains("[autoexec]") && !added.contains("# lines."), "{added}");
        let end = format!(
            "[drives]\nD=EI.iso cdrom\n\n[launch]\n{mark}\n\
             game=C:\\PROGRA~1\\ENEMYI~1\\EI.EXE\ninstaller=D:\\AUTO.EXE\n\n"
        );
        assert!(added.ends_with(&end), "{added}");
        // The profile that results starts the game as its [launch] says.
        let parsed = crate::config::parse(&added, Path::new("."), None);
        assert_eq!(parsed.launch, Some(ei(Some(r"D:\AUTO.EXE"))));
    }

    /// A [launch] with an installer and no game yet runs the installer
    /// alone, and gets the program the player picks after the install, or
    /// the almanac's: in its place, with every other line as it was, and
    /// the folder and arguments that the section doesn't give.
    #[test]
    fn a_launch_without_a_game_gets_the_one_picked() {
        let head = "[game]\nname=E\n\n[autoexec]\nSET A=B\n\n[launch]\n";
        let rest = "# My setup\ninstaller=D:\\SETUP.EXE\ninstaller_args=/S\npatch=D:\\P.EXE\n";
        let tail = "\n[drives]\nD=EI.iso cdrom\n";
        let picked = Launch { args: Some("-w".into()), ..ei(Some(r"D:\OTHER.EXE")) };
        for empty in ["", "game=\n", "args=\ngame =\n"] {
            let text = format!("{head}{rest}{empty}{tail}");
            let only = installer_only(&text);
            assert_eq!(only, Some((vec!["SET A=B".into()], r"D:\SETUP.EXE".into())), "{text}");
            let wanted = format!("{head}game={}\nargs=-w\n{rest}{tail}", picked.game);
            assert_eq!(finish_install(&text, &picked), LaunchFit::Added(wanted.clone()));
            let mark = format!("[launch]\n{GAME_FROM_ALMANAC}\n");
            let fetched = wanted.replace("[launch]\n", &mark);
            assert_eq!(with_launch(&text, &picked), LaunchFit::Added(fetched));
            assert_eq!(installer_only(&wanted), None);
            let parsed = crate::config::parse(&wanted, Path::new("."), None);
            let launch = parsed.launch.expect("a launch");
            assert_eq!(launch.installer.as_deref(), Some(r"D:\SETUP.EXE"));
            assert_eq!(launch.patches.len(), 1);
        }
        // Arguments the section has are the player's.
        let text = format!("{head}args=-own\n{rest}{tail}");
        let LaunchFit::Added(added) = finish_install(&text, &picked) else {
            panic!("no launch in {text}");
        };
        assert!(added.contains("args=-own\n") && !added.contains("-w\n"), "{added}");
        // The install test needs the program's extension.
        let bare = Launch { game: r"C:\E\EI".into(), ..Launch::default() };
        assert!(matches!(finish_install(&text, &bare), LaunchFit::Unreadable(_)));
        // A byte order mark, which `config::parse` skips, hides no header.
        let marked = "\u{FEFF}[launch]\ninstaller=D:\\SETUP.EXE\n";
        assert!(installer_only(marked).is_some());
        let game = ei(None);
        let wanted = format!("[launch]\ngame={}\ninstaller=D:\\SETUP.EXE\n", game.game);
        assert_eq!(finish_install(marked, &game), LaunchFit::Added(wanted));
    }

    /// The almanac's game in a [launch] of the player's makes way for the
    /// next one fetched, so that fetching another game mends a wrong pick,
    /// and the player's lines stay. Without the comment that marks it, it
    /// is the player's.
    #[test]
    fn a_fetched_game_makes_way_for_the_next() {
        let text = "[launch]\ninstaller=D:\\SETUP.EXE\nargs=-own\nexit=true\n";
        let wrong = Launch {
            game: r"C:\EIDEMO\EI.EXE".into(),
            ..Launch::default()
        };
        let LaunchFit::Added(first) = with_launch(text, &wrong) else {
            panic!("no game in {text}");
        };
        let right = with_launch(text, &ei(None));
        assert_eq!(with_launch(&first, &ei(None)), right);
        assert!(matches!(right, LaunchFit::Added(t) if t.contains("args=-own\nexit=true\n")));
        let kept = first.replace(&format!("{GAME_FROM_ALMANAC}\n"), "");
        assert_eq!(with_launch(&kept, &ei(None)), LaunchFit::HasLaunch);
    }

    /// Profiles that say how the game starts keep it: a [launch] of their
    /// own, even one that doesn't read, commands that start the game,
    /// which look the same as an installer's without make-config's
    /// comment, and commands a player added under that comment. One whose
    /// [autoexec] only sets the machine up, which starts nothing, gets
    /// the launch after it.
    #[test]
    fn a_profile_that_starts_its_game_keeps_how() {
        let launch = ei(None);
        let own = "[game]\nname=E\n\n[launch]\ngame=C:\\E\\E.EXE\n";
        assert_eq!(with_launch(own, &launch), LaunchFit::HasLaunch);
        let broken = "[game]\nname=E\n\n[launch]\ngame=E.EXE\n";
        assert_eq!(with_launch(broken, &launch), LaunchFit::HasLaunch);
        let doom = "[game]\nname=Doom\n\n[autoexec]\nC:\nCD \\DOOM\nDOOM.EXE\n";
        assert_eq!(installer_only(doom), None);
        assert_eq!(with_launch(doom, &launch), LaunchFit::OwnCommands);
        let added = NOTED.replace("SET TEMP=C:\\\n", "C:\nCD \\TOOLS\nPATCH.EXE\n");
        assert_eq!(installer_only(&added), None);
        assert_eq!(with_launch(&added, &launch), LaunchFit::OwnCommands);
        // Comments of either kind set nothing up and start nothing.
        let setup = "[game]\nname=E\n\n[autoexec]\n; Sound\nSET BLASTER=A220 I7 D1 T6\n";
        assert_eq!(
            with_launch(setup, &launch),
            LaunchFit::Added(format!(
                "[game]\nname=E\n\n[autoexec]\n; Sound\nSET BLASTER=A220 I7 D1 T6\n\n\
                 [launch]\n{FROM_ALMANAC}\ngame=C:\\PROGRA~1\\ENEMYI~1\\EI.EXE\n\n"
            ))
        );
    }

    /// A [launch] that the almanac gave makes way for the next one, so
    /// that fetching another game mends a wrong pick: it takes the
    /// installer the first took from the profile's lines, where it names
    /// none. Without the comment that marks it, it is the player's.
    #[test]
    fn a_fetched_launch_makes_way_for_the_next() {
        let wrong = Launch {
            game: r"C:\EIDEMO\EI.EXE".into(),
            ..Launch::default()
        };
        let LaunchFit::Added(first) = with_launch(NOTED, &wrong) else {
            panic!("no launch in {NOTED}");
        };
        let LaunchFit::Added(second) = with_launch(&first, &ei(None)) else {
            panic!("the fetched launch stayed in {first}");
        };
        let parsed = crate::config::parse(&second, Path::new("."), None);
        assert_eq!(parsed.launch, Some(ei(Some(r"D:\AUTO.EXE"))), "{second}");
        assert!(parsed.errors.is_empty(), "{:?}", parsed.errors);
        assert!(!second.contains("EIDEMO"), "{second}");
        assert_eq!(second.matches("[launch]").count(), 1, "{second}");
        assert_eq!(
            crate::config::autoexec_lines(&second),
            [r"SET TEMP=C:\"],
            "{second}"
        );
        // An installer of its own wins over the one it would take.
        let LaunchFit::Added(third) = with_launch(&second, &ei(Some(r"D:\SETUP.EXE"))) else {
            panic!("the fetched launch stayed in {second}");
        };
        let parsed = crate::config::parse(&third, Path::new("."), None);
        assert_eq!(parsed.launch, Some(ei(Some(r"D:\SETUP.EXE"))), "{third}");
        // The comment taken out, the [launch] is the player's own.
        let kept = first.replace(&format!("{FROM_ALMANAC}\n"), "");
        assert_eq!(with_launch(&kept, &ei(None)), LaunchFit::HasLaunch);
    }

    /// The almanac's program without its extension can't take the
    /// installer that the profile's lines ran: its install test would
    /// never find it, and the [launch] wouldn't read, so the game
    /// wouldn't start at all. The profile stays as it was. Without an
    /// installer, the same program is a launch.
    #[test]
    fn a_program_without_its_extension_takes_no_installer() {
        let bare = Launch {
            game: r"C:\GAME\GAME".into(),
            ..Launch::default()
        };
        let LaunchFit::Unreadable(problem) = with_launch(NOTED, &bare) else {
            panic!("a launch that doesn't read was added to {NOTED}");
        };
        assert!(problem.contains("needs its extension"), "{problem}");
        let setup = "[game]\nname=E\n\n[autoexec]\nSET BLASTER=A220 I7 D1 T6\n";
        let LaunchFit::Added(added) = with_launch(setup, &bare) else {
            panic!("no launch in {setup}");
        };
        let parsed = crate::config::parse(&added, Path::new("."), None);
        assert_eq!(parsed.launch, Some(bare.clone()), "{added}");
        let with_extension = ei(Some(r"D:\SETUP.EXE"));
        assert_eq!(launch_problem(&with_extension), None);
        let installed = Launch {
            installer: Some(r"D:\SETUP.EXE".into()),
            ..bare
        };
        assert!(launch_problem(&installed).is_some_and(|p| p.contains("needs its extension")));
    }

    /// The platform of the almanac's installer is read only from the drive
    /// the disc is: a path on another drive opens no image.
    #[test]
    fn only_the_disc_s_drive_is_read_for_a_platform() {
        let missing = Path::new("no such disc.iso");
        assert_eq!(
            disc_program_platform(missing, 'D', r"C:\SETUP.EXE"),
            Ok(None)
        );
        assert!(disc_program_platform(missing, 'D', r"D:\SETUP.EXE").is_err());
    }
}
