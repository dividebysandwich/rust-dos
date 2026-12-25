//! A game whose installer is a file on the host, with no CD: the profile
//! that the settings window's *Install a game from an installer file*
//! makes. The folder to install into is C:, and the installer's own
//! folder is D:, with what an installer writes there kept in the game's
//! saves, so the download stays as it is. The profile runs the installer
//! until the window knows the game's program
//! (`make_config::finish_install`).

use crate::config_ui::DiscGame;
use crate::make_config::{self, File, Game, Profile, Start};
use std::io::Read;
use std::path::{Path, PathBuf};

/// The files the window lists: the programs DOS and Windows start.
pub const EXTENSIONS: &[&str] = &["exe", "com", "bat"];

/// Names of folders that say nothing of the game an installer in them
/// installs.
const GENERAL_FOLDERS: [&str; 8] = [
    "downloads",
    "download",
    "desktop",
    "documents",
    "installer",
    "installers",
    "setup",
    "temp",
];

/// A game's name to start from: the installer's own (`dxball19.exe`), or
/// for a `SETUP.EXE` its folder's, without the year collections write
/// after it, unless that is a folder of downloads. The player can change
/// it.
pub fn name_of(installer: &Path) -> String {
    let stem = |p: &Path| {
        p.file_stem()
            .unwrap_or_default()
            .to_string_lossy()
            .to_string()
    };
    let file = installer
        .file_name()
        .unwrap_or_default()
        .to_string_lossy()
        .to_ascii_lowercase();
    if !crate::almanac::is_installer(&file) {
        return stem(installer);
    }
    let folder = installer
        .parent()
        .and_then(Path::file_name)
        .unwrap_or_default();
    let folder = folder.to_string_lossy();
    match GENERAL_FOLDERS
        .iter()
        .any(|g| g.eq_ignore_ascii_case(&folder))
    {
        true => String::new(),
        false => make_config::name_and_year(&folder).0,
    }
}

/// Whether nothing is in the folder but the files that the host's desktop
/// keeps in any folder, or it isn't there.
fn is_free(folder: &Path) -> bool {
    match std::fs::read_dir(folder) {
        Ok(entries) => entries.flatten().all(|e| {
            let name = e.file_name().to_string_lossy().to_ascii_lowercase();
            crate::disk::host_private(&name) || matches!(&*name, "desktop.ini" | "thumbs.db")
        }),
        Err(_) => !folder.exists(),
    }
}

/// The folder to offer the game's own folder in: the one that holds the
/// installer's folder, as the player may delete that once the game is
/// installed. It is the installer's folder itself where the one above
/// can't be written to or used, as a rule: at the top of a drive or of a
/// volume mounted in a folder, in the player's `home`, and at the top of
/// the folder `kept` that all profiles keep to (`games::kept_root`).
pub fn base_for(installer: &Path, home: Option<&Path>, kept: Option<&Path>) -> PathBuf {
    let real = |path: &Path| crate::config::resolved(path).unwrap_or(path.to_path_buf());
    let own = installer.parent().unwrap_or(Path::new(""));
    let is_own = |path: &Path| real(path) == real(own);
    own.parent()
        .filter(|above| same_volume(own, above))
        .filter(|_| ![home, kept].into_iter().flatten().any(is_own))
        .unwrap_or(own)
        .to_path_buf()
}

/// Whether two folders are on one volume, as far as the host tells: a USB
/// stick is mounted in a folder on Linux and macOS, and has a letter of
/// its own on Windows.
fn same_volume(a: &Path, b: &Path) -> bool {
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        let device = |path: &Path| std::fs::metadata(path).ok().map(|m| m.dev());
        device(a) == device(b)
    }
    #[cfg(not(unix))]
    {
        let _ = (a, b);
        true
    }
}

