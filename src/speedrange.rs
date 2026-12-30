//! `cycles=auto 10000-60000`: `auto` between two speeds that somebody
//! played the game at. At the higher one, the ideal, it runs as it should
//! and more brings nothing; below the lower one, the minimum, it isn't
//! worth playing. With both known there is nothing to find out from the
//! frames a game draws, as plain `auto` does: it runs at the ideal, or at
//! the most the host holds under it (`AutoSpeed::in_range`).
//!
//! What the host held is remembered for each game on this computer
//! (`HeldSpeeds`), and the next start goes on from it. That is only a
//! start: one that is wrong by now is left like any other speed.

use crate::bus::Bus;
use crate::config::Settings;
use crate::hardware::Hardware;
use crate::hostfs;
use crate::timer::{CpuSpeed, MAX_CYCLES, MIN_CYCLES, Pacer};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

/// The two speeds, in instructions per emulated millisecond.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SpeedRange {
    minimum: u32,
    ideal: u32,
}

impl SpeedRange {
    /// None where one isn't a speed `cycles` takes, or the ideal is less
    /// than the minimum.
    pub fn new(minimum: u32, ideal: u32) -> Option<Self> {
        let speeds = MIN_CYCLES..=MAX_CYCLES;
        (speeds.contains(&minimum) && speeds.contains(&ideal) && minimum <= ideal)
            .then_some(Self { minimum, ideal })
    }

    /// Parse `10000-60000`.
    pub fn parse(text: &str) -> Option<Self> {
        let (minimum, ideal) = text.split_once('-')?;
        Self::new(minimum.trim().parse().ok()?, ideal.trim().parse().ok()?)
    }

    pub fn minimum(self) -> u32 {
        self.minimum
    }

    pub fn ideal(self) -> u32 {
        self.ideal
    }

    pub fn clamp(self, speed: u32) -> u32 {
        speed.clamp(self.minimum, self.ideal)
    }
}

impl std::fmt::Display for SpeedRange {
    /// As `parse` reads it.
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        write!(f, "{}-{}", self.minimum, self.ideal)
    }
}

/// The windows of play (half a second each) before a speed is worth
/// remembering: a start that was over sooner says nothing.
const ENOUGH: u32 = 60;
/// The windows after which the older play counts half: an hour's.
const MANY: u32 = 7200;

/// How long a game ran at each speed that the host kept up with, and at
/// the range's minimum, which it runs at also where the host doesn't.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Played {
    windows: BTreeMap<u32, u32>,
}

impl Played {
    /// The game ran at `speed` for `windows`.
    pub fn add(&mut self, speed: u32, windows: u32) {
        *self.windows.entry(speed).or_default() += windows;
        if self.windows.values().sum::<u32>() > MANY {
            self.windows.retain(|_, n| {
                *n /= 2;
                *n > 0
            });
        }
    }

    /// The speed to start from the next time: a quarter of the play ran at
    /// this speed or a lower one. The highest speed would be a menu's or a
    /// quiet scene's, and the lowest a moment's in which the host had
    /// something else to do.
    pub fn held(&self) -> Option<u32> {
        let all: u32 = self.windows.values().sum();
        if all < ENOUGH {
            return None;
        }
        let mut seen = 0;
        let at = self.windows.iter().find(|&(_, n)| {
            seen += n;
            seen * 4 >= all
        });
        at.map(|(&speed, _)| speed)
    }
}

/// The file in Rust-DOS's own folder with the speeds held.
const FILE: &str = "held-speeds";
/// The most games it keeps.
const MOST: usize = 1000;

/// What Rust-DOS runs in. A frontend draws the core's pictures itself,
/// which leaves the machine another share of the host.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Front {
    Program,
    Libretro,
}

impl Front {
    fn name(self) -> &'static str {
        match self {
            Front::Program => "program",
            Front::Libretro => "libretro",
        }
    }
}

