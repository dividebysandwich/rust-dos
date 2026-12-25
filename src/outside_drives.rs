//! The drives of a game's configuration that lie outside the folder or
//! archive it came with (`config::confine`): the player is asked about
//! them as the game is imported, and when it can't start without its C:.

use crate::config;
use crate::disk::DriveKind;
use crate::mount::{MountSpec, display_host_path};
use crate::{boot_command, games, hostfs};
use std::path::{Path, PathBuf};

/// What to ask the player about a game's profile.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct OutsideDrives {
    pub id: String,
    pub name: String,
    /// The profile's file, to change by hand.
    pub file: String,
    pub drives: Vec<OutsideDrive>,
}

/// A drive that is left out, its texts fit to show (`shown`).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct OutsideDrive {
    /// Its line in `[drives]`.
    line: String,
    /// `C:`.
    pub name: String,
    /// The folder or the images, in full, and the disks that differencing
    /// images are the changes to.
    pub paths: Vec<String>,
    /// Whether the game could change what is there.
    pub writes: bool,
    /// Whether its images use a file that they didn't as the player was
    /// asked: the game starts only once the player says whether it may.
    pub new: bool,
}

impl OutsideDrive {
    /// Whether `warning` of the import says that this one is left out.
    pub fn is_told_by(&self, warning: &str) -> bool {
        let what = match config::is_boot(&self.line) {
            true => "the image of BOOT".to_string(),
            false => format!("drive {}", self.name.trim_end_matches(':')),
        };
        warning.starts_with(&format!("{}{what} is ", config::LEFT_OUT))
    }
}

impl OutsideDrives {
    /// The one among them without which the game doesn't start, as a
    /// message names it.
    pub fn needed(&self) -> Option<String> {
        let is_needed = |d: &&OutsideDrive| d.new || config::needed_drive(&d.line).is_some();
        let drive = self.drives.iter().find(is_needed)?;
        Some(games::needed_for(&drive.line))
    }

    /// Each drive on a line, for the terminal.
    pub fn lines(&self) -> impl Iterator<Item = String> {
        self.drives
            .iter()
            .map(|d| format!("{} {} ({})", d.name, d.paths.join(", "), d.access()))
    }
}

impl OutsideDrive {
    pub fn access(&self) -> &'static str {
        match self.writes {
            true => "the game may change files there",
            false => "read only, or changes are kept apart",
        }
    }
}

/// The drives left out of the profile `text`, the game `id` in the games
/// folder `dir`.
pub fn find(id: &str, text: &str, dir: &Path, home: Option<&Path>) -> Option<OutsideDrives> {
    let games::LookedAt { text, new, .. } = games::look_at(text, dir, home);
    // Only told of, not looked at.
    let _off = hostfs::keep_off_shares(&[dir]);
    let new_of = |line: &str| {
        let file = new.iter().find(|(new, _)| new == line);
        file.map(|(_, file)| file.as_path())
    };
    let own = config::parse(&text, dir, home);
    let drives: Vec<OutsideDrive> = config::drives_outside(&text)
        .into_iter()
        .filter_map(|line| {
            if let Some(spec) = boot_command::images_named([line.as_str()], &own.drives).first() {
                // Nor is this one if the player gave another disk to boot.
                let missing = !own.autoexec.iter().any(|own| config::is_boot(own));
                let new = new_of(&line);
                let asks = missing || new.is_some();
                return asks.then(|| outside_drive(line.clone(), spec, false, new));
            }
            let config = config::parse(&format!("[drives]\n{line}\n"), dir, home);
            // One the parser doesn't take is no drive with its mark away.
            let spec = config.drives.into_iter().next()?;
            // Nor is one whose letter the player gave another drive since.
            let missing = own.drive(spec.drive).is_none();
            let new = new_of(&line);
            missing.then(|| outside_drive(line.clone(), &spec, own.game_overlay, new))
        })
        .collect();
    let name = own.game_name.unwrap_or(id.to_string());
    let file = display_host_path(&dir.join(format!("{id}.conf")));
    (!drives.is_empty()).then(|| OutsideDrives {
        id: id.to_string(),
        name: shown(&name),
        file: shown(&file),
        drives,
    })
}

