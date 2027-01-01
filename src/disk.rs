use chrono::{DateTime, Datelike, Local, Timelike};
use std::borrow::Cow;
use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::io::{Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::rc::Rc;

use crate::cdrom::image::CdImage;
use crate::cdrom::Extent;
use crate::cdrom::iso9660::LongNames;
use crate::diskimage::{self, Chs, DiskImage, ImageKind, MemoryImage};
use crate::fat::{self, EntryRef, FatVolume};
use crate::hostfs::{self, File, OpenOptions};
use crate::memfs::{Bytes, MemFs, Node};
use crate::mount::MountSpec;

mod closed_files;
mod drives;
mod files;
mod host_alias;
mod host_dir;
mod identity;
mod layout;
mod locks;
mod look;
mod mount;
mod paths;
mod search;
mod state;
mod system_files;

use closed_files::ClosedFiles;
use host_alias::HostAliases;
pub(crate) use host_alias::SavedFolder;
pub(crate) use state::{FilesOnDiscs, JoinedDiscs, SavedDisc, SavedImage};
use host_dir::{DirCount, HostDirCache, HostStats, LargeUse, SearchKey, Size};
use identity::{FileId, moved_path};
pub use layout::{DriveKind, Fat32Layout, FatLayout, old_space};
pub use mount::{Discs, Picked};
pub use locks::{LOCK_VIOLATION, Lock, TASK_OWNER};
pub use search::NameFilter;

/// The open files are numbered as DOS numbers the entries of its System
/// File Table (see dos_files.rs), which the handles of each process refer
/// to: the first three are the standard devices, AUX, CON and PRN, which
/// are always open; the files opened come after them.
pub const SFT_AUX: u16 = 0;
pub const SFT_CON: u16 = 1;
pub const SFT_PRN: u16 = 2;
pub const FIRST_FILE: u16 = 3;
/// The number of entries in the System File Table (FILES=), as DOSBox
/// has them. At most 128, for `DiskController::sft_dirty`.
pub const FILES: u16 = 127;
/// The number of entries a Win32 call can open files in
/// (`win32_open_call`). Windows 9x's IFSMgr gives Win32 programs file
/// handles as they need them, and FILES= limits only DOS's opens, so the
/// entries past `FILES` take a Win32 open once DOS's table is full. They
/// have no copy in DOS memory, which has room for `FILES` only.
pub const WIN32_FILES: u16 = 4096;

// Drive numbers are 0-based (0=A:, 2=C:, 25=Z:).
pub const DRIVE_C: u8 = 2;
pub const DRIVE_D: u8 = 3;
pub const DRIVE_Z: u8 = 25;
/// A: and B: are the BIOS floppy units: whatever is mounted there is a
/// floppy drive.
pub const FLOPPY_DRIVES: u8 = 2;
/// Number of drive letters reported to programs (LASTDRIVE=Z).
pub const LASTDRIVE: u8 = 26;
/// Disks mounted by number instead of letter (`MOUNT 2 disk.img`, as in
/// DOSBox): images the BIOS has as units without a DOS drive, 0 and 1 the
/// floppy units 00h and 01h, 2 and 3 the hard disks 80h and 81h. The drive
/// table has them after Z:.
pub const NUMBERED_DRIVES: u8 = 4;
/// The drive table's size: the lettered drives, then the numbered ones.
pub const DRIVE_SLOTS: u8 = LASTDRIVE + NUMBERED_DRIVES;

/// Volume label used when a mount doesn't specify one.
pub const DEFAULT_LABEL: &str = "RUSTDOS";

/// Usable data clusters on a 1.44 MB floppy with 512-byte clusters.
const FLOPPY_CLUSTERS: u16 = 2847;

/// DOS time and date of the files held in memory: 1 January 2020.
const MEMORY_TIME: u16 = 0x0000;
const MEMORY_DATE: u16 = 0x5021;

/// A list of path components as the FAT driver takes them.
fn refs<S: AsRef<str>>(parts: &[S]) -> Vec<&str> {
    parts.iter().map(AsRef::as_ref).collect()
}

/// A path on a disk image the way DOS shows it: its components as they are
/// in the directory entries, "GAMES\DOOM".
fn canonical_path(parts: &[&str]) -> String {
    parts.iter().map(|p| fat::canonical_name(p).unwrap_or_else(|| p.to_ascii_uppercase())).collect::<Vec<_>>().join("\\")
}

pub fn drive_letter(drive: u8) -> char {
    (b'A' + drive) as char
}

/// The drive table's place of the disk mounted as `number` (0 to 3).
pub const fn numbered_drive(number: u8) -> u8 {
    LASTDRIVE + number
}

/// The BIOS unit of the disk mounted as `number`: 00h and 01h for the
/// floppies 0 and 1, 80h and 81h for the hard disks 2 and 3.
pub const fn numbered_unit(number: u8) -> u8 {
    if number < FLOPPY_DRIVES { number } else { 0x80 + number - FLOPPY_DRIVES }
}

/// The number of a disk mounted by number, None for a lettered drive.
pub fn drive_number(drive: u8) -> Option<u8> {
    (LASTDRIVE..DRIVE_SLOTS).contains(&drive).then(|| drive - LASTDRIVE)
}

/// A drive as MOUNT and `[drives]` name it: "C", or "2" for a disk
/// mounted by number.
/// The hard disk image the archive `path` holds, to mount instead of its
/// files (`archive_image`): a .vhd, or an image bigger than a floppy and
/// not a CD's. None for an archive of files.
pub fn archive_hard_disk(path: &Path) -> Option<String> {
    use crate::overlay::Lower;
    if !hostfs::is_file(path) || !crate::archive::is_archive_name(path) {
        return None;
    }
    let _opening = crate::beside::Opening::as_around();
    let stack = crate::archive::open_variant(path, None).ok()?;
    let image = archive_image(&stack.files())?;
    let ext = image.rsplit_once('.').map(|(_, x)| x.to_ascii_lowercase()).unwrap_or_default();
    let disk = match ext.as_str() {
        "vhd" => true,
        "img" | "ima" | "dsk" => stack.metadata(&image).is_ok_and(|m| m.len > 2_949_120),
        _ => false,
    };
    disk.then_some(image)
}

/// The disk or CD image an archive holds, of its files (paths from its
/// root), to mount instead of the files (`image_of`). None if there are
/// programs beside it.
fn archive_image(files: &[String]) -> Option<String> {
    if has_programs(files) {
        return None;
    }
    image_of(files)
}

/// Whether some of an archive's files (paths from its root) are
/// programs: .exe, .com or .bat files.
pub fn has_programs(files: &[String]) -> bool {
    let extension = |f: &str| f.rsplit_once('.').map(|(_, x)| x.to_ascii_lowercase()).unwrap_or_default();
    files.iter().any(|f| matches!(extension(f).as_str(), "exe" | "com" | "bat"))
}

/// The disk or CD image to mount of an archive's files (paths from its
/// root): its one CUE sheet, else its one CloneCD descriptor (whose
/// `.img` would count as a second image), else its one image. None if
/// it has no image, or several.
pub fn image_of(files: &[String]) -> Option<String> {
    let extension = |f: &str| f.rsplit_once('.').map(|(_, x)| x.to_ascii_lowercase()).unwrap_or_default();
    let one = |wanted: &dyn Fn(&str) -> bool| -> Option<String> {
        let found: Vec<&String> = files.iter().filter(|f| wanted(f)).collect();
        match found.as_slice() {
            [one] => Some((*one).clone()),
            _ => None,
        }
    };
    one(&|f| matches!(extension(f).as_str(), "cue" | "ins" | "inst" | "bdn"))
        .or_else(|| one(&|f| extension(f) == "ccd"))
        .or_else(|| one(&|f| crate::mount::is_image_name(Path::new(f))))
}

/// The images that the pick of a package's loose disc image
/// (`loose_image`) takes from among a game's files: those whose extension
/// only images have. Games keep their data in `.bin`, `.img` and `.dsk`
/// files too.
const SURE_IMAGES: &[&str] = &["cue", "bdn", "ccd", "mds", "b5t", "b6t", "iso", "chd", "vhd"];

/// GOG's CUE sheets, which count only beside the `.gog` of their name:
/// InstallShield's scripts and AdLib's instruments are `.ins` files too.
const GOG_SHEETS: &[&str] = &["ins", "inst"];

/// The disc image of `images` (paths) to mount (`image_of`). Err with the
/// images when there are several, so that a warning can name them.
pub fn pick_image(images: &[String]) -> Result<Option<String>, Vec<String>> {
    if let Some(picked) = image_of(images) {
        return Ok(Some(picked));
    }
    let several: Vec<String> = images
        .iter()
        .filter(|p| crate::mount::is_image_name(Path::new(p)))
        .cloned()
        .collect();
    match several.len() {
        0 | 1 => Ok(None),
        _ => Err(several),
    }
}

/// A game package's one loose disc image, of its files (`/`-separated
/// paths from its root), for a package whose configuration names no
/// drives and whose `automount` folder has none (GAME-PACKAGES.md). The
/// pick looks only at the files with an extension that game data doesn't
/// use, and GOG's sheets beside their `.gog`, so that a data file is
/// never taken for an image. A disc can have several of these files, a
/// rip's `GAME.CUE` beside its `GAME.CCD`, which share a folder and a
/// name; two discs, or a disc and a hard disk image, are several images.
/// A Mac's metadata files (`__MACOSX/`, `._GAME.CUE`) don't count. Err
/// with the images when there are several.
pub fn loose_image(files: &[String]) -> Result<Option<String>, Vec<String>> {
    let has = |path: &str, list: &[&str]| {
        Path::new(path)
            .extension()
            .is_some_and(|e| list.iter().any(|s| e.eq_ignore_ascii_case(s)))
    };
    let lower: std::collections::BTreeSet<String> =
        files.iter().map(|p| p.to_ascii_lowercase()).collect();
    let gog_beside = |path: &str| {
        let stem = path.rsplit_once('.').map_or(path, |(stem, _)| stem);
        lower.contains(&format!("{stem}.gog").to_ascii_lowercase())
    };
    let mac = |path: &str| {
        let name = path.rsplit('/').next().unwrap_or(path);
        path.split('/').any(|part| part.eq_ignore_ascii_case("__MACOSX")) || host_private(name)
    };
    let images: Vec<String> = files
        .iter()
        .filter(|p| !mac(p))
        .filter(|p| has(p, SURE_IMAGES) || (has(p, GOG_SHEETS) && gog_beside(p)))
        .cloned()
        .collect();
    let discs: std::collections::BTreeSet<String> = images
        .iter()
        .map(|p| p.rsplit_once('.').map_or(p.as_str(), |(stem, _)| stem).to_ascii_lowercase())
        .collect();
    if discs.len() > 1 {
        return Err(images);
    }
    pick_image(&images)
}

/// The kind of drive that `loose_image`'s pick goes in: a hard disk for a
/// `.vhd`, a CD-ROM drive for the others.
pub fn loose_image_kind(image: &str) -> DriveKind {
    match Path::new(image).extension() {
        Some(e) if e.eq_ignore_ascii_case("vhd") => DriveKind::HardDisk,
        _ => DriveKind::CdRom,
    }
}

pub fn drive_key(drive: u8) -> String {
    match drive_number(drive) {
        Some(number) => number.to_string(),
        None => drive_letter(drive).to_string(),
    }
}

/// A drive as messages name it: "C:", or "2" for a disk mounted by number.
pub fn drive_name(drive: u8) -> String {
    match drive_number(drive) {
        Some(number) => number.to_string(),
        None => format!("{}:", drive_letter(drive)),
    }
}

/// Split an optional leading "X:" off a DOS path. Works on bytes so that a
/// lossily-decoded non-ASCII first character can never cause a panic.
pub fn parse_drive_prefix(path: &str) -> (Option<u8>, &str) {
    let b = path.as_bytes();
    if b.len() >= 2 && b[1] == b':' && b[0].is_ascii_alphabetic() {
        (Some(b[0].to_ascii_uppercase() - b'A'), &path[2..])
    } else {
        (None, path)
    }
}

/// Whether `path` ends in a slash or backslash after a name, which leaves
/// its last name empty: "C:\GAMES\", "GAMES/". MS-DOS refuses such a
/// path with path not found (03h) in the calls that create, open, find,
/// delete or read the attributes of a file, whether a file, a folder or
/// nothing has the name before the slash, and makes nothing. PKUNZIP
/// creates a ZIP's folder entry ("DATA/") as a file, expects that error
/// and makes the folder after it. A drive's root ("C:\", "\") is no
/// such path.
pub fn ends_in_separator(path: &str) -> bool {
    let (_, rest) = parse_drive_prefix(path);
    rest.ends_with(['\\', '/']) && !rest.trim_end_matches(['\\', '/']).is_empty()
}

/// DOS volume labels are at most 11 uppercase characters.
pub fn normalize_label(label: &str) -> String {
    label.trim().to_ascii_uppercase().chars().take(11).collect()
}

/// Whether DOS allows `c` in a file name.
fn dos_name_char(c: char) -> bool {
    c.is_ascii_alphanumeric() || "!#$%&'()-@^_`{}~".contains(c)
}

/// Whether `name` already is a DOS 8.3 name, in any case.
fn is_short_name(name: &str) -> bool {
    let (stem, ext) = name.rsplit_once('.').unwrap_or((name, ""));
    !stem.is_empty()
        && stem.len() <= 8
        && ext.len() <= 3
        && !name.ends_with('.')
        && stem.chars().chain(ext.chars()).all(dos_name_char)
}

/// The name a new file or directory gets on a host drive when a program
/// asks for `name`. DOS's own calls uppercase an 8.3 name. A long-name
/// call (`keep_case`: a Win32 call, `long_name_call`) keeps the case it
/// was given, as Windows 9x does, whose VFAT gives a name that isn't all
/// uppercase a long-name entry:
/// Alice's installer makes "Program Files\EA Games" and the game writes
/// "config.cfg". A longer name keeps its case from DOS's calls too: on
/// DOS they would cut it to 8.3, but the name is made as asked, and what
/// DOS programs see of it is its generated 8.3 name either way. Oni's
/// setup makes "level0_Final.dat", and Oni reads the "Final" in the
/// name back, case and all.
pub(crate) fn new_entry_name(name: &str, keep_case: bool) -> String {
    if !keep_case && is_short_name(name) {
        name.to_ascii_uppercase()
    } else {
        name.to_string()
    }
}

/// Whether a host folder's entry `name` is the host's or Rust-DOS's own
/// and no file of the drive: an overlay's list of deleted names, a file
/// still being copied in, and what macOS and Linux desktops leave in the
/// folders they show and on the disks they mount. Programs don't see
/// these, in a listing or by name. Any other name that starts with a dot
/// is a file like the rest, as on Windows 95, where ".256" is a long name
/// with the short name 256~1: Myth keeps its 256-color collections in a
/// folder of that name, and its 1.3 patch copies one.
///
/// Case doesn't count: on a host that folds case, ".RUST-DOS-DELETED"
/// is the overlay's file, so a program that could create it would
/// replace the list. Every file Rust-DOS keeps in a host folder has a
/// name that starts with ".rust-dos" (`overlay::DELETED`) or ends with
/// `shared_disk::PARTIAL`.
pub(crate) fn host_private(name: &str) -> bool {
    let starts = |prefix: &str| {
        name.get(..prefix.len())
            .is_some_and(|s| s.eq_ignore_ascii_case(prefix))
    };
    let ends = |suffix: &str| {
        let at = name.len().wrapping_sub(suffix.len());
        name.get(at..)
            .is_some_and(|s| s.eq_ignore_ascii_case(suffix))
    };
    const DESKTOP: [&str; 11] = [
        ".DS_Store",
        ".localized",
        ".Spotlight-V100",
        ".Trashes",
        ".fseventsd",
        ".TemporaryItems",
        ".DocumentRevisions-V100",
        ".VolumeIcon.icns",
        ".apdisk",
        ".com.apple.timemachine.donotpresent",
        ".directory",
    ];
    starts(".rust-dos")
        || (name.starts_with('.') && ends(crate::shared_disk::PARTIAL))
        || starts("._")
        || starts(".Trash-")
        || DESKTOP.iter().any(|d| d.eq_ignore_ascii_case(name))
}

/// The DOS names of the entries of a directory, given in the order that
/// numbers them, as Windows 98 SE's VFAT makes them: names that are 8.3
/// already are only uppercased; the others lose their spaces and other
/// characters DOS doesn't allow, and become the start of the name with
/// the first number, `~N`, that makes a whole 8.3 name no entry has. So
/// the number counts per start and extension together: "Day Of The
/// Tentacle.BIN" and ".cue" are DAYOFT~1.BIN and DAYOFT~1.CUE, and
/// "DemiseAnim.ocx" beside "DEMISE Internet Server.exe" is DEMISE~1.OCX,
/// as GetShortPathNameA gives them on Windows 98 SE
/// (fixtures/probe-host-aliases). `fat::alias` numbers a FAT disk's
/// the same way, though it turns the characters DOS doesn't allow into
/// "_" where this drops them.
pub fn short_names<S: AsRef<str>>(names: &[S]) -> Vec<String> {
    let none = std::collections::HashSet::new();
    short_names_beside(names, &none, &none, AliasRule::Windows)
}

/// The DOS names rust-dos gave host folders' entries before it took
/// Windows' (`short_names`), made to match DOSBox's, which count `~N`
/// per start of the name whatever the extension: "Day Of The
/// Tentacle.BIN" and ".cue" are DAYOFT~1.BIN and DAYOFT~2.CUE. eXoDOS's
/// Ocean Battle starts "Ocean Battle.exe" as OCEANB~3 by this rule. So
/// rust-dos's names and those of DOSBox's configurations,
/// so DOSBox's configurations, and programs installed on a host folder
/// before then, may name files by them: a lookup that finds no entry by
/// Windows' names tries these next (`Dos::host_entry_named`), and
/// importing a DOSBox configuration maps them to the host's names
/// (`import::host_path`). CD-ROM images and folders made into one keep
/// them for the names of their records.
pub fn dosbox_short_names<S: AsRef<str>>(names: &[S]) -> Vec<String> {
    let none = std::collections::HashSet::new();
    short_names_beside(names, &none, &none, AliasRule::DosBox)
}

/// How `short_names_beside` numbers the names it makes.
#[derive(Clone, Copy, PartialEq, Eq)]
enum AliasRule {
    /// The first number free for the whole 8.3 name (`short_names`).
    Windows,
    /// One count for each start of a name (`dosbox_short_names`).
    DosBox,
}

/// `short_names` for names new to a folder whose other entries keep their
/// aliases (`HostAliases`): a name that is 8.3 already is its own alias
/// unless it is in `live`, the aliases those entries have, and the others
/// get the first numbers free that are in neither `live` nor `held`, the
/// aliases of entries just gone.
fn short_names_beside<S: AsRef<str>>(
    names: &[S],
    live: &std::collections::HashSet<String>,
    held: &std::collections::HashSet<String>,
    rule: AliasRule,
) -> Vec<String> {
    let mut used = live.clone();
    let mut result = vec![String::new(); names.len()];
    // 8.3 names come first, so that no generated name takes one.
    let mut long = Vec::new();
    for (i, name) in names.iter().enumerate() {
        let upper = name.as_ref().to_ascii_uppercase();
        if is_short_name(&upper) && used.insert(upper.clone()) {
            result[i] = upper;
        } else {
            long.push(i);
        }
    }
    // Names that start with a dot are numbered last: host drives showed
    // none of them before, and the names the others had stay theirs.
    // Windows numbers by when each file was made, which a host folder
    // doesn't keep.
    long.sort_by_key(|&i| names[i].as_ref().starts_with('.'));
    // The last number each start (and, by Windows' rule, extension)
    // took: the numbers below it are taken, so the search for a free one
    // goes on from there.
    let mut counters: HashMap<(String, String), u32> = HashMap::new();
    for i in long {
        // Windows drops the dots a name starts with: "..foo" is FOO~1,
        // ".a.b" A~1.B.
        let upper = names[i].as_ref().to_ascii_uppercase();
        let upper = upper.trim_start_matches('.');
        let (stem, ext) = match upper.rsplit_once('.') {
            Some((stem, ext)) if !stem.is_empty() => (stem, ext),
            _ => (upper, ""),
        };
        // Windows turns the characters that a long name may have and an
        // 8.3 name may not, + , ; = [ ], into "_" (Microsoft's "How
        // Windows generates 8.3 file names from long file names", KB
        // 142982); main's rule dropped them.
        let clean = |part: &str| -> String {
            part.chars()
                .filter_map(|c| match c {
                    '+' | ',' | ';' | '=' | '[' | ']' if rule == AliasRule::Windows => Some('_'),
                    c if dos_name_char(c) => Some(c),
                    _ => None,
                })
                .collect()
        };
        let mut stem = clean(stem);
        if stem.is_empty() {
            stem = "NONAME".to_string();
        }
        let ext: String = clean(ext).chars().take(3).collect();
        let key_ext = if rule == AliasRule::Windows { ext.clone() } else { String::new() };
        let counter = counters.entry((stem.chars().take(6).collect(), key_ext)).or_insert(0);
        loop {
            *counter += 1;
            let suffix = format!("~{}", counter);
            let keep = stem.len().min(8 - suffix.len());
            let mut name = format!("{}{}", &stem[..keep], suffix);
            if !ext.is_empty() {
                name = format!("{}.{}", name, ext);
            }
            if !held.contains(&name) && used.insert(name.clone()) {
                result[i] = name;
                break;
            }
        }
    }
    result
}

/// How a host directory or disk image is presented to DOS.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MountOptions {
    pub kind: DriveKind,
    pub label: Option<String>,
    pub read_only: bool,
    /// The images after the first of a drive mounted from a list of them,
    /// which Ctrl+F4 steps through.
    pub more_images: Vec<PathBuf>,
    /// A hard disk image's geometry, where it can't be found from the
    /// image.
    pub geometry: Option<Chs>,
    /// Where a booted system finds the disk or CD-ROM drive on the IDE
    /// channels (`-ide`); None where it goes by default.
    pub ide: Option<crate::ide::IdeSlot>,
    /// The disk image boots when Rust-DOS starts (`-boot`). One drive at a
    /// time has it (`DiskController::set_boot_drive`).
    pub boot: bool,
    /// A host directory on D: to Y: is a hard disk of a booted system
    /// (`shared_disk`) unless this says no (`-noshare`); C: only with yes
    /// (`-share`). None goes by the letter.
    pub share: Option<bool>,
    /// The folder a host directory's changes go to, which leave the
    /// directory as it is (`-overlay`, `overlay`); a disk image's go to a
    /// delta file in it (`diskdelta`).
    pub overlay: Option<PathBuf>,
    /// A hard disk image is written as it is (`-inplace`). Without it, or
    /// an overlay folder, its changes go to a delta file beside it
    /// (`<image>.rdelta`), and the image stays as it is.
    pub in_place: bool,
    /// The launch configuration of an archive's .dosc (its `[variant]`
    /// folder) over the archive (`-variant`).
    pub variant: Option<String>,
    /// How the CD reads its first pregap's sectors that the image doesn't
    /// keep (`-pregap`): as a pressed disc's zeros, failing as sectors a
    /// drive can't read, or by the program that reads them
    /// (`CdImage::set_pregap`). None follows `cd_pregap`
    /// (`DiskController::set_cd_pregap`).
    pub pregap: Option<crate::diskio::CdPregap>,
}

