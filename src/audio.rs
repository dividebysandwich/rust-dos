use crate::bus::Bus;

/// Where the mixed output goes: the SDL window's sound device, the null
/// output, or the browser's. Samples are 44.1 kHz stereo, interleaved.
pub trait AudioOutput {
    /// What plays it, for whoever reads a measurement: the SDL driver's
    /// name (`wasapi`, `alsa`, `dummy`...), `null` or `browser`.
    fn name(&self) -> &str;
    /// Stereo frames queued and not played yet.
    fn queued_frames(&self) -> usize;
    /// Queue samples behind those waiting.
    fn queue(&mut self, samples: &[i16]) -> Result<(), String>;
    /// The frames to keep queued when the next video frame's sound comes:
    /// enough that the device doesn't run dry while it waits, and no more,
    /// as each is latency.
    fn target_frames(&self) -> usize;
    /// Take on the sizes of `[mixer]`'s `blocksize` and `prebuffer`. Only
    /// the rust-dos program's sound device has them: the libretro
    /// frontend and the browser buffer the sound themselves.
    fn set_buffer(&mut self, _buffer: AudioBuffer) -> Result<(), String> {
        Ok(())
    }
}

/// What the rust-dos program plays its sound on (`[mixer]`'s
/// `audio_output`, `--audio-output`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum OutputChoice {
    /// SDL's sound device, or the null output in a headless run where
    /// `SDL_AUDIO_DRIVER` doesn't name a driver.
    #[default]
    Auto,
    /// SDL's sound device, headless or not.
    Sdl,
    /// The null output: no SDL audio at all.
    Null,
}

impl OutputChoice {
    pub fn parse(s: &str) -> Option<Self> {
        match s.trim().to_ascii_lowercase().as_str() {
            "auto" => Some(OutputChoice::Auto),
            "sdl" => Some(OutputChoice::Sdl),
            "null" => Some(OutputChoice::Null),
            _ => None,
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            OutputChoice::Auto => "auto",
            OutputChoice::Sdl => "sdl",
            OutputChoice::Null => "null",
        }
    }

    /// Whether to try SDL's sound device at all. A run with no window
    /// has nobody listening, so it stays off the host's speakers, unless
    /// `SDL_AUDIO_DRIVER` asks for a driver by name: that is how a timing
    /// run asks for a real device, and how SDL's own drivers are tested.
    pub fn wants_sdl(self, headless: bool, driver_named: bool) -> bool {
        match self {
            OutputChoice::Auto => !headless || driver_named,
            OutputChoice::Sdl => true,
            OutputChoice::Null => false,
        }
    }
}

/// How much sound waits for the host's sound device (`[mixer]`'s
/// `blocksize` and `prebuffer`), each frame of it latency: the device's
/// own buffer, and the queue kept on top of it for a video frame that
/// comes late. Less is heard sooner, but a busy host may then run the
/// device dry, which crackles.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct AudioBuffer {
    /// The sound device's buffer, in frames (`BLOCKSIZES`).
    pub blocksize: u16,
    /// The queue on top of it, in milliseconds (`PREBUFFERS`).
    pub prebuffer: u16,
}

impl Default for AudioBuffer {
    fn default() -> Self {
        Self { blocksize: 512, prebuffer: 20 }
    }
}

/// The device buffers to choose from, in frames: SDL's take powers of two.
pub const BLOCKSIZES: [u16; 5] = [128, 256, 512, 1024, 2048];

/// The queues to choose from, in milliseconds.
pub const PREBUFFERS: [u16; 8] = [5, 10, 15, 20, 25, 30, 40, 50];

impl AudioBuffer {
    /// The milliseconds `frames` play for at the mixer's rate.
    pub fn millis(frames: usize) -> f64 {
        frames as f64 * 1000.0 / crate::opl::RATE as f64
    }

    /// `prebuffer` in frames of a device playing `rate` frames a second.
    pub fn prebuffer_frames(self, rate: usize) -> usize {
        rate * self.prebuffer as usize / 1000
    }
}

/// A `blocksize` setting: one of `BLOCKSIZES`.
pub fn parse_blocksize(value: &str) -> Result<u16, String> {
    value
        .trim()
        .parse::<u16>()
        .ok()
        .filter(|n| BLOCKSIZES.contains(n))
        .ok_or_else(|| format!("invalid blocksize '{}' (128, 256, 512, 1024 or 2048)", value.trim()))
}

/// A `prebuffer` setting, in milliseconds: one of `PREBUFFERS`, with or
/// without "ms".
pub fn parse_prebuffer(value: &str) -> Result<u16, String> {
    let number = value.trim().trim_end_matches("ms").trim_end();
    number
        .parse::<u16>()
        .ok()
        .filter(|n| PREBUFFERS.contains(n))
        .ok_or_else(|| format!("invalid prebuffer '{}' (5, 10, 15, 20, 25, 30, 40 or 50 ms)", value.trim()))
}

