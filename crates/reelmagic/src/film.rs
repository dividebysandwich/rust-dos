//! One film: its bytes as they come, taken in when they are due, with the
//! pictures and the sound they bring.
//!
//! A film has a clock of its own, in the 90 kHz of its time stamps, which
//! follows the machine's. Everything a program can see (how far the film
//! is, whether it has ended) is worked out from that clock and the bytes
//! alone, for the moment asked about, however often and whenever anyone
//! asks. The pictures are decoded as they come due on that clock too
//! (`advance`), whether or not the host draws them, so a saved state is
//! the same however often it does.

use crate::{RATE, TICKS, fcode};
use rust_dos_mpeg1::picture::{self, Decoder, Sequence};
use rust_dos_mpeg1::sound::{self, Decoded, LayerII};
use rust_dos_mpeg1::system::{HZ, Part, Streams};
use rust_dos_mpeg1::{
    ChromaFormat, FrameBuffer, GROUP, PACK, PICTURE, SEQUENCE_HEADER, code_at, next_boundary,
};
use rust_dos_savestate::{Reader, Result, State, Writer, state_fields};
use std::collections::VecDeque;

/// How far ahead of the picture a video stream without a system stream
/// around it is taken in, which has no times of its own for that. A system
/// stream says when each pack is due: in the games' films, 0.3 s before
/// its pictures show.
const STREAM_LEAD: i64 = HZ / 4;

/// How long the clock goes on past the last pack when a program is late
/// with the next: the time a pack of the games' films lasts, and some.
const PATIENCE: i64 = HZ / 10;

/// A jump ahead of the film's times by more than this is a cut, where
/// another film was joined on, and no gap. A step back always is one, as a
/// film's own times only grow.
const CUT: i64 = HZ;

/// How far the sound may be from its time stamps before it is set right. A
/// stamp that is off by more than `CUT` isn't believed, and the sound goes
/// on as it was. Both are our choice, and so is the silence where sound is
/// missing: what the card does there isn't known.
const ASTRAY: i64 = HZ / 20;

/// The most pictures that wait for their time. Where the time stamps are
/// far ahead of the packs, the oldest ones are decoded early.
const MOST_WAITING: usize = 60;

/// The most bytes of video kept for one picture. The decoder's buffer has
/// 40 KB for a stream with constrained parameters (ISO/IEC 11172-2,
/// vbv_buffer_size), so a picture longer than this is damaged.
const MOST_CODED: usize = 1 << 20;

/// How far into a film both its streams have come up.
const LOOK: usize = 64 << 10;

/// The longest sequence header: 12 bytes and two matrices of 64.
const LONGEST_HEADER: usize = 12 + 2 * 64;

/// How much of a video stream is taken at a time.
const PIECE: usize = 2048;

/// A coded picture, with the sequence header before it if it has one, and
/// when it shows.
#[derive(Clone, Default)]
struct Coded {
    at: i64,
    sequence: Vec<u8>,
    data: Vec<u8>,
}
state_fields!(Coded { at, sequence, data });

/// A picture to show: its pixels in rows from the top.
#[derive(Clone, Default, PartialEq, Eq)]
pub struct Picture {
    pub width: usize,
    pub height: usize,
    pub rgb: Vec<[u8; 3]>,
}

/// How the pictures of a film come.
#[derive(Clone, Copy, Default, PartialEq, Eq, Debug)]
pub struct Video {
    pub width: u32,
    pub height: u32,
    /// Pictures: `rate.0` in `rate.1` seconds.
    pub rate: (u32, u32),
    /// Whether the f_codes were altered (`fcode`).
    altered: bool,
}
state_fields!(Video {
    width,
    height,
    rate,
    altered
});

impl Video {
    /// How long `n` pictures last.
    fn time(&self, n: i64) -> i64 {
        n * HZ * self.rate.1 as i64 / self.rate.0.max(1) as i64
    }
}

#[derive(Default)]
pub struct Film {
    /// The key of its f_codes.
    pub key: u32,
    /// The bytes that have come and aren't taken yet, from `taken` in
    /// `input` on, and where in the film those start.
    input: Vec<u8>,
    taken: usize,
    position: u64,
    /// The film has no more bytes, or isn't to be played past this one.
    over: bool,
    stop: Option<u64>,
    /// Whether it is a system stream, once that is known.
    system: Option<bool>,
    streams: (Option<u8>, Option<u8>),

