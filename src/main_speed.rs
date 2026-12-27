//! The speed that this computer holds in a game whose profile gives a
//! range (`cycles=auto 10000-60000`), remembered from one start of the
//! game to the next (`rust_dos::speedrange`).

use rust_dos::bus::Bus;
use rust_dos::config::Settings;
use rust_dos::speedrange::{self, HeldSpeeds, Setup};
use rust_dos::timer::{CpuSpeed, Pacer};
use std::time::{Duration, Instant};

/// How often the speed is looked at, and how often it is written at most:
/// a handheld is switched off without the game's end.
const LOOK: Duration = Duration::from_secs(1);
const WRITE: Duration = Duration::from_secs(60);

pub(crate) struct GameSpeed {
    kept: HeldSpeeds,
    playing: Option<Playing>,
}

struct Playing {
    game: String,
    setup: Setup,
    /// The speed held so far, and the one that the file has.
    held: Option<u32>,
    written: Option<u32>,
    looked: Instant,
    wrote: Instant,
}

impl GameSpeed {
    pub(crate) fn new() -> Self {
        Self {
            kept: HeldSpeeds::open(rust_dos::config::user_dir().as_deref()),
            playing: None,
        }
    }

    /// Before each frame's `Pacer::end_cpu_frame`: `game` is the id of the
    /// game that plays from its profile. Returns what to tell the player.
    pub(crate) fn frame(
        &mut self,
        game: Option<&str>,
        settings: &Settings,
        pacer: &mut Pacer,
        bus: &mut Bus,
        now: Instant,
    ) -> Option<String> {
        let told = pacer.take_too_slow().map(|(held, minimum)| {
            let text = speedrange::too_slow(held, minimum);
            bus.log_string(&format!("[SPEED] {}", text.replace('\n', " ")));
            text
        });
        let looked = |p: &Playing| now.saturating_duration_since(p.looked) < LOOK;
        if self.playing.as_ref().is_some_and(|p| Some(p.game.as_str()) == game && looked(p)) {
            return told;
        }
        let plays = match settings.cycles {
            CpuSpeed::Range(range) => game.map(|game| (game, Setup::of(settings, range))),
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
                        looked: now,
                        wrote: now,
                    }
                });
            }
        }
        told
    }

    /// Write the speed held, if the file has another.
    pub(crate) fn write(&mut self, bus: &mut Bus) {
        let Some(p) = &mut self.playing else {
            return;
        };
        let Some(held) = p.held.filter(|&held| Some(held) != p.written) else {
            return;
        };
        p.written = Some(held);
        if let Err(e) = self.kept.keep(&p.game, &p.setup, held) {
            bus.log_string(&format!("[SPEED] The speed held isn't kept: {e}"));
        }
    }
}
