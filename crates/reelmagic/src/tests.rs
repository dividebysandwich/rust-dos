//! Films and programs' calls, as the games make them.

use crate::driver::{Call, Driver, Event, Host, Next, PAUSED, PLAYING, STOPPED, event};
use crate::film::Film;
use crate::sample::{self, FPS, LEAD, PACK_BYTES};
use crate::{TICKS, fcode};
use rust_dos_mpeg1::system::HZ;
use rust_dos_savestate::{Reader, State, Writer};

/// The machine's ticks after `seconds`.
fn at(seconds: f64) -> u64 {
    (seconds * TICKS as f64) as u64
}

/// The luma of the picture a film shows, or None.
fn luma(film: &Film) -> Option<i32> {
    let rgb = film.picture()?.rgb[0];
    Some((rgb[0] as i32 * 219 + 127) / 255 + 16)
}

fn near(got: Option<i32>, wanted: u8) -> bool {
    got.is_some_and(|got| (got - wanted as i32).abs() <= 3)
}

fn whole(bytes: &[u8]) -> Film {
    let mut film = Film::new(fcode::DEFAULT_KEY);
    film.feed(bytes);
    film.feed(&[]);
    film
}

#[test]
fn pictures_show_when_their_time_stamps_say() {
    let mut film = whole(&sample::film(12));
    assert!(film.look());
    assert_eq!(film.kind(), 3);
    film.run(0, true);
    let lead = LEAD as f64 / HZ as f64;
    film.advance(at(lead / 2.0));
    film.sync(at(lead / 2.0));
    assert!(film.picture().is_none(), "nothing is due yet");
    for n in 0..12 {
        let now = at(lead + (n as f64 + 0.5) / FPS as f64);
        film.advance(now);
        film.sync(now);
        assert!(near(luma(&film), sample::luma(n)), "{n}: {:?}", luma(&film));
    }
    // The tone, whole frames of 1152 samples, is a little longer.
    let end = film.ends_at().unwrap();
    let video = at(lead + 12.0 / FPS as f64);
    assert!(
        (video - 100..video + at(0.06)).contains(&end),
        "{end} for {video}"
    );
}

/// However often it is looked after, and whether anyone sees or hears it,
/// a film is at the same place at the same time.
#[test]
fn a_films_place_depends_on_the_time_alone() {
    let bytes = sample::film(30);
    let place = |step: u64, watched: bool| {
        let mut film = whole(&bytes);
        film.run(500, true);
        let end = 500 + at(0.7);
        let mut now = 500;
        while now < end {
            now = (now + step).min(end);
            film.advance(now);
            if watched {
                film.sync(now);
                film.sound(now, &mut [(0.0, 0.0); 441]);
            }
        }
        film.sync(end);
        (film.position(), luma(&film), film.ends_at())
    };
    let once = place(u64::MAX / 4, false);
    assert_eq!(place(997, true), once);
    assert_eq!(place(TICKS / 100, false), once);
    // The packs due after 0.7 of its 1.2 s.
    let packs = bytes.len() / PACK_BYTES;
    let due = (0..packs)
        .filter(|&i| i as f64 / packs as f64 * 1.2 <= 0.7)
        .count();
    let got = once.0 as usize;
    assert!(
        got >= (due - 1) * PACK_BYTES && got <= due * PACK_BYTES + 12,
        "{got} for {due}"
    );
}

/// Moving pictures: with another key than the film's, they come out wrong.
#[test]
fn an_altered_film_needs_its_key() {
    // A bright bar that moves 12 pixels a picture.
    let frames: Vec<_> = (0..8)
        .map(|n| {
            let mut f = sample::flat(128, 32, 40);
            for row in 0..32 {
                for col in 0..16 {
                    f.y.put_sample(8 + n * 12 + col, row, 200);
                }
            }
            f
        })
        .collect();
    let plain = sample::coded(&frames, 3);
    let shown = |video: &[u8], key: u32| {
        let mut film = Film::new(key);
        film.feed(video);
        film.feed(&[]);
        film.run(0, true);
        let picture = |i: u32| {
            film.advance(at(i as f64 / 50.0));
            film.sync(at(i as f64 / 50.0));
            film.picture().map(|p| p.rgb.clone())
        };
        (0..20).map(picture).collect::<Vec<_>>()
    };
    let right = shown(&plain, 0);
    assert!(right[1].is_some() && right[1] != right[19]);
    for key in [fcode::DEFAULT_KEY, 0xC39D_7088] {
        let mut altered = plain.clone();
        sample::alter(&mut altered, key);
        assert_ne!(altered, plain);
        assert!(shown(&altered, key) == right, "key {key:X}");
        let other = if key == fcode::DEFAULT_KEY {
            0xC39D_7088
        } else {
            fcode::DEFAULT_KEY
        };
        assert!(shown(&altered, other) != right, "key {key:X} isn't needed");
    }
}