    /// The film's time at the machine's `ticks`, once its first pack has
    /// come, and whether it goes on from there.
    time: Option<i64>,
    ticks: u64,
    runs: bool,
    /// When the pack taken last was due.
    due: Option<i64>,

    pub video: Option<Video>,
    /// The last sequence header that came. After a jump the pictures have
    /// no other.
    known: Vec<u8>,
    /// The part of the video that no picture has been cut from yet, and
    /// the time stamps in it: where, and when.
    coded: Vec<u8>,
    stamps: VecDeque<(usize, i64)>,
    /// How far into `coded` the end of its first picture was looked for.
    /// A loaded state looks again from the start.
    searched: usize,
    /// When the first picture shows, and whether the film has started or
    /// been stepped to it.
    first: Option<i64>,
    begun: bool,
    /// The sequence header for the next picture. After a jump nothing is
    /// cut off before a sequence header or a group.
    sequence: Vec<u8>,
    in_step: bool,
    /// The film was joined in an open group (ISO/IEC 11172-2, closed_gop):
    /// whether its first I or P picture came. The B pictures before the
    /// second one need a picture from the group before, and are left out.
    open: Option<bool>,
    /// When the current group's first picture shows, and when the last
    /// picture so far has been shown.
    group: i64,
    last: Option<i64>,
    waiting: VecDeque<Coded>,

    /// The sound not decoded yet and the frame decoded last, and the
    /// decoded sound: when its first sample is heard, whether that is a
    /// guess until a time stamp comes, how many samples came and how many
    /// are gone since, and the part of a sample.
    audio: Vec<u8>,
    frame: Vec<u8>,
    samples: VecDeque<(i16, i16)>,
    rate: u32,
    heard_from: Option<i64>,
    guessed: bool,
    decoded: u64,
    heard: u64,
    phase: u32,
    layer: LayerII,

    decoder: Decoder<i64>,
    /// The sequence header the decoder has, for a saved state.
    decoding: Vec<u8>,
    shown: Option<Picture>,
    /// Counts the pictures shown.
    pub serial: u64,
}

impl Film {
    pub fn new(key: u32) -> Film {
        Film {
            key,
            in_step: true,
            ..Film::default()
        }
    }

    /// Where the next bytes come from in the film.
    pub fn wants(&self) -> u64 {
        self.position + self.ahead() as u64
    }

    /// The bytes that have come and aren't taken yet.
    pub fn ahead(&self) -> usize {
        self.input.len() - self.taken
    }

    /// How far the film has been taken in.
    pub fn position(&self) -> u64 {
        self.position
    }

    /// Whether no more bytes are wanted: they ended, or `stop` is reached.
    pub fn fed(&self) -> bool {
        self.over || self.stop.is_some_and(|stop| self.wants() >= stop)
    }

    /// The bytes from `wants` on; none when the film has no more.
    pub fn feed(&mut self, bytes: &[u8]) {
        if bytes.is_empty() {
            self.over = true;
            return;
        }
        if self.taken > 0 {
            self.input.drain(..self.taken);
            self.taken = 0;
        }
        self.input.extend_from_slice(bytes);
        self.cut_at_stop();
    }

    /// Play only up to the byte `stop`, or to the end.
    pub fn stop_at(&mut self, stop: Option<u64>) {
        self.stop = stop;
        self.cut_at_stop();
    }

    fn cut_at_stop(&mut self) {
        if let Some(stop) = self.stop {
            let keep = stop.saturating_sub(self.position).min(self.ahead() as u64) as usize;
            self.input.truncate(self.taken + keep);
        }
    }

    /// Go on from the byte `at`. The picture stays until the first new one.
    pub fn jump(&mut self, at: u64) {
        let was = std::mem::take(self);
        *self = Film {
            key: was.key,
            position: at,
            stop: was.stop,
            system: was.system,
            streams: was.streams,
            video: was.video,
            in_step: at == 0,
            sequence: if at == 0 {
                Vec::new()
            } else {
                was.known.clone()
            },
            known: was.known,
            shown: was.shown,
            serial: was.serial,
            ..Film::default()
        };
    }

