//! `rust-dos make-config`: a configuration for a game from its folder,
//! written where a profile wants it (make_config.rs). The game's name and
//! year come from the folder's name, its disc images from the folder, its
//! installer from the first disc, and its settings from
//! almanac.rust-dos.com, which finds it by `--slug`, by the checksums of
//! an installed `--program`, or by its name. A configuration that is there
//! already, a Rust-DOS one in the eXo layout or the `dosbox.conf` of a DOS
//! or Windows 3.x game in that layout, gives its settings and its
//! commands, which become a `[launch]` where they follow the usual
//! pattern. `--all` does a whole collection's games.

use crate::args::{Args, MakeConfigArgs};
use rust_dos::almanac;
use rust_dos::launch::{self, Launch};
use rust_dos::make_config::{self, Game, Profile, Setting, Split, Start};
use std::path::{Path, PathBuf};

/// Write the configuration, or a collection's; the process's exit code.
pub(crate) fn make_config(args: &Args, make: MakeConfigArgs) -> i32 {
    let result = match make.all {
        true => run_all(args, &make),
        false => one(args, &make, &make.dir, !make.offline).map(|outcome| {
            if let Some(note) = outcome.note() {
                eprintln!("rust-dos make-config: {}", note);
            }
        }),
    };
    match result {
        Ok(()) => 0,
        Err(e) => {
            eprintln!("rust-dos make-config: {}", e);
            1
        }
    }
}

fn absolute(path: &Path) -> Result<PathBuf, String> {
    std::path::absolute(path).map_err(|e| format!("{}: {}", path.display(), e))
}

/// How a game's configuration starts it.
#[derive(Clone, Debug, PartialEq, Eq)]
enum Outcome {
    /// From a `[launch]` section.
    Launch,
    /// With the commands it had, which start the game a way of its own.
    OwnStart,
    /// Its installer alone, a DOS path: the game's program isn't known.
    InstallerOnly(String),
    /// At the prompt: neither is known.
    Prompt,
}

impl Outcome {
    /// What the user should know of it, None when the game starts.
    fn note(&self) -> Option<String> {
        match self {
            Outcome::Launch => None,
            Outcome::OwnStart => Some(
                "the [autoexec] starts the game in a way of its own, so it stays as it was"
                    .to_string(),
            ),
            Outcome::InstallerOnly(installer) => Some(format!(
                "the game's program isn't known, so the configuration only runs {}: \
                 once the game is installed, give its program with --game-program",
                installer
            )),
            Outcome::Prompt => Some(
                "neither the game's program nor its installer is known: it starts at the prompt"
                    .to_string(),
            ),
        }
    }
}

/// Every game in the collection's `!` folder `make.dir`, each as `one`
/// makes it, without the almanac, whose settings the collection's own
/// replace: what became of each, and the counts. An error when a game's
/// files weren't written, so the exit code tells.
fn run_all(args: &Args, make: &MakeConfigArgs) -> Result<(), String> {
    if make.profile != Profile::Exo {
        return Err("--all takes the exo-layout profile".to_string());
    }
    let games = make_config::collection_games(&absolute(&make.dir)?)?;
    let (mut launch, mut own, mut partial, mut failed) = (0, 0, 0, 0);
    for dir in &games {
        let name = dir.file_name().unwrap_or_default().to_string_lossy().to_string();
        match one(args, make, dir, false) {
            Ok(Outcome::Launch) => launch += 1,
            Ok(outcome) => {
                if outcome == Outcome::OwnStart {
                    own += 1;
                } else {
                    partial += 1;
                }
                println!("{}: {}", name, outcome.note().unwrap_or_default());
            }
            Err(e) => {
                failed += 1;
                println!("{}: not written: {}", name, e);
            }
        }
    }
    println!(
        "{} games: {} start from [launch], {} with commands of their own, \
         {} without their program, {} not written",
        games.len(),
        launch,
        own,
        partial,
        failed
    );
    match failed {
        0 => Ok(()),
        _ => Err(format!("{} of {} games weren't written", failed, games.len())),
    }
}