/// What a remembered speed depends on. With another of these the entry
/// doesn't count, and the next one takes its place. The power supply and
/// the heat aren't here: they change while a game plays, too.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Setup {
    /// This Rust-DOS's version, and what it runs in.
    pub version: String,
    pub front: Front,
    pub renderer: String,
    /// The display adapter and the 3D card.
    pub card: String,
    /// The emulated processor.
    pub cpu: String,
    pub core: String,
    pub range: SpeedRange,
}

impl Setup {
    /// The setup of the machine that has `hardware` and otherwise runs with
    /// `settings`, in the `range`. A card or a processor picked while a game
    /// plays is in the settings at once, and in the machine only after it.
    pub fn of(front: Front, settings: &Settings, hardware: &Hardware, range: SpeedRange) -> Self {
        let settings = hardware.settings(settings);
        let entries = crate::config::setting_entries(&settings, None);
        let value = |key: &str| {
            let of = entries.iter().find(|e| e.0 == "emulator" && e.1 == key);
            of.and_then(|e| e.2.clone()).unwrap_or_default()
        };
        let cards = ["machine", "voodoo", "voodoo_model", "powervr"].map(value);
        Self {
            version: env!("CARGO_PKG_VERSION").to_string(),
            front,
            renderer: value("renderer"),
            card: cards.join(" "),
            cpu: settings.cpu_model().describe().to_string(),
            core: value("core"),
            range,
        }
    }

    /// The setup in one line of the file.
    fn line(&self) -> String {
        let range = self.range.to_string();
        let parts = [
            self.version.as_str(),
            self.front.name(),
            &self.renderer,
            &self.card,
            &self.cpu,
            &self.core,
            &range,
        ];
        // The line's last `=` is the one after the game (`read`).
        let clean = |part: &&str| {
            let part = part.replace(['|', '=', '\n', '\r'], " ");
            part.trim().to_string()
        };
        parts.iter().map(clean).collect::<Vec<_>>().join("|")
    }
}

/// The speeds that this computer held, by game. In the file, a line for
/// each game, the newest last: `<game>=<speed> <setup>`.
#[derive(Debug, Default)]
pub struct HeldSpeeds {
    file: Option<PathBuf>,
    games: Vec<(String, String)>,
}

impl HeldSpeeds {
    /// Those kept in the folder `dir`. Without one, they last for the run.
    pub fn open(dir: Option<&Path>) -> Self {
        let file = dir.map(|dir| dir.join(FILE));
        let games = file.as_deref().and_then(|file| read(file).ok());
        let games = games.unwrap_or_default();
        Self { file, games }
    }

    /// The speed held for `game`, if that was on this `setup`.
    pub fn of(&self, game: &str, setup: &Setup) -> Option<u32> {
        let (_, value) = self.games.iter().find(|(name, _)| name == game)?;
        let (speed, on) = value.split_once(' ')?;
        let speed: u32 = speed.parse().ok()?;
        (on == setup.line()).then(|| setup.range.clamp(speed))
    }

    /// Keep `speed` for `game`.
    pub fn keep(&mut self, game: &str, setup: &Setup, speed: u32) -> Result<(), String> {
        // Another Rust-DOS may have kept some since this one read them. A
        // file that can't be read now, as while another program has it, stays
        // as it is: written anew, it would lose the other games.
        if let Some(file) = &self.file {
            match read(file) {
                Ok(games) => self.games = games,
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
                Err(e) => return Err(format!("cannot read {}: {}", file.display(), e)),
            }
        }
        self.games.retain(|(name, _)| name != game);
        let value = format!("{speed} {}", setup.line());
        self.games.push((game.to_string(), value));
        self.games.drain(..self.games.len().saturating_sub(MOST));
        let Some(file) = &self.file else {
            return Ok(());
        };
        let mut text = String::from("# The speeds this computer held in your games.\n");
        for (game, value) in &self.games {
            text.push_str(&format!("{game}={value}\n"));
        }
        if let Some(dir) = file.parent() {
            hostfs::create_dir_all(dir).map_err(|e| format!("{}: {}", dir.display(), e))?;
        }
        crate::config::replace_file(file, text.as_bytes())
    }
}