#[test]
fn the_sound_goes_with_the_pictures() {
    let mut film = whole(&sample::film(25));
    film.run(0, true);
    let mut heard = Vec::new();
    for i in 1..=100 {
        let now = at(i as f64 / 100.0);
        film.advance(now);
        let mut out = [(0.0, 0.0); 441];
        film.sound(now, &mut out);
        heard.extend(out);
    }
    let first = heard.iter().position(|f| f.0.abs() > 500.0).unwrap() as f64 / 44100.0;
    // The coder's and decoder's filters take 481 samples between them.
    let lead = LEAD as f64 / HZ as f64;
    assert!((lead..lead + 0.015).contains(&first), "at {first}");
    // A tone without a gap: 1000 rising crossings a second.
    let tone = &heard[20_000..42_050];
    let crossings = tone
        .windows(2)
        .filter(|w| w[0].0 < 0.0 && w[1].0 >= 0.0)
        .count();
    assert!((499..=501).contains(&crossings), "{crossings}");
}

/// A machine with one file, and a program that brings the same bytes
/// itself, 4 KB at a time, as Return to Zork does.
struct Machine {
    film: Vec<u8>,
    reads: usize,
}

impl Host for Machine {
    fn name(&mut self, _: u32, _: bool) -> String {
        "C:\\FILM.MPG".into()
    }
    fn exists(&mut self, name: &str) -> bool {
        name == "C:\\FILM.MPG"
    }
    fn read(&mut self, _: &str, at: u64, len: usize) -> Vec<u8> {
        self.reads += 1;
        let from = (at as usize).min(self.film.len());
        self.film[from..(from + len).min(self.film.len())].to_vec()
    }
    fn buffer(&mut self, buffer: u32, offset: u32, len: usize) -> Vec<u8> {
        assert_eq!(buffer, 0x2000_0 | 7);
        self.film[offset as usize..offset as usize + len].to_vec()
    }
}

/// A program that calls the driver, with the events its routine got.
struct Program {
    driver: Driver,
    machine: Machine,
    now: u64,
    events: Vec<Event>,
    /// What its routine answers to the event for an opening film.
    refuses: bool,
}

impl Program {
    fn new(film: Vec<u8>) -> Program {
        Program {
            driver: Driver::default(),
            machine: Machine { film, reads: 0 },
            now: 0,
            events: Vec::new(),
            refuses: false,
        }
    }

    fn call(&mut self, command: u8, handle: u8, function: u16, value: u32) -> u32 {
        let call = Call {
            command,
            handle,
            function,
            value,
        };
        let next = self.driver.call(self.now, call, &mut self.machine);
        self.finish(next)
    }

    fn finish(&mut self, mut next: Next) -> u32 {
        loop {
            match next {
                Next::Done(result, _) => return result,
                Next::Event(e) => {
                    self.events.push(e);
                    if e.code == event::DATA {
                        let left = self.machine.film.len() as u32 - e.value;
                        // From within the routine.
                        for (item, value) in
                            [(0x307, 0x20007), (0x303, e.value), (0x304, left.min(4096))]
                        {
                            let set = Call {
                                command: 9,
                                handle: e.handle,
                                function: item,
                                value,
                            };
                            let done = self.driver.call(self.now, set, &mut self.machine);
                            assert!(matches!(done, Next::Done(_, 0)), "{done:?}");
                        }
                    }
                    let refused = self.refuses && e.code == event::OPENING;
                    next = self
                        .driver
                        .answered(self.now, refused as u16, &mut self.machine);
                }
            }
        }
    }

    fn get(&mut self, handle: u8, item: u16) -> u32 {
        self.call(0x0A, handle, item, 0)
    }

    /// Let time go on as the machine does, in the driver's turns.
    fn wait(&mut self, seconds: f64) {
        let end = self.now + at(seconds);
        while let Some(turn) = self.driver.next_turn(self.now).filter(|&t| t <= end) {
            self.now = turn;
            self.driver.advance(self.now, &mut self.machine);
            if self.driver.has_events() {
                let next = self.driver.send_events();
                self.finish(next);
            }
        }
        self.now = end;
    }

    /// The events but the ones for bytes, taken.
    fn told(&mut self) -> Vec<(u8, u32)> {
        let events = std::mem::take(&mut self.events);
        let data = |e: &Event| matches!(e.code, event::DATA | event::READ_AHEAD);
        events
            .iter()
            .filter(|e| !data(e))
            .map(|e| (e.code, e.value))
            .collect()
    }