    /// What it is made of, in the driver's bits: 1 sound, 2 pictures, 0 if
    /// it is no film or not enough of it has come.
    pub fn kind(&self) -> u32 {
        match self.system {
            Some(true) => self.streams.1.map_or(0, |_| 1) | self.streams.0.map_or(0, |_| 2),
            Some(false) => 2,
            None => 0,
        }
    }

    /// Whether it is a system stream, as films with sound are.
    pub fn is_system(&self) -> bool {
        self.system == Some(true)
    }

    /// Finds out what the film is made of from its first bytes, as far as
    /// they have come. True once that is settled.
    pub fn look(&mut self) -> bool {
        let head = &self.input[self.taken..];
        if self.system.is_none() {
            self.system = match code_at(head, 0) {
                Some(PACK) => Some(true),
                Some(SEQUENCE_HEADER) => Some(false),
                _ => None,
            };
        }
        match self.system {
            // No film, unless its first bytes are still missing.
            None => return head.len() >= 4 || self.fed(),
            Some(false) => {
                let head = head[..head.len().min(PIECE)].to_vec();
                self.look_at_video(&head);
            }
            Some(true) => {
                let (mut streams, mut i, mut first) = (Streams::default(), 0, Vec::new());
                while let Some((part, n)) = streams.next(&head[i..], self.fed()) {
                    if let (Part::Video(_, data), true) = (part, first.is_empty()) {
                        first = data.to_vec();
                    }
                    i += n;
                    if streams.video.is_some() && streams.audio.is_some() {
                        break;
                    }
                }
                let both = streams.video.is_some() && streams.audio.is_some();
                self.streams = (streams.video, streams.audio);
                self.look_at_video(&first);
                return both || self.fed() || i >= LOOK;
            }
        }
        true
    }

    fn look_at_video(&mut self, data: &[u8]) {
        if let Some(s) = Some(data).filter(|d| code_at(d, 0) == Some(SEQUENCE_HEADER)) {
            self.header(s);
        }
    }

    /// The sequence header at the start of `region`.
    fn header(&mut self, region: &[u8]) {
        let Some(sequence) = Sequence::parse(region) else {
            return;
        };
        self.known = region[..region.len().min(LONGEST_HEADER)].to_vec();
        let code = sequence.frame_rate_code;
        let altered = code & fcode::ALTERED != 0;
        let rate = picture::rate(if altered { code & 7 } else { code });
        if let (Some((width, height)), Some(rate)) = (sequence.size(), rate) {
            self.video = Some(Video {
                width,
                height,
                rate,
                altered,
            });
        }
    }

    // The clock.

    /// The film's time at `now`.
    fn time_at(&self, now: u64) -> Option<i64> {
        let time = self.time?;
        let gone = if self.runs {
            now.saturating_sub(self.ticks)
        } else {
            0
        };
        Some(time + (gone as u128 * HZ as u128 / TICKS as u128) as i64)
    }

    /// The first tick at which the film's time is `time`.
    fn tick_of(&self, time: i64) -> Option<u64> {
        let ahead = (time - self.time?).max(0);
        Some(self.ticks + (ahead as u128 * TICKS as u128).div_ceil(HZ as u128) as u64)
    }

    /// Let the clock go on from `now`, or stand.
    pub fn run(&mut self, now: u64, runs: bool) {
        if self.runs != runs || self.time.is_none() {
            self.time = self.time_at(now);
            self.ticks = now;
            self.runs = runs;
            self.begun |= runs;
        }
    }

    /// Move the film and all it has waiting by `by`: a cut in its times.
    fn shift(&mut self, by: i64) {
        self.time = self.time.map(|t| t + by);
        self.last = self.last.map(|t| t + by);
        self.first = self.first.map(|t| t + by);
        self.group += by;
        self.waiting.iter_mut().for_each(|w| w.at += by);
        self.stamps.iter_mut().for_each(|s| s.1 += by);
        self.heard_from = self.heard_from.map(|t| t + by);
        self.decoder.held = self.decoder.held.map(|t| t + by);
    }