impl Default for MountOptions {
    fn default() -> Self {
        Self {
            kind: DriveKind::HardDisk,
            label: None,
            read_only: false,
            more_images: Vec::new(),
            geometry: None,
            ide: None,
            boot: false,
            share: None,
            overlay: None,
            in_place: false,
            variant: None,
            pregap: None,
        }
    }
}

/// Public snapshot of a mounted drive.
#[derive(Clone, Debug)]
pub struct DriveInfo {
    pub drive: u8,
    pub kind: DriveKind,
    /// Host directory; `None` for the drives held in memory and images.
    /// Under an overlay, the directory below it.
    pub root: Option<PathBuf>,
    /// The folder a host directory's changes go to, under an overlay, or
    /// the delta file a disk image's do.
    pub overlay: Option<PathBuf>,
    /// The disk or CD image the drive shows.
    pub image: Option<PathBuf>,
    /// All the images of a drive mounted from a list of them, and which one
    /// it shows.
    pub images: Vec<PathBuf>,
    pub image_index: usize,
    pub label: String,
    /// True for CD-ROMs, `-ro` mounts and the drives held in memory.
    pub read_only: bool,
    pub current_dir: String,
    /// The mount as it was asked for (the path as given, the options before
    /// the label defaults and CD images' type), as the configuration file
    /// has it. None for the drives held in memory.
    pub mount: Option<MountSpec>,
}

