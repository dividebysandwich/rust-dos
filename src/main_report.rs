//! `rust-dos report`: a report to the almanac (almanac.rs) from the
//! command line, as the settings window's "Report settings to Almanac"
//! sends one. The settings are the ones rust-dos would start with: the
//! configuration file's, the machine options before `report`, and the
//! profile `--game` names over them. The program's file says which game
//! and version the report is of: a file on the host, else one on a drive
//! the game starts with, a CD or disk image's included.

use crate::args::{Args, ReportArgs};
use crate::config_file::{find_game, load_config};
use crate::startup::apply_args;
use rust_dos::almanac::{self, About, OwnPad, Subject};
use rust_dos::config::{Config, Settings};
use rust_dos::disk::{DRIVE_C, MountOptions};
use rust_dos::games;
use rust_dos::mount::MountSpec;
use rust_dos::speedrange::SpeedRange;

/// Send the report; the process's exit code.
pub(crate) fn report(args: &Args, report: ReportArgs) -> i32 {
    match send(args, report) {
        Ok(()) => 0,
        Err(e) => {
            eprintln!("rust-dos report: {}", e);
            1
        }
    }
}

fn send(args: &Args, report: ReportArgs) -> Result<(), String> {
    let home = rust_dos::hostdirs::home_dir();
    let config = load_config(args)?;
    let mut settings = Settings::from_config(&config);
    apply_args(&mut settings, args)?;

    // A profile's settings over the configuration's, and what it says of
    // its game, as when it is launched.
    let profile = match &args.game {
        Some(query) => Some(find_game(config.source.as_deref(), query)?),
        None => None,
    };
    let mut about = About::default();
    let mut pad = None;
    let mut touch = None;
    let mut name = report.name.clone();
    let mut drives = config.drives.clone();
    let mut machine = machine_drives(args, &config, &[]);
    let mut launch = config.launch.as_ref().map(|l| l.game.clone());
    if let Some((entry, text, dir)) = &profile {
        let mut prepared = crate::startup::prepare_game(args, &entry.id, &settings, text, dir)?;
        // Its drives show what the game changed in its saves folder, as
        // when it is launched.
        games::set_saves_overlays(&mut prepared, &entry.id, &games::saves_dir(dir));
        machine = machine_drives(args, &config, &prepared.drives);
        settings = prepared.settings;
        drives = prepared.drives;
        // Without a look at the drives that `prepare_game` left out.
        let _off = rust_dos::hostfs::keep_off_shares(&[dir]);
        launch = rust_dos::config::parse(text, dir, home.as_deref())
            .launch
            .map(|l| l.game);
        about = About::of_profile(text);
        pad = OwnPad::of_profile(text, dir).filter(|_| !report.no_gamepad);
        touch = almanac::touch_to_report(text, dir).filter(|_| !report.no_touch);
        let own = almanac::own_touch(text);
        if own != own.reported() && !report.no_touch {
            eprintln!(
                "rust-dos report: [touch]'s touch_hold isn't sent: it goes with a direct_touch \
                 of on or hidden there"
            );
        }
        name = name.or_else(|| Some(entry.name.clone()));
    }
    about.year = report.year.or(about.year);
    // On one line, as the settings window's dialog takes them: a line
    // break would end the profile's `notes=` line and start another.
    if let Some(publisher) = &report.publisher {
        about.publisher = games::one_line(publisher);
    }
    if let Some(notes) = &report.notes {
        about.notes = games::one_line(notes);
    }
    let key = match &report.key {
        Some(key) if games::valid_uuid(key) => Some(key.to_ascii_lowercase()),
        Some(key) => return Err(format!("--key {} isn't a UUID", key)),
        None => None,
    };
    // Before anything is asked or written: what is turned down here leaves
    // the profile as it is.
    let speed_range = match report.speed_range {
        true => {
            let text = profile.as_ref().map(|(_, text, _)| text.as_str());
            Some(range_to_send(&settings, text)?)
        }
        false => None,
    };

    let (program, bytes) = read_program(report.program.as_deref(), launch.as_deref(), &machine)?;
    let file = almanac::file_info(&program, &bytes);
    let platform =
        (!almanac::is_installer(&file.name)).then(|| almanac::platform_of(&bytes).to_string());
    let files = vec![file];

    let candidates = almanac::matches(&files, name.as_deref().unwrap_or(""), name.is_some())
        .map_err(limit_hint)?;
    let subject = almanac::subject_for(&candidates, name.as_deref()).ok_or_else(|| {
        format!(
            "{} doesn't know {}: give the game's name with --name",
            almanac::SITE,
            files[0].name.to_ascii_uppercase()
        )
    })?;

    // A profile keeps the year, publisher and notes, and a key, as the
    // settings window has it keep them: the key given if it has none of
    // its own. The report goes with the key given, else the profile's,
    // else a new one, printed. A dry run changes nothing.
    if let Some((entry, text, dir)) = profile.as_ref().filter(|_| !report.dry_run) {
        let with_key = match &key {
            Some(key) if About::of_profile(text).key.is_none() => {
                games::set_game_value(text, "uuid", Some(key))
            }
            _ => text.clone(),
        };
        let kept = about.into_profile(&with_key);
        if kept != *text {
            let path = dir.join(format!("{}.conf", entry.id));
            match std::fs::write(&path, &kept) {
                Ok(()) => about = About::of_profile(&kept),
                Err(e) => eprintln!(
                    "rust-dos report: the profile can't keep the year, publisher, notes \
                     and key: {}: {}",
                    path.display(),
                    e
                ),
            }
        }
    }
    let mut new_key = false;
    if key.is_some() {
        about.key = key;
    } else if about.key.is_none() && !report.dry_run {
        about.key = games::new_uuid();
        new_key = about.key.is_some();
    }
    about.gamepad = match pad {
        Some(OwnPad {
            lines: Ok(lines),
            imported: false,
        }) => lines,
        Some(OwnPad {
            lines: Err(why), ..
        }) => {
            eprintln!("rust-dos report: the gamepad mapping isn't sent: {}", why);
            Vec::new()
        }
        Some(_) => {
            eprintln!(
                "rust-dos report: the profile came with its game: its gamepad mapping isn't sent"
            );
            Vec::new()
        }
        None => Vec::new(),
    };
    about.speed_range = speed_range;
    match touch {
        Some((_, true)) => eprintln!(
            "rust-dos report: the profile came with its game: its [touch] settings aren't sent"
        ),
        Some((touch, false)) => about.touch = touch,
        None => {}
    }
    let touch_lines: String = (about.touch.lines().iter())
        .map(|(key, value)| format!("\n{key}={value}"))
        .collect();
    // A CD drive's `-pregap unreadable` goes as `cd_pregap`.
    let settings = almanac::with_drives_pregap(&settings, drives.iter().map(|d| &d.opts));
    let settings = almanac::report_settings(&settings, home.as_deref());
    if report.dry_run {
        match &subject {
            Subject::Game { slug, version } => {
                let version =
                    version.map_or("a new version".to_string(), |v| format!("version {}", v));
                println!(
                    "Would report to {} ({}), {}",
                    slug,
                    version,
                    report.rating.label()
                );
            }
            Subject::New(name) => {
                println!("Would add the game {}, {}", name, report.rating.label())
            }
        }
        for (section, values) in &settings {
            println!("[{}]", section);
            for (key, value) in values {
                println!("{}={}", key, value);
            }
        }
        if !about.gamepad.is_empty() {
            println!("[gamepad]\n{}", about.gamepad.join("\n"));
        }
        if let Some(range) = about.speed_range {
            println!("Speed range: {range}");
        }
        if !about.touch.is_empty() {
            println!("[touch]{touch_lines}");
        }
        return Ok(());
    }
    // The almanac shows it to everybody, with the player's words: they see
    // here what goes.
    if !about.gamepad.is_empty() {
        println!(
            "The profile's gamepad mapping goes with the report (--no-gamepad leaves it out):\n\
             [gamepad]\n{}",
            about.gamepad.join("\n")
        );
    }
    if !about.touch.is_empty() {
        println!(
            "The profile's settings for a touchscreen go with the report (--no-touch leaves \
             them out):\n[touch]{touch_lines}"
        );
    }
    let reported = almanac::report(
        &subject,
        &files,
        platform.as_deref(),
        report.rating,
        &settings,
        &about,
        // No game ran, so no fix applied.
        &[],
    )
    .map_err(limit_hint)?;

    let done = if reported.replaced {
        "replaces the one sent with its key before"
    } else {
        "is in the almanac"
    };
    println!(
        "Report #{} ({}) {}: https://{}/games/{}",
        reported.id,
        report.rating.label(),
        done,
        almanac::SITE,
        reported.slug
    );
    if let Some(key) = about.key.as_deref().filter(|_| new_key) {
        println!(
            "Its key is {}: report again with --key {} to replace it",
            key, key
        );
    }
    Ok(())
}