/// The games in `file`. A game's id is its profile's file name, which may
/// hold a `=` or start with a `#`: the last `=` ends it, and the comment at
/// the top is told by having none. Bytes that aren't UTF-8, as an editor may
/// leave, cost only the line they are in.
fn read(file: &Path) -> std::io::Result<Vec<(String, String)>> {
    let bytes = hostfs::read(file)?;
    let games = String::from_utf8_lossy(&bytes)
        .lines()
        .filter_map(|line| line.rsplit_once('='))
        .map(|(game, value)| (game.to_string(), value.to_string()))
        .collect();
    Ok(games)
}

/// A game that runs badly on this host, which can't hold the range's minimum.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RunsBadly {
    /// The speed that the host ran, and the minimum.
    pub held: u32,
    pub minimum: u32,
    /// Whether plain `auto` goes under the minimum in this game.
    pub auto_helps: bool,
    /// How much of its speed the game reaches.
    pub pace: f64,
    /// The pictures a second, as the statistics on the screen count them, if
    /// there were enough to count.
    pub pictures: Option<f64>,
}

/// Where a player reports a game.
const REPORT_TO: &str = "github.com/dividebysandwich/rust-dos/issues";

impl RunsBadly {
    /// What the player is told, a title and the text. `reports` is false
    /// where they should ask the game's seller instead (`asks_for_reports`).
    pub fn told(&self, reports: bool) -> (String, String) {
        let speed = format!("{:.0}% of its speed", self.pace * 100.0);
        let reaches = match self.shown() {
            Some(pictures) => format!("{pictures} ({speed})"),
            None => speed,
        };
        let mut text = format!(
            "This computer is too slow for it, or busy with other programs: it only reaches \
             {reaches}."
        );
        if self.auto_helps {
            text.push_str(
                " If you type auto as its CPU speed (cycles) in the settings window, it may keep \
                 its pace, with fewer pictures.",
            );
        }
        if reports {
            text.push_str(&format!(
                " If other games of its time run well here, please report it: {REPORT_TO}"
            ));
        }
        ("This game will probably not run well".to_string(), text)
    }

    /// The pictures a second in words.
    fn shown(&self) -> Option<String> {
        let pictures = self.pictures?.round();
        if pictures < 1.0 {
            return None;
        }
        let s = if pictures == 1.0 { "" } else { "s" };
        Some(format!("{pictures:.0} picture{s} a second"))
    }

    /// The line for the log, with what a report needs.
    fn logged(&self, game: Option<&str>, setup: &Setup) -> String {
        format!(
            "[SPEED] {} runs badly: this computer runs {} of the {} cycles it needs, at {:.0}% \
             of its speed{}. Range {}, processor {}, core {}, card {}, renderer {}, Rust-DOS {} \
             ({})",
            game.unwrap_or("A program without a profile"),
            self.held,
            self.minimum,
            self.pace * 100.0,
            self.shown()
                .map_or(String::new(), |shown| format!(" and {shown}")),
            setup.range,
            setup.cpu,
            setup.core,
            setup.card,
            setup.renderer,
            setup.version,
            setup.front.name(),
        )
    }
}

/// Whether a player may be asked to report a game: not in a copy sold with
/// it, whose settings end the questions to other sites for good.
fn asks_for_reports(settings: &Settings) -> bool {
    settings.version_check != crate::version_check::Setting::Never
        && settings.almanac != crate::almanac_note::Setting::Never
}

/// How often the speed is looked at, and how often it is written at most:
/// a handheld is switched off without the game's end.
const LOOK: Duration = Duration::from_secs(1);
const WRITE: Duration = Duration::from_secs(60);