    fn shown(&mut self) -> Option<i32> {
        let view = self.driver.view(self.now)?;
        Some((view.picture.rgb[0][0] as i32 * 219 + 127) / 255 + 16)
    }
}

#[test]
fn a_film_in_a_file_plays_to_its_end() {
    let mut p = Program::new(sample::film(50));
    let h = p.call(1, 0, 1, 0x1234_0000) as u8;
    assert_eq!(h, 1);
    assert_eq!((p.get(h, 0x202), p.get(h, 0x204)), (3, STOPPED));
    assert_eq!(p.get(h, 0x403), 32 | 32 << 16);
    assert!(p.shown().is_none(), "the VGA has the screen until play");
    p.call(3, h, 0, 0);
    p.wait(1.0);
    assert_eq!(p.get(h, 0x204), PLAYING);
    let half = p.get(h, 0x206);
    assert!(near(p.shown(), sample::luma(17)), "{:?}", p.shown());
    p.wait(1.5);
    assert_eq!(p.get(h, 0x204), STOPPED);
    assert!(p.get(h, 0x206) > half);
    assert!(p.shown().is_none(), "it gave the screen back");
    p.call(2, h, 0, 0);
    assert_eq!(p.call(3, h, 0, 0), 0);
}

/// The ends that play's low byte chooses, and what the routine is told.
#[test]
fn each_end_does_what_play_asked_for() {
    let play = |function: u16| {
        let mut p = Program::new(sample::film(10));
        p.call(0x0B, 0, 0x2000, 0x1000_0000);
        let h = p.call(1, 0, 1, 0) as u8;
        p.call(3, h, function, 0);
        p.wait(0.2);
        assert_eq!(p.told(), []);
        p.wait(0.8);
        let state = p.get(h, 0x204);
        let shown = p.shown().is_some();
        (state, shown, p.told())
    };
    let stopped = vec![(event::STOPPED, PLAYING)];
    assert_eq!(play(0), (STOPPED, false, stopped.clone()));
    assert_eq!(play(1), (PAUSED, true, stopped.clone()));
    assert_eq!(play(4), (PLAYING, true, vec![]));
    assert_eq!(play(5), (0, false, stopped));
}

/// Return to Zork's way: the bytes come from its routine, out of XMS.
#[test]
fn a_program_brings_the_bytes_itself() {
    let mut p = Program::new(sample::film(50));
    assert_eq!(p.call(1, 0, 2, 77), 0, "without a routine it can't");
    p.call(0x0B, 0, 0x2000, 0x1000_0000);
    let h = p.call(1, 0, 2, 77) as u8;
    assert_eq!(h, 1);
    assert_eq!(
        p.events[0],
        Event {
            code: event::OPENING,
            handle: 1,
            value: 77
        }
    );
    assert_eq!(
        p.events[1],
        Event {
            code: event::DATA,
            handle: 1,
            value: 0
        }
    );
    assert_eq!(p.get(h, 0x202), 3);
    p.told();
    p.call(3, h, 1, 0);
    p.wait(1.0);
    assert!(near(p.shown(), sample::luma(17)), "{:?}", p.shown());
    p.wait(2.0);
    assert_eq!(p.get(h, 0x204), PAUSED);
    assert_eq!(p.machine.reads, 0);
    p.call(2, h, 0, 0);
    let told = [
        (event::MOVED, 0),
        (event::STOPPED, PLAYING),
        (event::CLOSING, 0),
    ];
    assert_eq!(p.told(), told);
    assert_eq!(p.call(0x0A, h, 0x204, 0), 0);

    p.refuses = true;
    assert_eq!(p.call(1, 0, 2, 78), 0);
    assert_eq!(p.told(), [(event::OPENING, 78)]);
}

/// Crime Patrol's way: to a byte of a long film, and from there to another.
#[test]
fn a_part_of_a_film_plays() {
    let mut p = Program::new(sample::film(100));
    let h = p.call(1, 0, 1, 0) as u8;
    let packs = p.machine.film.len() / PACK_BYTES;
    let (from, to) = (packs / 4 * PACK_BYTES, packs / 2 * PACK_BYTES);
    p.call(6, h, 0x201, from as u32);
    assert_eq!(p.get(h, 0x204), PAUSED);
    p.call(3, h, 0x201, to as u32);
    p.wait(0.5);
    assert_eq!(p.get(h, 0x204), PLAYING);
    let seen = p.shown();
    assert!(seen.is_some());
    p.wait(1.2);
    assert_eq!(p.get(h, 0x204), PAUSED);
    assert_eq!(p.get(h, 0x206), to as u32);
}