    /// Take in all that is due by `now`, and decode the pictures that show
    /// by then. True if more bytes are needed for that than have come
    /// (`feed`).
    pub fn advance(&mut self, now: u64) -> bool {
        if self.system.is_none() && !self.look() {
            return !self.fed();
        }
        let hungry = match self.system {
            Some(true) => self.take_packs(now),
            Some(false) => self.take_video(now),
            None => {
                // No film: nothing to play in it.
                self.position += self.ahead() as u64;
                self.input.clear();
                self.taken = 0;
                self.over = true;
                false
            }
        };
        self.sync(now);
        while self.waiting.len() > MOST_WAITING {
            self.decode_next();
        }
        hungry && !self.fed()
    }

    fn take_packs(&mut self, now: u64) -> bool {
        let mut streams = Streams {
            video: self.streams.0,
            audio: self.streams.1,
        };
        loop {
            let input = std::mem::take(&mut self.input);
            let whole = self.fed_with(input.len());
            let next = streams.next(&input[self.taken..], whole);
            let mut waits = false;
            match next {
                Some((Part::Pack(Some(due)), _)) => {
                    match self.due {
                        // The clock starts at the first pack.
                        None => self.time = Some(due),
                        Some(before) if due < before || due - before > CUT => {
                            self.shift(due - before);
                            // The end of the sound's last frame doesn't
                            // come any more.
                            self.audio.clear();
                        }
                        _ => {}
                    }
                    waits = self.time_at(now).is_some_and(|time| due > time);
                    if !waits {
                        self.due = Some(due);
                    }
                }
                // What comes before the first pack after a jump is cut off
                // from its time.
                Some((Part::Video(stamp, data), _)) if self.due.is_some() => {
                    if let Some(at) = stamp {
                        self.stamps.push_back((self.coded.len(), at));
                    }
                    self.coded.extend_from_slice(data);
                }
                Some((Part::Audio(stamp, data), _)) if self.due.is_some() => {
                    self.hear(stamp, data);
                }
                _ => {}
            }
            // A file can hold many films, each with its end. The end of the
            // one before can come first after a jump: Crime Patrol's places
            // are some bytes before it.
            let ends = matches!(next, Some((Part::End, _))) && self.due.is_some();
            let size = next.map(|(_, n)| n);
            self.input = input;
            self.streams = (streams.video, streams.audio);
            match size {
                Some(n) if !waits => {
                    self.taken += n;
                    self.position += n as u64;
                    if ends {
                        self.over = true;
                        self.input.truncate(self.taken);
                    }
                }
                Some(_) => return false,
                None => {
                    if whole {
                        self.position += self.ahead() as u64;
                        self.taken = self.input.len();
                        self.cut_pictures(true);
                    }
                    return true;
                }
            }
            self.cut_pictures(false);
        }
    }

    /// `fed`, with the input's bytes, `len` of them, out of place.
    fn fed_with(&self, len: usize) -> bool {
        let wants = self.position + (len - self.taken) as u64;
        self.over || self.stop.is_some_and(|stop| wants >= stop)
    }

    fn take_video(&mut self, now: u64) -> bool {
        // The clock starts with the first picture.
        while self
            .last
            .zip(self.time_at(now))
            .is_none_or(|(last, time)| last - STREAM_LEAD <= time)
        {
            let n = self.ahead().min(PIECE);
            if n == 0 {
                if self.fed() {
                    self.cut_pictures(true);
                }
                return true;
            }
            self.coded
                .extend_from_slice(&self.input[self.taken..self.taken + n]);
            self.taken += n;
            self.position += n as u64;
            self.cut_pictures(false);
            if self.time.is_none() {
                self.time = self.waiting.iter().map(|w| w.at).min();
            }
        }
        false
    }

    /// The program hasn't brought the next bytes by `now`: the clock waits
    /// for them once the film can't go on.
    pub fn hold(&mut self, now: u64) {
        let limit = match self.system {
            Some(true) => self.due.map(|due| due + PATIENCE),
            _ => self.last,
        };
        match (self.time_at(now), limit) {
            (Some(time), Some(limit)) if time > limit => {
                self.time = Some(limit);
                self.ticks = now;
            }
            // Not started: it starts when they come.
            (None, _) => self.ticks = now,
            _ => {}
        }
    }