/// The BEL character's beep: 200 ms of 880 Hz, mixed into the output.
pub fn play_sdl_beep(bus: &mut Bus) {
    bus.audio_catch_up();
    bus.beep_frames = crate::opl::RATE / 5;
}

/// How far the resampling in `Feed` stretches or squeezes the sound to
/// bring the queue back to its target: by half the queue's distance from
/// it a second, and at most half a percent, about a twelfth of a semitone.
const MAX_DRIFT: f64 = 0.005;
const DRIFT_PER_SECOND: f64 = 0.5;

/// What `pump_audio` keeps between video frames to hold the device's queue
/// at its target. Emulated time follows the wall clock, but not exactly
/// the sound device's clock, and a slow frame brings the sound of several.
/// Sound that comes too late for the target is dropped at once, and a
/// queue that drifts away from it is brought back by playing the sound a
/// little faster or slower. The sound handed on for recordings stays as
/// it was.
#[derive(Clone, Debug)]
pub struct Feed {
    /// The queue's level when the sound comes, averaged over a few frames;
    /// none after the queue was padded or sound dropped.
    level: Option<f64>,
    /// Frames of input per frame of output: 1 unless drifting back to the
    /// target.
    step: f64,
    /// Where in the new sound the next output frame is, in frames: -1 to 0
    /// is between the last frame of the previous sound and the first.
    pos: f64,
    last: (i16, i16),
    /// Frames kept queued on top of the device's target since the host
    /// ran it dry (`GROWTH_MS`), and the frames of sound handed on since
    /// it last did or the queue last shrank.
    extra: usize,
    calm: usize,
    /// The device has played sound since the start or the last wait, and
    /// whether the last pump found it dry.
    playing: bool,
    dry: bool,
    /// Of `extra`, what the count of the stalls gives (`GROWTH_MS`). The
    /// rest is for the length of one, and goes sooner.
    steps: usize,
    /// When the last pump was, and the frames it left queued.
    left: Option<(web_time::Instant, usize)>,
    /// The emulated time that the machine is about to catch up with the
    /// wall clock (`Pacer::sound_due`), whose sound comes at once: what a
    /// queue found dry doesn't need silence for.
    pub due: std::time::Duration,
    /// The sound handed over in the middle of the frame (`pump_early`),
    /// for the frame's `pump_audio` to return.
    early: Vec<i16>,
    /// The last pump left less than half the target queued, or less than
    /// `blocksize` and `prebuffer` ask for. Not less than the whole target:
    /// what the queue grew by is there for stalls to use, and takes long to
    /// come back. GLQuake's batches were slowed for 10 seconds after a load
    /// while 50 to 80 ms were queued.
    pub low: bool,
    /// The frames of silence since the machine last made a sound.
    pub(crate) silent: usize,
    /// The batches slowed down so that their sound comes in time.
    pub held: crate::soundguard::Held,
}

/// After a pump that finds the queue dry, the queue is kept this much
/// longer, up to `MOST_GROWTH_MS` more than its target: a host that held
/// the frame loop up once (the thread woke late from its sleep, another
/// program took the processor) is likely to again, and each time the sound
/// gaps. Silence fills the queue up to the longer target at once, in the
/// gap that is there anyway. After `CALM_SECONDS` of the machine's sound
/// with sound queued all along, it shrinks by `SHRINK_MS`, which the
/// resampling takes out of the queue little by little. The time counts in
/// frames of sound, as the pumps come at the video mode's refresh rate:
/// 3,600 of them are 51 seconds at 70 Hz. So a quiet host keeps the
/// latency `blocksize` and `prebuffer` set, and a busy one trades a few
/// milliseconds of it for sound without gaps.
const GROWTH_MS: usize = 10;
const MOST_GROWTH_MS: usize = 60;
const CALM_SECONDS: usize = 60;
/// The queue also grows at once by what it was short of to last the stall
/// that ran it dry. The stalls of a load come within seconds of each other
/// and are about as long: Grom's first level starts with frames of 50 to
/// 100 ms, and at 10 ms more after each, its first dialogue had two or three
/// gaps before the queue lasted one (#4986). That part goes after
/// `QUICK_CALM_SECONDS` for each `SHRINK_MS`, so the longer latency of one
/// stall is over within about a minute.
const QUICK_CALM_SECONDS: usize = 10;
/// The least sound a pump that found the queue dry leaves in it, silence
/// included: with less, a machine that runs slower than the wall clock for
/// a while would gap at every pump.
const DRY_LEAST_MS: usize = 20;
/// How long after the last pump a batch hands over its sound so far
/// (`pump_early`). Chosen: a third of the default queue, and longer than
/// the frames of a host that keeps up take.
const EARLY_AFTER: std::time::Duration = std::time::Duration::from_millis(10);
/// How far the queue may stand above its target before the oldest sound is
/// dropped: two frames, and the emulated time that a batch catches up at
/// most after a slow frame (`timer::MAX_LAG`), whose sound the listener
/// hasn't heard yet. The resampling takes 5 ms a second of it out.
const MOST_ABOVE_MS: usize = 33 + crate::timer::MAX_LAG.as_millis() as usize;
/// More than `STEER_FROM_MS`: a smaller step leaves the queue inside the
/// band `steer` lets be, and its latency stays where it was.
const SHRINK_MS: usize = 10;
const _: () = assert!(SHRINK_MS > STEER_FROM_MS);
/// How far the queue's average strays from its target before `steer`
/// starts bringing it back.
const STEER_FROM_MS: usize = 5;