/// Make the configuration of the game in `dir`, asking the almanac if
/// `ask`.
fn one(args: &Args, make: &MakeConfigArgs, dir: &Path, ask: bool) -> Result<Outcome, String> {
    let dir = absolute(dir)?;
    if !dir.is_dir() {
        return Err(format!("{} isn't a folder", dir.display()));
    }
    // A DOSBox game in the eXo layout: its dosbox.conf, imported.
    let dosbox = match make.profile == Profile::Exo && make_config::is_exo_dosbox(&dir) {
        true => Some(make_config::exo_dosbox(&dir)?),
        false => None,
    };
    // Its drives are the ones its dosbox.conf mounts, which the files
    // written keep: say so, rather than leave out the ones given.
    if dosbox.is_some() && (!make.discs.is_empty() || make.installed.is_some()) {
        return Err(format!(
            "{} is a DOSBox game, whose dosbox.conf mounts its drives: --disc and \
             --installed don't apply to it",
            dir.display()
        ));
    }
    let folder = dir.file_name().unwrap_or_default().to_string_lossy().to_string();
    let (folder_name, folder_year) = match &dosbox {
        Some(d) => (d.name.clone(), d.year),
        None => make_config::name_and_year(&folder),
    };
    let mut game = Game {
        name: make.name.clone().unwrap_or(folder_name),
        year: make.year.or(folder_year),
        ..Game::default()
    };
    if dosbox.is_none() {
        game.discs = match make.discs.is_empty() {
            true => make_config::discs_in(&dir),
            false => make.discs.iter().map(|d| absolute(d)).collect::<Result<_, _>>()?,
        };
    }
    game.installed = make.installed.as_deref().map(absolute).transpose()?;

    // The installer: given, else found on the first disc, with whether
    // it is a Windows program. A given one on the disc is read there too,
    // so a Windows setup gets the Windows settings as a found one does.
    let mut platform = "dos".to_string();
    let installer = match (&make.installer, game.discs.first()) {
        (Some(value), disc) => {
            let path = launch::dos_path(value)?;
            if let Some(disc) = disc {
                match make_config::disc_program_platform(disc, 'D', &path) {
                    Ok(Some(found)) => platform = found,
                    Ok(None) => {}
                    Err(e) => eprintln!("rust-dos make-config: {}: {}", disc.display(), e),
                }
            }
            Some(path)
        }
        (None, Some(disc)) => match make_config::disc_installer(disc, 'D') {
            Ok(Some((path, found))) => {
                platform = found;
                Some(path)
            }
            Ok(None) => None,
            Err(e) => {
                eprintln!("rust-dos make-config: {}: {}", disc.display(), e);
                None
            }
        },
        (None, None) => None,
    };
    // The folder the game runs in, given: an empty one is the program's
    // own, and takes the place of one the lines or a [launch] there give.
    let game_folder = match make.game_folder.as_deref().map(str::trim) {
        Some("") => Some(None),
        Some(value) => Some(Some(launch::dos_folder(value)?)),
        None => None,
    };

    game.comments.push(format!("Made by rust-dos make-config {}.", env!("CARGO_PKG_VERSION")));
    let mut over: Vec<Setting> = Vec::new();
    // How the almanac says the game starts, a [launch] it has for it.
    let mut stored: Option<Launch> = None;
    if ask {
        match ask_almanac(make, &game) {
            Ok(Some((info, recommendation))) => {
                // The only game a search found, whose name isn't the one
                // searched for: say which, as it may be another game.
                let searched = make.slug.is_none() && make.program.is_none();
                let other = make_config::name_key(&info.name) != make_config::name_key(&game.name);
                if searched && other {
                    eprintln!(
                        "rust-dos make-config: {} has {} for {}: --slug picks another",
                        almanac::SITE,
                        info.slug,
                        game.name
                    );
                }
                if make.name.is_none() && dosbox.is_none() {
                    game.name = info.name.clone();
                }
                game.year = make.year.or(info.year).or(game.year);
                game.publisher = info.publisher.clone();
                // Without a 640x480 beside Windows 95, the old default,
                // which the profile would pin
                // (`almanac::without_old_desktop`). Reports always send
                // the version; without one, the profile's base settings
                // give it.
                let version = make
                    .profile
                    .base_settings(&platform)
                    .into_iter()
                    .rev()
                    .find(|s| s.key == "windows_version")
                    .and_then(|s| rust_dos::config::WindowsVersion::parse(&s.value))
                    .unwrap_or_default();
                over = almanac::without_old_desktop(recommendation.usable(), version)
                    .into_iter()
                    .map(|s| Setting::new(&s.section, &s.key, &s.value))
                    .collect();
                game.comments.push(format!(
                    "Settings from https://{}/games/{}: {}.",
                    almanac::SITE,
                    info.slug,
                    recommendation.describe()
                ));
                let notes = recommendation.notes_text();
                if !notes.is_empty() {
                    game.comments.push(format!("Players' notes: {}", notes));
                }
                if let Some(launch) = &recommendation.launch {
                    stored = launch.structured();
                    let custom = launch.custom_notes();
                    if !custom.is_empty() {
                        game.comments.push(
                            "The almanac says the game starts in a way of its own:".to_string(),
                        );
                        game.comments.extend(custom);
                    }
                }
            }
            Ok(None) => eprintln!(
                "rust-dos make-config: {} doesn't have {}: the profile's own settings are used",
                almanac::SITE,
                game.name
            ),
            Err(e) => return Err(format!("{} (--offline asks the almanac nothing)", e)),
        }
    }
    // The almanac's installer, over the one found on the disc: a disc's
    // AUTORUN.INF often opens a menu program rather than the setup. The
    // settings start from its platform, which can be another than the
    // menu program's.
    let installer = match (&make.installer, stored.as_ref().and_then(|l| l.installer.clone())) {
        (None, Some(theirs)) => {
            if installer.as_ref() != Some(&theirs)
                && let Some(disc) = game.discs.first()
            {
                match make_config::disc_program_platform(disc, 'D', &theirs) {
                    Ok(Some(found)) => platform = found,
                    Ok(None) => {}
                    Err(e) => eprintln!("rust-dos make-config: {}: {}", disc.display(), e),
                }
            }
            Some(theirs)
        }
        _ => installer,
    };
    // The almanac answers a rust-dos before 1.11.0 with the old names.
    let windows = over.iter().any(|s| {
        rust_dos::config::renamed(&s.section, &s.key).eq_ignore_ascii_case("builtin_windows")
            && s.value.eq_ignore_ascii_case("true")
    });
    if windows {
        platform = "win32".to_string();
    }
    // The folder that is C:, which the installer writes into, and which
    // has to be there. A DOSBox game's drives are the ones its dosbox.conf
    // mounts.
    let c_folder = match &dosbox {
        Some(_) => None,
        None => make.profile.c_folder(&dir, game.installed.as_deref()),
    };
    // Where the configuration goes: for rust-dos, the game's profile if
    // it has one already.
    let rust_dos_path = match make.profile {
        Profile::RustDos => {
            let layout = rust_dos::hostdirs::portable();
            let config_dir = match (&make.config_dir, layout, &args.config) {
                (Some(dir), _, _) => absolute(dir)?,
                (None, Some(layout), _) => layout.data.clone(),
                (None, None, Some(config)) => {
                    absolute(config)?.parent().map(Path::to_path_buf).unwrap_or_default()
                }
                (None, None, None) => rust_dos::config::default_path()
                    .and_then(|p| p.parent().map(Path::to_path_buf))
                    .ok_or("there is no configuration folder: give one with --config-dir")?,
            };
            let installed = c_folder.as_deref().unwrap_or(dir.as_path());
            Some(make_config::rust_dos_path(&game.name, installed, &config_dir))
        }
        Profile::Exo | Profile::Package => None,
    };
    // A configuration of the game's that is there already (the
    // collection's, for exo-layout): its settings over the almanac's, its
    // [game] lines, its [launch], and its [autoexec] as a [launch] where
    // its commands are the collections' pattern. For a DOSBox game, the
    // dosbox.conf is read each time in its place, and what an earlier run
    // wrote is made again from it.
    let existing = match (&dosbox, make.profile) {
        (Some(_), _) => None,
        (None, Profile::Exo) => make_config::exo_conf_path(&dir),
        (None, Profile::Package) => Some(dir.join("rust-dos.conf")),
        (None, Profile::RustDos) => rust_dos_path.clone(),
    };
    let mut from_existing = None;
    // The lines of an earlier run that only run the installer, with the
    // lines before them (make_config::installer_only).
    let mut earlier = None;
    // Commands to split into setup lines and a [launch], with the file
    // they come from.
    let mut commands = None;
    if let Some(d) = &dosbox {
        over = make_config::layer(over, &d.settings);
        game.comments.extend(d.warnings.iter().map(|w| format!("Not from DOSBox's: {}", w)));
        commands = Some((dir.join("dosbox.conf"), d.autoexec.clone()));
    }
    if let Some(path) = existing.filter(|p| p.is_file()) {
        let bytes = std::fs::read(&path).map_err(|e| format!("{}: {}", path.display(), e))?;
        let text = rust_dos::dosstr::decode_cp437(&bytes);
        over = make_config::layer(over, &make_config::settings_of(&text));
        game.game_extra = make_config::game_settings_of(&text);
        let lines = rust_dos::config::autoexec_lines(&text);
        earlier = make_config::installer_only(&text);
        let base_dir = path.parent().unwrap_or(Path::new(""));
        let parsed = rust_dos::config::parse(&text, base_dir, None);
        // A [launch] with a mistake reads as none: its [autoexec] lines
        // alone would then replace it, and the game would no longer start.
        let has_launch = text.lines().any(|l| l.trim().eq_ignore_ascii_case("[launch]"));
        if has_launch && parsed.launch.is_none() && make.game_program.is_none() {
            return Err(format!(
                "{}: its [launch] can't be read ({}): fix it, or give --game-program",
                path.display(),
                parsed.errors.join("; ")
            ));
        }
        match (parsed.launch, &make.game_program) {
            // A [launch] there already, as make-config writes it: it, after
            // the [autoexec] lines as they are.
            (Some(launch), None) => from_existing = Some(Ok(Split { setup: lines, launch })),
            (Some(_), Some(_)) => game.setup = lines,
            (None, _) => commands = Some((path, lines)),
        }
    }
    // The installer that an earlier run's lines name, when they only run
    // it: kept, unless --installer or the almanac gives another.
    let mut earlier_installer = None;
    if let Some((source, lines)) = commands.filter(|(_, lines)| !lines.is_empty()) {
        // Lines that only run the installer, as make-config writes them
        // while the game's program isn't known: the lines before them
        // stay, and a [launch] from --game-program or the almanac takes
        // their place, or, with neither, the installer's lines again.
        // Read as commands, they would make a [launch] that starts the
        // installer as the game, which a later launch couldn't replace.
        if let Some((setup, installer)) = earlier {
            game.setup = setup;
            earlier_installer = Some(installer);
        } else {
            match (make_config::split_autoexec(&lines), &make.game_program) {
                (Ok(Some(split)), None) => from_existing = Some(Ok(split)),
                (Ok(None), None) => from_existing = Some(Err(lines)),
                (Err(e), None) => {
                    return Err(format!("{}: {} (--game-program says which)", source.display(), e));
                }
                // --game-program says what starts the game: the lines before
                // the commands that started it stay.
                (Ok(Some(split)), Some(_)) => game.setup = split.setup,
                (Err(mismatch), Some(_)) => game.setup = mismatch.setup,
                (Ok(None), Some(_)) => eprintln!(
                    "rust-dos make-config: {}'s commands start the game in a way of their own: \
                     --game-program's [launch] takes their place",
                    source.display()
                ),
            }
        }
    }
    let theirs = stored.as_ref().is_some_and(|l| l.installer.is_some());
    let installer = match (&make.installer, earlier_installer) {
        (None, Some(earlier)) if !theirs => Some(earlier),
        _ => installer,
    };
    game.settings = make_config::layer(make.profile.base_settings(&platform), &over);

    // Whether the game closes Rust-DOS when it ends, where nothing says:
    // for a DOSBox game, as its DOSBox commands do (the import leaves out
    // the EXIT they end with), else for the exo-layout profile.
    let exits = match &dosbox {
        Some(d) => d.exits,
        None => make.profile == Profile::Exo,
    };
    let (start, outcome) = match (from_existing, &make.game_program, installer) {
        (Some(Ok(split)), _, installer) => {
            game.setup = split.setup;
            let mut launch = split.launch;
            let dosbox_exits = dosbox.as_ref().is_some_and(|d| d.exits);
            launch.exit = make.exit.unwrap_or(launch.exit || dosbox_exits);
            if let Some(args) = &make.game_args {
                launch.args = Some(args.clone()).filter(|a| !a.is_empty());
            }
            if make.installer.is_some() {
                launch.installer = installer;
            }
            if let Some(folder) = game_folder {
                launch.folder = folder;
            }
            (Start::Launch(launch), Outcome::Launch)
        }
        (Some(Err(mut lines)), _, _) => {
            // A DOSBox game's commands get back the EXIT the import left
            // out, as a [launch] gets exit=true.
            if let Some(d) = &dosbox
                && make.exit.unwrap_or(d.exits)
            {
                lines.push("EXIT".to_string());
            }
            (Start::Autoexec(lines), Outcome::OwnStart)
        }
        (None, Some(program), installer) => {
            let launch = Launch {
                game: launch::dos_path(program)?,
                folder: game_folder.flatten(),
                installer,
                args: make.game_args.clone().filter(|a| !a.is_empty()),
                exit: make.exit.unwrap_or(exits),
            };
            (Start::Launch(launch), Outcome::Launch)
        }
        // The almanac's [launch], with the installer chosen above, where
        // the two read as one: a program without its extension can't take
        // an installer, as its install test would never find it. Then the
        // installer runs alone.
        (None, None, installer) if stored.is_some() => {
            let stored = stored.unwrap_or_default();
            let what = match (&stored.installer, &make.installer) {
                (Some(_), None) => "the game's program and its installer",
                _ => "the game's program",
            };
            let launch = Launch {
                game: stored.game,
                folder: game_folder.flatten(),
                installer,
                args: make.game_args.clone().filter(|a| !a.is_empty()),
                exit: make.exit.unwrap_or(exits),
            };
            match make_config::launch_problem(&launch) {
                None => {
                    game.comments
                        .push(format!("[launch]: {} from {}.", what, almanac::SITE));
                    (Start::Launch(launch), Outcome::Launch)
                }
                Some(problem) => {
                    eprintln!(
                        "rust-dos make-config: {}'s launch for the game isn't used: {}",
                        almanac::SITE,
                        problem
                    );
                    match launch.installer {
                        Some(i) => (Start::Installer(i.clone()), Outcome::InstallerOnly(i)),
                        None => (Start::Prompt, Outcome::Prompt),
                    }
                }
            }
        }
        (None, None, Some(installer)) => {
            (Start::Installer(installer.clone()), Outcome::InstallerOnly(installer))
        }
        (None, None, None) => (Start::Prompt, Outcome::Prompt),
    };
    game.start = start;

    let files = match (make.profile, &dosbox, rust_dos_path) {
        (Profile::Exo, Some(d), _) => make_config::exo_dosbox_files(&game, &dir, d),
        (Profile::Exo, None, _) => make_config::exo_files(&game, &dir)?,
        (Profile::RustDos, _, Some(path)) => {
            vec![make_config::rust_dos_file(&game, &dir, path)]
        }
        (Profile::RustDos, _, None) => unreachable!("the rust-dos profile has its path"),
        (Profile::Package, _, _) => vec![make_config::package_file(&game, &dir)],
    };

    if make.dry_run {
        if !make.all {
            for file in &files {
                println!("=== {}", file.path.display());
                println!("{}", file.text);
            }
        }
        return Ok(outcome);
    }
    for file in &files {
        if file.path.exists() && !make.force {
            return Err(format!("{} is there already: --force replaces it", file.path.display()));
        }
    }
    if let Some(folder) = &c_folder {
        std::fs::create_dir_all(folder).map_err(|e| format!("{}: {}", folder.display(), e))?;
    }
    for file in &files {
        if let Some(parent) = file.path.parent() {
            std::fs::create_dir_all(parent).map_err(|e| format!("{}: {}", parent.display(), e))?;
        }
        std::fs::write(&file.path, &file.text)
            .map_err(|e| format!("{}: {}", file.path.display(), e))?;
        if !make.all {
            println!("{}", file.path.display());
        }
    }
    Ok(outcome)
}