/// Keeps the speed held in the game that plays, for its next start: the
/// front end asks it before each frame's `Pacer::end_cpu_frame`.
pub struct GameSpeed {
    front: Front,
    kept: HeldSpeeds,
    playing: Option<Playing>,
}

struct Playing {
    game: String,
    setup: Setup,
    /// The speed held so far, and the one that the file has.
    held: Option<u32>,
    written: Option<u32>,
    /// Whether the log has said that the file can't be written.
    failed: bool,
    looked: Instant,
    wrote: Instant,
}

impl GameSpeed {
    /// Speeds are kept in the folder `dir`.
    pub fn new(front: Front, dir: Option<&Path>) -> Self {
        Self {
            front,
            kept: HeldSpeeds::open(dir),
            playing: None,
        }
    }

    /// Before each frame's `Pacer::end_cpu_frame`: `game` is the id of the
    /// game that plays from its profile. Returns what to tell the player, a
    /// title and the text.
    pub fn frame(
        &mut self,
        game: Option<&str>,
        settings: &Settings,
        hardware: &Hardware,
        pacer: &mut Pacer,
        bus: &mut Bus,
        now: Instant,
    ) -> Option<(String, String)> {
        if self.playing.is_none() && !matches!(settings.cycles, CpuSpeed::Range(_)) {
            return None;
        }
        let told = pacer.take_runs_badly().map(|badly| {
            if let CpuSpeed::Range(range) = settings.cycles {
                let setup = Setup::of(self.front, settings, hardware, range);
                bus.log_string(&badly.logged(game, &setup));
            }
            badly.told(asks_for_reports(settings))
        });
        let looked = |p: &Playing| now.saturating_duration_since(p.looked) < LOOK;
        if self
            .playing
            .as_ref()
            .is_some_and(|p| Some(p.game.as_str()) == game && looked(p))
        {
            return told;
        }
        let plays = match settings.cycles {
            CpuSpeed::Range(range) => {
                game.map(|game| (game, Setup::of(self.front, settings, hardware, range)))
            }
            _ => None,
        };
        match (&mut self.playing, plays) {
            (Some(p), Some((game, setup))) if p.game == game && p.setup == setup => {
                p.looked = now;
                p.held = pacer.held_speed().or(p.held);
                if now.saturating_duration_since(p.wrote) >= WRITE {
                    p.wrote = now;
                    self.write(bus);
                }
            }
            (_, plays) => {
                self.write(bus);
                self.playing = plays.map(|(game, setup)| {
                    let held = self.kept.of(game, &setup);
                    if let Some(speed) = pacer.start_from(held) {
                        bus.log_string(&format!("[SPEED] {game} held {speed} cycles before"));
                        bus.set_cycles_per_ms(speed);
                    }
                    Playing {
                        game: game.to_string(),
                        setup,
                        held: None,
                        written: held,
                        failed: false,
                        looked: now,
                        wrote: now,
                    }
                });
            }
        }
        told
    }

    /// The game ends with the machine, which `pacer` paced: write the speed
    /// held until now, and not only until the last look.
    pub fn end(&mut self, pacer: &Pacer, bus: &mut Bus) {
        if let Some(p) = &mut self.playing {
            p.held = pacer.held_speed().or(p.held);
        }
        self.write(bus);
    }