impl Default for Feed {
    fn default() -> Self {
        Self {
            level: None,
            step: 1.0,
            pos: 0.0,
            last: (0, 0),
            extra: 0,
            calm: 0,
            playing: false,
            dry: false,
            steps: 0,
            left: None,
            due: std::time::Duration::ZERO,
            early: Vec::new(),
            low: false,
            silent: usize::MAX,
            held: Default::default(),
        }
    }
}

impl Feed {
    /// The frames kept queued on top of the device's target.
    pub fn extra_frames(&self) -> usize {
        self.extra
    }

    /// Whether the machine made a sound in the last second.
    pub fn sounding(&self) -> bool {
        self.silent < crate::opl::RATE as usize
    }

    /// Whether the last pump was `EARLY_AFTER` or longer before `now`, so
    /// that a batch still running should hand over its sound so far.
    pub fn early_due(&self, now: web_time::Instant) -> bool {
        self.left
            .is_some_and(|(at, _)| now.saturating_duration_since(at) >= EARLY_AFTER)
    }

    /// The device started over with an empty queue, as a new block size
    /// opens it again: its first pump finds it dry with no stall of the
    /// host, as after a wait.
    pub fn restart(&mut self) {
        self.playing = false;
        self.dry = false;
        self.left = None;
    }

    /// A pump found `queued` frames waiting and brought `frames` of
    /// sound, `idle` while the machine waits. The queue grows at the
    /// first dry pump of a stretch after the device played sound, by
    /// `GROWTH_MS` and the frames it was `short` of, and shrinks when calm.
    fn looked(&mut self, queued: usize, frames: usize, idle: bool, rate: usize, short: usize) {
        if idle {
            // The device may run out while nothing runs: no stall of the
            // host, and the next sound starts it again.
            self.restart();
            return;
        }
        if queued == 0 {
            if self.playing && !self.dry {
                let most = rate * MOST_GROWTH_MS / 1000;
                let step = rate * GROWTH_MS / 1000;
                self.steps = (self.steps + step).min(most);
                self.extra = (self.extra + step + short).min(most);
            }
            self.dry = true;
            self.calm = 0;
            return;
        }
        self.playing = true;
        self.dry = false;
        self.calm += frames;
        let shrunk = self.extra.saturating_sub(rate * SHRINK_MS / 1000);
        if self.extra > self.steps {
            if self.calm >= rate * QUICK_CALM_SECONDS {
                self.calm = 0;
                self.extra = shrunk.max(self.steps);
            }
        } else if self.calm >= rate * CALM_SECONDS {
            self.calm = 0;
            self.extra = shrunk;
            self.steps = shrunk;
        }
    }

    /// The resampling toward `target` for a queue of `queued` frames:
    /// starting when the average strays more than 5 ms from it, ending
    /// when it is back within about a millisecond.
    fn steer(&mut self, queued: usize, target: usize, rate: usize) {
        let level = self.level.map_or(queued as f64, |level| level + (queued as f64 - level) * 0.05);
        self.level = Some(level);
        let off = (level - target as f64) / rate as f64;
        let from = STEER_FROM_MS as f64 / 1000.0;
        if off.abs() > from || (self.step != 1.0 && off.abs() > 0.001) {
            self.step = 1.0 + (off * DRIFT_PER_SECOND).clamp(-MAX_DRIFT, MAX_DRIFT);
        } else {
            self.stop_drifting();
        }
    }

    /// Back to the sound as it is, on a whole frame.
    fn stop_drifting(&mut self) {
        self.step = 1.0;
        self.pos = self.pos.round();
    }

    /// Append `input` (stereo, interleaved) to `out`, resampled by `step`
    /// with linear interpolation. The last input frame waits for the next
    /// call, which interpolates from it; at a step of 1 on a whole frame,
    /// the sound goes as it is.
    fn resample(&mut self, input: &[i16], out: &mut Vec<i16>) {
        let frames = input.len() / 2;
        if frames == 0 {
            return;
        }
        let frame = |i: isize| if i < 0 { self.last } else { (input[i as usize * 2], input[i as usize * 2 + 1]) };
        if self.step == 1.0 && self.pos.fract() == 0.0 {
            if self.pos < 0.0 {
                out.extend_from_slice(&[self.last.0, self.last.1]);
            }
            out.extend_from_slice(input);
            self.last = frame(frames as isize - 1);
            self.pos = 0.0;
            return;
        }
        let lerp = |a: i16, b: i16, t: f64| (a as f64 + (b as f64 - a as f64) * t).round() as i16;
        let mut pos = self.pos;
        while pos < (frames - 1) as f64 {
            let i = pos.floor();
            let (t, i) = (pos - i, i as isize);
            let (a, b) = (frame(i), frame(i + 1));
            out.push(lerp(a.0, b.0, t));
            out.push(lerp(a.1, b.1, t));
            pos += self.step;
        }
        self.last = frame(frames as isize - 1);
        self.pos = pos - frames as f64;
    }
}