impl DriveInfo {
    pub fn letter(&self) -> char {
        drive_letter(self.drive)
    }

    /// "C:", or "2" for a disk mounted by number.
    pub fn name(&self) -> String {
        drive_name(self.drive)
    }
}

/// What holds a drive's files.
enum Storage {
    /// A host directory, acting as the drive's root: the directory itself,
    /// or the root of the drive's overlay (`layerN:/`).
    Host(PathBuf),
    /// A tree held in memory, whose files are either in memory too or on
    /// the CD image.
    Tree {
        files: MemFs,
        image: Option<Rc<CdImage>>,
        /// The sectors of the CD's file system (`IsoVolume::sectors`): 0
        /// for a disc without one, or without a disc.
        sectors: u32,
        /// The tree whose names Windows 98 shows for the disc
        /// (`IsoVolume::long_names`): `Primary` without a disc.
        long_names: LongNames,
        /// The label the built-in Windows gives for the disc in place of
        /// DOS's, kept from when it went in (`IsoVolume::win32_label`, or
        /// "Audio CD" for a disc of audio tracks alone). None without a
        /// disc, and where the mount names the label.
        win32_label: Option<String>,
    },
    /// The FAT file system of a floppy or hard disk image.
    Fat(Rc<FatVolume>),
    /// A disk mounted by number: its sectors for the BIOS, and no files.
    Raw(Rc<DiskImage>),
}

