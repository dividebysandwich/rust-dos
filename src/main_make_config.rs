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
use rust_dos::config_ui::{DiscAnswer, DiscGame, DiscJob, DiscRequest};
use rust_dos::launch::{self, Launch};
use rust_dos::make_config::{self, Game, Profile, Setting, Split, Start};
use std::path::{Path, PathBuf};

/// Write the configuration, or a collection's; the process's exit code.
pub(crate) fn make_config(args: &Args, make: MakeConfigArgs) -> i32 {
    let result = match make.all {
        true => run_all(args, &make),
        false => one_printed(args.config.as_deref(), &make, &make.dir, !make.offline).map(
            |outcome| {
                if let Some(note) = outcome.note() {
                    eprintln!("rust-dos make-config: {}", note);
                }
            },
        ),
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
pub(crate) enum Outcome {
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
    pub(crate) fn note(&self) -> Option<String> {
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

/// Something `one` found that the user should know, which the command
/// prints on stderr and the settings window shows in its own words.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Note {
    /// The first disc couldn't be read for its installer.
    Unreadable { disc: PathBuf, error: String },
    /// The almanac's only game for the name searched, whose name is
    /// another: it may be another game.
    OtherName { slug: String, searched: String },
    /// The almanac doesn't have the game.
    NotInAlmanac { name: String },
    /// A configuration's commands start the game a way of their own, and
    /// --game-program's [launch] takes their place.
    OwnCommands { source: PathBuf },
    LaunchProblem(String),
}

impl Note {
    /// The line the command prints.
    pub(crate) fn text(&self) -> String {
        match self {
            Note::Unreadable { disc, error } => format!("{}: {}", disc.display(), error),
            Note::OtherName { slug, searched } => {
                format!("{} has {} for {}: --slug picks another", almanac::SITE, slug, searched)
            }
            Note::NotInAlmanac { name } => format!(
                "{} doesn't have {}: the profile's own settings are used",
                almanac::SITE,
                name
            ),
            Note::LaunchProblem(problem) => format!(
                "{}'s launch for the game isn't used: {}",
                almanac::SITE,
                problem
            ),
            Note::OwnCommands { source } => format!(
                "{}'s commands start the game in a way of their own: \
                 --game-program's [launch] takes their place",
                source.display()
            ),
        }
    }
}

/// What `one` made of a game's folder, nothing written yet.
pub(crate) struct Made {
    /// The game's name, as the almanac or the folder gives it.
    pub(crate) name: String,
    /// Its disc images, for D:.
    pub(crate) discs: Vec<PathBuf>,
    /// The programs on the first disc that may be its installer, as DOS
    /// paths (`make_config::disc_installers`), and the one taken.
    pub(crate) installers: Vec<String>,
    pub(crate) installer: Option<String>,
    /// The almanac's game whose settings the files have, by its slug.
    pub(crate) slug: Option<String>,
    pub(crate) files: Vec<make_config::File>,
    /// The folder that is C:, which has to be there.
    pub(crate) c_folder: Option<PathBuf>,
    pub(crate) outcome: Outcome,
}

/// Why `one` made nothing.
#[derive(Debug)]
pub(crate) enum MakeError {
    /// The almanac has several games for the name: the message, and the
    /// games to pick one from (`--slug`).
    Several(String, Vec<almanac::GameSummary>),
    Lookup(String),
    Failed(String),
}

impl From<String> for MakeError {
    fn from(e: String) -> Self {
        MakeError::Failed(e)
    }
}

impl From<&str> for MakeError {
    fn from(e: &str) -> Self {
        MakeError::Failed(e.to_string())
    }
}

impl std::fmt::Display for MakeError {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        match self {
            MakeError::Several(message, _) | MakeError::Lookup(message) => {
                write!(f, "{} (--offline asks the almanac nothing)", message)
            }
            MakeError::Failed(message) => f.write_str(message),
        }
    }
}

/// `one`, with its notes on stderr, and its files printed (`--dry-run`)
/// or written, as the command does them.
fn one_printed(
    config: Option<&Path>,
    make: &MakeConfigArgs,
    dir: &Path,
    ask: bool,
) -> Result<Outcome, String> {
    let mut notes = Vec::new();
    let result = one(config, make, dir, ask, &mut notes);
    for note in notes {
        eprintln!("rust-dos make-config: {}", note.text());
    }
    let made = result.map_err(|e| e.to_string())?;
    if make.dry_run {
        if !make.all {
            for file in &made.files {
                println!("=== {}", file.path.display());
                println!("{}", file.text);
            }
        }
        return Ok(made.outcome);
    }
    make_config::write(&made.files, made.c_folder.as_deref(), make.force, |path| {
        if !make.all {
            println!("{}", path.display());
        }
    })?;
    Ok(made.outcome)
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
        match one_printed(args.config.as_deref(), make, dir, false) {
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
/// `ask`, without writing it. `config` is the configuration file given
/// on the command line, whose folder the rust-dos profile goes in when
/// `make.config_dir` doesn't say.
pub(crate) fn one(
    config: Option<&Path>,
    make: &MakeConfigArgs,
    dir: &Path,
    ask: bool,
    notes: &mut Vec<Note>,
) -> Result<Made, MakeError> {
    let dir = absolute(dir)?;
    if !dir.is_dir() {
        return Err(format!("{} isn't a folder", dir.display()).into());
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
        )
        .into());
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
            false => make.discs.iter().map(|d| absolute(d)).collect::<Result<_, String>>()?,
        };
    }
    game.installed = make.installed.as_deref().map(absolute).transpose()?;

    // Keep the disc's candidates for the chooser. Choose among them
    // after reading the almanac and any earlier profile.
    let found = match game.discs.first() {
        Some(disc) => match make_config::disc_installers(disc, 'D') {
            Ok(found) => found,
            Err(error) => {
                notes.push(Note::Unreadable { disc: disc.clone(), error });
                Vec::new()
            }
        },
        None => Vec::new(),
    };
    let explicit = make.installer.as_deref().map(launch::dos_path).transpose()?;
    let mut slug = None;
    // The folder the game runs in, given: an empty one is the program's
    // own, and takes the place of one the lines or a [launch] there give.
    let game_folder = match make.game_folder.as_deref().map(str::trim) {
        Some("") => Some(None),
        Some(value) => Some(Some(launch::dos_folder(value)?)),
        None => None,
    };

    game.comments.push(format!("Made by rust-dos make-config {}.", env!("CARGO_PKG_VERSION")));
    let mut over: Vec<Setting> = Vec::new();
    // They are from the almanac, which has reports of the game.
    let mut from_almanac = false;
    // The almanac's speed range, unless the game has a speed of its own.
    let mut range = None;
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
                    notes.push(Note::OtherName {
                        slug: info.slug.clone(),
                        searched: game.name.clone(),
                    });
                }
                slug = Some(info.slug.clone());
                if make.name.is_none() && dosbox.is_none() {
                    game.name = info.name.clone();
                }
                game.year = make.year.or(info.year).or(game.year);
                game.publisher = info.publisher.clone();
                let usable = recommendation.usable().into_iter();
                over = usable
                    .map(|s| Setting::new(&s.section, &s.key, &s.value))
                    .collect();
                from_almanac = recommendation.reported();
                range = recommendation.range();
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
            Ok(None) => notes.push(Note::NotInAlmanac { name: game.name.clone() }),
            Err(MakeError::Failed(e)) => return Err(MakeError::Lookup(e)),
            Err(e) => return Err(e),
        }
    }
    // The almanac answers a rust-dos before 1.11.0 with the old names.
    let windows = over.iter().any(|s| {
        rust_dos::config::renamed(&s.section, &s.key).eq_ignore_ascii_case("builtin_windows")
            && s.value.eq_ignore_ascii_case("true")
    });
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
            let config_dir = match (&make.config_dir, layout, config) {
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
    // Its lines that leave the machine at the default (`default_machine`).
    let mut unnamed = Vec::new();
    // What the [launch] that --game-program replaces has of the installer
    // and the patches.
    let mut replaced = None;
    // A [launch] that has an installer and no game yet: its lines stay, for
    // the game that the almanac or --game-program names.
    let mut waiting: Option<Launch> = None;
    let mut earlier_installer = None;
    // Commands to split into setup lines and a [launch], with the file
    // they come from.
    let mut commands = None;
    if let Some(d) = &dosbox {
        range = range.filter(|_| !almanac::names_speed(&d.settings));
        over = make_config::layer(over, &d.settings);
        game.comments.extend(d.warnings.iter().map(|w| format!("Not from DOSBox's: {}", w)));
        commands = Some((dir.join("dosbox.conf"), d.autoexec.clone()));
    }
    if let Some(path) = existing.filter(|p| p.is_file()) {
        let bytes = std::fs::read(&path).map_err(|e| format!("{}: {}", path.display(), e))?;
        let text = rust_dos::dosstr::decode_cp437(&bytes);
        // A byte order mark would hide a header on the first line.
        let text = text.trim_start_matches('\u{FEFF}').to_string();
        let own = make_config::settings_of(&text).into_iter();
        let (defaults, own): (Vec<_>, Vec<_>) = own.partition(almanac::is_default_machine);
        unnamed = defaults;
        range = range.filter(|_| !almanac::names_speed(&own));
        over = make_config::layer(over, &own);
        game.game_extra = make_config::game_settings_of(&text);
        let lines = rust_dos::config::autoexec_lines(&text);
        let base_dir = path.parent().unwrap_or(Path::new(""));
        let parsed = rust_dos::config::parse(&text, base_dir, None);
        // A [launch] with a mistake reads as none: its [autoexec] lines
        // alone would then replace it, and the game would no longer start.
        let has_launch = text.lines().any(|l| l.trim().eq_ignore_ascii_case("[launch]"));
        let reads = parsed.launch.is_some() || parsed.installs.is_some();
        if has_launch && !reads && make.game_program.is_none() {
            return Err(format!(
                "{}: its [launch] can't be read ({}): fix it, or give --game-program",
                path.display(),
                parsed.errors.join("; ")
            )
            .into());
        }
        // --game-program keeps the patches, also those of a [launch] with a
        // mistake, such as one that lacks its game=.
        if has_launch && make.game_program.is_some() {
            let had = make_config::launch_setup(&text).map_err(|e| {
                format!("{}: its [launch] can't be read ({}): fix that line", path.display(), e)
            })?;
            replaced = Some(had);
        }
        waiting = parsed.installs;
        match (parsed.launch, &make.game_program) {
            // A [launch] there already, as make-config writes it: it, after
            // the [autoexec] lines as they are.
            (Some(launch), None) => from_existing = Some(Ok(Split { setup: lines, launch })),
            (Some(_), Some(_)) => game.setup = lines,
            (None, _) => {
                // Do not turn the old installer into the game's program.
                // Keep any commands that set the machine up before it.
                if let Some((setup, installer)) = make_config::installer_only(&text) {
                    game.setup = setup;
                    earlier_installer = Some(installer);
                } else {
                    commands = Some((path, lines));
                }
            }
        }
    }
    if let Some((source, lines)) = commands.filter(|(_, lines)| !lines.is_empty()) {
        match (make_config::split_autoexec(&lines), &make.game_program) {
            (Ok(Some(split)), None) => from_existing = Some(Ok(split)),
            (Ok(None), None) => from_existing = Some(Err(lines)),
            (Err(e), None) => {
                return Err(format!("{}: {} (--game-program says which)", source.display(), e).into());
            }
            // --game-program says what starts the game: the lines before
            // the commands that started it stay.
            (Ok(Some(split)), Some(_)) => game.setup = split.setup,
            (Err(mismatch), Some(_)) => game.setup = mismatch.setup,
            (Ok(None), Some(_)) => notes.push(Note::OwnCommands { source }),
        }
    }
    let recommended = stored.as_ref().and_then(|launch| launch.installer.as_deref());
    // The player wrote the installer of a [launch] that waits for its game:
    // the almanac's doesn't take its place, as in one that has a game.
    let explicit = explicit.or_else(|| waiting.as_ref()?.installer.clone());
    let (installer, installers) =
        select_installer(explicit, recommended, earlier_installer, &found);
    // A disc menu and its setup can be for different systems. Use the
    // platform of the chosen installer, even for an earlier profile.
    let mut platform = "dos".to_string();
    if windows {
        platform = "win32".to_string();
    } else if let Some(path) = &installer {
        if let Some((_, kind)) = found.iter().find(|(p, _)| p == path) {
            platform.clone_from(kind);
        } else if let Some(disc) = game.discs.first()
            && !notes.iter().any(|n| matches!(n, Note::Unreadable { .. }))
        {
            match make_config::disc_program_platform(disc, 'D', path) {
                Ok(Some(kind)) => platform = kind,
                Ok(None) => {}
                Err(error) => notes.push(Note::Unreadable { disc: disc.clone(), error }),
            }
        }
    }
    let base = make_config::layer(unnamed, &make.profile.base_settings(&platform));
    game.settings = make_config::layer(base, &over);
    if from_almanac {
        almanac::default_machine(&mut game.settings);
    }
    // The player's own profile says whose the range is, as after the
    // question (`almanac::taken_range`). The others are for other players.
    if let Some(range) = range.filter(|_| make.profile == Profile::RustDos) {
        game.settings = make_config::layer(game.settings, &[almanac::range_note(range)]);
    }

    // Whether the game closes Rust-DOS when it ends, where nothing says:
    // for a DOSBox game, as its DOSBox commands do (the import leaves out
    // the EXIT they end with), else for the exo-layout profile.
    let exits = match &dosbox {
        Some(d) => d.exits,
        None => make.profile == Profile::Exo,
    };
    // The [launch] of the game's program, with the options over the folder,
    // the arguments and the exit that a section without a game has for it.
    let kept = waiting.clone().unwrap_or_default();
    let launch_of = |program: String, installer: Option<String>| Launch {
        game: program,
        folder: game_folder.clone().unwrap_or_else(|| kept.folder.clone()),
        installer,
        args: match &make.game_args {
            Some(args) => Some(args.clone()).filter(|a| !a.is_empty()),
            None => kept.args.clone(),
        },
        exit: make.exit.unwrap_or(exits || kept.exit),
        ..Launch::default()
    };
    // Running the installer alone, as a [launch] without a game does or as
    // the lines make-config writes do.
    let install_only = |installer: String| {
        let start = match &waiting {
            Some(had) => {
                let mut launch = launch_of(String::new(), Some(installer.clone()));
                launch.exit = make.exit.unwrap_or(had.exit);
                launch.keep_setup(had);
                Start::Launch(launch)
            }
            None => Start::Installer(installer.clone()),
        };
        (start, Outcome::InstallerOnly(installer))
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
            if make.installer.is_some() && launch.installer != installer {
                // The arguments were the other installer's.
                launch.installer = installer;
                launch.installer_args = None;
            }
            if let Some(folder) = &game_folder {
                launch.folder.clone_from(folder);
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
            let mut launch = launch_of(launch::dos_path(program)?, installer);
            if let Some(had) = &replaced {
                launch.keep_setup(had);
            }
            // A program without its extension can't take an installer or
            // patches, and rust-dos doesn't start with such a [launch].
            if let Some(problem) = make_config::launch_problem(&launch) {
                return Err(problem.into());
            }
            (Start::Launch(launch), Outcome::Launch)
        }
        // The almanac's [launch], with the installer chosen above, where
        // the two read as one: a program without its extension can't take
        // an installer, as its install test would never find it. Then the
        // installer runs alone.
        (None, None, installer) if stored.is_some() => {
            let stored = stored.unwrap_or_default();
            let own_installer = make.installer.is_some() || waiting.is_some();
            let what = match &stored.installer {
                Some(_) if !own_installer => "the game's program and its installer",
                _ => "the game's program",
            };
            let mut launch = launch_of(stored.game, installer);
            if let Some(had) = &waiting {
                launch.keep_setup(had);
            }
            match make_config::launch_problem(&launch) {
                None => {
                    game.comments
                        .push(format!("[launch]: {} from {}.", what, almanac::SITE));
                    (Start::Launch(launch), Outcome::Launch)
                }
                Some(problem) => {
                    notes.push(Note::LaunchProblem(problem));
                    match launch.installer {
                        Some(i) => install_only(i),
                        None => (Start::Prompt, Outcome::Prompt),
                    }
                }
            }
        }
        (None, None, Some(installer)) => install_only(installer),
        (None, None, None) => (Start::Prompt, Outcome::Prompt),
    };
    let installer_taken = match &start {
        Start::Launch(launch) => launch.installer.clone(),
        Start::Installer(path) => Some(path.clone()),
        Start::Autoexec(_) | Start::Prompt => None,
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

    Ok(Made {
        name: game.name,
        discs: game.discs,
        installers,
        installer: installer_taken,
        slug,
        files,
        c_folder,
        outcome,
    })
}

/// Keep the almanac's installer in the chooser even if it is in a
/// subfolder the disc scan missed. The player can then switch back to
/// it after selecting another program.
fn select_installer(
    explicit: Option<String>,
    recommended: Option<&str>,
    earlier: Option<String>,
    found: &[(String, String)],
) -> (Option<String>, Vec<String>) {
    let mut choices: Vec<String> = found.iter().map(|(path, _)| path.clone()).collect();
    if let Some(path) = recommended
        && !choices.iter().any(|p| p.eq_ignore_ascii_case(path))
    {
        choices.push(path.to_string());
    }
    let selected = explicit
        .or_else(|| recommended.map(str::to_string))
        .or(earlier)
        .or_else(|| choices.first().cloned());
    (selected, choices)
}

/// The almanac's game and its recommended settings: the one `--slug`
/// names, the one whose files `--program` matches, else the one the
/// game's name finds. None for a game the almanac doesn't have.
fn ask_almanac(
    make: &MakeConfigArgs,
    game: &Game,
) -> Result<Option<(almanac::GameInfo, almanac::Recommendation)>, MakeError> {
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
            let picked = almanac::pick(&found, &game.name, game.year)
                .map_err(|e| MakeError::Several(e, found.clone()))?;
            (picked.slug.clone(), None)
        }
    };
    let info = almanac::game(&slug)?;
    let recommendation = almanac::recommendation(&slug, version)?;
    Ok(Some((info, recommendation)))
}