/// Hand the audio rendered since the last call to the host: the output
/// device, which gets silence while the mixer is muted, and the debug
/// server's audio stream. Called once per video frame; `idle` while the
/// machine waits (paused, or in the settings window), when the device
/// running dry isn't an underrun. Returns the samples, for recordings,
/// which the mute leaves alone. `Bus::audio_underruns` counts the calls that
/// find the queue empty, and `Bus::host_frames` what happened around them.
pub fn pump_audio(bus: &mut Bus, idle: bool) -> Vec<i16> {
    let samples = pump(bus, idle, false);
    let mut early = std::mem::take(&mut bus.audio_feed.early);
    if early.is_empty() {
        return samples;
    }
    early.extend(samples);
    early
}

/// Hand over the sound of the frame so far, in the middle of a batch that
/// takes the host long: the device would otherwise wait for the whole
/// batch. The frame's `pump_audio` hands over the rest and returns both.
pub fn pump_early(bus: &mut Bus) {
    let samples = pump(bus, false, true);
    bus.audio_feed.early.extend(samples);
}

/// `pump_audio`, or `pump_early` when `early`: the samples handed over.
fn pump(bus: &mut Bus, idle: bool, early: bool) -> Vec<i16> {
    bus.host_frames.set_idle(idle);
    bus.audio_catch_up();
    let samples: Vec<i16> = bus.audio_out.drain(..).collect();
    let peak = samples.iter().map(|s| s.unsigned_abs()).max().unwrap_or(0);
    bus.audio_peak = bus.audio_peak.max(peak);
    if let Some(device) = &mut bus.audio_device {
        let feed = &mut bus.audio_feed;
        let queued = device.queued_frames();
        let rate = crate::opl::RATE as usize;
        // While the machine waits on the settings window's Mixer page,
        // the device gets the preview of the sources' last seconds, up to
        // its target, in place of the silence: recordings don't.
        let preview = if idle && bus.mixer.play_preview {
            let want = (device.target_frames() + feed.extra).saturating_sub(queued);
            bus.mixer.preview(want)
        } else {
            None
        };
        let played = preview.as_deref().unwrap_or(&samples);
        let frames = played.len() / 2;
        // How much longer the time since the last pump was than the sound
        // it left.
        let short = feed.left.take().map_or(0, |(at, after)| {
            let played = at.elapsed().as_secs_f64() * rate as f64;
            (played as usize).saturating_sub(after)
        });
        feed.looked(queued, frames, idle, rate, short);
        let target = device.target_frames() + feed.extra;
        // Run dry: silence up to the target, less the sound that is about
        // to come as emulated time catches up. Silence in its place would
        // make the gap longer, and leave no room in the queue for it. A
        // queue that is low but still playing gets none, as silence there
        // would be a gap: the sound coming now keeps it going, and the
        // sound of a slow frame comes with the frame after it.
        let mut pad = 0;
        if queued == 0 && preview.is_none() {
            let due = (feed.due.as_secs_f64() * rate as f64) as usize;
            let least = (rate * DRY_LEAST_MS / 1000).min(target);
            pad = target.saturating_sub(due).max(least.saturating_sub(frames));
            if !idle {
                bus.audio_underruns += 1;
            }
        }
        // More sound beyond the target than a slow frame leaves: the oldest
        // is too late, and goes, down to a frame's. The sound rather than
        // silence fills the queue back up.
        let mut drop = 0;
        if queued + pad + frames > target + rate * MOST_ABOVE_MS / 1000 {
            let keep = (target + frames.min(rate / 60)).saturating_sub(queued);
            drop = frames - frames.min(keep);
            pad = keep - (frames - drop);
        }
        if pad > 0 || drop > 0 {
            feed.level = None;
            feed.stop_drifting();
        } else if !early {
            // The level the sound of whole frames comes at.
            let handed = feed.early.len() / 2;
            feed.steer(queued.saturating_sub(handed), target, rate);
        }
        let mut out = vec![0; pad * 2];
        feed.resample(&played[drop * 2..], &mut out);
        if bus.mixer.muted || bus.mixer.fast_forward || bus.mixer.unpaced {
            out.fill(0);
        }
        if !out.is_empty()
            && let Err(e) = device.queue(&out)
        {
            eprintln!("[AUDIO] Queue error: {}", e);
        }
        // Fast forward and an unpaced run bring more sound than plays, on
        // purpose, and the device gets silence for it: what goes then is
        // no skip anyone hears, nor a sign that the host fell behind.
        let skipped = if bus.mixer.fast_forward || bus.mixer.unpaced {
            0
        } else {
            drop
        };
        let now = web_time::Instant::now();
        let pump = crate::hostframes::Pump {
            queued,
            after: device.queued_frames(),
            target,
            emulated_ns: bus.clock.now_ns(),
            dropped: skipped,
        };
        feed.low = !idle && pump.after < device.target_frames().max(target / 2);
        feed.silent = match peak {
            0 => feed.silent.saturating_add(samples.len() / 2),
            _ => 0,
        };
        feed.left = (!idle).then_some((now, pump.after));
        bus.host_frames.pump_at(pump, now);
        if let Some(line) = bus.host_frames.log_line(bus.audio_underruns, rate as u32, now) {
            bus.log_string(&line);
        }
    }
    if let Some(hook) = &mut bus.audio_hook {
        hook(&samples);
    }
    samples
}