/// The folder to offer in `base` (`base_for`) for the game `name`: one of
/// its name, with a number where that one has something in it, or
/// `NAME (installed)` where the installer is in the one of its name.
pub fn folder_for(installer: &Path, base: &Path, name: &str) -> PathBuf {
    // What no host takes in a name, nor a `[drives]` line in a path.
    let clean: String = name
        .chars()
        .filter(|c| !c.is_control() && !"<>:\"/\\|?*#;".contains(*c))
        .collect();
    let clean = match clean.trim().trim_end_matches('.') {
        "" => "installed",
        clean => clean,
    };
    let own = installer.parent().filter(|own| own.parent() == Some(base));
    let own = own.and_then(Path::file_name).unwrap_or_default();
    let clean = match own.to_string_lossy().to_lowercase() == clean.to_lowercase() {
        true => format!("{clean} (installed)"),
        false => clean.to_string(),
    };
    (1..)
        .map(|n| match n {
            1 => base.join(&clean),
            n => base.join(format!("{} {}", clean, n)),
        })
        .find(|folder| is_free(folder))
        .expect("a free number")
}

/// The installer's platform (`almanac::platform_of`), from its headers:
/// a download can be too large to read whole.
pub fn platform(installer: &Path) -> Result<&'static str, String> {
    let error = |e: std::io::Error| format!("{}: {}", installer.display(), e);
    let mut bytes = Vec::new();
    let file = std::fs::File::open(installer).map_err(error)?;
    let mut head = file.take(0x1_0000);
    head.read_to_end(&mut bytes).map_err(error)?;
    // A Windows 3.1 program is known by its whole file: its segments must
    // be there.
    if rust_dos_ne::is_ne(&bytes) {
        let mut rest = head.into_inner();
        rest.read_to_end(&mut bytes).map_err(error)?;
    }
    Ok(crate::almanac::platform_of(&bytes))
}

/// The id of the new game `name`: neither another profile's, nor one that
/// a deleted game left its saves under, as its changes to D: would cover
/// this installer's folder.
fn free_id(name: &str, library: &Path) -> String {
    let games = library.join("games");
    let taken: Vec<String> = [crate::games::saves_dir(&games), games]
        .iter()
        .filter_map(|dir| std::fs::read_dir(dir).ok())
        .flat_map(|entries| entries.flatten())
        .flat_map(|e| {
            let path = e.path();
            [path.file_name(), path.file_stem()]
                .map(|n| n.map(|n| n.to_string_lossy().into_owned()))
        })
        .flatten()
        .collect();
    crate::games::slug(name, &taken)
}

/// Write the profile `made`, and let its drives be used where the
/// profiles of `library` keep to their folder: the player picked them.
pub fn save(made: &DiscGame, library: &Path) -> Result<String, String> {
    let id = made.save()?;
    let games = library.join("games");
    for file in &made.files {
        let drives = crate::config::parse(&file.text, &games, None).drives;
        crate::games::allow_kept(&games, drives);
    }
    Ok(id)
}

