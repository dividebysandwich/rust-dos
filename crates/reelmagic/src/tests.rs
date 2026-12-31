//! Films and programs' calls, as the games make them.

use crate::driver::{Call, Driver, Event, Host, Next, PAUSED, PLAYING, STOPPED, event};
use crate::film::Film;
use crate::sample::{self, FPS, LEAD, PACK_BYTES};
use crate::{TICKS, fcode};
use rust_dos_mpeg1::system::HZ;
use rust_dos_mpeg1::{PACK, sound};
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

/// A picture that takes up many packs is whole only some packs after the
/// one with its time stamp, and still shows when that says.
#[test]
fn a_time_stamp_waits_for_the_end_of_its_picture() {
    let mut noise = 1u32;
    let frames: Vec<_> = (0..6)
        .map(|_| {
            let mut f = sample::flat(160, 112, 0);
            for row in 0..112 {
                for col in 0..160 {
                    noise = noise.wrapping_mul(1_103_515_245).wrapping_add(12_345);
                    f.y.put_sample(col, row, 40 + (noise >> 16) as u8 % 160);
                }
            }
            f
        })
        .collect();
    let video = sample::coded(&frames, 1);
    assert!(video.len() > 12 * PACK_BYTES, "{}", video.len());
    let mut film = whole(&sample::system(&video, &[], 0.2));
    assert!(film.look());
    film.run(0, true);
    let lead = LEAD as f64 / HZ as f64;
    for (seconds, shows) in [(lead - 0.02, false), (lead + 0.02, true)] {
        film.advance(at(seconds));
        film.sync(at(seconds));
        assert_eq!(film.picture().is_some(), shows, "after {seconds} s");
    }
}

/// Video that has no picture in it isn't kept.
#[test]
fn bytes_without_a_picture_take_no_memory() {
    let mut film = whole(&sample::system(&vec![0x55u8; 1 << 20], &[], 1.0));
    assert!(film.look());
    film.run(0, true);
    film.advance(at(2.0));
    let mut w = Writer::new();
    film.save(&mut w);
    assert!(w.buf.len() < 4096, "{} bytes", w.buf.len());
}