    /// Write the speed held, if the file has another. Where that fails, the
    /// next write tries again.
    pub fn write(&mut self, bus: &mut Bus) {
        let Some(p) = &mut self.playing else {
            return;
        };
        let Some(held) = p.held.filter(|&held| Some(held) != p.written) else {
            return;
        };
        match self.kept.keep(&p.game, &p.setup, held) {
            Ok(()) => p.written = Some(held),
            Err(e) => {
                if !std::mem::replace(&mut p.failed, true) {
                    bus.log_string(&format!("[SPEED] The speed held isn't kept: {e}"));
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_game_that_runs_badly_is_told_of_by_what_the_player_sees() {
        let late = RunsBadly {
            held: 31_000,
            minimum: 45_000,
            auto_helps: false,
            pace: 0.7,
            pictures: Some(9.2),
        };
        let (title, text) = late.told(true);
        assert_eq!(title, "This game will probably not run well");
        assert_eq!(
            text,
            "This computer is too slow for it, or busy with other programs: it only reaches 9 \
             pictures a second (70% of its speed). If other games of its time run well here, \
             please report it: github.com/dividebysandwich/rust-dos/issues"
        );
        // Where plain `auto` goes slower, what to do.
        let helped = RunsBadly {
            auto_helps: true,
            ..late
        };
        assert_eq!(
            helped.told(false).1,
            "This computer is too slow for it, or busy with other programs: it only reaches 9 \
             pictures a second (70% of its speed). If you type auto as its CPU speed (cycles) in \
             the settings window, it may keep its pace, with fewer pictures."
        );
        // Without pictures to count, the speed alone.
        let uncounted = RunsBadly {
            pictures: None,
            ..late
        };
        assert_eq!(
            uncounted.told(false).1,
            "This computer is too slow for it, or busy with other programs: it only reaches 70% \
             of its speed."
        );
        let one = RunsBadly {
            pictures: Some(0.9),
            ..late
        };
        assert!(
            one.told(false)
                .1
                .ends_with("reaches 1 picture a second (70% of its speed).")
        );
        let none = RunsBadly {
            pictures: Some(0.4),
            ..late
        };
        assert!(none.told(false).1.ends_with("reaches 70% of its speed."));
        assert_eq!(
            late.logged(Some("quake2"), &setup()),
            "[SPEED] quake2 runs badly: this computer runs 31000 of the 45000 cycles it needs, at \
             70% of its speed and 9 pictures a second. Range 10000-60000, processor Pentium, \
             core auto, card svga true voodoo1 off, renderer opengl, Rust-DOS 1.2.3 (program)"
        );
    }

    /// A copy sold with its game doesn't send its players to other sites.
    #[test]
    fn a_copy_sold_with_a_game_does_not_ask_for_reports() {
        let no_almanac = Settings {
            almanac: crate::almanac_note::Setting::Never,
            ..Settings::default()
        };
        let no_updates = Settings {
            version_check: crate::version_check::Setting::Never,
            ..Settings::default()
        };
        assert!(asks_for_reports(&Settings::default()));
        assert!(!asks_for_reports(&no_almanac) && !asks_for_reports(&no_updates));
    }

    fn range() -> SpeedRange {
        SpeedRange::parse("10000-60000").unwrap()
    }

    fn setup() -> Setup {
        Setup {
            version: "1.2.3".to_string(),
            front: Front::Program,
            renderer: "opengl".to_string(),
            card: "svga true voodoo1 off".to_string(),
            cpu: "Pentium".to_string(),
            core: "auto".to_string(),
            range: range(),
        }
    }

    #[test]
    fn a_range_has_its_minimum_first() {
        assert_eq!(range().to_string(), "10000-60000");
        assert_eq!(SpeedRange::parse("500 - 500"), SpeedRange::new(500, 500));
        for bad in [
            "60000-10000",
            "50-1000",
            "1000-9000000",
            "1000",
            "1000-",
            "-5",
            "1-2-3",
        ] {
            assert_eq!(SpeedRange::parse(bad), None, "{bad}");
        }
    }

    /// A quiet menu's speed, or a moment's low one, isn't what the next
    /// start goes on from.
    #[test]
    fn the_heavier_scenes_speed_is_remembered() {
        let mut played = Played::default();
        played.add(60_000, 59);
        assert_eq!(played.held(), None, "too short");
        played.add(60_000, 141);
        played.add(26_000, 100);
        played.add(12_000, 5);
        assert_eq!(played.held(), Some(26_000));
        // Hours at the ideal later, the old scenes don't hold it back.
        for _ in 0..4 {
            played.add(60_000, 5000);
        }
        assert_eq!(played.held(), Some(60_000));
    }

    #[test]
    fn a_speed_is_kept_for_its_game_and_setup() {
        let dir = crate::test_dir::path("held-speeds");
        let _ = std::fs::remove_file(dir.join(FILE));
        let mut kept = HeldSpeeds::open(Some(&dir));
        kept.keep("one", &setup(), 26_000).unwrap();
        // A second Rust-DOS keeps its own beside it.
        let mut other = HeldSpeeds::default();
        other.file = kept.file.clone();
        other.keep("two", &setup(), 31_000).unwrap();
        kept.keep("one", &setup(), 27_000).unwrap();
        let kept = HeldSpeeds::open(Some(&dir));
        assert_eq!(kept.of("one", &setup()), Some(27_000));
        assert_eq!(kept.of("two", &setup()), Some(31_000));
        assert_eq!(kept.of("three", &setup()), None);
        let changes: [fn(&mut Setup); 7] = [
            |s| s.front = Front::Libretro,
            |s| s.version = "1.2.4".to_string(),
            |s| s.renderer = "software".to_string(),
            |s| s.card = "svga_s3 false voodoo1 off".to_string(),
            |s| s.cpu = "Pentium II".to_string(),
            |s| s.core = "normal".to_string(),
            |s| s.range = SpeedRange::new(10_000, 50_000).unwrap(),
        ];
        for change in changes {
            let mut setup = setup();
            change(&mut setup);
            assert_eq!(kept.of("one", &setup), None, "{setup:?}");
        }
    }

    #[test]
    fn a_games_file_name_may_hold_the_files_signs() {
        let dir = crate::test_dir::path("held-speeds-names");
        let _ = std::fs::remove_file(dir.join(FILE));
        let mut kept = HeldSpeeds::open(Some(&dir));
        let games = ["E=MC2", "#1 Golf"];
        for game in games {
            kept.keep(game, &setup(), 26_000).unwrap();
        }
        let kept = HeldSpeeds::open(Some(&dir));
        assert_eq!(kept.games.len(), 2);
        for game in games {
            assert_eq!(kept.of(game, &setup()), Some(26_000), "{game}");
        }
    }

    /// A name saved by an editor that doesn't write UTF-8 costs that game's
    /// speed, and a file that can't be read isn't written over.
    #[test]
    fn a_broken_file_loses_no_other_game() {
        let dir = crate::test_dir::path("held-speeds-broken");
        let _ = std::fs::remove_dir_all(&dir);
        let mut kept = HeldSpeeds::open(Some(&dir));
        kept.keep("one", &setup(), 26_000).unwrap();
        let mut bytes = std::fs::read(dir.join(FILE)).unwrap();
        bytes.extend_from_slice(b"caf\xE9=1000 x\n");
        std::fs::write(dir.join(FILE), bytes).unwrap();
        kept.keep("two", &setup(), 31_000).unwrap();
        let mut kept = HeldSpeeds::open(Some(&dir));
        assert_eq!(kept.of("one", &setup()), Some(26_000));
        assert_eq!(kept.of("two", &setup()), Some(31_000));
        // A folder in its place can't be read as a file.
        std::fs::remove_file(dir.join(FILE)).unwrap();
        std::fs::create_dir(dir.join(FILE)).unwrap();
        assert!(kept.keep("two", &setup(), 32_000).is_err());
        assert_eq!(kept.of("one", &setup()), Some(26_000));
    }

    /// The libretro core's folder can be the frontend's, at a path that
    /// `std::fs` can't open: Android's `saf://`.
    #[test]
    fn speeds_are_kept_in_a_folder_of_the_frontends() {
        let dir = hostfs::tests::mapped("held-speeds");
        let ours = Path::new("mem://saves/rust-dos");
        for (game, speed) in [("one", 26_000), ("two", 31_000)] {
            let mut kept = HeldSpeeds::open(Some(ours));
            kept.keep(game, &setup(), speed).unwrap();
        }
        let kept = HeldSpeeds::open(Some(ours));
        hostfs::set_backend(None);
        assert!(dir.join("saves/rust-dos").join(FILE).is_file());
        assert_eq!(kept.of("one", &setup()), Some(26_000));
        assert_eq!(kept.of("two", &setup()), Some(31_000));
    }

    /// A game that ends within a second of the last look keeps what it
    /// held until then.
    #[test]
    fn a_game_that_ends_keeps_the_speed_held_since_the_last_look() {
        let dir = crate::test_dir::path("game-speed-end");
        let _ = std::fs::remove_file(dir.join(FILE));
        let settings = Settings {
            cycles: CpuSpeed::Range(range()),
            ..Settings::default()
        };
        let hardware = Hardware::of(&settings);
        let start = Instant::now();
        let mut bus = Bus::new(".".into());
        let mut pacer = Pacer::for_settings(&settings, start);
        let mut speed = GameSpeed::new(Front::Libretro, Some(&dir));
        speed.frame(
            Some("doom"),
            &settings,
            &hardware,
            &mut pacer,
            &mut bus,
            start,
        );
        pacer.played().add(26_000, ENOUGH);
        speed.end(&pacer, &mut bus);
        let on = Setup::of(Front::Libretro, &settings, &hardware, range());
        assert_eq!(HeldSpeeds::open(Some(&dir)).of("doom", &on), Some(26_000));
    }

    /// The disk is full, or another program has the file: the speed is
    /// written a minute later, though it is still the same.
    #[test]
    fn a_speed_that_could_not_be_written_is_tried_again() {
        let dir = crate::test_dir::path("game-speed-again");
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join(FILE)).unwrap();
        let settings = Settings {
            cycles: CpuSpeed::Range(range()),
            ..Settings::default()
        };
        let hardware = Hardware::of(&settings);
        let start = Instant::now();
        let mut bus = Bus::new(".".into());
        let mut pacer = Pacer::for_settings(&settings, start);
        let mut speed = GameSpeed::new(Front::Program, Some(&dir));
        speed.frame(
            Some("doom"),
            &settings,
            &hardware,
            &mut pacer,
            &mut bus,
            start,
        );
        pacer.played().add(26_000, ENOUGH);
        let later = start + WRITE;
        speed.frame(
            Some("doom"),
            &settings,
            &hardware,
            &mut pacer,
            &mut bus,
            later,
        );
        std::fs::remove_dir(dir.join(FILE)).unwrap();
        let later = later + WRITE;
        speed.frame(
            Some("doom"),
            &settings,
            &hardware,
            &mut pacer,
            &mut bus,
            later,
        );
        let on = Setup::of(Front::Program, &settings, &hardware, range());
        assert_eq!(HeldSpeeds::open(Some(&dir)).of("doom", &on), Some(26_000));
    }

    /// A processor picked in the settings window while a game plays waits
    /// for the game's end: until then, the speed held is the old one's.
    #[test]
    fn hardware_that_waits_for_the_games_end_does_not_count_yet() {
        let mut settings = Settings {
            cycles: CpuSpeed::Range(range()),
            ..Settings::default()
        };
        let hardware = Hardware::of(&settings);
        let before = Setup::of(Front::Program, &settings, &hardware, range());
        settings.cpu = Some(crate::cpu::CpuModel::I386);
        let waits = Setup::of(Front::Program, &settings, &hardware, range());
        assert_eq!(waits, before);
        let hardware = Hardware::of(&settings);
        let after = Setup::of(Front::Program, &settings, &hardware, range());
        assert_ne!(after, before);
    }

    /// A game plays on a slow host, is switched off without an end, and
    /// starts again: from the speed it held, and with another renderer from
    /// the minimum.
    #[test]
    fn a_game_starts_from_the_speed_it_held() {
        let dir = crate::test_dir::path("game-speed");
        let _ = std::fs::remove_file(dir.join(FILE));
        let mut settings = Settings {
            cycles: CpuSpeed::Range(range()),
            ..Settings::default()
        };
        let start = Instant::now();
        let begin = |settings: &Settings| {
            let mut bus = Bus::new(".".into());
            let mut pacer = Pacer::for_settings(settings, start);
            let mut speed = GameSpeed::new(Front::Libretro, Some(&dir));
            bus.set_cycles_per_ms(settings.cycles.initial_cycles());
            let hardware = Hardware::of(settings);
            speed.frame(
                Some("doom"),
                settings,
                &hardware,
                &mut pacer,
                &mut bus,
                start,
            );
            (bus, pacer, speed)
        };
        let (mut bus, mut pacer, mut speed) = begin(&settings);
        assert_eq!(bus.clock.cycles_per_ms(), 10_000);
        pacer.played().add(26_000, ENOUGH);
        let hardware = Hardware::of(&settings);
        for second in 1..=60 {
            let now = start + Duration::from_secs(second);
            speed.frame(
                Some("doom"),
                &settings,
                &hardware,
                &mut pacer,
                &mut bus,
                now,
            );
        }
        let (bus, ..) = begin(&settings);
        assert_eq!(bus.clock.cycles_per_ms(), 26_000);
        settings.core = crate::cpu::CoreMode::Normal;
        let (bus, ..) = begin(&settings);
        assert_eq!(bus.clock.cycles_per_ms(), 10_000);
    }

    /// The speed that this computer held is no setting: the game's validated
    /// configuration still matches, in its file and in the settings that it
    /// plays with.
    #[test]
    fn a_held_speed_changes_no_known_good_configuration() {
        use crate::known_good::{Check, check_file, record};
        let dir = crate::test_dir::path("held-known-good");
        let _ = std::fs::remove_file(dir.join(FILE));
        std::fs::create_dir_all(&dir).unwrap();
        let conf = dir.join("doom.conf");
        let text = "[emulator]\ncycles=auto 10000-60000\n";
        std::fs::write(&conf, text).unwrap();
        std::fs::write(dir.join("doom.meta"), "[game]\ntitle=Doom\n").unwrap();
        record(&conf).unwrap();
        let recorded = Settings::from_config(&crate::config::parse(text, &dir, None));
        let settings = recorded.clone();
        let mut kept = HeldSpeeds::open(Some(&dir));
        let hardware = Hardware::of(&settings);
        let on = Setup::of(Front::Program, &settings, &hardware, range());
        kept.keep("doom", &on, 26_000).unwrap();

        let start = Instant::now();
        let mut bus = Bus::new(".".into());
        let mut pacer = Pacer::for_settings(&settings, start);
        let mut speed = GameSpeed::new(Front::Program, Some(&dir));
        speed.frame(
            Some("doom"),
            &settings,
            &hardware,
            &mut pacer,
            &mut bus,
            start,
        );
        assert_eq!(bus.clock.cycles_per_ms(), 26_000);
        pacer.played().add(31_000, ENOUGH);
        let later = start + WRITE;
        speed.frame(
            Some("doom"),
            &settings,
            &hardware,
            &mut pacer,
            &mut bus,
            later,
        );
        assert_eq!(HeldSpeeds::open(Some(&dir)).of("doom", &on), Some(31_000));

        assert!(crate::almanac_note::changes(&recorded, &settings).is_empty());
        assert_eq!(check_file(&conf).unwrap().1, Check::Matches);
    }

    /// Somebody's edit of the file can't take a game out of its range.
    #[test]
    fn a_speed_out_of_the_range_is_brought_into_it() {
        let games = |speed: &str| HeldSpeeds {
            file: None,
            games: vec![("one".to_string(), format!("{speed} {}", setup().line()))],
        };
        assert_eq!(games("5").of("one", &setup()), Some(10_000));
        assert_eq!(games("999999").of("one", &setup()), Some(60_000));
        assert_eq!(games("fast").of("one", &setup()), None);
    }
}