/// The profile, in the games folder of `library`, that installs the game
/// `name` with `installer` into `folder`. Nothing is written yet.
pub fn profile(
    installer: &Path,
    name: &str,
    folder: &Path,
    library: &Path,
) -> Result<DiscGame, String> {
    let name = crate::games::one_line(name).ok_or("Give the game a name")?;
    if !folder.is_absolute() {
        return Err("Give the full path of the folder to install into".to_string());
    }
    if folder.is_file() {
        return Err(format!("{} is a file: pick a folder", folder.display()));
    }
    // An install over other files could replace them, and the search for
    // the game's program would find theirs.
    if !is_free(folder) {
        return Err(format!(
            "{} isn't empty: pick another folder",
            folder.display()
        ));
    }
    if make_config::existing_profile(folder, library).is_some() {
        return Err(format!("{} is another game's drive C:", folder.display()));
    }
    let platform = platform(installer)?;
    let file = installer.file_name().unwrap_or_default().to_string_lossy();
    // The prompt finds a file by its name in code page 437, which most
    // letters outside ASCII don't come through.
    if !file.is_ascii() {
        return Err("Rename the installer first, with only plain letters (A to Z)".to_string());
    }
    let start = crate::launch::dos_path(&format!("D:\\{}", file))
        .map_err(|e| format!("Rename the installer first: {}", e))?;
    let beside = installer.parent().unwrap_or(Path::new(""));
    let games = library.join("games");
    let id = free_id(&name, library);
    let path = games.join(format!("{}.conf", id));
    let changes = crate::games::saves_dir(&games).join(id).join("D");
    let game = Game {
        name: name.clone(),
        settings: Profile::RustDos.base_settings(platform),
        start: Start::Installer(start.clone()),
        ..Game::default()
    };
    let text = make_config::installer_file_text(&game, folder, beside, &changes);
    // A path that a `[drives]` line can't hold would leave its drive out,
    // and the installer would run on the player's own C:.
    let read = crate::config::parse(&text, &games, None);
    let (c, d) = (read.drive(2), read.drive(3));
    if c.is_none_or(|c| c.path != folder) {
        let folder = folder.display();
        return Err(format!(
            "{folder} can't be a drive: pick a folder with a plainer name"
        ));
    }
    if d.is_none_or(|d| d.path != beside || d.opts.overlay.as_deref() != Some(&*changes)) {
        let beside = beside.display();
        return Err(format!(
            "{beside} can't be a drive: move the installer to another folder"
        ));
    }
    let text = crate::config::output_text(&games, crate::games::with_uuid(&text));
    Ok(DiscGame {
        name,
        installer: Some(start),
        files: vec![File { path, text }],
        c_folder: Some(folder.to_path_buf()),
        ..DiscGame::default()
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn dir(name: &str) -> PathBuf {
        let dir = std::path::absolute(crate::test_dir::path("installer-game").join(name)).unwrap();
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn the_name_comes_from_the_download_or_its_folder() {
        assert_eq!(name_of(Path::new("/x/Downloads/dxball19.exe")), "dxball19");
        assert_eq!(name_of(Path::new("/x/Outlaws (1997)/SETUP.EXE")), "Outlaws");
        assert_eq!(name_of(Path::new("/x/Downloads/setup.exe")), "");
    }

    /// A second game installed from one downloads folder gets a folder of
    /// its own.
    #[test]
    fn the_folder_offered_is_empty_and_has_a_name_the_host_takes() {
        let dir = dir("folder");
        let installer = dir.join("installer/setup.exe");
        let offered = |name: &str| folder_for(&installer, &dir, name);
        assert_eq!(offered("Game: Two?"), dir.join("Game Two"));
        std::fs::create_dir_all(dir.join("Game")).unwrap();
        assert_eq!(offered("Game"), dir.join("Game"));
        std::fs::write(dir.join("Game/A.TXT"), "a").unwrap();
        assert_eq!(offered("Game"), dir.join("Game 2"));
        assert_eq!(offered(" "), dir.join("installed"));
        // The installer's own folder isn't a first game of that name.
        assert_eq!(offered("Installer"), dir.join("Installer (installed)"));
    }

    /// The game goes outside the installer's folder, but not where the
    /// player can't write or the profile couldn't use it.
    #[test]
    fn the_folder_offered_is_beside_the_installer_s_where_it_can_be() {
        let dir = dir("base");
        let own = dir.join("pack");
        std::fs::create_dir_all(&own).unwrap();
        let installer = own.join("setup.exe");
        assert_eq!(base_for(&installer, None, None), dir);
        assert_eq!(base_for(&installer, Some(&dir), Some(&dir)), dir);
        assert_eq!(base_for(&installer, Some(&own), None), own);
        assert_eq!(base_for(&installer, None, Some(&own)), own);
        let top = dir.ancestors().last().unwrap();
        assert_eq!(base_for(&top.join("setup.exe"), None, None), top);
    }

    /// The profile mounts both folders and runs the installer, the
    /// installer's folder kept as it is; a path with a space reads back.
    #[test]
    fn the_profile_installs_from_d_into_c() {
        let dir = dir("my games");
        let library = dir.join("config");
        let installer = dir.join("My Setup.exe");
        // The headers that make it a Windows program.
        let mut pe = vec![0u8; 0x44];
        pe[..2].copy_from_slice(b"MZ");
        pe[0x3C] = 0x40;
        pe[0x40..].copy_from_slice(b"PE\0\0");
        std::fs::write(&installer, pe).unwrap();
        let folder = dir.join("The Game");
        let made = profile(&installer, "The Game", &folder, &library).unwrap();
        let text = &made.files[0].text;
        let config = crate::config::parse(text, &library.join("games"), None);
        assert_eq!(config.errors, Vec::<String>::new());
        assert_eq!(config.drive(2).unwrap().path, folder);
        let d = config.drive(3).unwrap();
        assert_eq!(d.path, dir);
        assert_eq!(d.opts.overlay, Some(library.join("saves/the-game/D")));
        let settings = make_config::settings_of(text);
        let is = |key: &str, value: &str| settings.iter().any(|s| s.key == key && s.value == value);
        assert!(is("windows_version", "98se") && is("machine", "svga_voodoo3"));
        assert_eq!(
            make_config::installer_only(text),
            Some((Vec::new(), "D:\\MY SETUP.EXE".to_string()))
        );
        assert_eq!(made.save().unwrap(), "the-game");
        assert!(folder.is_dir());
        // The same folder again is that game's.
        let again = profile(&installer, "Other", &folder, &library).unwrap_err();
        assert!(again.contains("another game's drive C:"), "{again}");
    }

    /// The game writes to its own folder, reads the installer's and keeps
    /// its changes there in the saves, and has nothing else to mount, while
    /// it installs and once its program is known.
    #[test]
    fn the_game_has_its_folder_and_the_installer_s_to_mount_from() {
        use crate::host_guard::Access;
        let dir = dir("own drives");
        for folder in ["home", "Downloads", "other"] {
            std::fs::create_dir_all(dir.join(folder)).unwrap();
        }
        let installer = dir.join("Downloads/INSTALL.BAT");
        std::fs::write(&installer, "").unwrap();
        let library = dir.join("config");
        let folder = dir.join("Quake");
        let made = profile(&installer, "Quake", &folder, &library).unwrap();
        let id = save(&made, &library).unwrap();
        let text = &made.files[0].text;
        let launch = crate::launch::Launch {
            game: "C:\\QUAKE.EXE".to_string(),
            ..Default::default()
        };
        let make_config::LaunchFit::Added(finished) = make_config::finish_install(text, &launch)
        else {
            panic!("not added");
        };
        let games = library.join("games");
        for text in [text, &finished] {
            assert!(crate::outside_drives::find(&id, text, &games, None).is_none());
            let base = crate::config::Settings::default();
            let prepared = crate::games::prepare(&id, &base, text, &games, None).unwrap();
            let mut cpu = crate::cpu::Cpu::new(dir.join("home"));
            let drives = crate::config::parse(text, &games, None).drives;
            assert_eq!(prepared.drives, drives);
            let notes = crate::games::mount_profile_drives(&mut cpu, &drives, None, None);
            assert_eq!(notes, Vec::<String>::new());
            let guard = &cpu.bus.disk.guard;
            assert_eq!(guard.access(&folder), Some(Access::Write));
            assert_eq!(guard.access(&dir.join("Downloads")), Some(Access::Kept));
            assert!(guard.check_write(&installer).is_err());
            assert_eq!(guard.access(&dir.join("other")), None);
            assert_eq!(guard.access(&dir.join("home")), None);
            assert!(cpu.bus.disk.write_whole_file("D:\\NEW.TXT", b"new", None).is_ok());
            assert!(!dir.join("Downloads/NEW.TXT").exists());
            assert!(library.join("saves/quake/D/NEW.TXT").exists());
        }
    }

    /// Once the program is known, the profile starts it, and runs the
    /// installer only while it isn't there.
    #[test]
    fn the_program_picked_replaces_the_installer_s_commands() {
        let dir = dir("finish");
        let installer = dir.join("INSTALL.BAT");
        std::fs::write(&installer, "@echo off\r\n").unwrap();
        let made = profile(&installer, "Quake", &dir.join("Quake"), &dir.join("config")).unwrap();
        let text = &made.files[0].text;
        assert!(
            !text.contains("windows_version"),
            "a DOS game keeps the player's machine"
        );
        let launch = crate::launch::Launch {
            game: "C:\\QUAKE_SW\\QUAKE.EXE".to_string(),
            ..Default::default()
        };
        let make_config::LaunchFit::Added(text) = make_config::finish_install(text, &launch) else {
            panic!("not added");
        };
        let config = crate::config::parse(&text, &dir, None);
        let launch = config.launch.expect("a [launch]");
        assert_eq!(launch.game, "C:\\QUAKE_SW\\QUAKE.EXE");
        assert_eq!(launch.installer.as_deref(), Some("D:\\INSTALL.BAT"));
        assert!(crate::config::autoexec_lines(&text).is_empty());
        assert!(!text.contains("almanac"), "{text}");
        assert!(make_config::installer_only(&text).is_none());
    }

    /// A Windows 3.1 setup is one whatever its size, though its segments
    /// end after what is read of a download.
    #[test]
    fn a_large_windows_3_1_setup_is_a_windows_program() {
        let mut ne = vec![0u8; 0x1_2200];
        let mut put = |at: usize, bytes: &[u8]| ne[at..at + bytes.len()].copy_from_slice(bytes);
        put(0, b"MZ");
        put(0x3C, &[0x40]);
        put(0x40, b"NE");
        // The entry table and its length; one segment; the tables.
        put(0x44, &[0x4D, 0, 1]);
        put(0x5C, &[1]);
        put(0x62, &[0x40, 0, 0x48, 0, 0x48, 0, 0x4D, 0, 0x4D]);
        // For Windows. The segment is 200h bytes at 90h sectors.
        put(0x76, &[2]);
        put(0x80, &[0x90, 0, 0, 2]);
        put(0x88, &[1, b'A']);
        let installer = dir("win16").join("SETUP.EXE");
        std::fs::write(&installer, ne).unwrap();
        assert_eq!(platform(&installer).unwrap(), "win16");
    }

    /// Folders with white space that isn't a plain space are read back, and
    /// a deleted game's saves aren't the new game's.
    #[test]
    fn any_white_space_is_quoted_and_old_saves_are_left_alone() {
        let dir = dir("full\u{3000}width");
        let library = dir.join("config");
        std::fs::create_dir_all(library.join("saves/quake/D")).unwrap();
        let installer = dir.join("INSTALL.BAT");
        std::fs::write(&installer, "").unwrap();
        let folder = dir.join("no\u{a0}break");
        std::fs::create_dir_all(&folder).unwrap();
        std::fs::write(folder.join("desktop.ini"), "").unwrap();
        let made = profile(&installer, "Quake", &folder, &library).unwrap();
        assert_eq!(made.files[0].path, library.join("games/quake-2.conf"));
        let config = crate::config::parse(&made.files[0].text, &library.join("games"), None);
        assert_eq!(config.drive(2).unwrap().path, folder);
        let d = config.drive(3).unwrap();
        assert_eq!(d.path, dir);
        assert_eq!(d.opts.overlay, Some(library.join("saves/quake-2/D")));
        let named = dir.join("f\u{fc}r.exe");
        std::fs::write(&named, "MZ").unwrap();
        let refused = profile(&named, "G", &dir.join("g"), &library).unwrap_err();
        assert!(refused.contains("Rename the installer"), "{refused}");
    }

    #[test]
    fn a_folder_in_use_or_a_name_dos_can_t_start_is_refused() {
        let dir = dir("refused");
        let installer = dir.join("a+b.exe");
        std::fs::write(&installer, "MZ").unwrap();
        let ask = |name: &str, folder: &Path| profile(&installer, name, folder, &dir.join("c"));
        assert!(ask("G", &dir).unwrap_err().contains("isn't empty"));
        assert!(ask("G", &installer).unwrap_err().contains("is a file"));
        assert!(ask(" ", &dir.join("g")).unwrap_err().contains("name"));
        assert!(ask("G", Path::new("g")).unwrap_err().contains("full path"));
        assert!(
            ask("G", &dir.join("g"))
                .unwrap_err()
                .contains("Rename the installer")
        );
    }
}
