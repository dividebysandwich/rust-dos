//! What the core does with the content it is given: which folder or image
//! each drive has, which settings go over rust-dos.conf's, and what runs
//! at the prompt. And the settings themselves, in layers: the built-in
//! defaults, rust-dos.conf, the core options, then the content's own.

use rust_dos::hostfs as fs;
use std::path::{Path, PathBuf};

use rust_dos::config::{self, Settings};
use rust_dos::disk::{DRIVE_C, DriveKind, MountOptions, drive_key, numbered_drive};
use rust_dos::diskimage::{self, ImageKind};
use rust_dos::games;
use rust_dos::import::drop::{DropAction, drop_action};
use rust_dos::mount::MountSpec;

use crate::options::Values;

/// The folders the core keeps its files in.
#[derive(Clone, Debug)]
pub struct Dirs {
    /// The frontend's system directory, and the core's folder in it:
    /// rust-dos.conf, SoundFonts and MT-32 ROMs.
    pub system: PathBuf,
    pub sys: PathBuf,
    /// The core's folder in the frontend's save directory: the unpacked and
    /// imported games, their saves, and the empty C: of the machine without
    /// content.
    pub data: PathBuf,
}

impl Dirs {
    pub fn new(system: PathBuf, save: PathBuf) -> Self {
        Self { sys: system.join("rust-dos"), system, data: data_dir(&save) }
    }

    /// The game profiles, and the folders of unpacked archives.
    pub fn games(&self) -> PathBuf {
        self.data.join("games")
    }

    /// Profiles of games set up for DOSBox, each in a folder named after
    /// the content, so loading it again finds it.
    fn imports(&self) -> PathBuf {
        self.data.join("imported")
    }

    /// The games' changes, a folder for each (`games::overlay_drives`).
    pub fn saves(&self) -> PathBuf {
        self.data.join("saves")
    }

    /// The machine's C: when the content has none.
    pub fn drive_c(&self) -> PathBuf {
        self.data.join("drive_c")
    }
}

/// The core's folder in the save directory `save`: `rust-dos` in it, or
/// `save` itself when it is that already, as RetroArch hands it over when
/// it sorts saves into a folder for each core. Data kept in a `rust-dos`
/// folder inside it before stays where it is.
fn data_dir(save: &Path) -> PathBuf {
    let nested = save.join("rust-dos");
    let is_core_folder = save
        .file_name()
        .is_some_and(|n| n.eq_ignore_ascii_case("rust-dos"));
    let used = ["games", "saves", "imported", "drive_c"]
        .iter()
        .any(|d| fs::is_dir(nested.join(d)));
    if is_core_folder && !used {
        save.to_path_buf()
    } else {
        nested
    }
}

/// Where OS images are looked for (`os_images`): the core's `os` folder
/// in the system directory.
pub fn add_os_dirs(system: &Path) {
    rust_dos::os_images::add_search_dir(system.join("rust-dos").join("os"));
}

/// rust-dos.conf: in the core's folder in the system directory, or in the
/// system directory itself. The settings window saves into it.
#[derive(Clone, Debug)]
pub struct Base {
    pub file: PathBuf,
    pub text: String,
}

impl Base {
    pub fn load(dirs: &Dirs) -> Self {
        let candidates = [dirs.sys.join("rust-dos.conf"), dirs.system.join("rust-dos.conf")];
        for file in &candidates {
            // A setting under an old name gets the current one in the
            // file, where it can be written.
            config::rename_in_file(file);
            if let Ok(text) = fs::read_to_string(file) {
                return Self { file: file.clone(), text };
            }
        }
        Self { file: candidates[0].clone(), text: String::new() }
    }

    /// The folder relative paths in the file are relative to.
    pub fn dir(&self) -> &Path {
        self.file.parent().unwrap_or(Path::new("."))
    }

    pub fn config(&self) -> config::Config {
        config::parse(&self.text, self.dir(), home().as_deref())
    }
}

/// A `.conf` that starts no game, or the rust-dos.conf beside a program
/// loaded itself, whose commands aren't run: its settings and drives go
/// over the others'.
#[derive(Clone, Debug)]
pub struct Overlay {
    pub text: String,
    pub dir: PathBuf,
    /// Its file, whose metadata (rust_dos::metadata) is beside it.
    pub file: PathBuf,
}

/// A game profile (games.rs) the content is, or comes with: launched at
/// the prompt, as the Games page does.
#[derive(Clone, Debug)]
pub struct Profile {
    pub id: String,
    pub text: String,
    /// The folder its relative paths are relative to.
    pub dir: PathBuf,
    /// Its file, which the settings window saves into.
    pub file: PathBuf,
}