/// The speeds that `--speed-range` sends: the range that `settings` have,
/// unless the almanac gave it to the game's profile, `text`.
fn range_to_send(settings: &Settings, text: Option<&str>) -> Result<SpeedRange, String> {
    let range = almanac::range_of(settings.cycles)
        .ok_or("--speed-range needs a range, as in cycles=auto 10000-60000")?;
    if text.and_then(almanac::taken_range) == Some(range) {
        return Err("--speed-range: this range is the almanac's own".to_string());
    }
    Ok(range)
}

/// The program the report is of, as a path its name is taken from, and
/// its contents: `given`, a file on the host, else a full DOS path on one
/// of `drives`; with none given, `launch`, the DOS path `[launch]` starts.
fn read_program(
    given: Option<&std::path::Path>,
    launch: Option<&str>,
    drives: &[MountSpec],
) -> Result<(String, Vec<u8>), String> {
    let Some(given) = given else {
        let path = launch.ok_or("name the game's program: no [launch] game names it")?;
        return Ok((path.to_string(), almanac::read_from_drives(drives, path)?));
    };
    let name = given.to_string_lossy().into_owned();
    let on_host = match std::fs::read(given) {
        Ok(bytes) => return Ok((name, bytes)),
        Err(e) => format!("{}: {}", given.display(), e),
    };
    // Not on the host: a full DOS path on one of the machine's drives, if
    // it is one. If it isn't there either, both say why.
    let Ok(dos) = rust_dos::launch::dos_path(&name) else {
        return Err(on_host);
    };
    match almanac::read_from_drives(drives, &dos) {
        Ok(bytes) => Ok((dos, bytes)),
        Err(e) => Err(format!("{} (on the host); {}", on_host, e)),
    }
}