/// Crime Patrol's scenes are films one after another in a file. The game
/// plays from a place just before the end of the film before, and goes on
/// to the next scene when the card says that the film is over.
#[test]
fn a_film_ends_at_its_end_code_within_a_file() {
    let first = sample::film(25).len();
    let mut p = Program::new([sample::film(25), sample::film(25), sample::film(25)].concat());
    let h = p.call(1, 0, 1, 0) as u8;
    p.call(6, h, 0x201, first as u32 - 13);
    p.call(3, h, 0x301, 0);
    p.wait(0.5);
    assert_eq!(p.get(h, 0x204), PLAYING);
    p.wait(1.0);
    assert_eq!(p.get(h, 0x204), PAUSED);
    assert_eq!(p.get(h, 0x206), 2 * first as u32);

    // The end of the file is no other.
    p.call(6, h, 0x201, 2 * first as u32);
    p.call(3, h, 0x301, 0);
    p.wait(0.5);
    assert_eq!(p.get(h, 0x204), PLAYING);
    p.wait(1.0);
    assert_eq!(p.get(h, 0x206), 3 * first as u32);
}

#[test]
fn steps_and_pauses_move_by_pictures() {
    let mut p = Program::new(sample::film(20));
    let h = p.call(1, 0, 1, 0) as u8;
    p.call(7, h, 0, 1);
    assert_eq!(p.get(h, 0x204), PAUSED);
    assert!(near(p.shown(), sample::luma(0)), "{:?}", p.shown());
    p.call(7, h, 0, 3);
    assert!(near(p.shown(), sample::luma(3)), "{:?}", p.shown());
    p.wait(1.0);
    assert!(near(p.shown(), sample::luma(3)));
    p.call(3, h, 1, 0);
    p.wait(0.1);
    p.call(4, h, 0, 0);
    let shown = p.shown();
    p.wait(1.0);
    assert_eq!((p.get(h, 0x204), p.shown()), (PAUSED, shown));
}

/// The card has one channel: a second film takes it, the first one waits.
#[test]
fn a_second_film_takes_the_screen() {
    let mut p = Program::new(sample::film(50));
    let (a, b) = (p.call(1, 0, 1, 0) as u8, p.call(1, 0, 1, 0) as u8);
    p.call(3, a, 1, 0);
    p.wait(0.5);
    p.call(3, b, 1, 0);
    assert_eq!((p.get(a, 0x204), p.get(b, 0x204)), (PAUSED, PLAYING));
    p.wait(0.5);
    p.call(2, a, 0, 0);
    assert!(p.shown().is_some(), "closing the first leaves the second");
}

#[test]
fn items_answer_as_the_driver_does() {
    let mut p = Program::new(sample::film(5));
    assert_eq!(p.call(9, 0, 0x40D, 5), 0);
    let h = p.call(1, 0, 1, 0) as u8;
    assert_eq!(
        (p.get(h, 0x40D), p.get(h, 0x40E), p.get(h, 0x40C)),
        (5, 2, 0xFF00)
    );
    assert_eq!(p.call(9, 0, 0x240D, 6), 5);
    assert_eq!(p.get(h, 0x40D), 6);
    let mut error = |command, handle, function| {
        let call = Call {
            command,
            handle,
            function,
            value: 0,
        };
        match p.driver.call(p.now, call, &mut p.machine) {
            Next::Done(0, error) => error,
            other => panic!("{other:?}"),
        }
    };
    assert_eq!(error(0x0A, h, 0x7FF), 0x700);
    assert_eq!(error(0x09, h, 0x204), 0x900);
    assert_eq!(error(0x0A, 9, 0x204), 0x300);
    assert_eq!(error(0x20, h, 0), 0x500);
    assert_eq!(error(0x01, 0, 9), 0x200);
}

/// A saved film goes on as if nothing had happened, sound included.
#[test]
fn a_saved_film_goes_on() {
    let mut p = Program::new(sample::film(50));
    let h = p.call(1, 0, 1, 0) as u8;
    p.call(3, h, 1, 0);
    p.wait(0.9);
    let now = p.now;
    p.driver.view(now);
    p.driver.sound(now, &mut [(0.0, 0.0); 441]);
    let mut w = Writer::new();
    p.driver.save(&mut w);
    let saved = w.buf;
    let mut q = Program::new(p.machine.film.clone());
    q.now = now;
    q.driver.load(&mut Reader::new(&saved)).unwrap();
    for _ in 0..12 {
        let mut heard = Vec::new();
        for p in [&mut p, &mut q] {
            p.wait(0.1);
            let mut out = vec![(0.0, 0.0); 4410];
            p.driver.sound(p.now, &mut out);
            heard.push((out, p.shown(), p.get(h, 0x204), p.get(h, 0x206)));
        }
        assert!(heard[0] == heard[1]);
    }
}