/// `new`: a file that its images use now and that the player wasn't asked
/// about.
fn outside_drive(
    line: String,
    spec: &MountSpec,
    overlay: bool,
    new: Option<&Path>,
) -> OutsideDrive {
    let opts = &spec.opts;
    // As `games::set_saves_overlays` keeps the changes in the saves. An
    // image's go there too, but the game's COMMIT writes them into it.
    let archive = (crate::archive::is_archive_name(&spec.path) && hostfs::is_file(&spec.path))
        || crate::archive::split(&spec.path).is_some();
    let kept_apart = opts.overlay.is_none() && (archive || (overlay && hostfs::is_dir(&spec.path)));
    let read_only = opts.read_only || opts.kind == DriveKind::CdRom;
    let name_of = |path: &Path| shown(&display_host_path(&target(path)));
    let images = || std::iter::once(&spec.path).chain(&opts.more_images);
    // The disk that an image has the changes to can be what is outside, or
    // a track of a CD. An archive's parent has files on the drive too.
    let changes: Vec<PathBuf> = images().map(|i| crate::diskdelta::beside(i)).collect();
    let parents = images().flat_map(|image| {
        let archives = crate::archive::parent_paths(image);
        archives.into_iter().chain(crate::vhd::parent_paths(image))
    });
    let mut files: Vec<PathBuf> = parents.collect();
    let far = new.into_iter().map(Path::to_path_buf).chain(games::far_files(spec));
    for file in far {
        if !files.contains(&file) && file != spec.path {
            files.push(file);
        }
    }
    let changed = !read_only && files.iter().any(|file| changes.contains(file));
    let mut paths: Vec<String> = images()
        .chain(&opts.overlay)
        .map(|path| name_of(path))
        .collect();
    for file in &files {
        paths.push(match changes.contains(file) {
            true => format!("{} (its changes go there)", name_of(file)),
            false => format!("{} (only read)", name_of(file)),
        });
    }
    OutsideDrive {
        line,
        name: format!("{}:", crate::disk::drive_key(spec.drive)),
        paths,
        writes: !read_only && (changed || !kept_apart),
        new: new.is_some(),
    }
}

/// Where `path` leads: links in it are followed. A share's isn't asked
/// for, as that alone would sign in to it.
fn target(path: &Path) -> PathBuf {
    match hostfs::is_share(path) {
        true => path.to_path_buf(),
        false => config::resolved(path).unwrap_or_else(|| path.to_path_buf()),
    }
}

/// `text` so that nothing in it is hidden on the screen: a character that
/// the window's font hasn't, a control character or a space that isn't one
/// is its number.
pub fn shown(text: &str) -> String {
    let plain = |c: char| {
        c == '?' || (!c.is_control() && c != '\u{A0}' && crate::config_ui::cp437(c) != b'?')
    };
    text.chars().fold(String::new(), |mut out, c| {
        match plain(c) {
            true => out.push(c),
            false => out.push_str(&format!("<U+{:04X}>", c as u32)),
        }
        out
    })
}

/// The profile `text` with the drives of `asked` allowed, which the player
/// was shown. Others that are left out stay so, and it counts as looked at.
pub fn allow(text: &str, dir: &Path, home: Option<&Path>, asked: &OutsideDrives) -> String {
    let (text, _) = games::looked_at(text, dir, home);
    let lines: Vec<&str> = asked.drives.iter().map(|d| d.line.as_str()).collect();
    let mut drives = config::parse(&format!("[drives]\n{}\n", lines.join("\n")), dir, home).drives;
    drives.extend(boot_command::images_named(lines.iter().copied(), &[]));
    games::allow_kept(dir, drives);
    games::mark_checked(&config::allow_drives(&text, &lines), dir, home)
}

/// Whether the DOSBox configuration `source` is the player's own: a file
/// in the folder where DOSBox keeps it for each user, or that folder.
pub fn is_players_dosbox(source: &Path) -> bool {
    let env = |name| {
        std::env::var_os(name)
            .map(PathBuf::from)
            .filter(|p| p.is_absolute())
    };
    let home = crate::hostdirs::home_dir();
    let folders = dosbox_folders(home.as_deref(), env("LOCALAPPDATA"), env("XDG_CONFIG_HOME"));
    in_folders(source, &folders)
}