/// A drive's write overlay (`overlay::Overlay`), as long as the drive has
/// it: over a host directory, or an archive.
struct Overlaid {
    layer: hostfs::Layer,
    /// The directory or archive below, and where the changes go.
    lower: PathBuf,
    upper: Option<PathBuf>,
}

impl Overlaid {
    /// A path under the overlay's root as people know it: under the
    /// directory or archive below.
    fn shown(&self, path: &Path) -> Option<PathBuf> {
        path.starts_with(self.layer.root()).then(|| self.lower.join(hostfs::layer_path(path)))
    }
}

struct Drive {
    kind: DriveKind,
    storage: Storage,
    current_dir: String, // DOS directory relative to root (e.g., "GAMES\DOOM")
    label: String,
    /// The label SetVolumeLabelA gave the drive in place of `label`, ""
    /// for none, until another disk goes in or the drive is mounted
    /// again. A state keeps it in a section of its own (LABL).
    set_label: Option<String>,
    read_only: bool,
    /// The mount as it was asked for, which the configuration keeps.
    mount: Option<MountSpec>,
    /// The images of a drive mounted from images, and which one is in.
    images: Vec<PathBuf>,
    image: usize,
    /// The images that `mount` names, while others that joined them
    /// (`DiskController::set_images`) are among `images` too.
    own: Option<Vec<PathBuf>>,
    /// Another disk went in since INT 13h last looked (AH=16h).
    media_changed: bool,
    /// For a host folder mounted as a CD, the disc made from it that a
    /// booted system's CD-ROM drive reads (`prepare_boot_cds`).
    boot_cd: Option<Rc<CdImage>>,
    /// For a host directory shared with a booted system, the disk made of
    /// it (`prepare_shared_disks`).
    shared: Option<crate::shared_disk::SharedDisk>,
    /// The overlay the drive's files are in: a host directory's with
    /// `-overlay`, or an archive's.
    overlay: Option<Overlaid>,
    /// The files that its images were opened with (beside.rs).
    beside: Vec<PathBuf>,
    /// Whether a batch file, a program or a state from elsewhere mounted
    /// it: its images open only what the machine was given.
    by_guest: bool,
}

impl Drive {
    fn writable(&self) -> bool {
        !self.read_only
    }

    /// The label DOS and the built-in Windows give: the one
    /// SetVolumeLabelA set, or the one the drive was mounted with.
    fn shown_label(&self) -> &str {
        self.set_label.as_deref().unwrap_or(&self.label)
    }

    /// The host directory behind the drive, if there is one.
    fn host_root(&self) -> Option<&Path> {
        match &self.storage {
            Storage::Host(root) => Some(root),
            _ => None,
        }
    }

    /// The host directory as people know it: under an overlay, the one
    /// below.
    fn shown_root(&self) -> Option<&Path> {
        match &self.overlay {
            Some(overlaid) if self.host_root().is_some() => Some(&overlaid.lower),
            _ => self.host_root(),
        }
    }

    /// A path under the drive's overlay as people know it, in the
    /// directory or archive below; others as they are.
    fn shown(&self, path: PathBuf) -> PathBuf {
        self.overlay.as_ref().and_then(|o| o.shown(&path)).unwrap_or(path)
    }

    /// `shown` the other way: the path that the drive's images have for
    /// one as people know it.
    fn unshown(&self, path: &Path) -> PathBuf {
        let inner = self.overlay.as_ref().and_then(|o| {
            let inner = path.strip_prefix(&o.lower).ok()?;
            Some(o.layer.root().join(inner))
        });
        inner.unwrap_or_else(|| path.to_path_buf())
    }

    /// The images the drive was mounted from, without those that joined
    /// them.
    fn own_images(&self) -> &[PathBuf] {
        self.own.as_deref().unwrap_or(&self.images)
    }

    /// Whether the drive was mounted from `image` or has it in. One that
    /// only joined its images leaves for a drive that is mounted from it
    /// (`DiskController::take_from_others`).
    fn holds(&self, image: &Path) -> bool {
        self.holds_one(|own| own == image)
    }

    /// `holds`, for an image that `is` tells.
    fn holds_one(&self, is: impl Fn(&Path) -> bool) -> bool {
        self.own_images().iter().chain(self.images.get(self.image)).any(|image| is(image))
    }

    /// `holds`, for the image `inner` of the archive at `archive`. Each
    /// mount of an archive gives its images paths of its own (`layerN:/`).
    fn holds_of_archive(&self, archive: &Path, inner: &str) -> bool {
        self.overlay.as_ref().is_some_and(|o| o.lower == archive)
            && self.holds_one(|image| hostfs::layer_path(image).eq_ignore_ascii_case(inner))
    }

    /// The mount that has image `index` in the drive, and the image's
    /// place in it, as a save state keeps them: the drive's own for an
    /// image it was mounted from, and a mount of that image alone for one
    /// that joined. The label a mount names is its own images'.
    fn mount_of(&self, index: usize) -> (Option<MountSpec>, usize) {
        let Some((own, image)) = self.own.as_ref().zip(self.images.get(index)) else {
            return (self.mount.clone(), index);
        };
        if let Some(at) = own.iter().position(|i| i == image) {
            return (self.mount.clone(), at);
        }
        let alone = self.mount.clone().map(|mut spec| {
            spec.path = image.clone();
            spec.opts.label = None;
            spec.opts.more_images.clear();
            spec.opts.variant = None;
            spec
        });
        (alone, 0)
    }

    /// The options that image `index` is opened with.
    fn options_of(&self, index: usize) -> MountOptions {
        self.mount_of(index).0.map(|m| m.opts).unwrap_or_default()
    }