    /// When all of the film has been seen and heard, if all of it has come:
    /// a tick of the machine's.
    pub fn ends_at(&self) -> Option<u64> {
        if !self.fed() || self.ahead() > 0 {
            return None;
        }
        let sound = self.sample_at(self.decoded).filter(|_| self.decoded > 0);
        let end = self.last.into_iter().chain(sound).max();
        // Nothing in it that plays.
        Some(end.and_then(|end| self.tick_of(end)).unwrap_or(self.ticks))
    }

    // The pictures.

    /// Cut the whole pictures off the video that has come; `all`, the last
    /// one too, which no start code ends.
    fn cut_pictures(&mut self, all: bool) {
        let mut done = 0;
        // Whether a picture waits for its end.
        let mut waits = false;
        while let Some(start) = next_boundary(&self.coded, done) {
            let from = self.searched.max(start + 4);
            let end = match next_boundary(&self.coded, from) {
                Some(end) => end,
                None if all => self.coded.len(),
                None => {
                    done = start;
                    waits = self.coded.len() - start <= MOST_CODED;
                    break;
                }
            };
            done = end;
            match self.coded[start + 3] {
                SEQUENCE_HEADER => {
                    let region = self.coded[start..end].to_vec();
                    self.header(&region);
                    self.sequence = region;
                    self.in_step = true;
                }
                GROUP => {
                    // Its first picture shows after the last one, unless a
                    // time stamp says otherwise.
                    self.group = self.last.unwrap_or(self.group);
                    let closed = self.coded.get(start + 7).is_some_and(|b| b & 0x40 != 0);
                    self.open = (self.last.is_none() && !closed).then_some(false);
                    self.in_step = true;
                }
                PICTURE => self.cut_picture(start, end),
                _ => {}
            }
        }
        // Bytes that no picture starts in are of no use. The last three may
        // be the start of a start code.
        let searched = self.coded.len().saturating_sub(3);
        if !waits {
            done = done.max(searched);
        }
        if done > 0 {
            self.coded.drain(..done);
            // A stamp from before is for the first picture that is left:
            // the last one, if there are more.
            for stamp in &mut self.stamps {
                stamp.0 = stamp.0.saturating_sub(done);
            }
            while self.stamps.get(1).is_some_and(|s| s.0 == 0) {
                self.stamps.pop_front();
            }
        }
        self.searched = searched.saturating_sub(done);
    }

    fn cut_picture(&mut self, start: usize, end: usize) {
        // A stamp is for the first picture that starts after it.
        let mut stamp = None;
        while let Some(&(at, time)) = self.stamps.front().filter(|s| s.0 <= start) {
            debug_assert!(at <= start);
            stamp = Some(time);
            self.stamps.pop_front();
        }
        let region = &self.coded[start..end];
        let (Some(video), Some(n), true) = (
            self.video,
            picture::temporal_reference(region),
            self.in_step,
        ) else {
            return;
        };
        if let Some(time) = stamp {
            self.group = time - video.time(n as i64);
        }
        if let Some(anchor) = self.open {
            // The picture's type: 3 is a B picture.
            if region.get(5).is_some_and(|b| b >> 3 & 7 == 3) {
                return;
            }
            self.open = (!anchor).then_some(true);
        }
        let at = self.group + video.time(n as i64);
        self.last = self.last.max(Some(self.group + video.time(n as i64 + 1)));
        self.first = Some(self.first.map_or(at, |first| first.min(at)));
        // The decoder wants the start code after the last slice.
        let mut data = region.to_vec();
        data.extend([0, 0, 1, PICTURE]);
        let sequence = std::mem::take(&mut self.sequence);
        self.waiting.push_back(Coded { at, sequence, data });
    }

    fn decode_next(&mut self) {
        let Some(coded) = self.waiting.pop_front() else {
            return;
        };
        if !coded.sequence.is_empty() {
            self.decoder.sequence = Sequence::parse(&coded.sequence);
            self.decoding = coded.sequence;
        }
        let (key, altered) = (self.key, self.video.is_some_and(|v| v.altered));
        let mend = |t: u16, f: u8| if altered { fcode::mend(key, t, f) } else { f };
        if let Some((_, frame)) = self.decoder.picture(&coded.data, coded.at, mend) {
            self.show(&frame);
        }
    }

    fn show(&mut self, frame: &FrameBuffer) {
        self.shown = Some(picture_of(frame));
        self.serial += 1;
    }