/// What the sound overlay shows (`sound_view`): how the host's sound
/// device has kept up since the start.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct SoundView {
    /// The output's name (`wasapi`, `null`...), or None without one.
    pub driver: Option<String>,
    /// Times the device ran dry (a gap each), and the frames that found
    /// it empty (`Bus::audio_underruns`), leaving out the check at the
    /// start, which finds any device's queue empty.
    pub underruns: u64,
    pub dry_checks: u64,
    /// Times sound came too late for the queue and was dropped (a skip
    /// each), and how much of it, in ms.
    pub drops: u64,
    pub dropped_ms: u64,
    /// The sound queued now and the queue's target, in ms.
    pub queued_ms: f32,
    pub target_ms: f32,
    /// Seconds since the device last ran dry (any check of an underrun,
    /// so a long one stays recent) and since sound was last dropped.
    pub since_underrun: Option<f32>,
    pub since_drop: Option<f32>,
}

/// The sound overlay's numbers, as of `now`.
pub fn sound_view(bus: &Bus, now: web_time::Instant) -> SoundView {
    let rate = crate::opl::RATE as f32;
    let ms = |frames: usize| frames as f32 * 1000.0 / rate;
    let (drops, dropped) = bus.host_frames.drops();
    let (last_underrun, last_drop) = bus.host_frames.last_events();
    let since = |at: Option<web_time::Instant>| at.map(|at| (now - at).as_secs_f32());
    let (driver, queued_ms, target_ms) = match &bus.audio_device {
        Some(device) => (
            Some(device.name().to_string()),
            ms(device.queued_frames()),
            ms(device.target_frames() + bus.audio_feed.extra_frames()),
        ),
        None => (None, 0.0, 0.0),
    };
    SoundView {
        driver,
        underruns: bus.host_frames.underrun_events() - bus.host_frames.startup_underruns(),
        dry_checks: bus.audio_underruns.saturating_sub(bus.host_frames.startup_checks()),
        drops,
        dropped_ms: (dropped as f32 * 1000.0 / rate) as u64,
        queued_ms,
        target_ms,
        since_underrun: since(last_underrun),
        since_drop: since(last_drop),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A sound device playing `rate` frames a second of wall time, for
    /// `pump_audio` called at 60 frames a second.
    struct Device {
        queued: usize,
        target: usize,
        played: Vec<i16>,
    }

    impl AudioOutput for std::rc::Rc<std::cell::RefCell<Device>> {
        fn name(&self) -> &str {
            "test"
        }

        fn queued_frames(&self) -> usize {
            self.borrow().queued
        }

        fn queue(&mut self, samples: &[i16]) -> Result<(), String> {
            let mut device = self.borrow_mut();
            device.queued += samples.len() / 2;
            device.played.extend_from_slice(samples);
            Ok(())
        }

        fn target_frames(&self) -> usize {
            self.borrow().target
        }
    }

    #[test]
    fn the_output_choice_decides_who_opens_sdl() {
        use OutputChoice::{Auto, Null, Sdl};
        assert!(Auto.wants_sdl(false, false), "a window plays on the device");
        assert!(
            !Auto.wants_sdl(true, false),
            "headless runs take the null output"
        );
        assert!(Auto.wants_sdl(true, true), "SDL_AUDIO_DRIVER names a driver");
        assert!(Sdl.wants_sdl(true, false));
        assert!(!Null.wants_sdl(false, true));
        for choice in [Auto, Sdl, Null] {
            assert_eq!(OutputChoice::parse(choice.name()), Some(choice));
        }
        assert_eq!(OutputChoice::parse(" NULL "), Some(Null));
        assert_eq!(OutputChoice::parse("dummy"), None);
    }

    #[test]
    fn resampling_at_one_passes_the_sound_on_as_it_is() {
        let mut feed = Feed::default();
        let mut out = Vec::new();
        feed.resample(&[1, -1, 2, -2, 3, -3], &mut out);
        feed.resample(&[4, -4, 5, -5], &mut out);
        assert_eq!(out, [1, -1, 2, -2, 3, -3, 4, -4, 5, -5]);

        // Back from drifting, the frame it waited with first.
        feed.step = 1.0025;
        feed.resample(&[6, -6, 7, -7], &mut out);
        feed.stop_drifting();
        feed.resample(&[8, -8], &mut out);
        assert_eq!(out[10..], [6, -6, 7, -7, 8, -8]);
    }

    #[test]
    fn resampling_faster_plays_fewer_frames() {
        let mut feed = Feed { step: 1.005, ..Feed::default() };
        let input: Vec<i16> = (0..2000).flat_map(|i| [i as i16, -(i as i16)]).collect();
        let mut out = Vec::new();
        feed.resample(&input, &mut out);
        assert_eq!(out.len() / 2, (1999.0f64 / 1.005).ceil() as usize);
        // Linear: the sound's ramp is still a ramp.
        assert_eq!(out[2 * 1000], (1000.0f64 * 1.005).round() as i16);
    }

    fn pump(bus: &mut Bus, device: &std::rc::Rc<std::cell::RefCell<Device>>, frames: usize, played: usize) {
        bus.audio_out.extend(std::iter::repeat_n(100i16, frames * 2));
        let mut d = device.borrow_mut();
        d.queued = d.queued.saturating_sub(played);
        drop(d);
        pump_audio(bus, false);
    }

    #[test]
    fn the_frames_of_a_machine_that_waits_do_not_count_without_a_device() {
        let mut bus = Bus::new(std::path::PathBuf::from("."));
        pump_audio(&mut bus, true);
        bus.host_frames.frame(std::time::Duration::from_millis(900), 0);
        assert_eq!(bus.host_frames.frame_count(), 0);
        pump_audio(&mut bus, false);
        bus.host_frames.frame(std::time::Duration::from_millis(9), 0);
        assert_eq!(bus.host_frames.frame_count(), 1);
    }

    /// Sound dropped as too late is counted, and the log says so: without
    /// that, a skip in the sound left no trace anywhere.
    #[test]
    fn sound_that_comes_too_late_is_counted_and_logged() {
        let mut bus = Bus::new(std::path::PathBuf::from("."));
        let lines = std::rc::Rc::new(std::cell::RefCell::new(Vec::<String>::new()));
        let seen = lines.clone();
        bus.log_hook = Some(Box::new(move |s: &str| seen.borrow_mut().push(s.to_string())));
        let device = Device { queued: 0, target: 1400, played: Vec::new() };
        let device = std::rc::Rc::new(std::cell::RefCell::new(device));
        bus.audio_device = Some(Box::new(device.clone()));
        pump(&mut bus, &device, 735, 0);
        for _ in 0..60 {
            pump(&mut bus, &device, 735, 735);
        }
        assert_eq!(bus.host_frames.drops(), (0, 0));
        // A frame brings 100 ms more sound while the device played one
        // frame's worth: the queue keeps its target and a frame's sound,
        // and the rest goes.
        pump(&mut bus, &device, 735 + 4410, 735);
        let (drops, frames) = bus.host_frames.drops();
        assert_eq!(drops, 1);
        assert_eq!(frames, 4410, "the 100 ms beyond the queue");
        assert_eq!(device.borrow().queued, 1400 + 735);
        let view = sound_view(&bus, web_time::Instant::now());
        assert_eq!((view.drops, view.dropped_ms), (1, 100));
        assert_eq!((view.underruns, view.dry_checks), (0, 0), "the start's empty queue is no gap");
        assert!(view.since_drop.is_some());
        let lines = lines.borrow();
        assert!(
            lines.iter().any(|l| l.contains("100 ms of sound came too late and was dropped")),
            "{lines:?}"
        );
    }

    /// Fast forward and an unpaced run bring more sound than plays, on
    /// purpose: what goes then is no skip, and counting it would show
    /// skips (and log a line a second) while the host keeps up.
    #[test]
    fn sound_dropped_while_fast_forwarding_is_no_skip() {
        let mut bus = Bus::new(std::path::PathBuf::from("."));
        let device = Device {
            queued: 0,
            target: 1400,
            played: Vec::new(),
        };
        let device = std::rc::Rc::new(std::cell::RefCell::new(device));
        bus.audio_device = Some(Box::new(device.clone()));
        pump(&mut bus, &device, 735, 0);
        bus.mixer.fast_forward = true;
        pump(&mut bus, &device, 735 * 8, 735);
        bus.mixer.fast_forward = false;
        bus.mixer.unpaced = true;
        pump(&mut bus, &device, 735 * 8, 735);
        assert_eq!(device.borrow().queued, 1400 + 735, "the sound still went");
        assert_eq!(bus.host_frames.drops(), (0, 0));
        assert_eq!(sound_view(&bus, web_time::Instant::now()).since_drop, None);
    }

    #[test]
    fn the_queue_holds_its_target_through_a_slow_frame_and_drift() {
        let mut bus = Bus::new(std::path::PathBuf::from("."));
        let device = std::rc::Rc::new(std::cell::RefCell::new(Device { queued: 0, target: 1400, played: Vec::new() }));
        bus.audio_device = Some(Box::new(device.clone()));
        // `audio_catch_up` renders nothing on its own: emulated time stands.
        pump(&mut bus, &device, 735, 0);
        assert_eq!(device.borrow().queued, 1400 + 735);
        assert_eq!(bus.audio_underruns, 1);
        for _ in 0..60 {
            pump(&mut bus, &device, 735, 735);
        }
        assert_eq!(device.borrow().queued, 1400 + 735);

        // A frame 25 ms late: the device nearly runs dry, the frame brings a
        // frame's sound, as emulated time ran to where the wall clock was
        // when it began, and the frame after it the 25 ms. The sound goes
        // on without silence.
        pump(&mut bus, &device, 735, 1102 + 735);
        pump(&mut bus, &device, 735 + 1102, 735);
        assert_eq!(device.borrow().queued, 1400 + 735);
        assert_eq!(bus.audio_underruns, 1);
        assert!(device.borrow().played[1400 * 2..].iter().all(|&s| s == 100));

        // A frame 100 ms late: the device plays what it had, then waits,
        // and the sound of those 100 ms comes at once.
        pump(&mut bus, &device, 735 + 4410, 4410 + 735);
        // It ran dry after playing, so the queue is kept 10 ms longer.
        let target = 1400 + 441;
        assert_eq!(bus.audio_feed.extra_frames(), 441);
        let queued = device.borrow().queued;
        assert!(queued <= target + 735 + 1, "{queued}");
        assert_eq!(bus.audio_underruns, 2);
        assert_eq!(
            bus.host_frames.underrun_events(),
            2,
            "two with sound between them"
        );

        // The device's clock 0.14% slower than emulated time: the queue
        // stays within 6 ms of its target, 5 and the average's lag.
        for _ in 0..3600 {
            pump(&mut bus, &device, 735, 734);
            let queued = device.borrow().queued - 735;
            assert!((target - 44..target + 265).contains(&queued), "{queued}");
        }
    }

    #[test]
    fn the_queue_grows_after_the_host_runs_it_dry_and_shrinks_when_calm() {
        let mut bus = Bus::new(std::path::PathBuf::from("."));
        let device = std::rc::Rc::new(std::cell::RefCell::new(Device {
            queued: 0,
            target: 1400,
            played: Vec::new(),
        }));
        bus.audio_device = Some(Box::new(device.clone()));
        // Empty at the start: that is no stall.
        pump(&mut bus, &device, 735, 0);
        assert_eq!(bus.audio_feed.extra_frames(), 0);
        pump(&mut bus, &device, 735, 735);

        // A stall: the device plays all it had. One stretch of dry pumps
        // grows the queue once, and the silence fills it to the new target.
        pump(&mut bus, &device, 735, 10_000);
        assert_eq!(bus.audio_feed.extra_frames(), 441);
        assert_eq!(device.borrow().queued, 1400 + 441 + 735);
        pump(&mut bus, &device, 735, 10_000);
        assert_eq!(bus.audio_feed.extra_frames(), 441, "the same stretch");

        // More stalls with sound between them: up to 60 ms more.
        for _ in 0..10 {
            pump(&mut bus, &device, 735, 735);
            pump(&mut bus, &device, 735, 10_000);
        }
        assert_eq!(bus.audio_feed.extra_frames(), 2646);

        // A wait (paused, the settings window) that runs the device out
        // doesn't count, nor does the first pump after it.
        pump_audio(&mut bus, true);
        device.borrow_mut().queued = 0;
        pump(&mut bus, &device, 735, 0);
        assert_eq!(bus.audio_feed.extra_frames(), 2646);

        // A minute of sound with sound queued all along takes 10 ms off,
        // and the queue drifts down to the shorter target in seconds.
        let shrink = 44_100 * SHRINK_MS / 1000;
        let minute = 3600;
        for _ in 0..minute {
            pump(&mut bus, &device, 735, 735);
        }
        assert_eq!(bus.audio_feed.extra_frames(), 2646 - shrink);
        let near = |device: &std::rc::Rc<std::cell::RefCell<Device>>, target: usize| {
            let queued = device.borrow().queued - 735;
            assert!(queued.abs_diff(target) <= 66, "{queued} for {target}");
        };
        for _ in 0..600 {
            pump(&mut bus, &device, 735, 735);
        }
        near(&device, 1400 + 2646 - shrink);
        // The time is the sound's: frames of a 70 Hz mode bring less each.
        for _ in 0..(minute - 600) * 735 / 630 - 1 {
            pump(&mut bus, &device, 630, 630);
        }
        assert_eq!(bus.audio_feed.extra_frames(), 2646 - shrink, "{}", bus.audio_feed.calm);
        for _ in 0..(2646 / shrink) * minute {
            pump(&mut bus, &device, 735, 735);
        }
        assert_eq!(bus.audio_feed.extra_frames(), 0);
        for _ in 0..600 {
            pump(&mut bus, &device, 735, 735);
        }
        near(&device, 1400);
    }

    /// A stall 40 ms longer than the sound queued grows the queue by that
    /// and a step at once, so the next one as long leaves no gap. All but
    /// the step goes within a minute of calm.
    #[test]
    fn the_queue_grows_by_what_a_stall_was_longer_and_soon_gives_it_back() {
        let ms = |ms: usize| 44_100 * ms / 1000;
        let mut feed = Feed::default();
        feed.looked(1000, 735, false, 44_100, 0);
        feed.looked(0, 735, false, 44_100, ms(40));
        assert_eq!(feed.extra_frames(), ms(10) + ms(40));
        // Never more than the most, however long the stall was.
        feed.looked(1000, 735, false, 44_100, 0);
        feed.looked(0, 735, false, 44_100, ms(900));
        assert_eq!(feed.extra_frames(), ms(60));
        for _ in 0..QUICK_CALM_SECONDS * 60 {
            feed.looked(1000, 735, false, 44_100, 0);
        }
        assert_eq!(feed.extra_frames(), ms(50));
        for _ in 0..3 * QUICK_CALM_SECONDS * 60 {
            feed.looked(1000, 735, false, 44_100, 0);
        }
        assert_eq!(feed.extra_frames(), ms(20), "the two steps stay longer");
        for _ in 0..QUICK_CALM_SECONDS * 60 {
            feed.looked(1000, 735, false, 44_100, 0);
        }
        assert_eq!(feed.extra_frames(), ms(20));
    }

    /// A device run dry by a stall gets silence only for the sound that
    /// emulated time doesn't bring at once as it catches up. A full queue of
    /// silence before it made the gap 50 ms longer and left no room for the
    /// sound, which was dropped: the talk of Grom's first level lost
    /// syllables after each gap (#4986).
    #[test]
    fn a_dry_queue_leaves_room_for_the_sound_about_to_come() {
        let ms = |ms: usize| 44_100 * ms / 1000;
        let mut bus = Bus::new(std::path::PathBuf::from("."));
        let device = std::rc::Rc::new(std::cell::RefCell::new(Device {
            queued: 0,
            target: ms(30),
            played: Vec::new(),
        }));
        bus.audio_device = Some(Box::new(device.clone()));
        pump(&mut bus, &device, 735, 0);
        pump(&mut bus, &device, 735, 735);
        // The host stands still until the device has played all it had.
        bus.audio_feed.due = std::time::Duration::from_millis(40);
        device.borrow_mut().played.clear();
        pump(&mut bus, &device, 735, 10_000);
        let silence = device.borrow().played.iter().filter(|&&s| s == 0).count() / 2;
        assert_eq!(silence, ms(20) - 735, "up to 20 ms with the frame's own");
        // The 40 ms come with the frame after it, and all of them play.
        bus.audio_feed.due = std::time::Duration::ZERO;
        pump(&mut bus, &device, 735 + ms(40), 735);
        assert_eq!(bus.host_frames.drops(), (0, 0));
        let sound = device.borrow().played.iter().filter(|&&s| s == 100).count() / 2;
        // The resampling may stretch it by 0.5%.
        assert!(sound.abs_diff(2 * 735 + ms(40)) <= 13, "{sound}");
    }

    /// Sound handed over in the middle of a slow frame reaches the device
    /// at once, and the recorder and the stream get the frame's whole, once
    /// and in order.
    #[test]
    fn sound_handed_over_early_is_recorded_whole_and_in_order() {
        let mut bus = Bus::new(std::path::PathBuf::from("."));
        let heard = std::rc::Rc::new(std::cell::RefCell::new(Vec::<i16>::new()));
        let hook = heard.clone();
        bus.audio_hook = Some(Box::new(move |s: &[i16]| hook.borrow_mut().extend(s)));
        let device = std::rc::Rc::new(std::cell::RefCell::new(Device {
            queued: 0,
            target: 1400,
            played: Vec::new(),
        }));
        bus.audio_device = Some(Box::new(device.clone()));
        pump(&mut bus, &device, 735, 0);
        heard.borrow_mut().clear();
        device.borrow_mut().played.clear();
        // The frame's sound finds the queue at its target.
        device.borrow_mut().queued = 1400;
        bus.audio_out.extend([1, 2, 3, 4]);
        pump_early(&mut bus);
        assert_eq!(device.borrow().played, [1, 2, 3, 4]);
        bus.audio_out.extend([5, 6]);
        pump_early(&mut bus);
        bus.audio_out.extend([7, 8]);
        assert_eq!(pump_audio(&mut bus, false), [1, 2, 3, 4, 5, 6, 7, 8]);
        assert_eq!(*heard.borrow(), [1, 2, 3, 4, 5, 6, 7, 8]);
        assert_eq!(device.borrow().played, [1, 2, 3, 4, 5, 6, 7, 8]);
        bus.audio_out.extend([9, 10]);
        assert_eq!(pump_audio(&mut bus, false), [9, 10], "the next frame's alone");
    }
}