    /// The drive's files, if they are held in memory.
    fn tree(&self) -> Option<&MemFs> {
        match &self.storage {
            Storage::Tree { files, .. } => Some(files),
            _ => None,
        }
    }

    fn image(&self) -> Option<&Rc<CdImage>> {
        match &self.storage {
            Storage::Tree { image, .. } => image.as_ref(),
            _ => None,
        }
    }

    /// The sectors of the file system on the drive's CD image, read from
    /// its primary volume descriptor when it went in: None without an
    /// image, 0 for a disc of audio tracks alone.
    fn image_sectors(&self) -> Option<u32> {
        match &self.storage {
            Storage::Tree {
                image: Some(_),
                sectors,
                ..
            } => Some(*sectors),
            _ => None,
        }
    }

    /// For a drive that holds a CD image, the tree whose names Windows
    /// 98 shows for the disc.
    fn cd_long_names(&self) -> Option<LongNames> {
        match &self.storage {
            Storage::Tree {
                image: Some(_),
                long_names,
                ..
            } => Some(*long_names),
            _ => None,
        }
    }

    /// The file system of a drive mounted from a disk image.
    fn fat(&self) -> Option<&Rc<FatVolume>> {
        match &self.storage {
            Storage::Fat(volume) => Some(volume),
            _ => None,
        }
    }

    /// The floppy or hard disk image in the drive, as the BIOS reads it:
    /// the one mounted, or the disk made of a shared host directory.
    fn disk(&self) -> Option<&Rc<DiskImage>> {
        self.mounted_disk().or(self.shared.as_ref().map(|s| &s.disk))
    }

    /// The floppy or hard disk image mounted in the drive.
    fn mounted_disk(&self) -> Option<&Rc<DiskImage>> {
        match &self.storage {
            Storage::Fat(volume) => Some(volume.disk()),
            Storage::Raw(disk) => Some(disk),
            _ => None,
        }
    }
}

/// An open file as the System File Table has it (`DiskController::sft_entry`).
pub struct SftEntry {
    pub refs: u16,
    /// The access mode it was opened with, and 8000h for an FCB's.
    pub mode: u16,
    pub device: Option<CharDevice>,
    pub drive: u8,
    /// The PSP of the process that opened it.
    pub owner: u16,
    /// Its name as in a directory entry: 8 characters and 3 of extension.
    pub name: [u8; 11],
    pub size: u32,
    pub time: u16,
    pub date: u16,
    /// A device in raw mode (bit 5 of IOCTL 4400h's information word).
    pub raw: bool,
}

struct OpenFile {
    data: OpenData,
    drive: u8,
    /// PSP of the process that opened the file. DOS closes a process's files
    /// when it terminates.
    owner: u16,
    /// The file, whatever name opened it (`DiskController::file_id`).
    id: FileId,
    /// The file as it was opened, for a save state to open it again: its
    /// full DOS path and access mode.
    path: String,
    mode: u8,
    /// The handles and FCBs that refer to it: it is closed when the last
    /// of them is.
    refs: u16,
    /// Opened for an FCB rather than a handle.
    fcb: bool,
    /// Made by a create call over a file that had bytes: they go
    /// when the program first uses the handle (`DiskController::settle`).
    empty_on_use: bool,
    /// A device a program put in raw (binary) mode with IOCTL 4401h:
    /// its output goes out as it is, a tab without being expanded.
    raw: bool,
}

impl OpenFile {
    /// The number for the file (`FileId::key`).
    fn key(&self) -> u64 {
        self.id.key()
    }

    /// Give a host file the guest changed the time of that change by the
    /// machine's clock (`HostFile::stamp_written`), for a file that goes
    /// without a close call: a terminating process's FCBs, the files of
    /// a drive taken away, or every file as the shell is reloaded.
    fn stamp_written(&self) {
        if let OpenData::Host(file, Some(_)) = &self.data {
            file.stamp_written();
        }
    }
}

/// Empty a file a create call opened, which nothing has used yet.
fn empty_created(open: &OpenFile) {
    match &open.data {
        OpenData::Host(file, _) => {
            let _ = file.set_len(0);
        }
        OpenData::Fat { volume, at, write: true, .. } => {
            let _ = volume.truncate(*at, 0);
        }
        _ => {}
    }
}

/// What an open handle reads and writes.
enum OpenData {
    /// A host file, and its host path when it was opened for writing, by
    /// which writes tell the searches of its folder that it changed
    /// (`HostDirCache::touched`). A rename by the guest moves the path
    /// along (`written_files_moved`).
    Host(HostFile, Option<PathBuf>),
    /// A file held in memory, and the position, which the handles
    /// duplicated from this one share.
    Memory(Bytes, Rc<Cell<u64>>),
    /// A file on a CD image, and the shared position.
    Image(Rc<CdImage>, Extent, Rc<Cell<u64>>),
    /// A file on a disk image: where its directory entry is, the shared
    /// position, and whether it was opened for writing.
    Fat { volume: Rc<FatVolume>, at: EntryRef, pos: Rc<Cell<u64>>, write: bool },
    /// A character device opened by name (NUL, CON, PRN...).
    Device(CharDevice),
}

/// An open host file, and its position as the last read, write or seek
/// left it. Only these calls move the host's file pointer (`set_len`
/// forgets it), so asking for the position, or seeking to where the
/// pointer is, needs no system call of the host's. A program may do that
/// hundreds of thousands of times a second: Railroad Tycoon II keeps a
/// file's position on a stack in its main loop (#685).
///
/// A libretro frontend keeps its files as C streams, which need a seek
/// between a read and a write that follows it, or the other way round.
/// The seeks this leaves out are the ones that move nothing, so the
/// frontend's handle (`VfsFile` in the libretro crate) makes that seek
/// itself.
///
/// Its length is kept the same way (`len`), for `LEN_TRUST` after it was
/// asked of the host, while nothing writes to a host file by another
/// handle or by name (`HOST_WRITES`): MechCommander asks for the size of
/// a file it writes 9,500 times in 17 ms of a mission's load, which at a
/// call of the host's each took 25 ms of a host frame (#1359). Another
/// program's change to the file's length shows within `LEN_TRUST`, as a
/// change to a folder does (`HostDirCache`).
struct HostFile {
    file: File,
    /// Whether anything was written or cut through it, or the guest made
    /// it with this handle (`note_made`): only such a handle is kept
    /// after the guest closes it (`ClosedFiles`), and stamped then.
    wrote: Cell<bool>,
    /// None until it is asked for, and after a call that failed, which
    /// may have left the pointer anywhere.
    pos: Cell<Option<u64>>,
    /// None until it is asked for, and after a write that may have left
    /// it anywhere.
    len: Cell<Option<KnownLen>>,
    /// Whether the guest wrote to it or cut it since it was opened or its
    /// time was set, and the time of that change by the machine's clock
    /// (`hosttime::now`) once it was asked for: the time of its last
    /// change while it is open, and the one it gets when it is closed
    /// (`stamp_written`). The host would stamp it with its own clock,
    /// which a deterministic run doesn't follow (#3206).
    written: Cell<Written>,
}

/// The guest's change to a host file (`HostFile::written`).
#[derive(Clone, Copy)]
enum Written {
    /// None since it was opened or its time was set.
    No,
    /// One whose time no one asked for yet. The clock is read when the
    /// time is asked for or the file is closed, not at each write: a
    /// program may write to a file thousands of times in a frame
    /// (`HostFile`'s comment), and every write after the time was taken
    /// comes back here.
    Since,
    /// One at this time.
    At(std::time::SystemTime),
}

/// A host file's length as `HostFile` keeps it.
#[derive(Clone, Copy)]
struct KnownLen {
    len: u64,
    /// `HOST_WRITES` when it was known.
    writes: u64,
    /// When the host was asked for it.
    asked: web_time::Instant,
}

/// How long a host file's length asked of the host is taken as it was
/// (`HostFile`).
const LEN_TRUST: std::time::Duration = std::time::Duration::from_secs(1);

thread_local! {
    /// Counts the guest's writes to host files, and the cuts and changes
    /// by name, through any handle: a length kept from before one of them
    /// is asked of the host again (`HostFile::len`).
    static HOST_WRITES: Cell<u64> = const { Cell::new(0) };
}