/// A film whose packs are all due at once isn't read to its end at once.
#[test]
fn packs_due_at_once_come_a_part_at_a_time() {
    let mut p = Program::new(sample::system(&vec![0x55u8; 1 << 20], &[], 0.0));
    let h = p.call(1, 0, 1, 0) as u8;
    p.call(3, h, 1, 0);
    let reads = p.machine.reads;
    assert!(reads <= 16, "{reads} reads of 32 KB");
    assert_eq!(p.get(h, 0x204), PLAYING);
    p.wait(0.5);
    assert_eq!(p.get(h, 0x204), PAUSED);
    assert!(p.machine.reads > 32);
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

/// A film joined on a short one, whose times start again, plays from its
/// start: what is due by then isn't taken in at once, which would put the
/// place the program asks for ahead of the picture.
#[test]
fn a_joined_film_plays_from_its_start() {
    let mut one = sample::film(18);
    one.truncate(one.len() - 4); // without the end code
    let mut film = whole(&[one.clone(), one.clone()].concat());
    film.run(0, true);
    let seconds = 18.0 / FPS as f64;
    let mut now = 0;
    while now < at(seconds * 1.5) {
        now += at(0.01);
        film.advance(now);
        film.sync(now);
    }
    // The joined film's first pack is due with the last one before it, a
    // pack's time early. Half a film later, half its packs have followed.
    let packs = one.len() / PACK_BYTES;
    let taken = film.position() as usize / PACK_BYTES;
    assert_eq!(taken, packs + 1 + packs / 2 + 1, "of {packs} a film");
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

/// How long `frames` frames of sound last.
fn length(frames: usize) -> i64 {
    frames as i64 * 1152 * HZ / 44100
}

/// The frames of `tone`: where each starts, and its bytes.
fn frames(tone: &[u8]) -> Vec<(usize, usize)> {
    let (mut frames, mut i) = (Vec::new(), 0);
    while let Some(h) = sound::header(&tone[i..]) {
        frames.push((i, h.len));
        i += h.len;
    }
    frames
}

/// A film of sound alone, in packets of 700 bytes. Each has a time stamp
/// for the first frame that starts in it, but for the first `bare` ones.
/// `starts` has the frames' places and their numbers.
fn sound_film(audio: &[u8], starts: &[(usize, usize)], bare: usize) -> Vec<u8> {
    let mut bytes = Vec::new();
    for (n, data) in audio.chunks(700).enumerate() {
        let frame = starts.iter().find(|s| s.0 >= n * 700);
        let head = match frame {
            Some(&(_, frame)) if n >= bare => {
                sample::stamp(0x20, HZ + LEAD + length(frame)).to_vec()
            }
            _ => vec![0x0F],
        };
        bytes.extend([0, 0, 1, PACK]);
        bytes.extend(sample::stamp(0x20, HZ + length(n)));
        bytes.extend([0x80, 0x18, 0x01]);
        bytes.extend([0, 0, 1, 0xC0]);
        bytes.extend(((head.len() + data.len()) as u16).to_be_bytes());
        bytes.extend(head);
        bytes.extend(data);
    }
    bytes
}

/// Louder than what the filters leave around the tone.
const LOUD: f32 = 1000.0;

/// The sound of a film's first `seconds`, as the mixer takes it.
fn heard(film: &mut Film, seconds: f64) -> Vec<f32> {
    film.run(0, true);
    let mut heard = Vec::new();
    for i in 1..=(seconds * 100.0) as usize {
        let now = at(i as f64 / 100.0);
        film.advance(now);
        let mut out = [(0.0, 0.0); 441];
        film.sound(now, &mut out);
        heard.extend(out.map(|f| f.0));
    }
    heard
}

/// The tenths of a second in which the tone of 1 kHz sounds throughout.
fn sounding(heard: &[f32]) -> Vec<usize> {
    let loud = |tenth: &[f32]| tenth.chunks(441).all(|c| c.iter().any(|v| v.abs() > LOUD));
    let tenths = heard.chunks(4410).enumerate();
    tenths.filter(|(_, t)| loud(t)).map(|(n, _)| n).collect()
}

/// After a jump the first sound can come without a time stamp. The first
/// one that comes sets it right.
#[test]
fn a_later_time_stamp_sets_the_sound_right() {
    let tone = sample::tone(1.0);
    let starts: Vec<_> = frames(&tone).iter().map(|f| f.0).zip(0..).collect();
    let mut film = whole(&sound_film(&tone, &starts, 1));
    film.run(0, true);
    film.advance(at(5.0));
    let got = film.ends_at().unwrap();
    let end = at((LEAD + length(starts.len())) as f64 / HZ as f64);
    assert!(got.abs_diff(end) < at(0.001), "{got} for {end}");
}

/// Return to Zork's introduction has a frame in every 16 or so that says
/// it is a byte longer than it is. The next one begins with that byte, and
/// is heard too.
#[test]
fn a_frame_shorter_than_its_header_says_loses_no_sound() {
    let mut tone = sample::tone(12.0);
    let starts = frames(&tone);
    let mut wrong = 0;
    for &(start, len) in &starts {
        if len == 626 {
            tone[start + 2] |= 2;
            wrong += 1;
        }
    }
    assert!(wrong > 20, "{wrong}");
    let starts: Vec<_> = starts.iter().map(|f| f.0).zip(0..).collect();
    // Without the time stamps, which would set the sound right.
    let mut film = whole(&sound_film(&tone, &starts, usize::MAX));
    let sound = heard(&mut film, 12.0);
    assert_eq!(sounding(&sound), (1..120).collect::<Vec<_>>());
}

/// A film that ends within a sound frame, with another joined on: the
/// second one's first frame isn't taken for the end of that one, so its
/// sound comes when its stamps say.
#[test]
fn a_joined_films_sound_starts_with_its_first_frame() {
    let tone = sample::tone(4.0);
    let starts: Vec<_> = frames(&tone).iter().map(|f| f.0).zip(0..).collect();
    let torn = &tone[..starts[100].0 + 300];
    let one = sound_film(torn, &starts[..=100], 0);
    let mut film = whole(&[one, sound_film(&tone, &starts, 0)].concat());
    film.run(0, true);
    film.advance(at(9.0));
    // The joined film's first pack is due with the last one before it.
    let packs = torn.len().div_ceil(700);
    let end = length(packs - 1) + LEAD + length(starts.len());
    let (got, end) = (film.ends_at().unwrap(), at(end as f64 / HZ as f64));
    assert!(got.abs_diff(end) < at(0.001), "{got} for {end}");
}

/// Where frames are missing, the sound after them still comes at the time
/// its stamps say, and doesn't fall behind until none is heard.
#[test]
fn missing_frames_leave_the_rest_of_the_sound_in_time() {
    let tone = sample::tone(12.0);
    let (mut audio, mut starts) = (Vec::new(), Vec::new());
    for (n, (at, len)) in frames(&tone).into_iter().enumerate() {
        // From the third second on, one frame in ten isn't there.
        if n < 115 || n % 10 != 0 {
            starts.push((audio.len(), n));
            audio.extend(&tone[at..at + len]);
        }
    }
    let mut film = whole(&sound_film(&audio, &starts, 0));
    let sound = heard(&mut film, 11.0);
    let loud = |second: usize| {
        let parts = sound[second * 44100..][..44100].chunks(441);
        parts.filter(|c| c.iter().any(|v| v.abs() > LOUD)).count()
    };
    assert_eq!(loud(2), 100);
    for second in 4..11 {
        assert!(
            (80..100).contains(&loud(second)),
            "{second}: {}",
            loud(second)
        );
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
    /// How many bytes its routine brings at a time.
    brings: u32,
}

impl Program {
    fn new(film: Vec<u8>) -> Program {
        Program {
            driver: Driver::default(),
            machine: Machine { film, reads: 0 },
            now: 0,
            events: Vec::new(),
            refuses: false,
            brings: 4096,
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
                        for (item, value) in [
                            (0x307, 0x20007),
                            (0x303, e.value),
                            (0x304, left.min(self.brings)),
                        ] {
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
        while let Some(turn) = self.driver.next_turn().filter(|&t| t <= end) {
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
        let view = self.driver.view()?;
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
        p.events[..4]
            .iter()
            .map(|e| (e.code, e.handle, e.value))
            .collect::<Vec<_>>(),
        [
            (event::OPENING, 1, 77),
            (event::MOVED, 1, 0),
            (event::READ_AHEAD, 1, 0),
            (event::DATA, 1, 0),
        ]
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
        (event::STOPPED, PAUSED),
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

/// A film that another one took the screen from has it again once it is
/// stepped on.
#[test]
fn a_step_takes_the_screen_back() {
    let mut p = Program::new(sample::film(50));
    let (a, b) = (p.call(1, 0, 1, 0) as u8, p.call(1, 0, 1, 0) as u8);
    p.call(3, a, 1, 0);
    p.wait(0.5);
    p.call(3, b, 1, 0);
    p.call(5, b, 0, 0);
    assert!(p.shown().is_none());
    p.call(7, a, 0, 1);
    assert!(p.shown().is_some());
}

/// Where the last play was to stop is no bound for a film that then goes
/// to a place past it and is stepped on there. That is a choice of ours:
/// the driver keeps the stop.
#[test]
fn a_seek_leaves_the_end_of_the_last_play_behind() {
    let mut p = Program::new(sample::film(100));
    let h = p.call(1, 0, 1, 0) as u8;
    let packs = p.machine.film.len() / PACK_BYTES;
    let (first, second) = (packs / 4 * PACK_BYTES, packs / 2 * PACK_BYTES);
    p.call(3, h, 0x201, first as u32);
    p.wait(3.0);
    assert_eq!(p.get(h, 0x204), PAUSED);
    p.call(6, h, 0x201, second as u32);
    p.call(7, h, 0, 1);
    assert!(p.get(h, 0x206) > second as u32);
}

/// Play called again on a film that plays, with "go back to the state
/// before": that is playing, so it starts again.
#[test]
fn a_film_played_twice_goes_on() {
    let mut p = Program::new(sample::film(10));
    p.call(0x0B, 0, 0x2000, 0x1000_0000);
    let h = p.call(1, 0, 1, 0) as u8;
    p.call(3, h, 2, 0);
    p.wait(0.2);
    p.call(3, h, 2, 0);
    p.wait(1.5);
    assert_eq!(p.get(h, 0x204), PLAYING);
    assert_eq!(p.told(), []);
}

/// A film keeps the routine that was there when it was opened, until it
/// gets one of its own.
#[test]
fn each_film_has_its_routine() {
    let mut p = Program::new(sample::film(50));
    p.call(0x0B, 0, 0x2000, 0x1000_0000);
    let a = p.call(1, 0, 1, 0) as u8;
    p.call(0x0B, 0, 0x1000, 0x2000_0000);
    let b = p.call(1, 0, 1, 0) as u8;
    p.call(0x0B, 0, 0, 0);
    let c = p.call(1, 0, 1, 0) as u8;
    let mut stopped = |h| {
        p.events.clear();
        p.call(3, h, 0, 0);
        p.call(5, h, 0, 0);
        let events = std::mem::take(&mut p.events);
        events.iter().map(|e| e.routine.address).collect::<Vec<_>>()
    };
    assert_eq!(stopped(a), [0x1000_0000]);
    assert_eq!(stopped(b), [0x2000_0000]);
    assert!(stopped(c).is_empty());
    p.call(0x0B, a, 0, 0x3000_0000);
    p.call(3, a, 0, 0);
    p.call(4, a, 0, 0);
    p.call(0x0E, 0, 0, 0);
    let told = p.events.iter().map(|e| (e.routine.address, e.value));
    let told: Vec<_> = told.collect();
    assert_eq!(told, [(0x3000_0000, PLAYING), (0x3000_0000, PAUSED)]);
    assert_eq!(p.get(a, 0x204), 0, "a reset closes the films");
}

/// A seek pauses a playing film for its routine, and lets it play on.
#[test]
fn a_seek_tells_of_a_pause() {
    let mut p = Program::new(sample::film(50));
    p.call(0x0B, 0, 0x2000, 0x1000_0000);
    let h = p.call(1, 0, 2, 0) as u8;
    p.call(3, h, 1, 0);
    p.told();
    p.call(6, h, 0x201, 2 * PACK_BYTES as u32);
    let told = [
        (event::STOPPED, PLAYING),
        (event::MOVED, 2 * PACK_BYTES as u32),
    ];
    assert_eq!(p.told(), told);
    assert_eq!(p.get(h, 0x204), PLAYING);
}

/// Each buffer the film takes is followed by "read ahead", also with item
/// 302h set, as Return to Zork does.
#[test]
fn reading_ahead_comes_with_each_buffer() {
    let mut p = Program::new(sample::film(100));
    p.call(0x0B, 0, 0x2000, 0x1000_0000);
    let h = p.call(1, 0, 2, 0) as u8;
    p.call(9, h, 0x302, 1);
    p.call(3, h, 1, 0);
    p.events.clear();
    p.wait(2.0);
    let codes: Vec<u8> = p.events.iter().map(|e| e.code).collect();
    assert!(codes.len() >= 4, "{codes:?}");
    for pair in codes.chunks(2) {
        assert_eq!(pair, [event::DATA, event::READ_AHEAD]);
    }
}

/// A film that is closed while its routine is about to be asked for bytes
/// tells nothing more after it closed.
#[test]
fn a_closed_film_tells_nothing_more() {
    let mut p = Program::new(sample::film(100));
    p.call(0x0B, 0, 0x2000, 0x1000_0000);
    let h = p.call(1, 0, 2, 0) as u8;
    p.call(3, h, 1, 0);
    p.events.clear();
    p.now += at(0.9);
    p.call(2, h, 0, 0);
    let codes: Vec<u8> = p.events.iter().map(|e| e.code).collect();
    assert_eq!(codes, [event::DATA, event::STOPPED, event::CLOSING]);
}

/// A seek on a playing film is a pause and a play that goes back to the
/// state before: a film that was to stop at its end now pauses there.
#[test]
fn a_seek_makes_a_stop_at_the_end_a_pause() {
    let state = |function: u16| {
        let mut p = Program::new(sample::film(10));
        let h = p.call(1, 0, 1, 0) as u8;
        p.call(3, h, function, 0);
        p.call(6, h, 0x201, 0);
        p.wait(1.0);
        p.get(h, 0x204)
    };
    assert_eq!([0, 1, 2, 5].map(state), [PAUSED, PAUSED, PAUSED, STOPPED]);
}

/// Whoever draws the films tells a picture from the one before by its
/// serial: also from the one of a film that had the same handle, and from
/// itself in another place.
#[test]
fn another_view_has_another_serial() {
    let mut p = Program::new(sample::film(5));
    let mut seen = Vec::new();
    for _ in 0..2 {
        let h = p.call(1, 0, 1, 0) as u8;
        p.call(7, h, 0, 1);
        seen.push(p.driver.view().unwrap().serial);
        assert_eq!(p.driver.view().unwrap().serial, seen[seen.len() - 1]);
        p.call(9, h, 0x408, 10 | 20 << 16);
        seen.push(p.driver.view().unwrap().serial);
        p.call(2, h, 0, 0);
    }
    for (i, serial) in seen.iter().enumerate() {
        assert!(!seen[..i].contains(serial), "{seen:?}");
    }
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
    p.call(9, h, 0x40E, 0x1234_0004);
    assert_eq!(p.get(h, 0x40E), 4, "the order is a byte");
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
    assert_eq!(error(0x0A, h, 0x2FF), 0x700);
    assert_eq!(error(0x0A, h, 0x7FF), 0x800);
    assert_eq!(error(0x0A, h, 0x304), 0x800, "it is in a file");
    assert_eq!(error(0x0A, 0, 0x40D), 0x700, "handle 0's are only set");
    assert_eq!(error(0x09, 0, 0x302), 0x700, "a buffer is one film's");
    assert_eq!(error(0x0B, 9, 0), 0x300);
    assert_eq!(error(0x01, 0, 2), 0xD00);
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
