//! `rust-dos make-config`: a configuration for a game from its folder,
//! written where a profile wants it (make_config.rs). The game's name and
//! year come from the folder's name, its disc images from the folder, its
//! installer from the first disc, and its settings from
//! almanac.rust-dos.com, which finds it by `--slug`, by the checksums of
//! an installed `--program`, or by its name. A configuration that is there
//! already, eXo's for Rust-DOS or a DOSBox one of eXo's DOS and Windows
//! 3.x collections, gives its settings and its commands, which become a
//! `[launch]` where they follow the usual pattern. `--all` does a whole
//! collection's games.

use crate::args::{Args, MakeConfigArgs};
use rust_dos::almanac;
use rust_dos::launch::{self, Launch};
use rust_dos::make_config::{self, Game, Profile, Setting, Start};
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

/// Every game of the collection folder `make.dir`, each as `one` makes
/// it, without the almanac, whose settings eXo's own replace: what became
/// of each, and the counts. An error when a game's files weren't written,
/// so the exit code tells.
fn run_all(args: &Args, make: &MakeConfigArgs) -> Result<(), String> {
    if make.profile != Profile::Exo {
        return Err("--all takes the exo profile".to_string());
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
        "{} games: {} start from [launch], {} with commands of their own, {} without their program, {} not written",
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
    // eXo's DOS and Windows 3.x games: a DOSBox configuration, imported.
    let dosbox = match make.profile == Profile::Exo && make_config::is_exo_dosbox(&dir) {
        true => Some(make_config::exo_dosbox(&dir)?),
        false => None,
    };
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
    // it is a Windows program.
    let mut platform = "dos".to_string();
    let installer = match (&make.installer, game.discs.first()) {
        (Some(value), _) => Some(launch::dos_path(value)?),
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

    game.comments.push(format!("Made by rust-dos make-config {}.", env!("CARGO_PKG_VERSION")));
    let mut over: Vec<Setting> = Vec::new();
    if ask {
        match ask_almanac(make, &game) {
            Ok(Some((info, recommendation))) => {
                if make.name.is_none() && dosbox.is_none() {
                    game.name = info.name.clone();
                }
                game.year = make.year.or(info.year).or(game.year);
                game.publisher = info.publisher.clone();
                over = recommendation
                    .usable()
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
            }
            Ok(None) => eprintln!(
                "rust-dos make-config: {} doesn't have {}: the profile's own settings are used",
                almanac::SITE,
                game.name
            ),
            Err(e) => return Err(format!("{} (--offline asks the almanac nothing)", e)),
        }
    }
    let windows = over.iter().any(|s| {
        s.key.eq_ignore_ascii_case("win32") && s.value.eq_ignore_ascii_case("true")
    });
    if windows {
        platform = "win32".to_string();
    }

    // A configuration of the game's that is there already: its settings
    // over the almanac's, and its commands as a [launch], where they are
    // the collections' pattern.
    let existing = match (&dosbox, make.profile) {
        (Some(_), _) => None,
        (None, Profile::Exo) => make_config::exo_conf_path(&dir).filter(|p| p.is_file()),
        (None, Profile::Package) => Some(dir.join("rust-dos.conf")).filter(|p| p.is_file()),
        (None, Profile::RustDos) => None,
    };
    // The commands, with the file they come from.
    let mut commands = None;
    // A [launch] the configuration there has already, made before by
    // make-config or by hand, with its [autoexec] as the setup.
    let mut kept = None;
    if let Some(d) = &dosbox {
        over = make_config::layer(over, &d.settings);
        game.comments.extend(d.warnings.iter().map(|w| format!("Not from DOSBox's: {}", w)));
        commands = Some((dir.join("dosbox.conf"), d.autoexec.clone()));
    }
    if let Some(path) = &existing {
        let bytes = std::fs::read(path).map_err(|e| format!("{}: {}", path.display(), e))?;
        let text = rust_dos::dosstr::from_bytes(&bytes);
        over = make_config::layer(over, &make_config::settings_of(&text));
        let lines = rust_dos::config::autoexec_lines(&text);
        let base = path.parent().unwrap_or(dir.as_path());
        match rust_dos::config::parse(&text, base, None).launch {
            Some(launch) => {
                let setup = lines.into_iter().filter(|l| !l.trim().is_empty()).collect();
                kept = Some(make_config::Split { setup, launch });
            }
            None => commands = Some((path.clone(), lines)),
        }
    }
    let from_commands = match (kept, commands) {
        _ if make.game_program.is_some() => None,
        (Some(split), _) => Some(Ok(split)),
        (None, Some((source, lines))) if !lines.is_empty() => {
            Some(match make_config::split_autoexec(&lines) {
                Ok(Some(split)) => Ok(split),
                Ok(None) => Err(lines),
                Err(e) => {
                    return Err(format!("{}: {} (--game-program says which)", source.display(), e));
                }
            })
        }
        (None, _) => None,
    };
    game.settings = make_config::layer(make.profile.base_settings(&platform), &over);

    let (start, outcome) = match (from_commands, &make.game_program, installer) {
        (Some(Ok(split)), _, _) => {
            game.setup = split.setup;
            let mut launch = split.launch;
            // DOSBox's import leaves out the EXIT its commands end with.
            let exits = dosbox.as_ref().is_some_and(|d| d.exits);
            launch.exit = make.exit.unwrap_or(launch.exit || exits);
            (Start::Launch(launch), Outcome::Launch)
        }
        (Some(Err(lines)), _, _) => (Start::Autoexec(lines), Outcome::OwnStart),
        (None, Some(program), installer) => {
            let launch = Launch {
                game: launch::dos_path(program)?,
                installer,
                args: make.game_args.clone(),
                exit: make.exit.unwrap_or(make.profile == Profile::Exo),
            };
            (Start::Launch(launch), Outcome::Launch)
        }
        (None, None, Some(installer)) => {
            (Start::Installer(installer.clone()), Outcome::InstallerOnly(installer))
        }
        (None, None, None) => (Start::Prompt, Outcome::Prompt),
    };
    game.start = start;

    let files = match (make.profile, &dosbox) {
        (Profile::Exo, Some(d)) => make_config::exo_dosbox_files(&game, &dir, d),
        (Profile::Exo, None) => make_config::exo_files(&game, &dir)?,
        (Profile::RustDos, _) => {
            let config_dir = match (&make.config_dir, &args.config) {
                (Some(dir), _) => absolute(dir)?,
                (None, Some(config)) => absolute(config)?.parent().map(Path::to_path_buf).unwrap_or_default(),
                (None, None) => rust_dos::config::default_path()
                    .and_then(|p| p.parent().map(Path::to_path_buf))
                    .ok_or("there is no configuration folder: give one with --config-dir")?,
            };
            vec![make_config::rust_dos_file(&game, &dir, &config_dir)]
        }
        (Profile::Package, _) => vec![make_config::package_file(&game, &dir)],
    };
    // The folder that is C:, which the installer writes into, and which
    // has to be there. eXo's DOS games' drives are the collection's own.
    let c_folder = match (make.profile, &dosbox) {
        (Profile::Exo, Some(_)) => None,
        (Profile::Exo, None) => Some(game.installed.clone().unwrap_or_else(|| dir.join("Game"))),
        (Profile::RustDos, _) => Some(game.installed.clone().unwrap_or_else(|| dir.join("installed"))),
        (Profile::Package, _) => game.installed.clone(),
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
        std::fs::write(&file.path, &file.text).map_err(|e| format!("{}: {}", file.path.display(), e))?;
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
            let bytes = std::fs::read(program).map_err(|e| format!("{}: {}", program.display(), e))?;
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