/// The almanac's game and its recommended settings: the one `--slug`
/// names, the one whose files `--program` matches, else the one the
/// game's name finds. None for a game the almanac doesn't have.
fn ask_almanac(
    make: &MakeConfigArgs,
    game: &Game,
) -> Result<Option<(almanac::GameInfo, almanac::Recommendation)>, String> {
    let (slug, version) = match (&make.slug, &make.program) {
        (Some(slug), _) => (slug.clone(), None),
        (None, Some(program)) => {
            let bytes =
                std::fs::read(program).map_err(|e| format!("{}: {}", program.display(), e))?;
            let files = vec![almanac::file_info(&program.to_string_lossy(), &bytes)];
            let candidates = almanac::matches(&files, "", false)?;
            let Some(found) = candidates.into_iter().find(|c| c.hash_match) else {
                return Ok(None);
            };
            (found.slug, found.version.map(|(id, _)| id))
        }
        (None, None) => {
            let found = almanac::search(&make_config::search_name(&game.name))?;
            if found.is_empty() {
                return Ok(None);
            }
            let picked = almanac::pick(&found, &game.name, game.year)?;
            (picked.slug.clone(), None)
        }
    };
    let info = almanac::game(&slug)?;
    let recommendation = almanac::recommendation(&slug, version)?;
    Ok(Some((info, recommendation)))
}