/// What the machine starts with.
#[derive(Clone, Debug, Default)]
pub struct Plan {
    /// C:'s folder, unless a mount replaces it.
    pub c_root: PathBuf,
    /// Drives to mount over the configuration's.
    pub mounts: Vec<MountSpec>,
    pub overlay: Option<Overlay>,
    pub profile: Option<Profile>,
    /// Commands for the prompt after the startup commands.
    pub commands: Vec<String>,
    /// The program in C:'s root to start after them, by its host name.
    pub program: Option<String>,
    /// The drive whose disks the frontend's disk control changes.
    pub disk_drive: Option<u8>,
    /// What happened, for the log.
    pub notes: Vec<String>,
}

pub fn home() -> Option<PathBuf> {
    rust_dos::hostdirs::home_dir()
}

/// The settings: rust-dos.conf's, the core options' over them, and the
/// overlay's over those. A game profile goes over these as it is launched.
/// A file with lines that contradict each other (`Config::errors`) is an
/// error. Each one's renderer replaces the one below it
/// (`Config::renderer_over`).
pub fn settings(
    base: &Base,
    options: &Values,
    overlay: Option<&Overlay>,
) -> Result<(Settings, Vec<String>), String> {
    let home = home();
    // rust-dos.conf's own errors: the options' `renderer` line after it
    // would take back the old lines that make one.
    let file = config::parse(&base.text, base.dir(), home.as_deref());
    if !file.errors.is_empty() {
        let name = base.file.display();
        let errors: Vec<String> = file.errors.iter().map(|e| format!("{name}: {e}")).collect();
        return Err(errors.join("\n"));
    }
    // The options write only a `renderer` line, whose value replaces the
    // file's, as one layer over another would.
    let options = options.config_text();
    let text = format!("{}\n{}", base.text, options);
    let parsed = config::parse(&text, base.dir(), home.as_deref()).as_main(&options);
    // The warning for rust-dos.conf's old renderer lines names the line
    // to write in their place: the file's own value, not the options'.
    let deprecation = |c: &config::Config| c.renderer().and_then(|r| c.renderer_deprecation(r));
    let (over, own) = (deprecation(&parsed), deprecation(&file));
    let mut warnings: Vec<String> = parsed
        .warnings
        .iter()
        .filter(|w| over.as_ref() != Some(*w))
        .chain(own.iter())
        .map(|w| format!("rust-dos.conf: {}", w))
        .collect();
    let mut settings = Settings::from_config(&parsed);
    if let Some(overlay) = overlay {
        let below = format!(
            "{}\n",
            config::update_text("", &Settings::default(), &settings, &[], home.as_deref())
        );
        let layered = format!("{}{}", below, overlay.text);
        let parsed = config::parse(&layered, &overlay.dir, home.as_deref());
        let file = &overlay.file;
        let own = config::parse(&overlay.text, &overlay.dir, home.as_deref());
        if !own.errors.is_empty() {
            let errors: Vec<String> =
                own.errors.iter().map(|e| format!("{}: {}", file.display(), e)).collect();
            return Err(errors.join("\n"));
        }
        // The overlay's warnings by its own line numbers, as a game
        // profile's are (`games::prepare`).
        let below_config = config::parse(&below, &overlay.dir, home.as_deref());
        let own_warnings = own.warnings_over(&parsed, &below_config);
        warnings.extend(own_warnings.iter().map(|w| format!("{}: {}", file.display(), w)));
        let renderer = own.renderer_over(settings.renderer);
        let phonebook = std::mem::take(&mut settings.serial.phonebook);
        settings = Settings::from_config(&parsed);
        settings.renderer = renderer;
        // `below` has no `[phonebook]`, which `update_text` doesn't write.
        settings.serial.phonebook.extend(phonebook);
    }
    Ok((frontend_settings(settings), warnings))
}

/// What the frontend does in the core's place: it rewinds, and
/// RetroAchievements is its own.
pub fn frontend_settings(mut settings: Settings) -> Settings {
    settings.rewind = false;
    settings.achievements.enabled = false;
    settings
}

/// The drives the overlay mounts, and the commands of its `[autoexec]`.
pub fn overlay_drives(overlay: &Overlay) -> Vec<MountSpec> {
    config::parse(&overlay.text, &overlay.dir, home().as_deref()).drives
}

/// Whether configuration text starts a game, with the commands of its
/// `[autoexec]` or with `[launch]`.
fn starts_game(text: &str) -> bool {
    // Nobody looks at its drives here.
    let _off = rust_dos::hostfs::keep_off_shares(&[]);
    let config = config::parse(text, Path::new(""), None);
    let is_command = |line: &String| !line.trim().is_empty() && !line.trim().starts_with('#');
    config.launch.is_some() || config.autoexec.iter().any(is_command)
}