    /// Decode up to the picture that shows at `now`.
    pub fn sync(&mut self, now: u64) {
        let Some(time) = self.time_at(now) else {
            return;
        };
        while self.waiting.iter().any(|w| w.at <= time) {
            self.decode_next();
        }
        if self.decoder.held.is_some_and(|at| at <= time)
            && let Some((_, frame)) = self.decoder.take_held()
        {
            self.show(&frame);
        }
    }

    /// The picture last shown.
    pub fn picture(&self) -> Option<&Picture> {
        self.shown.as_ref()
    }

    /// Let go of the picture: another film has the screen.
    pub fn hide(&mut self) {
        self.shown = None;
        self.serial += 1;
    }

    /// Move the standing clock on by a picture, or to the first one. False
    /// if more bytes are needed to do it.
    pub fn step(&mut self, now: u64) -> bool {
        while self.first.is_none() {
            if self.advance(now) {
                return false;
            }
            if self.fed() && self.ahead() == 0 {
                break;
            }
            self.time = self.time.map(|time| time + HZ / 10);
        }
        if let (Some(time), Some(first), Some(video)) = (self.time, self.first, self.video) {
            let next = if self.begun {
                time + video.time(1)
            } else {
                first
            };
            self.time = Some(next.max(time));
        }
        self.begun = true;
        true
    }

    // The sound.

    fn hear(&mut self, stamp: Option<i64>, data: &[u8]) {
        if self.heard_from.is_none() {
            // After a jump the first bytes may have no time stamp: they
            // are heard when their pack is due, until one says better.
            self.heard_from = stamp.or(self.due);
            self.guessed = stamp.is_none();
        } else if let Some(at) = stamp {
            // It is for the first frame that starts in these bytes, after
            // the one whose end they bring.
            let begun = self.rate > 0 && !self.audio.is_empty();
            let before = self.decoded + if begun { sound::SAMPLES } else { 0 };
            let from = at - before as i64 * HZ / self.rate.max(1) as i64;
            let astray = from - self.heard_from.unwrap_or(from);
            if self.guessed || (-CUT..-ASTRAY).contains(&astray) {
                self.heard_from = Some(from);
            } else if (ASTRAY + 1..=CUT).contains(&astray) {
                // Sound is missing before this. What came before the gap
                // keeps its time.
                let missing = astray * self.rate as i64 / HZ;
                self.samples
                    .extend(std::iter::repeat_n((0, 0), missing as usize));
                self.decoded += missing as u64;
            }
            self.guessed = false;
        }
        self.audio.extend_from_slice(data);
        // `next` is the place right after a frame.
        let (mut i, mut next) = (0, 0);
        while i + 4 <= self.audio.len() {
            let Some(h) = sound::header(&self.audio[i..]) else {
                if i == next && sound::took_the_next(&self.frame, &self.audio[i..]) {
                    self.audio.insert(i, 0xFF);
                    continue;
                }
                i += 1;
                continue;
            };
            if i + h.len > self.audio.len() {
                break;
            }
            self.frame = self.audio[i..i + h.len].to_vec();
            let pcm = self.decode_frame();
            self.decoded += pcm.len() as u64;
            self.samples.extend(pcm);
            i += h.len;
            next = i;
        }
        self.audio.drain(..i);
        // Nobody listens.
        let most = 4 * self.rate as usize;
        self.forget(self.samples.len().saturating_sub(most));
    }

    /// The samples of `frame`, the next one of the sound.
    fn decode_frame(&mut self) -> Vec<(i16, i16)> {
        let mut pcm = Vec::new();
        if let Decoded::Changed(_) = self.layer.decode(&self.frame, &mut pcm) {
            self.layer = LayerII::default();
            self.layer.decode(&self.frame, &mut pcm);
        }
        let Some((rate, channels)) = self.layer.format() else {
            return Vec::new();
        };
        self.rate = rate;
        let sample = |b: &[u8]| i16::from_le_bytes([b[0], b[1]]);
        pcm.chunks_exact(2 * channels as usize)
            .map(|f| (sample(f), sample(&f[f.len() - 2..])))
            .collect()
    }

    /// When the sample `n` of the sound is heard.
    fn sample_at(&self, n: u64) -> Option<i64> {
        Some(self.heard_from? + n as i64 * HZ / self.rate.max(1) as i64)
    }