/// The drives the machine has as the game starts, which a DOS path is
/// read from: drive C: as the start gives it (`-d`, else the
/// configuration's, else the current folder, as `startup::drive_c` picks
/// it), the configuration's other drives, and over them a profile's
/// `own` drives, which launching it mounts in their places.
fn machine_drives(args: &Args, config: &Config, own: &[MountSpec]) -> Vec<MountSpec> {
    let folder = |path: std::path::PathBuf| MountSpec {
        drive: DRIVE_C,
        path,
        opts: MountOptions::default(),
    };
    let c = match (&args.dir, config.drive(DRIVE_C)) {
        (Some(dir), _) => Some(folder(dir.into())),
        (None, Some(spec)) => Some(spec.clone()),
        (None, None) => (!config.empty_c).then(|| folder(".".into())),
    };
    let base = c.into_iter().chain(config.drives.iter().filter(|d| d.drive != DRIVE_C).cloned());
    base.filter(|d| own.iter().all(|o| o.drive != d.drive))
        .chain(own.iter().cloned())
        .collect()
}

/// The almanac's error `e`, with how to lift its limit on an address if
/// that is what turned the request down.
fn limit_hint(e: String) -> String {
    if e.contains("too many requests") {
        format!(
            "{} (an almanac staff token in {} lifts the limit)",
            e,
            almanac::TOKEN_VARIABLE
        )
    } else {
        e
    }
}