/// The guest wrote to a host file, cut it, or changed one by name: the
/// lengths kept are asked of the host again, but where the writing handle
/// keeps its own.
fn host_file_written() -> u64 {
    HOST_WRITES.with(|w| {
        w.set(w.get().wrapping_add(1));
        w.get()
    })
}

impl HostFile {
    fn new(file: File) -> Self {
        HostFile {
            file,
            wrote: Cell::new(false),
            pos: Cell::new(None),
            len: Cell::new(None),
            written: Cell::new(Written::No),
        }
    }

    /// The guest changed the file.
    fn note_written(&self) {
        self.wrote.set(true);
        self.written.set(Written::Since);
    }

    /// The time of the guest's last change, by the machine's clock, if
    /// it changed the file (`Written`).
    fn written_time(&self) -> Option<std::time::SystemTime> {
        match self.written.get() {
            Written::No => None,
            Written::Since => {
                let at = crate::hosttime::now().into();
                self.written.set(Written::At(at));
                Some(at)
            }
            Written::At(at) => Some(at),
        }
    }

    /// The guest made the file now: it was made and changed at the
    /// machine's time, not the host's.
    fn note_made(&self) {
        self.note_written();
        if let Some(at) = self.written_time() {
            let _ = self.file.set_stamp(crate::hostfs::Stamp::Created, at);
        }
    }

    /// Give the host file the time of the guest's last change, if it
    /// changed it: as the guest closes it.
    fn stamp_written(&self) {
        if let Some(at) = self.written_time() {
            let _ = self.file.set_modified(at);
        }
        self.written.set(Written::No);
    }

    /// Where the next read or write goes.
    fn position(&self) -> std::io::Result<u64> {
        if let Some(pos) = self.pos.get() {
            return Ok(pos);
        }
        let pos = (&self.file).stream_position()?;
        self.pos.set(Some(pos));
        Ok(pos)
    }

    /// Move the position on by the bytes a read or write `result` says it
    /// moved, or forget it after one that failed.
    fn moved(&self, result: std::io::Result<usize>) -> std::io::Result<usize> {
        let pos = match &result {
            Ok(n) => self.pos.get().map(|p| p + *n as u64),
            Err(_) => None,
        };
        self.pos.set(pos);
        result
    }

    /// The length kept (`KnownLen`), where no write by another handle
    /// came since and it was asked of the host less than `LEN_TRUST` ago.
    fn len(&self) -> std::io::Result<u64> {
        let writes = HOST_WRITES.with(Cell::get);
        if let Some(known) = self.len.get()
            && known.writes == writes
            && known.asked.elapsed() < LEN_TRUST
        {
            return Ok(known.len);
        }
        let len = self.file.len();
        self.len.set(len.as_ref().ok().map(|&len| KnownLen {
            len,
            writes,
            asked: web_time::Instant::now(),
        }));
        len
    }

    /// The host's own file systems leave the pointer where it was, even
    /// past the new end, but a libretro frontend cuts the file its own
    /// way: the position is asked of the host again after it. Programs
    /// seldom cut a file, so that costs nothing that matters.
    fn set_len(&self, len: u64) -> std::io::Result<()> {
        self.pos.set(None);
        self.note_written();
        self.len.set(None);
        host_file_written();
        self.file.set_len(len)
    }

    fn modified(&self) -> Option<std::time::SystemTime> {
        self.written_time().or_else(|| self.file.modified())
    }

    /// Set the time of its last change, which the guest's writes after
    /// it change again.
    fn set_modified(&self, time: std::time::SystemTime) -> std::io::Result<()> {
        self.written.set(Written::No);
        self.file.set_modified(time)
    }

    fn stamp(&self, which: crate::hostfs::Stamp) -> Option<std::time::SystemTime> {
        self.file.stamp(which)
    }

    fn set_stamp(
        &self,
        which: crate::hostfs::Stamp,
        time: std::time::SystemTime,
    ) -> std::io::Result<()> {
        self.file.set_stamp(which, time)
    }
}

impl Read for HostFile {
    fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
        self.moved((&self.file).read(buf))
    }
}

impl Write for HostFile {
    /// A write that leaves the position known keeps the length known: it
    /// ends there or further on.
    fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
        self.note_written();
        let known = self
            .len
            .get()
            .filter(|known| known.writes == HOST_WRITES.with(Cell::get));
        let result = self.moved((&self.file).write(buf));
        let writes = host_file_written();
        let len = match (known, &result, self.pos.get()) {
            (Some(known), Ok(_), Some(pos)) => Some(KnownLen {
                len: known.len.max(pos),
                writes,
                ..known
            }),
            _ => None,
        };
        self.len.set(len);
        result
    }

    fn flush(&mut self) -> std::io::Result<()> {
        (&self.file).flush()
    }
}

impl Seek for HostFile {
    fn seek(&mut self, to: SeekFrom) -> std::io::Result<u64> {
        let here = self.pos.get();
        match to {
            SeekFrom::Start(to) if here == Some(to) => return Ok(to),
            SeekFrom::Current(0) => return self.position(),
            _ => {}
        }
        let result = (&self.file).seek(to);
        self.pos.set(result.as_ref().ok().copied());
        result
    }

    fn stream_position(&mut self) -> std::io::Result<u64> {
        self.position()
    }
}

/// Where the contents of a file are.
#[derive(Clone, Debug)]
pub enum FileData {
    Host(PathBuf),
    Memory(Bytes),
    Image(Rc<CdImage>, Extent),
    Fat(Rc<FatVolume>, fat::Entry),
}

impl std::fmt::Debug for CdImage {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "CdImage({})", self.path().display())
    }
}

impl FileData {
    /// The whole file.
    pub fn read(&self) -> std::io::Result<Bytes> {
        match self {
            FileData::Host(path) => hostfs::read(path).map(Bytes::Owned),
            FileData::Memory(data) => Ok(data.clone()),
            FileData::Image(image, extent) => {
                let mut data = vec![0u8; extent.size as usize];
                image.read_extent(extent, 0, &mut data)?;
                Ok(Bytes::Owned(data))
            }
            FileData::Fat(volume, entry) => {
                let mut data = vec![0u8; entry.size as usize];
                let n = volume.read(entry, 0, &mut data).map_err(|_| std::io::ErrorKind::InvalidData)?;
                data.truncate(n);
                Ok(Bytes::Owned(data))
            }
        }
    }

    /// Fill `data` with the file's bytes from `at` on, as far as it goes.
    /// Returns how many there were.
    pub fn read_at(&self, at: u64, data: &mut [u8]) -> std::io::Result<usize> {
        use std::io::{Read, Seek};
        let size = self.size()?;
        let len = (data.len() as u64).min(size.saturating_sub(at)) as usize;
        let data = &mut data[..len];
        if len == 0 {
            return Ok(0);
        }
        match self {
            FileData::Host(path) => {
                let mut file = hostfs::File::open(path)?;
                file.seek(std::io::SeekFrom::Start(at))?;
                file.read_exact(data)?;
            }
            FileData::Memory(bytes) => data.copy_from_slice(&bytes[at as usize..at as usize + len]),
            FileData::Image(image, extent) => {
                image.read_extent(extent, at, data)?;
            }
            FileData::Fat(volume, entry) => {
                return volume
                    .read(entry, at, data)
                    .map_err(|_| std::io::ErrorKind::InvalidData.into());
            }
        }
        Ok(len)
    }

    /// The file's size in bytes, without reading it.
    pub fn size(&self) -> std::io::Result<u64> {
        match self {
            FileData::Host(path) => hostfs::metadata(path).map(|m| m.len),
            FileData::Memory(data) => Ok(data.len() as u64),
            FileData::Image(_, extent) => Ok(extent.size as u64),
            FileData::Fat(_, entry) => Ok(entry.size as u64),
        }
    }
}