    /// Whether it has no sound to give now.
    pub fn is_silent(&self) -> bool {
        !self.runs || self.samples.is_empty()
    }

    /// The sound of the time up to `now`, added to `out`, whose last frame
    /// is the one at `now`.
    pub fn sound(&mut self, now: u64, out: &mut [(f32, f32)]) {
        let Some(time) = self.time_at(now).filter(|_| !self.is_silent()) else {
            return;
        };
        let Some(next) = self.sample_at(self.heard) else {
            return;
        };
        // It starts when the film's clock says so, and then goes on
        // without a gap: a frame's rounding isn't one.
        let starts = time - out.len() as i64 * HZ / RATE as i64;
        let silent = match (next - starts) * RATE as i64 / HZ {
            0..=441 if self.heard > 0 => 0,
            frames => frames.clamp(0, out.len() as i64) as usize,
        };
        let step = (((self.rate as u64) << 16) / RATE as u64) as u32;
        // Late by more than a tenth of a second: the film went on without
        // it, as while a program was late with its bytes.
        if starts - next > HZ / 10 {
            let late = ((starts - next) * self.rate as i64 / HZ) as usize;
            self.forget(late);
        }
        for frame in &mut out[silent..] {
            let Some(&a) = self.samples.front() else {
                break;
            };
            let b = self.samples.get(1).copied().unwrap_or(a);
            let part = self.phase as f32 / 65536.0;
            let mix = |a: i16, b: i16| a as f32 + (b as f32 - a as f32) * part;
            frame.0 += mix(a.0, b.0);
            frame.1 += mix(a.1, b.1);
            self.phase += step;
            self.forget((self.phase >> 16) as usize);
            self.phase &= 0xFFFF;
        }
    }

    fn forget(&mut self, samples: usize) {
        let n = samples.min(self.samples.len());
        self.samples.drain(..n);
        self.heard += n as u64;
    }
}

/// A decoded frame's visible pixels, in the colours of ITU-R BT.601.
fn picture_of(frame: &FrameBuffer) -> Picture {
    let (width, height) = (frame.width, frame.height);
    let (yw, cw) = (frame.y.width(), frame.cb.width());
    let (y, cb, cr) = (frame.y.samples(), frame.cb.samples(), frame.cr.samples());
    let mut rgb = Vec::with_capacity(width * height);
    for row in 0..height {
        for col in 0..width {
            let c = (row / 2) * cw + col / 2;
            let l = 76309 * (y[row * yw + col] as i32 - 16) + 32768;
            let (u, v) = (cb[c] as i32 - 128, cr[c] as i32 - 128);
            rgb.push(
                [l + 104597 * v, l - 25675 * u - 53279 * v, l + 132201 * u]
                    .map(|c| (c >> 16).clamp(0, 255) as u8),
            );
        }
    }
    Picture { width, height, rgb }
}

fn save_frame(frame: &Option<FrameBuffer>, w: &mut Writer) {
    let size = frame.as_ref().map_or((0, 0), |f| (f.width, f.height));
    size.save(w);
    if let Some(f) = frame {
        for plane in [&f.y, &f.cb, &f.cr] {
            w.bytes(plane.samples());
        }
    }
}

fn load_frame(r: &mut Reader) -> Result<Option<FrameBuffer>> {
    let mut size = (0usize, 0usize);
    size.load(r)?;
    let (width, height) = size;
    if width == 0 {
        return Ok(None);
    }
    if width > 1024 || height > 1024 {
        let what = format!("a film of {width}x{height}");
        return Err(rust_dos_savestate::StateError::Invalid(what));
    }
    // MPEG-1's one chroma format.
    let mut f = FrameBuffer::new(width, height, ChromaFormat::Yuv420);
    for plane in [&mut f.y, &mut f.cb, &mut f.cr] {
        let (w, h) = (plane.width(), plane.height());
        for row in 0..h {
            let from = r.take(w)?;
            plane.row_span_mut(0, row, w).copy_from_slice(from);
        }
    }
    Ok(Some(f))
}