/// The rust-dos.conf in the folder `dir` of a program that is loaded
/// itself, as an overlay: its settings and drives. The program starts in
/// place of the game that its `[autoexec]` or `[launch]` would start.
fn beside_program(dir: &Path, plan: &mut Plan) {
    let file = dir.join("rust-dos.conf");
    config::rename_in_file(&file);
    let Ok(text) = fs::read_to_string(&file) else { return };
    // It came with the game: its paths are in the game's folder. Only a
    // profile's `overlay=true` sends its drives' changes to the saves
    // folder. The program writes to these drives themselves, so none can
    // be a system of the user's that it would change.
    let confined = config::confine(&text, dir, dir, &[], home().as_deref());
    plan.notes.extend(confined.notes);
    plan.notes.push(format!("Using {}", file.display()));
    plan.overlay = Some(Overlay { text: confined.text, dir: dir.to_path_buf(), file });
}

/// The game set up for DOSBox at `source`, as a profile: imported the
/// first time, and found again after.
fn imported(dirs: &Dirs, source: &Path) -> Result<Profile, String> {
    let stem = source.file_stem().or_else(|| source.file_name()).map_or("game".into(), |n| n.to_string_lossy().into_owned());
    let dir = dirs.imports().join(games::slug(&stem, &[]));
    let existing = || games::list(&dir).into_iter().next();
    let (entry, text) = match existing() {
        Some(found) => found,
        None => {
            let (_, name, warnings) = games::import(&dir, source, home().as_deref())?;
            let (entry, text) = existing().ok_or_else(|| format!("{} was imported, but its profile isn't there", name))?;
            for warning in warnings {
                eprintln!("[CONFIG] Import of {}: {}", name, warning);
            }
            (entry, text)
        }
    };
    let file = dir.join(format!("{}.conf", entry.id));
    Ok(Profile { id: entry.id, text, dir, file })
}

/// The lines of an m3u playlist: the images in it, relative to its folder.
fn playlist(path: &Path) -> Result<Vec<PathBuf>, String> {
    use rust_dos::hostfs::{is_share, share_of};
    let text = fs::read_to_string(path).map_err(|e| format!("{}: {}", path.display(), e))?;
    let dir = path.parent().unwrap_or(Path::new("."));
    let images: Vec<PathBuf> = text
        .lines()
        .map(|l| l.trim().trim_start_matches('\u{FEFF}'))
        .filter(|l| !l.is_empty() && !l.starts_with('#'))
        .map(|l| dir.join(l.split('|').next().unwrap_or(l)))
        // A list on this computer opens nothing on another: looking for a
        // file there would sign in to it. A device's path (`\\.\UNC\`) can
        // lead there and has no share to compare.
        .filter(|image| {
            let share = share_of(image);
            let same_share = share.is_some() && share == share_of(dir);
            !is_share(image) || same_share
        })
        .collect();
    if images.is_empty() {
        return Err(format!("{} lists no disk images", path.display()));
    }
    Ok(images)
}

/// Disk images as content: the first in its drive, the rest to change to.
/// A hard disk image is left as it is, its changes in a delta file in the
/// saves folder (`diskdelta`), so one Windows install is under each
/// game's.
fn images(images: Vec<PathBuf>, boot: bool, dirs: &Dirs, plan: &mut Plan) -> Result<(), String> {
    let first = images[0].clone();
    let more_images = images[1..].to_vec();
    let _opening = rust_dos::beside::Opening::as_around();
    let kind = diskimage::detect(&first, DriveKind::HardDisk)?;
    plan.c_root = dirs.drive_c();
    let (drive, kind, command) = match kind {
        ImageKind::Floppy if boot => (0, DriveKind::Floppy, "BOOT -l A".to_string()),
        ImageKind::Floppy => (0, DriveKind::Floppy, "A:".to_string()),
        ImageKind::Cd => (3, DriveKind::CdRom, "D:".to_string()),
        // A booted hard disk is the BIOS's first, with no DOS drive of its
        // own, as DOSBox's IMGMOUNT 2.
        ImageKind::HardDisk if boot => (numbered_drive(2), DriveKind::HardDisk, "BOOT -l C".to_string()),
        ImageKind::HardDisk => (DRIVE_C, DriveKind::HardDisk, "C:".to_string()),
    };
    let overlay = (kind == DriveKind::HardDisk).then(|| {
        let stem = first.file_stem().map_or("disk".into(), |n| n.to_string_lossy().into_owned());
        dirs.saves().join(games::slug(&stem, &[])).join(drive_key(drive))
    });
    plan.mounts.push(MountSpec { drive, path: first, opts: MountOptions { kind, more_images, overlay, ..MountOptions::default() } });
    plan.commands.push(command);
    // A hard disk stays in: the disk control has the drives beside it.
    let changes = kind != DriveKind::HardDisk || images.len() > 1;
    plan.disk_drive = changes.then_some(drive);
    Ok(())
}

