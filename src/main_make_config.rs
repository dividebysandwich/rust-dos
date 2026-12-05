//! `rust-dos make-config`: a configuration for a game from its folder,
//! written where a profile wants it (make_config.rs). The game's name and
//! year come from the folder's name, its disc images from the folder, its
//! installer from the first disc, and its settings from
//! almanac.rust-dos.com, which finds it by `--slug`, by the checksums of
//! an installed `--program`, or by its name.

use crate::args::{Args, MakeConfigArgs};
use rust_dos::almanac;
use rust_dos::launch::{self, Launch};
use rust_dos::make_config::{self, Game, Profile, Setting, Start};
use std::path::{Path, PathBuf};

/// Write the configuration; the process's exit code.
pub(crate) fn make_config(args: &Args, make: MakeConfigArgs) -> i32 {
    match run(args, make) {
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

fn run(args: &Args, make: MakeConfigArgs) -> Result<(), String> {
    let dir = absolute(&make.dir)?;
    if !dir.is_dir() {
        return Err(format!("{} isn't a folder", dir.display()));
    }
    let folder = dir.file_name().unwrap_or_default().to_string_lossy().to_string();
    let (folder_name, folder_year) = make_config::name_and_year(&folder);
    let mut game = Game {
        name: make.name.clone().unwrap_or(folder_name),
        year: make.year.or(folder_year),
        ..Game::default()
    };
    game.discs = match make.discs.is_empty() {
        true => make_config::discs_in(&dir),
        false => make.discs.iter().map(|d| absolute(d)).collect::<Result<_, _>>()?,
    };
    game.installed = make.installed.as_deref().map(absolute).transpose()?;

    // The installer: given, else found on the first disc, with whether
    // it is a Windows program.
    let mut platform = "dos".to_string();
    let installer = match &make.installer {
        Some(value) => Some(launch::dos_path(value)?),
        None => match game.discs.first() {
            Some(disc) => match make_config::disc_installer(disc, 'D') {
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
            None => None,
        },
    };

    game.comments.push(format!("Made by rust-dos make-config {}.", env!("CARGO_PKG_VERSION")));
    let mut over: Vec<Setting> = Vec::new();
    if !make.offline {
        match ask_almanac(&make, &game) {
            Ok(Some((info, recommendation))) => {
                if make.name.is_none() {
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
    // A configuration of the game's that is there already (eXo's, for
    // the exo profile): its settings over the almanac's, and its
    // [autoexec] as a [launch], where its commands are the collections'
    // pattern.
    let existing = match make.profile {
        Profile::Exo => make_config::exo_conf_path(&dir).filter(|p| p.is_file()),
        Profile::Package => Some(dir.join("rust-dos.conf")).filter(|p| p.is_file()),
        Profile::RustDos => None,
    };
    let mut from_existing = None;
    if let Some(path) = &existing {
        let bytes = std::fs::read(path).map_err(|e| format!("{}: {}", path.display(), e))?;
        let text = rust_dos::dosstr::from_bytes(&bytes);
        over = make_config::layer(over, &make_config::settings_of(&text));
        let lines = rust_dos::config::autoexec_lines(&text);
        if !lines.is_empty() && make.game_program.is_none() {
            from_existing = Some(match make_config::split_autoexec(&lines) {
                Ok(Some(split)) => Ok(split),
                Ok(None) => Err(lines),
                Err(e) => return Err(format!("{}: {} (--game-program says which)", path.display(), e)),
            });
        }
    }
    game.settings = make_config::layer(make.profile.base_settings(&platform), &over);

    game.start = match (from_existing, &make.game_program, installer) {
        (Some(Ok(split)), _, _) => {
            game.setup = split.setup;
            let mut launch = split.launch;
            if let Some(exit) = make.exit {
                launch.exit = exit;
            }
            Start::Launch(launch)
        }
        (Some(Err(lines)), _, _) => {
            eprintln!(
                "rust-dos make-config: the configuration's [autoexec] starts the game in a way of its \
                 own, so it stays as it is"
            );
            Start::Autoexec(lines)
        }
        (None, Some(program), installer) => Start::Launch(Launch {
            game: launch::dos_path(program)?,
            installer,
            args: make.game_args.clone(),
            exit: make.exit.unwrap_or(make.profile == Profile::Exo),
        }),
        (None, None, Some(installer)) => {
            eprintln!(
                "rust-dos make-config: the game's program isn't known, so the configuration only runs \
                 {}: once the game is installed, give its program with --game-program",
                installer
            );
            Start::Installer(installer)
        }
        (None, None, None) => Start::Prompt,
    };

    let files = match make.profile {
        Profile::Exo => make_config::exo_files(&game, &dir)?,
        Profile::RustDos => {
            let config_dir = match (&make.config_dir, &args.config) {
                (Some(dir), _) => absolute(dir)?,
                (None, Some(config)) => absolute(config)?.parent().map(Path::to_path_buf).unwrap_or_default(),
                (None, None) => rust_dos::config::default_path()
                    .and_then(|p| p.parent().map(Path::to_path_buf))
                    .ok_or("there is no configuration folder: give one with --config-dir")?,
            };
            vec![make_config::rust_dos_file(&game, &dir, &config_dir)]
        }
        Profile::Package => vec![make_config::package_file(&game, &dir)],
    };
    // The folder that is C:, which the installer writes into, and which
    // has to be there.
    let c_folder = match make.profile {
        Profile::Exo => Some(game.installed.clone().unwrap_or_else(|| dir.join("Game"))),
        Profile::RustDos => Some(game.installed.clone().unwrap_or_else(|| dir.join("installed"))),
        Profile::Package => game.installed.clone(),
    };

    if make.dry_run {
        for file in &files {
            println!("=== {}", file.path.display());
            println!("{}", file.text);
        }
        return Ok(());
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
        println!("{}", file.path.display());
    }
    Ok(())
}

/// The almanac's game and its recommended settings: the one `--slug`
/// names, the one whose files `--program` matches, else the one the
/// game's name finds. None for a program the almanac doesn't know.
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