impl FileData {
    fn of(node: &Node, image: Option<&Rc<CdImage>>) -> Option<Self> {
        match node {
            Node::Bytes(data) => Some(FileData::Memory(data.clone())),
            Node::Extent(extent) => Some(FileData::Image(image?.clone(), *extent)),
            Node::Fetched(file) => file.data().map(FileData::Memory),
        }
    }
}

/// A DOS character device a program opened by name.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum CharDevice {
    /// NUL, and the printer and serial ports, which nothing is attached
    /// to: reads find nothing, writes vanish.
    #[default]
    Nul,
    /// CON: writes go to the screen.
    Con,
    /// EMMXXXX0, the expanded memory manager, which programs open to see
    /// whether there is EMS.
    Emm,
    /// A serial port: writes go out through it, reads take what came.
    /// Without the port, it is NUL.
    Com1,
    Com2,
    Com3,
    Com4,
    /// PRN and LPT1: writes go to the printer. Without one, it is NUL.
    Prn,
    /// An end of a pipe that a Windows program gave a DOS program as a
    /// standard handle (win32/dosvm/standard.rs). No name opens it.
    Pipe,
}

impl CharDevice {
    /// The serial port's index (0 for COM1).
    pub fn com_port(self) -> Option<usize> {
        match self {
            CharDevice::Com1 => Some(0),
            CharDevice::Com2 => Some(1),
            CharDevice::Com3 => Some(2),
            CharDevice::Com4 => Some(3),
            _ => None,
        }
    }
}

/// The name of the device `filename` would open, in upper case: the last
/// part of the path, without its extension. DOS finds devices by name in
/// any directory, with any extension: "C:\GAME\NUL.TXT" is NUL. A colon
/// may end the name, as in `DIR >NUL:` or `COPY FILE.TXT PRN:`.
pub fn device_name(filename: &str) -> Option<String> {
    let name = filename.trim_end();
    let name = name.strip_suffix(':').unwrap_or(name);
    let last = name.rsplit(['\\', '/', ':']).next()?;
    Some(last.split('.').next()?.trim().to_ascii_uppercase())
}

/// The character device a file name names (see `device_name`).
pub fn char_device(filename: &str) -> Option<CharDevice> {
    match device_name(filename)?.as_str() {
        "CON" => Some(CharDevice::Con),
        "COM1" => Some(CharDevice::Com1),
        "COM2" => Some(CharDevice::Com2),
        "COM3" => Some(CharDevice::Com3),
        "COM4" => Some(CharDevice::Com4),
        "PRN" | "LPT1" => Some(CharDevice::Prn),
        "NUL" | "AUX" | "LPT2" | "LPT3" | "CLOCK$" => Some(CharDevice::Nul),
        _ => None,
    }
}

/// Helper struct to transfer directory search results back to the CPU
#[allow(dead_code)]
#[derive(Clone)]
pub struct DosDirEntry {
    pub filename: String,
    pub size: u32,
    pub is_dir: bool,
    pub is_readonly: bool,
    pub dos_time: u16,
    pub dos_date: u16,
    /// DOS attribute byte (0x01 R/O, 0x08 label, 0x10 dir, 0x20 archive).
    pub attr: u8,
}

pub struct DiskController {
    /// The open files by their System File Table entry.
    open_files: HashMap<u16, OpenFile>,
    /// The entries whose copy in DOS memory is out of date: all of it, or
    /// only the position (`dos_files::flush`).
    sft_dirty: u128,
    position_dirty: u128,
    /// The locked ranges of the open files (INT 21h AH=5Ch, locks.rs).
    locks: Vec<locks::Lock>,

    // File System State
    /// The lettered drives, then the disks mounted by number.
    drives: [Option<Drive>; DRIVE_SLOTS as usize],
    current_drive: u8, // 0=A, ... 2=C, ... 25=Z
    /// Whether the expanded memory manager's EMMXXXX0 device is there.
    pub emm_device: bool,
    /// The disks a state just loaded goes back to the checkpoints of, and
    /// those checkpoints, once all of the state is in (`revert_disks`).
    pub(crate) reverts: Vec<(u8, u64)>,
    /// The state file being loaded, whose copies of disks the drives are
    /// offered once they are mounted as it has them (savestate/disks.rs).
    pub(crate) copies_from: Option<PathBuf>,
    /// The folder drives the state being loaded takes as mounted from other
    /// host folders, by drive number (a debug server load's `folders`).
    pub folders_from_state: Vec<(u8, PathBuf)>,
    /// The overlay folders of the drives the state being loaded mounts
    /// with other ones, by drive number (savestate/overlays.rs).
    pub overlays_from_state: Vec<(u8, PathBuf)>,
    /// What a state being loaded keeps of the images its system writes to
    /// (`saved_images`).
    pub(crate) images_from_state: Vec<SavedImage>,
    /// What the state being loaded says of who gave it what.
    pub(crate) owners_from_state: Option<crate::savestate::owners::Owners>,
    /// The drives that have another image than the state being loaded
    /// names, and the file that its system wrote to (`check_image`).
    other_images: Vec<(u8, Option<PathBuf>)>,
    /// While a state loads, the drives it replaced, the latest last
    /// (`put_drives_back`). None at any other time.
    replaced: Option<Vec<state::Replaced>>,
    /// The disks made of shared host directories that a state being loaded
    /// has, with their manifests, for once the drives are mounted as it
    /// has them (`restore_shared`).
    pub(crate) shared_from_state: Option<Vec<(u8, String)>>,
    /// What mounting found to tell the user (a .dosc's patch that can't
    /// be used), for the bus's log (`Bus::mount_drive`).
    pub notes: Vec<String>,
    /// Warnings about host folders a call couldn't list, for the bus's log
    /// (`note_listing`).
    listing_notes: RefCell<Vec<String>>,
    /// What of the host the machine was given.
    pub guard: crate::host_guard::HostGuard,
    /// The state being loaded can be anyone's, such as one that a frontend
    /// keeps or gets over the network: its drives have to lie in what the
    /// machine was given.
    pub foreign_state: bool,
    /// The record of the drives' media a state's header has, kept with
    /// the mounts it was made of (savestate/media.rs).
    pub(crate) media: Cell<Option<crate::savestate::media::Kept>>,
    /// The entries of host folders as last read (`host_entries`).
    host_dirs: HostDirCache,
    /// The aliases the entries of host folders keep (`read_host_entries`).
    host_aliases: HostAliases,
    /// The aliases a state being loaded keeps, for once its drives are
    /// mounted (`load_state`).
    pub(crate) aliases_from_state: Option<Vec<SavedFolder>>,
    /// The discs of a state's open files that aren't in their drives
    /// (`saved_discs`), for `load_state` to open the files on.
    pub(crate) discs_from_state: Option<Vec<SavedDisc>>,
    /// The discs that joined the drives' own in a state (`saved_joined`),
    /// for `load_state` to put in.
    pub(crate) joined_from_state: Vec<JoinedDiscs>,
    /// The files on discs that were open before a load that failed, for
    /// the load that goes back: a disc held in memory can't be read again.
    /// Empty at any other time.
    pub(crate) held_discs: FilesOnDiscs,
    /// The files shown in directories that the drive doesn't have: the
    /// built-in Windows's DLLs and its NOTEPAD.EXE (system_files.rs).
    system_files: system_files::SystemFiles,
    /// Whether the call running now is a long-name call
    /// (`long_name_call`).
    long_call: bool,
    /// Whether it is one of INT 21h's, which take "..." for two folders up
    /// (`fold_dots`).
    folds_dots: bool,
    /// How CD drives mounted without `-pregap` read the first pregap
    /// (`cd_pregap`, `set_cd_pregap`).
    cd_pregap: crate::diskio::CdPregap,
    /// Whether the call running now is a Win32 open (`win32_open_call`).
    win32_open: bool,
}