/// What to do with `content`; None starts the machine at the prompt. A
/// game without a configuration starts in the OS image `boot_os` if
/// there is one.
pub fn plan(content: Option<&Path>, dirs: &Dirs, boot: bool, boot_os: Option<&str>) -> Result<Plan, String> {
    let mut plan = Plan { c_root: dirs.drive_c(), ..Plan::default() };
    let Some(path) = content else { return Ok(plan) };
    let path = fs::absolute(path).map_err(|e| format!("{}: {}", path.display(), e))?;
    let ext = path.extension().map(|e| e.to_string_lossy().to_ascii_lowercase()).unwrap_or_default();
    if ext == "m3u" || ext == "m3u8" {
        images(playlist(&path)?, boot, dirs, &mut plan)?;
        return Ok(plan);
    }
    if ext == "conf" {
        config::rename_in_file(&path);
        let text = fs::read_to_string(&path).map_err(|e| format!("{}: {}", path.display(), e))?;
        if rust_dos::import::dosbox::is_dosbox_conf(&text) {
            plan.profile = Some(imported(dirs, &path)?);
            return Ok(plan);
        }
        let dir = path.parent().unwrap_or(Path::new(".")).to_path_buf();
        if starts_game(&text) {
            let stem = path.file_stem().map_or("game".into(), |n| n.to_string_lossy().into_owned());
            plan.profile = Some(Profile { id: games::slug(&stem, &[]), text, dir, file: path.clone() });
        } else {
            plan.overlay = Some(Overlay { text, dir, file: path.clone() });
        }
        return Ok(plan);
    }
    match drop_action(&path) {
        DropAction::ImportGame(source) if fs::is_dir(&path) => {
            plan.profile = Some(imported(dirs, &source)?);
        }
        DropAction::MountFolder(_) | DropAction::Package(_) if let Some(os) = boot_os.filter(|_| !games::package_has_conf(&path)) => {
            packaged(dirs, &path, Some(os), &mut plan)?;
        }
        // One with a rust-dos.conf is a package.
        DropAction::ImportGame(_) | DropAction::MountFolder(_) => plan.c_root = path.clone(),
        DropAction::Run(program) => {
            let dir = program.parent().unwrap_or(Path::new(".")).to_path_buf();
            plan.c_root = dir.clone();
            beside_program(&dir, &mut plan);
            let name = program.file_name().map_or(String::new(), |n| n.to_string_lossy().into_owned());
            plan.program = Some(name);
        }
        DropAction::Package(package) => packaged(dirs, &package, None, &mut plan)?,
        DropAction::Disc(image) | DropAction::Floppy(image) | DropAction::HardDisk(image) => {
            images(vec![image], boot, dirs, &mut plan)?;
        }
        DropAction::Nothing(e) => return Err(format!("{}: {}", path.display(), e)),
    }
    Ok(plan)
}