impl State for Film {
    fn save(&self, w: &mut Writer) {
        self.key.save(w);
        self.input[self.taken..].to_vec().save(w);
        self.position.save(w);
        self.over.save(w);
        self.stop.save(w);
        self.system.save(w);
        self.streams.save(w);
        self.time.save(w);
        self.ticks.save(w);
        self.runs.save(w);
        self.due.save(w);
        self.video.save(w);
        self.known.save(w);
        self.coded.save(w);
        self.stamps.save(w);
        self.sequence.save(w);
        self.in_step.save(w);
        self.open.save(w);
        self.group.save(w);
        self.last.save(w);
        self.first.save(w);
        self.begun.save(w);
        self.waiting.save(w);
        self.audio.save(w);
        self.frame.save(w);
        self.samples.save(w);
        self.rate.save(w);
        self.heard_from.save(w);
        self.guessed.save(w);
        self.decoded.save(w);
        self.heard.save(w);
        self.phase.save(w);
        self.decoding.save(w);
        self.decoder.held.save(w);
        save_frame(&self.decoder.past, w);
        save_frame(&self.decoder.future, w);
        let size = self.shown.as_ref().map(|p| (p.width, p.height));
        size.save(w);
        if let Some(p) = &self.shown {
            w.bytes(p.rgb.as_flattened());
        }
    }

    fn load(&mut self, r: &mut Reader) -> Result<()> {
        let serial = self.serial + 1;
        *self = Film {
            serial,
            ..Film::default()
        };
        self.key.load(r)?;
        self.input.load(r)?;
        self.position.load(r)?;
        self.over.load(r)?;
        self.stop.load(r)?;
        self.system.load(r)?;
        self.streams.load(r)?;
        self.time.load(r)?;
        self.ticks.load(r)?;
        self.runs.load(r)?;
        self.due.load(r)?;
        self.video.load(r)?;
        self.known.load(r)?;
        self.coded.load(r)?;
        self.stamps.load(r)?;
        self.sequence.load(r)?;
        self.in_step.load(r)?;
        self.open.load(r)?;
        self.group.load(r)?;
        self.last.load(r)?;
        self.first.load(r)?;
        self.begun.load(r)?;
        self.waiting.load(r)?;
        self.audio.load(r)?;
        self.frame.load(r)?;
        self.samples.load(r)?;
        self.rate.load(r)?;
        self.heard_from.load(r)?;
        self.guessed.load(r)?;
        self.decoded.load(r)?;
        self.heard.load(r)?;
        self.phase.load(r)?;
        // A frame's sound reaches into the next one.
        self.decode_frame();
        self.decoding.load(r)?;
        self.decoder.sequence = Sequence::parse(&self.decoding);
        self.decoder.held.load(r)?;
        self.decoder.past = load_frame(r)?;
        self.decoder.future = load_frame(r)?;
        let mut size: Option<(usize, usize)> = None;
        size.load(r)?;
        if let Some((width, height)) = size {
            let bytes = r.take(width.saturating_mul(height).saturating_mul(3))?;
            let rgb = bytes.as_chunks::<3>().0.to_vec();
            self.shown = Some(Picture { width, height, rgb });
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sample;

    /// B pictures that need the group before the place a film goes on from
    /// are left out.
    #[test]
    fn an_open_group_starts_with_its_i_picture() {
        let one = sample::coded(&[sample::flat(32, 32, 90)], 1);
        let find = |code: u8| one.windows(4).position(|w| w == [0, 0, 1, code]).unwrap();
        let (group, first) = (find(GROUP), find(PICTURE));
        let kept = |closed: u8| {
            let mut coded = one[..first].to_vec();
            coded[group + 7] = coded[group + 7] & !0x40 | closed << 6;
            for (n, kind) in [(2, 1), (0, 3), (1, 3), (5, 2), (3, 3), (4, 3)] {
                // Its number, type, and f_codes of 7.
                let bits: u32 = n << 22 | kind << 19 | 3;
                coded.extend([0, 0, 1, PICTURE]);
                coded.extend(bits.to_be_bytes());
                coded.extend([0xB8, 0, 0, 0]);
            }
            let mut film = Film::new(0);
            film.coded = coded;
            film.cut_pictures(true);
            let kept = film.waiting.iter();
            kept.map(|w| picture::temporal_reference(&w.data).unwrap())
                .collect::<Vec<_>>()
        };
        assert_eq!(kept(1), [2, 0, 1, 5, 3, 4]);
        assert_eq!(kept(0), [2, 5, 3, 4]);
    }
}