/// The settings window's *Install a game from its CD images*
/// (`Host::disc_game`): `one` for the rust-dos profile, in the games
/// folder of `library`, with what the window asks in place of the
/// command's options, as the work to run on a thread of its own.
pub(crate) fn disc_job(library: PathBuf, request: DiscRequest) -> DiscJob {
    Box::new(move || {
        // An existing profile belongs to the Games list. Find it by
        // its C: before asking the almanac or reading the disc.
        if let Some(installed) = Profile::RustDos.c_folder(&request.dir, None)
            && let Some(path) = make_config::existing_profile(&installed, &library)
            && let Some(id) = path.file_stem().and_then(|s| s.to_str())
        {
            return DiscAnswer::Existing(id.to_string());
        }
        let discs = make_config::discs_in(&request.dir);
        if discs.is_empty() {
            return DiscAnswer::Failed(format!("{} has no disc images", request.dir.display()));
        }
        let make = MakeConfigArgs {
            profile: Profile::RustDos,
            dir: request.dir.clone(),
            name: None,
            year: None,
            slug: request.slug.clone(),
            program: None,
            offline: request.offline,
            discs,
            installed: None,
            game_program: None,
            game_folder: None,
            installer: request.installer.clone(),
            game_args: None,
            exit: None,
            config_dir: Some(library),
            force: false,
            all: false,
            dry_run: true,
        };
        let mut notes = Vec::new();
        match one(None, &make, &request.dir, !request.offline, &mut notes) {
            Ok(made) if made.outcome == Outcome::Prompt => DiscAnswer::Failed(
                notes
                    .iter()
                    .find(|n| matches!(n, Note::Unreadable { .. }))
                    .map(Note::text)
                    .unwrap_or_else(|| "No installer found on the first disc".into()),
            ),
            Ok(made) => DiscAnswer::Made(disc_game(made, &notes)),
            Err(MakeError::Lookup(e)) => DiscAnswer::LookupFailed(e),
            Err(MakeError::Several(_, games)) => DiscAnswer::Several(games),
            Err(MakeError::Failed(e)) => DiscAnswer::Failed(e),
        }
    })
}