impl DiskController {
    /// Creates the controller with C: backed by `root_path` and the virtual
    /// Z: drive. C: and Z: are always present; everything else is mounted.
    /// The folder isn't created: a C: that isn't there lists as a path
    /// that isn't found, and a caller that wants the folder makes it
    /// first, as the start checks `-d` and `[drives] C=` (startup.rs).
    pub fn new(root_path: PathBuf) -> Self {
        let canonical = hostfs::canonicalize(&root_path).unwrap_or_else(|_| root_path.clone());
        let guard = crate::host_guard::HostGuard::default();
        guard.set_anywhere(crate::config::host_code().guest_mounts_anywhere);
        guard.mounted(DRIVE_C, &canonical, &MountOptions::default(), &[]);
        crate::beside::machine_starts();

        // COMMAND.COM on Z:, which programs run to shell out.
        let mut z_files = MemFs::new();
        z_files.insert("COMMAND.COM", crate::command_com::stub_code());

        let mut drives: [Option<Drive>; DRIVE_SLOTS as usize] = std::array::from_fn(|_| None);
        drives[DRIVE_C as usize] = Some(Drive {
            kind: DriveKind::HardDisk,
            storage: Storage::Host(canonical),
            current_dir: String::new(),
            label: DEFAULT_LABEL.to_string(),
            set_label: None,
            read_only: false,
            mount: Some(MountSpec { drive: DRIVE_C, path: root_path.clone(), opts: MountOptions::default() }),
            images: Vec::new(),
            image: 0,
            media_changed: false,
            own: None,
            boot_cd: None,
            shared: None,
            overlay: None,
            beside: Vec::new(),
            by_guest: false,
        });
        drives[DRIVE_Z as usize] = Some(Self::memory_drive(z_files, DEFAULT_LABEL));

        let mut disk = Self {
            open_files: HashMap::new(),
            sft_dirty: 0,
            position_dirty: 0,
            locks: Vec::new(),
            drives,
            current_drive: DRIVE_C, // Default to C:
            emm_device: false,
            reverts: Vec::new(),
            copies_from: None,
            folders_from_state: Vec::new(),
            overlays_from_state: Vec::new(),
            images_from_state: Vec::new(),
            owners_from_state: None,
            replaced: None,
            other_images: Vec::new(),
            shared_from_state: None,
            notes: Vec::new(),
            listing_notes: RefCell::default(),
            guard,
            foreign_state: false,
            media: Cell::new(None),
            host_dirs: HostDirCache::default(),
            host_aliases: HostAliases::default(),
            aliases_from_state: None,
            discs_from_state: None,
            joined_from_state: Vec::new(),
            held_discs: FilesOnDiscs::default(),
            system_files: Default::default(),
            long_call: false,
            folds_dots: false,
            win32_open: false,
            cd_pregap: Default::default(),
        };
        disk.open_standard_devices();
        disk
    }

    /// Run `call` as a long-name call, as Windows 9x's VFAT runs a Win32
    /// call: the files and directories it makes on host drives keep the
    /// case of their names (`new_entry_name`), and on disk images it
    /// finds entries by their long names or their DOS names and makes
    /// names with the long name entries they need (`FatVolume::find_long`,
    /// `create_long`). Every function of the built-in Windows's DLLs runs
    /// as one (`win32::stubs::call`), and so do INT 21h's AX=71xxh calls
    /// (`interrupts::lfn`); DOS's other INT 21h calls keep to 8.3 names.
    pub fn long_name_call<R>(&mut self, call: impl FnOnce(&mut Self) -> R) -> R {
        let was = self.set_long_name_call(true);
        let result = call(self);
        self.set_long_name_call(was);
        result
    }

    /// Run `call` as a Win32 open: the files it opens take entries past
    /// `FILES` once DOS's table is full, up to `WIN32_FILES`. Only the
    /// built-in Windows's KERNEL32 opens that way, as no DOS handle
    /// refers to its files.
    pub fn win32_open_call<R>(&mut self, call: impl FnOnce(&mut Self) -> R) -> R {
        let was = std::mem::replace(&mut self.win32_open, true);
        let result = call(self);
        self.win32_open = was;
        result
    }

    /// Start (`on`) or end a long-name call, for a caller that can't run
    /// it as a closure (`long_name_call`): whether one ran before, to put
    /// back after it.
    pub fn set_long_name_call(&mut self, on: bool) -> bool {
        std::mem::replace(&mut self.long_call, on)
    }

    /// Whether names in "..." and longer ones go two folders up and more,
    /// for INT 21h's long name calls. The command line's own calls don't.
    pub(crate) fn fold_dots(&mut self, on: bool) {
        self.folds_dots = on;
    }

    /// Whether a long-name call runs now.
    pub fn in_long_name_call(&self) -> bool {
        self.long_call
    }

    /// The name a new entry `name` gets on a host drive, for the call
    /// running now (`new_entry_name`).
    fn entry_name(&self, name: &str) -> String {
        new_entry_name(name, self.long_call)
    }

    /// AUX, CON and PRN in the first entries of the file table, where DOS
    /// opens them at startup and the handles 0 to 4 of every process
    /// start out referring to.
    fn open_standard_devices(&mut self) {
        for (sft, name, device) in
            [(SFT_AUX, "AUX", CharDevice::Nul), (SFT_CON, "CON", CharDevice::Con), (SFT_PRN, "PRN", CharDevice::Prn)]
        {
            let file = OpenFile {
                data: OpenData::Device(device),
                drive: DRIVE_C,
                owner: 0,
                id: FileId::Device,
                path: name.to_string(),
                mode: 0x02,
                refs: 0,
                fcb: false,
                empty_on_use: false,
                raw: false,
            };
            self.open_files.insert(sft, file);
        }
        self.sft_dirty = u128::MAX;
    }

    /// Put a file on Z:, where programs find it on the PATH.
    pub fn add_virtual_file(&mut self, name: &str, bytes: Vec<u8>) {
        if let Some(Storage::Tree { files, .. }) = self.drives[DRIVE_Z as usize].as_mut().map(|d| &mut d.storage) {
            files.insert(name, bytes);
        }
    }

    /// Take a file off Z: (`add_virtual_file`). A program that has it
    /// open keeps reading what it opened.
    pub fn remove_virtual_file(&mut self, name: &str) {
        let drive = self.drives[DRIVE_Z as usize].as_mut();
        if let Some(Storage::Tree { files, .. }) = drive.map(|d| &mut d.storage) {
            files.remove(name);
        }
    }

    fn memory_drive(files: MemFs, label: &str) -> Drive {
        Drive {
            kind: DriveKind::Virtual,
            storage: Storage::Tree {
                files,
                image: None,
                sectors: 0,
                long_names: LongNames::Primary,
                win32_label: None,
            },
            current_dir: String::new(),
            label: normalize_label(label),
            set_label: None,
            read_only: true,
            mount: None,
            images: Vec::new(),
            image: 0,
            media_changed: false,
            own: None,
            boot_cd: None,
            shared: None,
            overlay: None,
            beside: Vec::new(),
            by_guest: false,
        }
    }
}

/// The packed DOS time and date of a host file time, in local time; 1 Jan
/// 1980 for times before it.
pub fn system_time_to_dos(at: std::time::SystemTime) -> (u16, u16) {
    let datetime: DateTime<Local> = at.into();
    let time = ((datetime.hour() as u16) << 11) | ((datetime.minute() as u16) << 5) | ((datetime.second() as u16) / 2);
    let year = datetime.year();
    let date = match year {
        ..1980 => return (0, 0x0021),
        2108.. => 127 << 9 | 12 << 5 | 31,
        _ => (((year - 1980) as u16) << 9) | ((datetime.month() as u16) << 5) | (datetime.day() as u16),
    };
    (time, date)
}

/// The local time a packed DOS time and date stand for.
pub fn dos_to_system_time(time: u16, date: u16) -> Option<std::time::SystemTime> {
    use chrono::TimeZone;
    let (year, month, day) = (1980 + (date >> 9) as i32, (date >> 5 & 0x0F) as u32, (date & 0x1F) as u32);
    let (hour, minute, second) = ((time >> 11) as u32, (time >> 5 & 0x3F) as u32, (time & 0x1F) as u32 * 2);
    let local = chrono::Local.with_ymd_and_hms(year, month, day, hour, minute, second).earliest()?;
    Some(local.into())
}

#[cfg(test)]
mod given_tests;
#[cfg(test)]
mod tests;