fn in_folders(source: &Path, folders: &[(PathBuf, bool)]) -> bool {
    if hostfs::is_share(source) {
        return false;
    }
    // By the names the host gives them: a link in a game's folder leads to
    // where it leads.
    let Some(source) = config::resolved(source) else {
        return false;
    };
    // The macOS versions of DOSBox and DOSBox-X keep theirs in the folder of
    // all programs' settings, under these names.
    let name = source.file_name().unwrap_or_default().to_string_lossy();
    let named = ["DOSBox ", "DOSBox-X "].iter().any(|n| name.starts_with(n));
    let folder = if source.is_dir() {
        Some(source.as_path())
    } else {
        source.parent()
    };
    folders.iter().any(|(own, any)| {
        own.is_dir()
            && config::resolved(own).as_deref() == folder
            && (*any || (named && name.ends_with(" Preferences")))
    })
}

/// The folders where DOSBox, DOSBox Staging and DOSBox-X keep each user's
/// configuration (`GetPlatformConfigDir` and Staging's `init_config_dir` in
/// their src/misc/cross.cpp), and whether any file there is one.
fn dosbox_folders(
    home: Option<&Path>,
    local_appdata: Option<PathBuf>,
    xdg: Option<PathBuf>,
) -> Vec<(PathBuf, bool)> {
    let in_home = |path: &str| home.map(|home| home.join(path));
    if cfg!(windows) {
        let local = local_appdata.or_else(|| in_home("AppData/Local"));
        let folders = local
            .iter()
            .flat_map(|l| [l.join("DOSBox"), l.join("DOSBox-X")]);
        return folders.map(|folder| (folder, true)).collect();
    }
    let xdg = xdg.or_else(|| in_home(".config"));
    let mut folders: Vec<(PathBuf, bool)> = in_home(".dosbox")
        .into_iter()
        .chain(
            xdg.iter()
                .flat_map(|c| [c.join("dosbox"), c.join("dosbox-x")]),
        )
        .map(|folder| (folder, true))
        .collect();
    if cfg!(target_os = "macos") {
        folders.extend(in_home("Library/Preferences/DOSBox").map(|f| (f, true)));
        folders.extend(in_home("Library/Preferences").map(|f| (f, false)));
    }
    folders
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    fn scratch(name: &str) -> PathBuf {
        let dir = crate::test_dir::path("outside-drives").join(name);
        let _ = fs::remove_dir_all(&dir);
        for folder in ["games", "DOSGAMES", "CD", "local/DOSBox"] {
            fs::create_dir_all(dir.join(folder)).unwrap();
        }
        dir
    }

    /// The player sees where each drive leads and whether the game could
    /// write there, and allowing them allows those and nothing else.
    #[test]
    fn the_drives_shown_are_the_ones_allowed() {
        let dir = scratch("allow");
        let games = dir.join("games");
        let text = "[game]\nname=My\tGame\n[printer]\n#outside docpath=../CD\n[drives]\n\
                    #outside C=../DOSGAMES/../DOSGAMES\n#outside D=../CD -t cdrom\n";
        let asked = find("mine", text, &games, None).unwrap();
        assert_eq!(asked.name, "My<U+0009>Game");
        assert!(asked.needed().is_some());
        let [c, d] = &asked.drives[..] else {
            panic!("{asked:?}")
        };
        let full = hostfs::canonicalize_plain(dir.join("DOSGAMES")).unwrap();
        assert_eq!((c.name.as_str(), c.writes), ("C:", true));
        assert_eq!(c.paths, [display_host_path(&full)]);
        assert_eq!((d.name.as_str(), d.writes), ("D:", false));

        // One that came into the file since isn't allowed with them.
        let since = format!("{text}#outside E=../CD\n");
        let allowed = allow(&since, &games, None, &asked);
        assert!(
            allowed.contains("\nC=../DOSGAMES/../DOSGAMES\nD=../CD -t cdrom\n"),
            "{allowed}"
        );
        assert!(allowed.contains("\n#outside docpath=../CD\n"), "{allowed}");
        assert_eq!(config::drives_outside(&allowed), ["E=../CD"]);
        assert!(!find("mine", &allowed, &games, None).unwrap().needed().is_some());
    }

    /// An image's changes are kept in the saves until the game's COMMIT
    /// writes them into it, so it isn't said to stay as it is. Nor is the
    /// disk it takes its data from kept quiet.
    #[test]
    fn an_image_is_shown_with_all_it_reads_and_writes() {
        let dir = scratch("images");
        let games = dir.join("games");
        fs::write(dir.join("DOSGAMES/disk.img"), vec![0u8; 512]).unwrap();
        let child = crate::vhd::make_differencing(4 << 20, 1 << 20, [1; 16], "../CD/base.vhd");
        fs::write(dir.join("DOSGAMES/child.vhd"), child).unwrap();
        fs::write(dir.join("CD/base.vhd"), b"").unwrap();
        let text = "[game]\nname=A\noverlay=true\n[drives]\n#outside C=../DOSGAMES\n\
                    #outside D=../DOSGAMES/disk.img\n#outside E=../DOSGAMES/child.vhd -ro\n";
        let asked = find("a", text, &games, None).unwrap();
        let writes: Vec<bool> = asked.drives.iter().map(|d| d.writes).collect();
        assert_eq!(writes, [false, true, false]);
        let [_, _, e] = &asked.drives[..] else {
            panic!("{asked:?}")
        };
        assert_eq!(e.paths.len(), 2, "{e:?}");
        assert!(e.paths[1].contains("base.vhd"), "{e:?}");
    }

    /// Characters that would hide or reorder a path are told by number.
    #[test]
    fn nothing_in_a_path_is_hidden() {
        let path = "C:\\Games\r\n\u{202E}moc\u{A0}\u{200B}x";
        assert_eq!(
            shown(path),
            "C:\\Games<U+000D><U+000A><U+202E>moc<U+00A0><U+200B>x"
        );
        assert_eq!(shown("C:\\Spiele\\Größe?"), "C:\\Spiele\\Größe?");
    }

    /// Only DOSBox's own folder makes a configuration the player's: not a
    /// folder of that name in a game's, however the path is written.
    #[test]
    fn only_dosboxs_folder_is_the_players() {
        let dir = scratch("dosbox");
        let own = dir.join("local/DOSBox");
        fs::write(own.join("dosbox-staging.conf"), "").unwrap();
        let package = dir.join("Game/DOSBox");
        fs::create_dir_all(&package).unwrap();
        fs::create_dir_all(own.join("Game")).unwrap();
        for file in [package.join("dosbox.conf"), own.join("Game/dosbox.conf")] {
            fs::write(file, "").unwrap();
        }
        let folders = [(own.clone(), true)];
        assert!(in_folders(&own, &folders));
        assert!(in_folders(&own.join("dosbox-staging.conf"), &folders));
        assert!(in_folders(
            &package.join("../../local/DOSBox/dosbox-staging.conf"),
            &folders
        ));
        assert!(!in_folders(&package.join("dosbox.conf"), &folders));
        assert!(!in_folders(
            &own.join("../../Game/DOSBox/dosbox.conf"),
            &folders
        ));
        assert!(!in_folders(&own.join("Game/dosbox.conf"), &folders));
        assert!(!in_folders(&own, &[(dir.join("not-there"), true)]));

        let home = Path::new(if cfg!(windows) {
            "C:\\Users\\x"
        } else {
            "/home/x"
        });
        let folders = dosbox_folders(Some(home), None, None);
        assert!(folders.len() >= 2 && folders.iter().all(|(f, _)| f.starts_with(home)));

        // macOS's folder has every program's settings.
        let preferences = [(package.clone(), false)];
        for (name, players) in [
            ("DOSBox 0.74-3-3 Preferences", true),
            ("DOSBox-X 2025.05.03 Preferences", true),
            ("DOSBoxes Preferences", false),
            ("dosbox.conf", false),
        ] {
            fs::write(package.join(name), "").unwrap();
            assert_eq!(
                in_folders(&package.join(name), &preferences),
                players,
                "{name}"
            );
        }
    }
}