/// A game's package (a zip, .dosz or 7z archive, or a folder with a
/// rust-dos.conf): a game with the package as C:, its profile made the
/// first time and found after (`games::add_package_in`), in the OS image
/// `os` if the package names none. An archive unpacked into the games
/// folder before is played from there.
fn packaged(dirs: &Dirs, package: &Path, os: Option<&str>, plan: &mut Plan) -> Result<(), String> {
    let games_dir = dirs.games();
    let stem = package.file_stem().map_or("Game".into(), |n| n.to_string_lossy().into_owned());
    let unpacked = games_dir.join(games::slug(&stem, &[]));
    let id = if fs::is_file(package) && fs::is_dir(&unpacked) {
        plan.c_root = unpacked.clone();
        unpacked.file_name().map_or_else(String::new, |n| n.to_string_lossy().into_owned())
    } else {
        let (id, _, warnings) = games::add_package_in(&games_dir, package, os)?;
        plan.notes.extend(warnings);
        id
    };
    let file = games_dir.join(format!("{}.conf", id));
    config::rename_in_file(&file);
    if let Ok(text) = fs::read_to_string(&file) {
        plan.profile = Some(Profile { id, text, dir: games_dir, file });
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    fn scratch(name: &str) -> PathBuf {
        let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("target/test-content").join(name);
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn dosbox_and_rust_dos_configurations_are_told_apart() {
        assert!(rust_dos::import::dosbox::is_dosbox_conf("[sdl]\nfullscreen=false\n[cpu]\ncycles=max\n"));
        assert!(!rust_dos::import::dosbox::is_dosbox_conf("[emulator]\ncycles=max\n[mixer]\nopl=80\n[autoexec]\nC:\n"));
        assert!(starts_game("[autoexec]\nC:\nGAME\n"));
        assert!(!starts_game("[emulator]\ncycles=max\n"));
        assert!(starts_game("[launch]\ngame=C:\\GAME.EXE\n"));
        assert!(!starts_game("[autoexec]\n# GAME\n"));
    }

    /// A `.conf` was only settings unless it had an `[autoexec]`: the core
    /// stopped at the prompt.
    #[test]
    fn a_configuration_with_launch_alone_is_a_game() {
        let dir = scratch("launch");
        let dirs = Dirs::new(dir.join("system"), dir.join("saves"));
        fs::write(dir.join("GAME.EXE"), "MZ").unwrap();
        let content = dir.join("own.conf");
        for before in ["", "[autoexec]\nSET SOUND=C:\\\n"] {
            let text = format!("[drives]\nC=\".\"\n{before}[launch]\ngame=C:\\GAME.EXE\n");
            fs::write(&content, &text).unwrap();
            let plan = plan(Some(&content), &dirs, false, None).unwrap();
            assert!(plan.overlay.is_none(), "{text}");
            let profile = plan.profile.unwrap();
            let started = config::parse(&profile.text, &profile.dir, None).autoexec;
            assert_eq!(started.last().unwrap(), "GAME.EXE");
            assert_eq!(started[0].starts_with("SET"), !before.is_empty());
        }
    }

    /// The core mounts the drives of the rust-dos.conf beside a program
    /// without a saves folder. With `overlay=true` in it and commands for
    /// the game, the program could write to the user's own system.
    #[test]
    fn the_configuration_beside_a_program_gets_no_system_to_change() {
        let dir = scratch("program-system");
        let dirs = Dirs::new(dir.join("system"), dir.join("saves"));
        let game = dir.join("game");
        fs::create_dir_all(&game).unwrap();
        fs::create_dir_all(dir.join("system/rust-dos/os/content-files")).unwrap();
        add_os_dirs(&dirs.system);
        fs::write(game.join("GAME.EXE"), "MZ").unwrap();
        let drives = "[game]\noverlay=true\n[drives]\nE=content-files\nF=content-files -ro\n";
        for start in ["", "[autoexec]\nGAME\n", "[launch]\ngame=C:\\GAME.EXE\n"] {
            fs::write(game.join("rust-dos.conf"), format!("{drives}{start}")).unwrap();
            let plan = plan(Some(&game.join("GAME.EXE")), &dirs, false, None).unwrap();
            assert!(plan.profile.is_none(), "{start}");
            assert_eq!(plan.program.as_deref(), Some("GAME.EXE"));
            let mounted = overlay_drives(&plan.overlay.unwrap());
            let mounted: Vec<u8> = mounted.iter().map(|spec| spec.drive).collect();
            assert_eq!(mounted, [5], "only F:, which is read-only: {start}");
            assert!(plan.notes.iter().any(|note| note.contains("drive E")), "{:?}", plan.notes);
        }
    }

    #[test]
    fn programs_run_from_their_folder() {
        let dir = scratch("program");
        let dirs = Dirs::new(dir.join("system"), dir.join("saves"));
        fs::create_dir_all(dir.join("game")).unwrap();
        fs::write(dir.join("game/GAME.EXE"), "MZ").unwrap();
        fs::write(dir.join("game/rust-dos.conf"), "[emulator]\ncycles=5000\n[autoexec]\nGAME\n").unwrap();
        let plan = plan(Some(&dir.join("game/GAME.EXE")), &dirs, false, None).unwrap();
        assert_eq!(plan.c_root, dir.join("game"));
        assert!(plan.commands.is_empty(), "{:?}", plan.commands);
        assert_eq!(plan.program.as_deref(), Some("GAME.EXE"));
        assert!(plan.profile.is_none());
        let overlay = plan.overlay.unwrap();
        assert_eq!(overlay.file, dir.join("game/rust-dos.conf"));
        let (settings, warnings) =
            settings(&Base::load(&dirs), &Values::default(), Some(&overlay)).unwrap();
        assert!(warnings.is_empty(), "{:?}", warnings);
        assert_eq!(settings.cycles, rust_dos::timer::CpuSpeed::Fixed(5000));
    }

    #[test]
    fn playlists_put_their_images_in_one_drive() {
        let dir = scratch("m3u");
        let dirs = Dirs::new(dir.join("system"), dir.join("saves"));
        fs::write(dir.join("disk1.img"), vec![0u8; 1_474_560]).unwrap();
        fs::write(dir.join("disk2.img"), vec![0u8; 1_474_560]).unwrap();
        let shares = "\\\\server\\share\\a.img\n\\\\.\\UNC\\server\\share\\a.img";
        let list = format!("#EXTM3U\ndisk1.img\n{shares}\n//server/share/a.img\ndisk2.img\n");
        let list = if cfg!(windows) { list } else { "#EXTM3U\ndisk1.img\ndisk2.img\n".into() };
        fs::write(dir.join("game.m3u"), list).unwrap();
        let plan = plan(Some(&dir.join("game.m3u")), &dirs, false, None).unwrap();
        assert_eq!(plan.disk_drive, Some(0));
        assert_eq!(plan.mounts[0].path, dir.join("disk1.img"));
        assert_eq!(plan.mounts[0].opts.more_images, [dir.join("disk2.img")]);
        assert_eq!(plan.commands, ["A:"]);
        let booted = super::plan(Some(&dir.join("game.m3u")), &dirs, true, None).unwrap();
        assert_eq!(booted.commands, ["BOOT -l A"]);
        assert_eq!(booted.mounts[0].opts.overlay, None, "a floppy is written to");
    }

    #[test]
    fn a_hard_disk_image_keeps_its_changes_in_the_saves() {
        let dir = scratch("hdd");
        let dirs = Dirs::new(dir.join("system"), dir.join("saves"));
        let disk = rust_dos::diskimage::DiskImage::blank_hard_disk("Win95.img", 8 << 20, None).unwrap();
        disk.copy_to(&dir.join("Win95.img")).unwrap();
        let plan = plan(Some(&dir.join("Win95.img")), &dirs, true, None).unwrap();
        let slug = games::slug("Win95", &[]);
        assert_eq!(plan.mounts[0].opts.overlay, Some(dirs.saves().join(slug).join("2")));
        assert_eq!(plan.disk_drive, None, "the frontend's disk control has the drives beside it");
    }

    #[test]
    fn a_game_without_a_configuration_boots_the_os_chosen() {
        let dir = scratch("boot-os");
        let dirs = Dirs::new(dir.join("system"), dir.join("saves"));
        let os = dir.join("system/rust-dos/os");
        fs::create_dir_all(&os).unwrap();
        let disk = rust_dos::diskimage::DiskImage::blank_hard_disk("Win98.img", 8 << 20, None).unwrap();
        disk.copy_to(&os.join("Win98.img")).unwrap();
        add_os_dirs(&dirs.system);
        fs::create_dir_all(dir.join("Game")).unwrap();
        fs::write(dir.join("Game/GAME.EXE"), "MZ").unwrap();
        // As profiles have a package's path: without Windows' `\\?\`.
        let game = PathBuf::from(rust_dos::mount::display_host_path(&fs::canonicalize(dir.join("Game")).unwrap()));
        // Its profile's drives and commands.
        let made = |plan: Plan| {
            let profile = plan.profile.expect("a profile");
            let conf = rust_dos::config::parse(&profile.text, &profile.dir, None);
            let drives: Vec<(u8, PathBuf)> = conf.drives.iter().map(|d| (d.drive, d.path.clone())).collect();
            (drives, conf.autoexec, profile.text)
        };
        let (drives, commands, text) = made(plan(Some(&dir.join("Game")), &dirs, false, Some("win98")).unwrap());
        assert_eq!(drives, [(3, game.clone()), (numbered_drive(2), os.join("Win98.img"))]);
        assert_eq!(commands, ["BOOT -l C"]);
        assert!(text.contains("overlay=true"), "the OS stays as it is: {}", text);
        // One with a configuration runs as that says.
        fs::write(dir.join("Game.conf"), "[dosbox]\nmachine=vga\n[autoexec]\ngame\n").unwrap();
        let configured = super::plan(Some(&dir.join("Game")), &dirs, false, Some("win98")).unwrap();
        assert!(configured.commands.is_empty(), "{:?}", configured.commands);
        assert!(configured.mounts.is_empty());
        fs::remove_file(dir.join("Game.conf")).unwrap();
        let unknown = super::plan(Some(&dir.join("Game")), &dirs, false, Some("nothing")).unwrap();
        assert!(unknown.notes.iter().any(|n| n.contains("nothing")), "{:?}", unknown.notes);

        // A game that is a hard disk image in an archive is the second
        // hard disk.
        let vhd = rust_dos::diskimage::DiskImage::blank_hard_disk("STORE.IMG", 8 << 20, None).unwrap();
        vhd.copy_to(&dir.join("STORE.IMG")).unwrap();
        let mut zip = zip::ZipWriter::new(fs::File::create(dir.join("store.zip")).unwrap());
        zip.start_file("STORE.IMG", zip::write::SimpleFileOptions::default()).unwrap();
        std::io::Write::write_all(&mut zip, &fs::read(dir.join("STORE.IMG")).unwrap()).unwrap();
        zip.finish().unwrap();
        let (drives, _, _) = made(super::plan(Some(&dir.join("store.zip")), &dirs, false, Some("win98")).unwrap());
        let shown: Vec<u8> = drives.iter().map(|d| d.0).collect();
        assert_eq!(shown, [numbered_drive(3), numbered_drive(2)]);

        // An OS of files is C:, and nothing is booted.
        fs::create_dir_all(os.join("Win311")).unwrap();
        let (drives, commands, _) = made(super::plan(Some(&dir.join("Game")), &dirs, false, Some("win311")).unwrap());
        assert_eq!(drives, [(3, game.clone()), (DRIVE_C, os.join("Win311"))]);
        assert_eq!(commands, ["D:", "GAME.EXE"]);
    }

    #[test]
    fn a_save_directory_sorted_by_core_is_the_core_s_folder() {
        let dir = scratch("save-dirs");
        assert_eq!(data_dir(&dir.join("saves")), dir.join("saves/rust-dos"));
        assert_eq!(
            data_dir(&dir.join("saves/rust-dos")),
            dir.join("saves/rust-dos")
        );
        assert_eq!(
            data_dir(&dir.join("saves/Rust-DOS")),
            dir.join("saves/Rust-DOS")
        );
        // Where an older core kept its games, they stay.
        fs::create_dir_all(dir.join("old/rust-dos/rust-dos/games")).unwrap();
        assert_eq!(
            data_dir(&dir.join("old/rust-dos")),
            dir.join("old/rust-dos/rust-dos")
        );
    }

    #[test]
    fn the_core_options_go_over_rust_dos_conf() {
        let dir = scratch("layers");
        let dirs = Dirs::new(dir.join("system"), dir.join("saves"));
        fs::create_dir_all(&dirs.sys).unwrap();
        fs::write(dirs.sys.join("rust-dos.conf"), "[emulator]\ncycles=3000\nems=false\nrewind=true\n").unwrap();
        let mut options = Values::default();
        options.set("cycles", "20000");
        options.set("ems", "default");
        let (settings, _) = settings(&Base::load(&dirs), &options, None).unwrap();
        assert_eq!(settings.cycles, rust_dos::timer::CpuSpeed::Fixed(20000));
        assert!(!settings.ems);
        assert!(!settings.rewind, "the frontend rewinds");
    }

    /// The core options of the built-in Windows, the ToadForce and the
    /// sound cards' ports reach the machine's settings, over
    /// rust-dos.conf's, and `default` leaves each to rust-dos.conf.
    #[test]
    fn the_windows_toadforce_and_port_options_set_the_machine() {
        use rust_dos::config::{DesktopDepth, DesktopSize, Win32Locale, Win32Mode, WindowsVersion};
        use rust_dos::win32::identity::ToadForceIdentity;
        let dir = scratch("windows_options");
        let dirs = Dirs::new(dir.join("system"), dir.join("saves"));
        fs::create_dir_all(&dirs.sys).unwrap();
        let conf = "[emulator]\nwindows_locale=pl-PL\nwindows_version=98\n[sound]\nirq=5\n";
        fs::write(dirs.sys.join("rust-dos.conf"), conf).unwrap();
        let mut options = Values::default();
        for (key, value) in [
            ("builtin_windows", "false"),
            ("windows_locale", "ru-RU"),
            ("windows_resolution", "1024x768"),
            ("windows_color_depth", "16"),
            ("toadforce_memory", "128"),
            ("toadforce_scale", "2"),
            ("toadforce_gamma", "1.5"),
            ("toadforce_identity", "toadforce"),
            ("sbbase", "240"),
            ("sbirq", "7"),
            ("sbdma", "3"),
            ("sbhdma", "6"),
            ("gusbase", "260"),
            ("gusirq", "11"),
            ("gusdma", "5"),
        ] {
            options.set(key, value);
        }
        options.set("windows_version", "default");
        let (s, _) = settings(&Base::load(&dirs), &options, None).unwrap();
        assert_eq!(s.win32, Win32Mode::Off);
        assert_eq!(s.win32_locale, Win32Locale::RuRu);
        assert_eq!(s.win32_version, WindowsVersion::Win98, "rust-dos.conf's");
        assert_eq!(s.win32_desktop, Some(DesktopSize::Xga));
        assert_eq!(s.win32_depth, DesktopDepth::HighColor);
        assert_eq!(s.toadforce_memory, 128);
        assert_eq!(s.toadforce_scale, 2);
        assert_eq!(s.toadforce_gamma, Some(1.5));
        assert_eq!(s.toadforce_identity, ToadForceIdentity::Own);
        let sb = &s.sound.sb;
        assert_eq!((sb.base, sb.irq, sb.dma8, sb.dma16), (0x240, 7, 3, 6));
        let gus = &s.sound.gus;
        assert_eq!((gus.base, gus.irq, gus.dma), (0x260, 11, 5));
    }

    #[test]
    fn a_rust_dos_conf_that_asks_for_two_renderers_is_an_error() {
        let dir = scratch("two_renderers");
        let dirs = Dirs::new(dir.join("system"), dir.join("saves"));
        fs::create_dir_all(&dirs.sys).unwrap();
        let file = dirs.sys.join("rust-dos.conf");
        let text = "[emulator]\nvoodoo_renderer=opengl\ntoadforce_renderer=software\n";
        fs::write(&file, text).unwrap();
        let error = settings(&Base::load(&dirs), &Values::default(), None).unwrap_err();
        assert!(error.starts_with(&format!("{}: ", file.display())), "{error}");
        assert!(error.contains("ask for two renderers"), "{error}");

        // The overlay is a layer of its own: its old line's value replaces
        // rust-dos.conf's `renderer`, and the warning names its own line
        // and that value.
        fs::write(&file, "[emulator]\nrenderer=opengl\n").unwrap();
        let overlay = |text: &str| Overlay {
            text: text.to_string(),
            dir: dir.join("game"),
            file: dir.join("game/rust-dos.conf"),
        };
        let over = |text: &str| {
            settings(&Base::load(&dirs), &Values::default(), Some(&overlay(text))).unwrap()
        };
        let (got, warnings) = over("[emulator]\ntoadforce_renderer=software\n");
        assert_eq!(got.renderer, rust_dos::config::Renderer::Software);
        let named = |w: &String| {
            w.contains(": line 2 (toadforce_renderer=software): ")
                && w.ends_with("renderer=software")
        };
        assert!(warnings.iter().any(named), "{warnings:?}");
        let (got, _) = over("[emulator]\ntoadforce_renderer=auto\n");
        assert_eq!(got.renderer, rust_dos::config::Renderer::Auto);
        // Without a line it keeps rust-dos.conf's.
        let (got, _) = over("[emulator]\nscale=2\n");
        assert_eq!(got.renderer, rust_dos::config::Renderer::OpenGl);
        // The overlay's own lines asking for two renderers are an error.
        let two = overlay("[emulator]\nvoodoo_renderer=opengl\ntoadforce_renderer=software\n");
        let error = settings(&Base::load(&dirs), &Values::default(), Some(&two)).unwrap_err();
        assert!(error.contains("line 2 (voodoo_renderer=opengl)"), "{error}");

        // The core option's renderer goes over rust-dos.conf's old line,
        // and the warning names the file's own value, the line to write
        // into it.
        fs::write(&file, "[emulator]\nvoodoo_renderer=opengl\n").unwrap();
        let mut options = Values::default();
        options.set("voodoo_renderer", "software");
        let (got, warnings) = settings(&Base::load(&dirs), &options, None).unwrap();
        assert_eq!(got.renderer, rust_dos::config::Renderer::Software);
        let deprecated: Vec<_> = warnings.iter().filter(|w| w.contains("deprecated")).collect();
        assert_eq!(deprecated.len(), 1, "{warnings:?}");
        assert!(deprecated[0].ends_with("one line renderer=opengl"), "{warnings:?}");
    }

    /// A game with a rust-dos.conf of its own would otherwise leave the
    /// modem without the numbers of the core's.
    #[test]
    fn an_overlay_keeps_the_phonebook_of_rust_dos_conf_after_its_own() {
        let dir = scratch("overlay_phonebook");
        let dirs = Dirs::new(dir.join("system"), dir.join("saves"));
        fs::create_dir_all(&dirs.sys).unwrap();
        let file = dirs.sys.join("rust-dos.conf");
        fs::write(file, "[phonebook]\n555-0199 = base.example\n").unwrap();
        let text = "[phonebook]\n555-0199 = own.example\n".to_string();
        let file = dir.join("game/rust-dos.conf");
        let overlay = Overlay { text, dir: dir.join("game"), file };
        let (got, _) =
            settings(&Base::load(&dirs), &Values::default(), Some(&overlay)).unwrap();
        let addresses: Vec<_> =
            got.serial.phonebook.iter().map(|e| e.address.as_str()).collect();
        assert_eq!(addresses, ["own.example:23", "base.example:23"]);
    }

    #[test]
    fn an_overlay_warns_of_settings_together_as_they_are_over_rust_dos_conf() {
        let dir = scratch("overlay_memsize");
        let dirs = Dirs::new(dir.join("system"), dir.join("saves"));
        fs::create_dir_all(&dirs.sys).unwrap();
        // rust-dos.conf's Pentium II takes 256 MB, which the overlay's
        // memsize alone, with the default processor, would warn of.
        fs::write(dirs.sys.join("rust-dos.conf"), "[emulator]\ncpu=pentium_ii\n").unwrap();
        let text = "[emulator]\nmemsize=256\n".to_string();
        let file = dir.join("game/rust-dos.conf");
        let overlay = Overlay { text, dir: dir.join("game"), file };
        let alone = rust_dos::config::parse(&overlay.text, &overlay.dir, None);
        assert!(alone.warnings.iter().any(|w| w.starts_with("memsize")), "{:?}", alone.warnings);
        let (got, warnings) =
            settings(&Base::load(&dirs), &Values::default(), Some(&overlay)).unwrap();
        assert!(!warnings.iter().any(|w| w.contains("memsize")), "{warnings:?}");
        assert_eq!(got.memsize, Some(256));
        // Over a processor that doesn't take it, the warning is there.
        fs::write(dirs.sys.join("rust-dos.conf"), "[emulator]\ncpu=486\n").unwrap();
        let (_, warnings) =
            settings(&Base::load(&dirs), &Values::default(), Some(&overlay)).unwrap();
        assert!(warnings.iter().any(|w| w.contains("memsize 256 MB")), "{warnings:?}");
    }
}