/// What the window shows of `made`, its notes in the window's words.
fn disc_game(made: Made, found: &[Note]) -> DiscGame {
    let mut notes: Vec<String> = found
        .iter()
        .map(|note| match note {
            Note::Unreadable { disc, error } => {
                format!("{} can't be read for its installer: {}", disc.display(), error)
            }
            Note::OtherName { searched, .. } => format!(
                "The almanac has no game named {}, but has {}, whose settings the profile \
                 gets: if it is another game, Cancel",
                searched, made.name
            ),
            Note::NotInAlmanac { name } => format!(
                "The almanac doesn't have {}: the profile gets Rust-DOS's own settings",
                name
            ),
            Note::OwnCommands { .. } | Note::LaunchProblem(_) => note.text(),
        })
        .collect();
    match &made.outcome {
        Outcome::InstallerOnly(installer) => notes.push(format!(
            "The game's program isn't known yet: the profile runs {}, and once that has \
             ended, Rust-DOS asks which program starts the game",
            installer
        )),
        Outcome::Prompt => unreachable!("a game profile needs a start"),
        Outcome::OwnStart => notes.extend(made.outcome.note()),
        Outcome::Launch => {}
    }
    DiscGame {
        name: made.name,
        discs: made.discs,
        installers: if made.outcome == Outcome::OwnStart {
            Vec::new()
        } else {
            made.installers
        },
        installer: made.installer,
        slug: made.slug,
        files: made.files,
        c_folder: made.c_folder,
        notes,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_almanac_setup_overrides_the_old_menu_but_not_the_players_choice() {
        let menu = r"D:\AUTO.EXE";
        let setup = r"D:\WIN\SETUP.EXE";
        let found = vec![(menu.to_string(), "dos".to_string())];
        let (chosen, choices) = select_installer(None, Some(setup), Some(menu.into()), &found);
        assert_eq!(chosen.as_deref(), Some(setup));
        assert_eq!(choices, [menu, setup]);
        let (chosen, choices) = select_installer(Some(menu.into()), Some(setup), None, &found);
        assert_eq!(chosen.as_deref(), Some(menu));
        assert_eq!(choices, [menu, setup]);
    }

    /// A [launch] whose game isn't installed yet keeps the lines that its
    /// player wrote for the game, with the options over them, while it
    /// waits and once --game-program names the game.
    #[test]
    fn a_launch_that_waits_for_its_game_keeps_its_lines() {
        let dir = crate::test_dir::path("launch-without-game");
        std::fs::create_dir_all(&dir).unwrap();
        let conf = "[launch]\ngame=\ninstaller=D:\\SETUP.EXE\ninstaller_args=/S\n\
                    folder=C:\\DATA\nargs=-w\nexit=true\npatch=D:\\P.EXE\n";
        std::fs::write(dir.join("rust-dos.conf"), conf).unwrap();
        let made = |program: Option<&str>, args: Option<&str>, exit: Option<bool>| {
            let make = MakeConfigArgs {
                profile: Profile::Package,
                dir: dir.clone(),
                name: None,
                year: None,
                slug: None,
                program: None,
                offline: true,
                discs: Vec::new(),
                installed: None,
                game_program: program.map(str::to_string),
                game_folder: None,
                installer: None,
                game_args: args.map(str::to_string),
                exit,
                config_dir: None,
                force: false,
                all: false,
                dry_run: true,
            };
            let made = one(None, &make, &dir, false, &mut Vec::new()).unwrap();
            rust_dos::config::parse(&made.files[0].text, &dir, None)
        };
        let had = rust_dos::config::parse(conf, &dir, None).installs.unwrap();
        assert_eq!(made(None, None, None).installs, Some(had.clone()));
        let changed = Launch {
            args: Some("-x".into()),
            exit: false,
            ..had.clone()
        };
        assert_eq!(made(None, Some("-x"), Some(false)).installs, Some(changed));
        let game = r"C:\G\G.EXE";
        let named = Launch {
            game: game.into(),
            ..had
        };
        assert_eq!(made(Some(game), None, None).launch, Some(named));
    }

    #[test]
    fn disc_job_finds_the_existing_profile_by_drive_before_lookup() {
        let dir = crate::test_dir::path("existing-disc-game");
        let library = dir.join("config");
        let games = library.join("games");
        std::fs::create_dir_all(&games).unwrap();
        let profile = games.join("different-name.conf");
        let text = format!("[drives]\nC=\"{}\"\n", dir.join("installed").display());
        std::fs::write(&profile, &text).unwrap();
        let request = DiscRequest {
            dir,
            ..Default::default()
        };
        assert_eq!(disc_job(library, request)(), DiscAnswer::Existing("different-name".into()));
        assert_eq!(std::fs::read_to_string(profile).unwrap(), text);
    }

    #[test]
    fn disc_job_rejects_empty_folders_and_unreadable_images_without_a_start() {
        let dir = crate::test_dir::path("empty-disc-folder");
        std::fs::create_dir_all(&dir).unwrap();
        let request = DiscRequest {
            dir: dir.clone(),
            offline: true,
            ..Default::default()
        };
        let preview = || disc_job(dir.join("config"), request.clone())();
        assert!(matches!(preview(), DiscAnswer::Failed(e) if e.contains("no disc images")));
        std::fs::write(dir.join("broken.iso"), b"").unwrap();
        assert!(matches!(preview(), DiscAnswer::Failed(e) if e.contains("broken.iso")));
    }
}
