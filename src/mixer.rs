//! The host's mixer (`[mixer]`): a volume for each sound source and one for
//! them all, the PC speaker's and the Sound Blaster's filters, and a reverb
//! and a chorus the synthesizers are sent to. It sits on top of the
//! emulated cards' own levels, such as the Sound Blaster's mixer chip,
//! which programs set and a new program resets.

use crate::dsp::{
    Chorus, DcBlocker, OutputCoupling, Reverb, SpeakerDecimator, SpeakerFilter, StereoLowpass,
};
pub use crate::dsp::{ChorusPreset, ReverbPreset};

/// A sound source the mixer has a volume for, or `Master` for the mix.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Channel {
    Master,
    /// The PC speaker, and the beep of the BEL character.
    Speaker,
    /// The Sound Blaster's digital audio.
    Sb,
    /// The OPL2 or OPL3 FM synthesizer.
    Fm,
    Gus,
    /// General MIDI sent to the MPU-401.
    Midi,
    CdAudio,
    DiskNoise,
    /// The Covox or Disney Sound Source on the parallel port.
    LptDac,
    /// The Tandy's and PCjr's sound chip.
    Tandy,
    /// The AWE32's EMU8000 wavetable synthesizer.
    Awe,
    /// The monitor's relay clicks and degaussing (`monitor_effects`).
    Monitor,
    /// The modem's speaker: dialing and the handshake.
    Modem,
    /// The built-in Windows's sound device: DirectSound and WinMM's wave
    /// audio.
    Windows,
    /// The AdLib Gold's sampled sound (its MMA), through the card's mixer
    /// and output stage. Its FM goes on `Fm`.
    AdlibGold,
    /// The Creative Music System's SAA1099s (a Game Blaster).
    Cms,
    /// The sound of the ReelMagic card's films.
    ReelMagic,
}

pub const CHANNELS: usize = 17;

/// The loudest volume, in percent.
pub const MAX_LEVEL: u16 = 200;

/// How far a volume hotkey turns the master volume, in percent.
pub const VOLUME_STEP: u16 = 5;

/// The wettest mix of an effect, in percent, and the one where the music
/// and the effect both play in full.
pub const MAX_MIX: u16 = 100;
pub const DEFAULT_MIX: u16 = 50;

impl Channel {
    pub const ALL: [Channel; CHANNELS] = [
        Channel::Master,
        Channel::Speaker,
        Channel::Sb,
        Channel::Fm,
        Channel::Gus,
        Channel::Midi,
        Channel::CdAudio,
        Channel::DiskNoise,
        Channel::LptDac,
        Channel::Tandy,
        Channel::Awe,
        Channel::Monitor,
        Channel::Modem,
        Channel::Windows,
        Channel::AdlibGold,
        Channel::Cms,
        Channel::ReelMagic,
    ];

    /// Its key in `[mixer]`.
    pub fn key(self) -> &'static str {
        match self {
            Channel::Master => "master",
            Channel::Speaker => "speaker",
            Channel::Sb => "sb",
            Channel::Fm => "fm",
            Channel::Gus => "gus",
            Channel::Midi => "midi",
            Channel::CdAudio => "cdaudio",
            Channel::DiskNoise => "disknoise",
            Channel::LptDac => "lptdac",
            Channel::Tandy => "tandy",
            Channel::Awe => "awe32",
            Channel::Monitor => "monitor",
            Channel::Modem => "modem",
            Channel::Windows => "windows",
            Channel::AdlibGold => "adlibgold",
            Channel::Cms => "cms",
            Channel::ReelMagic => "reelmagic",
        }
    }

    pub fn parse(key: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|channel| channel.key().eq_ignore_ascii_case(key.trim()))
    }

    /// Its name, as the settings window shows it.
    pub fn label(self) -> &'static str {
        match self {
            Channel::Master => "Master",
            Channel::Speaker => "PC speaker",
            Channel::Sb => "Sound Blaster",
            Channel::Fm => "FM synthesizer",
            Channel::Gus => "Gravis Ultrasound",
            Channel::Midi => "MIDI",
            Channel::CdAudio => "CD audio",
            Channel::DiskNoise => "Disk noise",
            Channel::LptDac => "Covox/Disney",
            Channel::Tandy => "Tandy/PCjr",
            Channel::Awe => "AWE32 wavetable",
            Channel::Monitor => "Monitor",
            Channel::Modem => "Modem",
            Channel::Windows => "Windows sound",
            Channel::AdlibGold => "AdLib Gold digital",
            Channel::Cms => "Game Blaster (CMS)",
            Channel::ReelMagic => "ReelMagic",
        }
    }

    /// Its place in the mixer's arrays and masks.
    pub fn index(self) -> usize {
        self as usize
    }
}

/// The Sound Blaster's output filter (`sb_filter`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SbFilter {
    /// The low-pass of the model: 4.8 kHz on an SB 2.0, 3.2 kHz on an SB
    /// Pro, and half the sample rate on an SB16.
    Auto,
    Off,
}

impl SbFilter {
    pub fn parse(s: &str) -> Option<Self> {
        match s.trim().to_ascii_lowercase().as_str() {
            "auto" | "on" | "true" => Some(SbFilter::Auto),
            "off" | "false" | "none" => Some(SbFilter::Off),
            _ => None,
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            SbFilter::Auto => "auto",
            SbFilter::Off => "off",
        }
    }
}

/// The volumes in percent, 0 to `MAX_LEVEL`, and the filters and effects.
/// At 100, the default, a source plays as loud as its card makes it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MixerSettings {
    levels: [u16; CHANNELS],
    /// The PC speaker's filter, which gives it the sound of the small
    /// speaker of a PC (`speaker_filter`).
    pub speaker_filter: bool,
    pub sb_filter: SbFilter,
    /// The capacitor on the sound card's output, which keeps a level the
    /// DAC of the Sound Blaster or the AdLib Gold, or the FM synthesizer,
    /// holds between sounds out of the mix (`sb_coupling`).
    pub sb_coupling: bool,
    /// The reverb and chorus the FM synthesizer, the Gravis Ultrasound and
    /// MIDI are sent to.
    pub reverb: ReverbPreset,
    pub chorus: ChorusPreset,
    /// How the sources sent to the reverb and the chorus are heard, in
    /// percent from 0 (dry: without the effect) to `MAX_MIX` (wet: only
    /// the effect). At `DEFAULT_MIX` both play in full; towards dry the
    /// effect fades out, towards wet the sources themselves do.
    pub reverb_mix: u16,
    pub chorus_mix: u16,
}

impl Default for MixerSettings {
    fn default() -> Self {
        Self {
            levels: [100; CHANNELS],
            speaker_filter: true,
            sb_filter: SbFilter::Auto,
            sb_coupling: true,
            reverb: ReverbPreset::Off,
            chorus: ChorusPreset::Off,
            reverb_mix: DEFAULT_MIX,
            chorus_mix: DEFAULT_MIX,
        }
    }
}

impl MixerSettings {
    pub fn level(&self, channel: Channel) -> u16 {
        self.levels[channel.index()]
    }

    /// Set a volume, at most `MAX_LEVEL`.
    pub fn set_level(&mut self, channel: Channel, percent: u16) {
        self.levels[channel.index()] = percent.min(MAX_LEVEL);
    }

    /// Turn a volume up or down by `VOLUME_STEP`, to the next multiple of
    /// it, from 0 to `MAX_LEVEL`, as the volume hotkeys do. Returns the
    /// new volume.
    pub fn step_level(&mut self, channel: Channel, up: bool) -> u16 {
        let level = self.level(channel);
        let level = if up {
            (level / VOLUME_STEP + 1) * VOLUME_STEP
        } else {
            level.saturating_sub(1) / VOLUME_STEP * VOLUME_STEP
        };
        self.set_level(channel, level);
        self.level(channel)
    }
}

/// A volume as written: a number of percent, with or without the %.
pub fn parse_level(value: &str) -> Result<u16, String> {
    let number = value.trim().trim_end_matches('%').trim_end();
    match number.parse::<u16>() {
        Ok(percent) if percent <= MAX_LEVEL => Ok(percent),
        _ => Err(format!("invalid volume '{}' (0 to {})", value.trim(), MAX_LEVEL)),
    }
}

/// A mix as written: a number of percent, with or without the %.
pub fn parse_mix(value: &str) -> Result<u16, String> {
    let number = value.trim().trim_end_matches('%').trim_end();
    match number.parse::<u16>() {
        Ok(percent) if percent <= MAX_MIX => Ok(percent),
        _ => Err(format!("invalid mix '{}' (0 to {})", value.trim(), MAX_MIX)),
    }
}

/// The gains of the sources sent to an effect and of the effect, of a mix
/// in percent: both 1 at `DEFAULT_MIX`, the one falling to 0 towards its
/// end.
fn dry_wet(mix: u16) -> (f32, f32) {
    let wet = mix.min(MAX_MIX) as f32 / MAX_MIX as f32;
    ((2.0 - 2.0 * wet).min(1.0), (2.0 * wet).min(1.0))
}

/// The filters' and effects' state.
#[derive(Clone, Debug, Default)]
struct Dsp {
    /// The speaker's level, band-limited to the mix rate.
    speaker_level: SpeakerDecimator,
    speaker: SpeakerFilter,
    /// The speaker's steady level taken out while its filter is off.
    speaker_dc: DcBlocker,
    sb: StereoLowpass,
    sb_coupling: OutputCoupling,
    /// The capacitor on the FM synthesizer's output: the AdLib's, the
    /// AdLib Gold's, or the Sound Blaster's that its FM chip shares with
    /// the DAC.
    fm_coupling: OutputCoupling,
    /// The capacitor on the AdLib Gold's output, for its sampled sound.
    adlib_gold_coupling: OutputCoupling,
    reverb: Option<Reverb>,
    chorus: Option<Chorus>,
}

/// The mixer as it plays: the volumes as gains, whether the output is
/// muted, how loud each source was lately, and each source's sends to the
/// effects, crossfeed and line-out, which the MIXER command sets.
#[derive(Clone, Debug)]
pub struct Mixer {
    settings: MixerSettings,
    gains: [f32; CHANNELS],
    /// Silence at the output device. Recordings still get the sound.
    pub muted: bool,
    /// Fast forwarding, whose sound, too fast and too much of it, the
    /// output device doesn't get either.
    pub fast_forward: bool,
    /// An unpaced run (`--unpaced`), whose sound the output device doesn't
    /// get for the same reason. Set once at startup, unlike `fast_forward`,
    /// which the window's keys and focus turn off.
    pub unpaced: bool,
    /// The loudest sample of each source since `take_peaks`, after its
    /// volume, as a fraction of full scale; `Master`'s is the mix's.
    peaks: [f32; CHANNELS],
    /// How much of each source goes into the reverb and the chorus, 0 to 1.
    reverb_sends: [f32; CHANNELS],
    chorus_sends: [f32; CHANNELS],
    /// The gain of each source itself, less than 1 where the mix of an
    /// effect it is sent to is on the wet side, and of the effects' sound.
    dry: [f32; CHANNELS],
    reverb_wet: f32,
    chorus_wet: f32,
    /// How much of each source's left channel goes to the right and back,
    /// 0 to 1 (mono), and whether its channels are swapped.
    crossfeed: [f32; CHANNELS],
    reverse: [bool; CHANNELS],
    dsp: Dsp,
    /// The sources left out of the mix for now (the sound visualizer's
    /// mute and solo, never saved), a bit each by `Channel::index`.
    pub silenced: u32,
    /// What each source played lately, while the sound visualizer shows
    /// it.
    pub scopes: Option<Box<Scopes>>,
    /// The last seconds of each source, for the settings window's Mixer
    /// page to play over again while the program waits
    /// (`keep_history`, `preview`).
    history: Option<Box<History>>,
    /// Mixing the preview: the sources' frames come from `history`, and
    /// don't go back into it.
    previewing: bool,
    /// The output device gets the preview while the machine waits
    /// (`audio::pump_audio`): the frontend says so each frame
    /// (`set_play_preview`).
    pub(crate) play_preview: bool,
    /// The PC speaker's eighths of a mix frame taken in since start
    /// (`/api/stats`): one by one, and in blocks of a level held.
    pub speaker_parts: u64,
    pub speaker_parts_held: u64,
}

/// The frames a scope keeps of each source.
pub const SCOPE_LEN: usize = 1024;

/// The last `SCOPE_LEN` frames of each source, mono, after its volume,
/// full scale 32768: a ring, the oldest at `at`.
#[derive(Clone, Debug)]
pub struct Scopes {
    pub frames: [[f32; SCOPE_LEN]; CHANNELS],
    pub at: usize,
}

/// The frames `History` keeps of each source: 3 seconds at the mix's
/// 44,100 Hz, 8 MB in all for the 16 channels' rings.
pub const HISTORY_LEN: usize = 1 << 17;

/// How many frames the preview fades in and out over at the ends of its
/// loop, 10 ms, so that the jump back to the start doesn't click.
const PREVIEW_FADE: usize = 512;

/// The last `HISTORY_LEN` frames of each source as it came to the mixer,
/// before its volume, stereo, full scale 32768. Each source's frame `n`
/// (counted in `now`) is at `n % HISTORY_LEN` in its ring. A source that
/// is silent adds no frames; the frames it skipped are zeroed when it
/// plays again, and those after its last one read as silence.
#[derive(Clone)]
pub struct History {
    frames: Box<[[i16; 2]]>,
    /// The frames mixed so far, those skipped as silence included.
    now: u64,
    /// For each source, the frame after the last one it added.
    written: [u64; CHANNELS],
    /// Where the preview plays in its loop, from its oldest frame.
    played: usize,
    /// The program's reverb and chorus, put aside with the sound ringing
    /// in them while the preview plays through effects of its own
    /// (`Mixer::set_play_preview`).
    kept: Option<KeptEffects>,
}

/// The program's reverb and chorus while the preview plays, and the
/// presets they were made for.
#[derive(Clone)]
struct KeptEffects {
    reverb: Option<Reverb>,
    chorus: Option<Chorus>,
    presets: (ReverbPreset, ChorusPreset),
}

impl std::fmt::Debug for History {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("History").field("now", &self.now).field("written", &self.written).finish()
    }
}

impl History {
    fn new() -> Self {
        Self {
            frames: vec![[0; 2]; HISTORY_LEN * CHANNELS].into_boxed_slice(),
            now: 0,
            written: [0; CHANNELS],
            played: 0,
            kept: None,
        }
    }

    /// Source `i`'s frame of the frame being mixed.
    #[inline]
    fn put(&mut self, i: usize, (l, r): (f32, f32)) {
        if self.written[i] != self.now {
            self.clear_gap(i);
        }
        // `as` saturates, so a frame past i16's range is clipped.
        let at = i * HISTORY_LEN + (self.now as usize & (HISTORY_LEN - 1));
        if let Some(frame) = self.frames.get_mut(at) {
            *frame = [l as i16, r as i16];
        }
        self.written[i] = self.now + 1;
    }

    /// Silence in source `i`'s ring since its last frame, or since the
    /// start: off the path of a source that adds a frame each time.
    #[cold]
    #[inline(never)]
    fn clear_gap(&mut self, i: usize) {
        let ring = &mut self.frames[i * HISTORY_LEN..(i + 1) * HISTORY_LEN];
        let gap = (self.now - self.written[i]).min(HISTORY_LEN as u64);
        for n in self.now - gap..self.now {
            ring[n as usize % HISTORY_LEN] = [0; 2];
        }
    }

    /// The frames the preview loops over: the last `HISTORY_LEN`, or as
    /// many as have been mixed.
    fn len(&self) -> usize {
        self.now.min(HISTORY_LEN as u64) as usize
    }

    /// Source `i`'s frame `played` frames into the loop, silence where it
    /// added none.
    fn get(&self, i: usize, played: usize) -> Option<(f32, f32)> {
        let n = self.now - self.len() as u64 + played as u64;
        if n >= self.written[i] {
            return None;
        }
        let [l, r] = self.frames[i * HISTORY_LEN + n as usize % HISTORY_LEN];
        (l != 0 || r != 0).then_some((l as f32, r as f32))
    }
}

impl Default for Scopes {
    fn default() -> Self {
        Self { frames: [[0.0; SCOPE_LEN]; CHANNELS], at: 0 }
    }
}

impl Default for Mixer {
    fn default() -> Self {
        Self {
            settings: MixerSettings::default(),
            gains: [1.0; CHANNELS],
            muted: false,
            fast_forward: false,
            unpaced: false,
            peaks: [0.0; CHANNELS],
            reverb_sends: [0.0; CHANNELS],
            chorus_sends: [0.0; CHANNELS],
            dry: [1.0; CHANNELS],
            reverb_wet: 1.0,
            chorus_wet: 1.0,
            crossfeed: [0.0; CHANNELS],
            reverse: [false; CHANNELS],
            dsp: Dsp::default(),
            silenced: 0,
            scopes: None,
            history: None,
            previewing: false,
            play_preview: false,
            speaker_parts: 0,
            speaker_parts_held: 0,
        }
    }
}

/// The sends of a preset: the synthesizers, FM, the Gravis Ultrasound and
/// MIDI, at `level`, the other sources dry.
fn synth_sends(level: f32) -> [f32; CHANNELS] {
    let mut sends = [0.0; CHANNELS];
    for channel in [Channel::Fm, Channel::Gus, Channel::Midi] {
        sends[channel.index()] = level;
    }
    sends
}

/// One frame of the mix on its way: the sources added up, and what they
/// send into the reverb and the chorus.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct MixFrame {
    dry: (f32, f32),
    reverb: (f32, f32),
    chorus: (f32, f32),
}

impl Mixer {
    /// Take new settings. A new reverb or chorus starts afresh, with the
    /// preset's sends; a filter switched on or off starts from silence.
    pub fn set(&mut self, settings: MixerSettings) {
        let old = std::mem::replace(&mut self.settings, settings);
        self.gains = settings.levels.map(|percent| percent as f32 / 100.0);
        if settings.reverb != old.reverb {
            self.dsp.reverb = (settings.reverb != ReverbPreset::Off).then(|| Reverb::new(settings.reverb));
            self.reverb_sends = synth_sends(settings.reverb.synth_send());
        }
        if settings.chorus != old.chorus {
            self.dsp.chorus = (settings.chorus != ChorusPreset::Off).then(Chorus::new);
            self.chorus_sends = synth_sends(settings.chorus.synth_send());
        }
        if settings.speaker_filter != old.speaker_filter {
            self.dsp.speaker = SpeakerFilter::default();
            self.dsp.speaker_dc = DcBlocker::default();
        }
        if settings.sb_filter != old.sb_filter {
            self.dsp.sb = StereoLowpass::default();
        }
        if settings.sb_coupling != old.sb_coupling {
            self.dsp.sb_coupling = OutputCoupling::default();
            self.dsp.fm_coupling = OutputCoupling::default();
            self.dsp.adlib_gold_coupling = OutputCoupling::default();
        }
        self.mix();
    }

    /// Start the filters and effects from silence, dropping the sound that
    /// rang on in them, as after a save state was loaded.
    pub fn clear_tails(&mut self) {
        self.dsp.speaker_level = SpeakerDecimator::default();
        self.dsp.speaker = SpeakerFilter::default();
        self.dsp.speaker_dc = DcBlocker::default();
        self.dsp.sb = StereoLowpass::default();
        self.dsp.sb_coupling = OutputCoupling::default();
        self.dsp.fm_coupling = OutputCoupling::default();
        self.dsp.adlib_gold_coupling = OutputCoupling::default();
        self.dsp.reverb = (self.settings.reverb != ReverbPreset::Off).then(|| Reverb::new(self.settings.reverb));
        self.dsp.chorus = (self.settings.chorus != ChorusPreset::Off).then(Chorus::new);
        // The program's effects put aside for the preview go too: they
        // start afresh when it stops.
        if let Some(history) = &mut self.history {
            history.kept = None;
        }
    }

    /// Work out the dry and wet gains from the mixes and the sends.
    fn mix(&mut self) {
        let (reverb_dry, reverb_wet) = dry_wet(self.settings.reverb_mix);
        let (chorus_dry, chorus_wet) = dry_wet(self.settings.chorus_mix);
        let (reverb, chorus) = (self.dsp.reverb.is_some(), self.dsp.chorus.is_some());
        for i in 0..CHANNELS {
            let mut dry = 1.0;
            if reverb && self.reverb_sends[i] > 0.0 {
                dry *= reverb_dry;
            }
            if chorus && self.chorus_sends[i] > 0.0 {
                dry *= chorus_dry;
            }
            self.dry[i] = dry;
        }
        (self.reverb_wet, self.chorus_wet) = (reverb_wet, chorus_wet);
    }

    /// A source's send to the reverb, 0 to 1.
    pub fn reverb_send(&self, channel: Channel) -> f32 {
        self.reverb_sends[channel.index()]
    }

    pub fn set_reverb_send(&mut self, channel: Channel, level: f32) {
        self.reverb_sends[channel.index()] = level.clamp(0.0, 1.0);
        self.mix();
    }

    /// A source's send to the chorus, 0 to 1.
    pub fn chorus_send(&self, channel: Channel) -> f32 {
        self.chorus_sends[channel.index()]
    }

    pub fn set_chorus_send(&mut self, channel: Channel, level: f32) {
        self.chorus_sends[channel.index()] = level.clamp(0.0, 1.0);
        self.mix();
    }

    /// How much a source's channels are mixed into each other, 0 to 1.
    pub fn crossfeed(&self, channel: Channel) -> f32 {
        self.crossfeed[channel.index()]
    }

    pub fn set_crossfeed(&mut self, channel: Channel, strength: f32) {
        self.crossfeed[channel.index()] = strength.clamp(0.0, 1.0);
    }

    /// Whether a source's left and right are swapped.
    pub fn reverse(&self, channel: Channel) -> bool {
        self.reverse[channel.index()]
    }

    pub fn set_reverse(&mut self, channel: Channel, reverse: bool) {
        self.reverse[channel.index()] = reverse;
    }

    /// Mix a source's stereo frame into `frame`, at its channel's gain,
    /// with its line-out and crossfeed, sending it to the effects, and note
    /// its peak.
    #[inline(always)]
    pub(crate) fn add(&mut self, frame: &mut MixFrame, peaks: &mut [f32; CHANNELS], channel: Channel, (l, r): (f32, f32)) {
        let i = channel.index();
        if let Some(history) = &mut self.history
            && !self.previewing
        {
            history.put(i, (l, r));
        }
        let gain = self.gains[i];
        let (mut l, mut r) = (l * gain, r * gain);
        if let Some(scopes) = &mut self.scopes {
            scopes.frames[i][scopes.at] = (l + r) * 0.5;
        }
        if self.silenced >> i & 1 != 0 {
            return;
        }
        if self.reverse[i] {
            std::mem::swap(&mut l, &mut r);
        }
        let x = self.crossfeed[i] / 2.0;
        if x > 0.0 {
            (l, r) = (l * (1.0 - x) + r * x, r * (1.0 - x) + l * x);
        }
        let peak = &mut peaks[i];
        *peak = peak.max(l.abs()).max(r.abs());
        let dry = self.dry[i];
        frame.dry.0 += l * dry;
        frame.dry.1 += r * dry;
        let send = self.reverb_sends[i];
        if send > 0.0 {
            frame.reverb.0 += l * send;
            frame.reverb.1 += r * send;
        }
        let send = self.chorus_sends[i];
        if send > 0.0 {
            frame.chorus.0 += l * send;
            frame.chorus.1 += r * send;
        }
    }

    /// Take in the PC speaker's mean level over the next eighth of a mix
    /// frame (`SpeakerDecimator`).
    #[inline]
    pub(crate) fn speaker_part(&mut self, level: f32) {
        self.speaker_parts += 1;
        self.dsp.speaker_level.push(level);
    }

    /// Take in `parts` eighths of a mix frame at `level`, as that many
    /// `speaker_part`s do (`SpeakerDecimator::hold`).
    pub(crate) fn speaker_hold(&mut self, level: f32, parts: usize) {
        self.speaker_parts_held += parts as u64;
        self.dsp.speaker_level.hold(level, parts);
    }

    /// The PC speaker's level for the frame whose last eighth came in
    /// last, band-limited.
    #[inline]
    pub(crate) fn speaker_level(&self) -> f32 {
        self.dsp.speaker_level.output()
    }

    /// Whether the speaker's level held at `level` comes out as `level`
    /// and leaves its band-limiting as it is.
    pub(crate) fn speaker_level_rests_on(&self, level: f32) -> bool {
        self.dsp.speaker_level.rests_on(level)
    }

    /// The PC speaker's sample through its filter, if it is on. Without
    /// it, the level the speaker rests at is taken out still, so a speaker
    /// left high adds nothing to the mix.
    #[inline]
    pub(crate) fn speaker_filter(&mut self, sample: f32) -> f32 {
        if self.settings.speaker_filter {
            self.dsp.speaker.process(sample)
        } else {
            self.dsp.speaker_dc.process(sample)
        }
    }

    /// Whether `speaker_filter(sample)` would give exactly 0 and change
    /// nothing, its filter's first sample after a reset included, so that
    /// leaving the call out leaves the state it leaves.
    pub(crate) fn speaker_filter_holds(&self, sample: f32) -> bool {
        if self.settings.speaker_filter {
            self.dsp.speaker.holds(sample)
        } else {
            self.dsp.speaker_dc.holds(sample)
        }
    }

    /// Whether a speaker sample of `sample` would give exactly 0 and leave
    /// the speaker's filter as it is (see `speaker_filter`).
    pub(crate) fn speaker_rests_on(&self, sample: f32) -> bool {
        if self.settings.speaker_filter {
            self.dsp.speaker.rests_on(sample)
        } else {
            self.dsp.speaker_dc.rests_on(sample)
        }
    }

    /// The Sound Blaster's frame through its low-pass at `cutoff` Hz, of
    /// `order` 2 or 4.
    #[inline]
    pub(crate) fn sb_filter(&mut self, frame: (f32, f32), cutoff: f32, order: usize) -> (f32, f32) {
        self.dsp.sb.process(frame, cutoff, order)
    }

    /// The Sound Blaster's frame through the capacitor on its output
    /// (`OutputCoupling`), if `sb_coupling` is on.
    #[inline]
    pub(crate) fn sb_coupling(&mut self, frame: (f32, f32)) -> (f32, f32) {
        if self.settings.sb_coupling {
            self.dsp.sb_coupling.process(frame)
        } else {
            frame
        }
    }

    /// The Sound Blaster's frame while a transfer plays: the
    /// capacitor tracks it (so a level left held when playback
    /// stops is already faded) but the frame passes as it is, as
    /// DOSBox passes the DAC's level during playback. A stream
    /// whose level sits steady for a stretch (1942: The Pacific
    /// Air War's zero-filled buffer between its FM Morse beeps)
    /// would otherwise thump at every step to and from it.
    #[inline]
    pub(crate) fn sb_coupling_pass(&mut self, frame: (f32, f32)) -> (f32, f32) {
        if self.settings.sb_coupling {
            self.dsp.sb_coupling.process(frame);
        }
        frame
    }

    /// Whether the Sound Blaster's frame `frame`, held, gives silence
    /// through `sb_coupling` and changes nothing in it: the capacitor has
    /// let all of the level through that it will, or there is none to let
    /// through.
    pub(crate) fn sb_coupling_rests_on(&self, frame: (f32, f32)) -> bool {
        if self.settings.sb_coupling {
            self.dsp.sb_coupling.rests_on(frame)
        } else {
            frame == (0.0, 0.0)
        }
    }

    /// The FM synthesizer's frame through the capacitor on the card's
    /// output (`OutputCoupling`), if `sb_coupling` is on. A note left
    /// keyed off with no release, at a frequency of 0, holds the chip's
    /// output at a level; the capacitor takes it out of the sound.
    #[inline]
    pub(crate) fn fm_coupling(&mut self, frame: (f32, f32)) -> (f32, f32) {
        if self.settings.sb_coupling {
            self.dsp.fm_coupling.process(frame)
        } else {
            frame
        }
    }

    /// Whether silence from the FM synthesizer gives silence through
    /// `fm_coupling` and changes nothing in it: what the capacitor let
    /// through of the chip's last level has faded out.
    pub(crate) fn fm_coupling_rests(&self) -> bool {
        !self.settings.sb_coupling || self.dsp.fm_coupling.rests_on((0.0, 0.0))
    }

    /// The AdLib Gold's sampled sound through the capacitor on the card's
    /// output (`OutputCoupling`), if `sb_coupling` is on. The MMA's DAC
    /// holds the last sample a program played; the capacitor takes that
    /// level out of the sound.
    #[inline]
    pub(crate) fn adlib_gold_coupling(&mut self, frame: (f32, f32)) -> (f32, f32) {
        if self.settings.sb_coupling {
            self.dsp.adlib_gold_coupling.process(frame)
        } else {
            frame
        }
    }

    /// Whether silence from the AdLib Gold's sampled sound gives silence
    /// through `adlib_gold_coupling` and changes nothing in it: what the
    /// capacitor let through of the DAC's last level has faded out.
    pub(crate) fn adlib_gold_coupling_rests(&self) -> bool {
        !self.settings.sb_coupling || self.dsp.adlib_gold_coupling.rests_on((0.0, 0.0))
    }

    /// The mix of a frame: the sources with the reverb and chorus of what
    /// they sent, as the mixes have them, at the master volume. Notes the mix's peak.
    #[inline(always)]
    pub(crate) fn finish(&mut self, frame: MixFrame, peaks: &mut [f32; CHANNELS]) -> (f32, f32) {
        let (mut l, mut r) = frame.dry;
        if let Some(reverb) = &mut self.dsp.reverb {
            let (a, b) = reverb.process(frame.reverb);
            l += a * self.reverb_wet;
            r += b * self.reverb_wet;
        }
        if let Some(chorus) = &mut self.dsp.chorus {
            let (a, b) = chorus.process(frame.chorus);
            l += a * self.chorus_wet;
            r += b * self.chorus_wet;
        }
        let gain = self.gains[Channel::Master.index()];
        let (l, r) = (l * gain, r * gain);
        if let Some(scopes) = &mut self.scopes {
            scopes.frames[Channel::Master.index()][scopes.at] = (l + r) * 0.5;
            // The next frame's place, silent for the sources that don't
            // play then.
            scopes.at = (scopes.at + 1) % SCOPE_LEN;
            let at = scopes.at;
            scopes.frames.iter_mut().for_each(|f| f[at] = 0.0);
        }
        let peak = &mut peaks[Channel::Master.index()];
        *peak = peak.max(l.abs()).max(r.abs());
        if let Some(history) = &mut self.history
            && !self.previewing
        {
            history.now += 1;
        }
        (l, r)
    }

    /// Keep the last seconds of each source (`History`), for `preview`,
    /// or stop and drop them. The frontend that has the settings window's
    /// Mixer page turns it on; it costs a store of each source's frame.
    pub fn keep_history(&mut self, on: bool) {
        if on != self.history.is_some() {
            // The program gets its effects back from a preview playing.
            self.set_play_preview(false);
            self.history = on.then(|| Box::new(History::new()));
        }
    }

    /// Whether the output device gets the preview (`preview`), for the
    /// frontend to say each frame. Each time it starts, it plays from the
    /// oldest of the last seconds, through a reverb and a chorus of its
    /// own: the program's are put aside, with the sound ringing in them,
    /// until it stops. So the program's sound, which recordings get,
    /// carries none of the preview's, and goes on as after any other wait.
    pub fn set_play_preview(&mut self, on: bool) {
        if on == self.play_preview {
            return;
        }
        self.play_preview = on;
        let Some(history) = &mut self.history else {
            return;
        };
        let (reverb, chorus) = (self.settings.reverb, self.settings.chorus);
        let fresh_reverb = || (reverb != ReverbPreset::Off).then(|| Reverb::new(reverb));
        let fresh_chorus = || (chorus != ChorusPreset::Off).then(Chorus::new);
        if on {
            history.played = 0;
            history.kept = Some(KeptEffects {
                reverb: std::mem::replace(&mut self.dsp.reverb, fresh_reverb()),
                chorus: std::mem::replace(&mut self.dsp.chorus, fresh_chorus()),
                presets: (reverb, chorus),
            });
        } else {
            // An effect whose preset changed meanwhile starts afresh, as
            // it does when the preset changes while the program runs.
            let (kept_reverb, kept_chorus) = match history.kept.take() {
                Some(kept) => (
                    (kept.presets.0 == reverb).then_some(kept.reverb),
                    (kept.presets.1 == chorus).then_some(kept.chorus),
                ),
                None => (None, None),
            };
            self.dsp.reverb = kept_reverb.unwrap_or_else(fresh_reverb);
            self.dsp.chorus = kept_chorus.unwrap_or_else(fresh_chorus);
        }
    }

    /// `frames` frames went by in silence, unmixed (`Bus::audio_catch_up`
    /// skips them while every source is quiet).
    #[inline]
    pub(crate) fn skip_history(&mut self, frames: usize) {
        if let Some(history) = &mut self.history {
            history.now += frames as u64;
        }
    }

    /// `frames` frames of the preview the Mixer page plays while the
    /// program waits: the last seconds of each source over again, in a
    /// loop, mixed as the program's sound is, at the volumes, the effects
    /// and the mutes set now, interleaved as `Bus::audio_out` is. The
    /// meters show it. None without a history.
    pub fn preview(&mut self, frames: usize) -> Option<Vec<i16>> {
        let mut history = self.history.take()?;
        let len = history.len();
        let mut out = Vec::with_capacity(frames * 2);
        if len == 0 {
            out.resize(frames * 2, 0);
            self.history = Some(history);
            return Some(out);
        }
        self.previewing = true;
        let mut peaks = [0.0f32; CHANNELS];
        let mut played = history.played % len;
        for _ in 0..frames {
            let mut mix = MixFrame::default();
            for channel in Channel::ALL.into_iter().skip(1) {
                if let Some(frame) = history.get(channel.index(), played) {
                    self.add(&mut mix, &mut peaks, channel, frame);
                }
            }
            let (l, r) = self.finish(mix, &mut peaks);
            // In and out at the ends of the loop.
            let edge = played.min(len - 1 - played);
            let fade = if edge < PREVIEW_FADE { edge as f32 / PREVIEW_FADE as f32 } else { 1.0 };
            out.push((l * fade).clamp(-32768.0, 32767.0) as i16);
            out.push((r * fade).clamp(-32768.0, 32767.0) as i16);
            played = (played + 1) % len;
        }
        self.previewing = false;
        history.played = played;
        self.history = Some(history);
        self.add_peaks(peaks);
        Some(out)
    }

    pub fn settings(&self) -> MixerSettings {
        self.settings
    }

    /// The gains of all channels, by `Channel as usize`.
    pub fn gains(&self) -> [f32; CHANNELS] {
        self.gains
    }

    /// Take in the loudest samples of a stretch of output (full scale is
    /// 32768), as `gains` weighed them.
    pub fn add_peaks(&mut self, peaks: [f32; CHANNELS]) {
        for (peak, new) in self.peaks.iter_mut().zip(peaks) {
            *peak = peak.max(new / 32768.0);
        }
    }

    /// How loud each source was since the last call, 0 to 1 and above
    /// where it clips.
    pub fn take_peaks(&mut self) -> [f32; CHANNELS] {
        std::mem::take(&mut self.peaks)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Mix one frame with `sources` adding to it, as `Bus::audio_catch_up`
    /// does.
    fn mix_frame(mixer: &mut Mixer, sources: &[(Channel, (f32, f32))]) -> (f32, f32) {
        let mut frame = MixFrame::default();
        let mut peaks = [0.0; CHANNELS];
        for &(channel, sample) in sources {
            mixer.add(&mut frame, &mut peaks, channel, sample);
        }
        mixer.finish(frame, &mut peaks)
    }

    /// The Mixer page's preview plays each source's own last frames over
    /// again, at the volume set now, which the program's sound had been
    /// mixed at another: what the player hears is the volume being set.
    /// A source that went quiet is silent for the frames it skipped, and
    /// the quiet frames `audio_catch_up` skips count as time gone by.
    #[test]
    fn the_preview_loops_each_source_s_last_frames_at_the_volume_set_now() {
        let mut mixer = Mixer::default();
        assert_eq!(mixer.preview(4), None, "nothing without a history");
        mixer.keep_history(true);
        // 2000 frames: FM all along, the Sound Blaster for the first
        // 1000, then 500 frames of silence skipped unmixed.
        for n in 0..2000 {
            let sb = if n < 1000 { vec![(Channel::Sb, (-50.0, -50.0))] } else { Vec::new() };
            let sources: Vec<_> = [(Channel::Fm, (100.0, 200.0))].into_iter().chain(sb).collect();
            mix_frame(&mut mixer, &sources);
        }
        mixer.skip_history(500);
        let mut settings = mixer.settings();
        settings.set_level(Channel::Fm, 50);
        settings.set_level(Channel::Sb, 200);
        mixer.set(settings);
        mixer.take_peaks();
        let out = mixer.preview(2500).unwrap();
        assert_eq!(out.len(), 5000);
        let frame = |n: usize| (out[2 * n], out[2 * n + 1]);
        assert_eq!(frame(700), (50 - 100, 100 - 100), "FM at half, the Sound Blaster at double");
        assert_eq!(frame(1500), (50, 100), "FM alone once the Sound Blaster stopped");
        assert_eq!(frame(2200), (0, 0), "the silence skipped");
        assert_eq!(frame(0), (0, 0), "faded in at the loop's start");
        assert!(frame(100).0.abs() < 50, "still fading in");
        assert!(mixer.take_peaks()[Channel::Sb.index()] > 0.0, "the meters show the preview");
        // The next call goes on from there, round the loop.
        let more = mixer.preview(2500).unwrap();
        assert_eq!(&more[..], &out[..], "the loop is 2500 frames long");
        // Each time it starts again, it plays from the loop's start.
        mixer.set_play_preview(true);
        mixer.set_play_preview(false);
        mixer.set_play_preview(true);
        assert_eq!(mixer.preview(2500).unwrap(), out);
    }

    /// A source that comes back after a lap of silence leaves no stale
    /// frames from before it, and the preview doesn't go into the history.
    #[test]
    fn a_source_back_after_silence_leaves_no_stale_frames() {
        let mut mixer = Mixer::default();
        mixer.keep_history(true);
        for _ in 0..HISTORY_LEN {
            mix_frame(&mut mixer, &[(Channel::Gus, (300.0, 300.0))]);
        }
        mixer.skip_history(HISTORY_LEN - 10);
        for _ in 0..10 {
            mix_frame(&mut mixer, &[(Channel::Gus, (300.0, 300.0))]);
        }
        let out = mixer.preview(HISTORY_LEN).unwrap();
        let loud = out.chunks(2).filter(|f| f[0] != 0).count();
        assert!(loud <= 10, "{loud} frames sound, of the last 10");
        let now = mixer.history.as_ref().unwrap().now;
        assert_eq!(now, 2 * HISTORY_LEN as u64, "the preview mixed nothing into it");
        mixer.keep_history(false);
        assert!(mixer.history.is_none());
    }

    /// The preview rings through a reverb of its own: once it stops, the
    /// program's reverb rings on with the program's sound alone, as it
    /// does after a wait without the preview. With the program's reverb
    /// in the preview, its sound after the wait, which recordings get,
    /// carried the preview's tail.
    #[test]
    fn the_preview_s_reverb_leaves_the_program_s_alone() {
        let settings = MixerSettings {
            reverb: ReverbPreset::Large,
            ..MixerSettings::default()
        };
        let after_a_wait = |preview: bool| {
            let mut mixer = Mixer::default();
            mixer.set(settings);
            mixer.keep_history(true);
            for _ in 0..2000 {
                mix_frame(&mut mixer, &[(Channel::Fm, (1000.0, 1000.0))]);
            }
            if preview {
                mixer.set_play_preview(true);
                mixer.preview(5000).unwrap();
                mixer.set_play_preview(false);
            }
            (0..100)
                .map(|_| mix_frame(&mut mixer, &[]))
                .collect::<Vec<_>>()
        };
        let tail = after_a_wait(false);
        assert!(
            tail.iter().any(|&frame| frame != (0.0, 0.0)),
            "the reverb rings on"
        );
        assert_eq!(after_a_wait(true), tail);
    }

    #[test]
    fn keys_parse_back() {
        for channel in Channel::ALL {
            assert_eq!(Channel::parse(channel.key()), Some(channel));
        }
        assert_eq!(Channel::parse(" CDAudio "), Some(Channel::CdAudio));
        assert_eq!(Channel::parse("opl"), None);
    }

    #[test]
    fn levels() {
        assert_eq!(parse_level("80"), Ok(80));
        assert_eq!(parse_level(" 150 % "), Ok(150));
        assert_eq!(parse_level("0"), Ok(0));
        assert!(parse_level("201").is_err());
        assert!(parse_level("-5").is_err());
        assert!(parse_level("loud").is_err());
        let mut settings = MixerSettings::default();
        settings.set_level(Channel::Fm, 500);
        assert_eq!(settings.level(Channel::Fm), MAX_LEVEL);
        assert_eq!(settings.level(Channel::Sb), 100);
    }

    /// The volume hotkeys go in steps of 5, from a level between steps to
    /// the next step, and stop at 0 and `MAX_LEVEL`.
    #[test]
    fn volume_steps() {
        let mut settings = MixerSettings::default();
        assert_eq!(settings.step_level(Channel::Master, true), 105);
        assert_eq!(settings.step_level(Channel::Master, false), 100);
        assert_eq!(settings.step_level(Channel::Master, false), 95);
        settings.set_level(Channel::Master, 83);
        assert_eq!(settings.step_level(Channel::Master, true), 85);
        settings.set_level(Channel::Master, 83);
        assert_eq!(settings.step_level(Channel::Master, false), 80);
        settings.set_level(Channel::Master, 3);
        assert_eq!(settings.step_level(Channel::Master, false), 0);
        assert_eq!(settings.step_level(Channel::Master, false), 0);
        settings.set_level(Channel::Master, MAX_LEVEL - 2);
        assert_eq!(settings.step_level(Channel::Master, true), MAX_LEVEL);
        assert_eq!(settings.step_level(Channel::Master, true), MAX_LEVEL);
        assert_eq!(settings.level(Channel::Sb), 100);
    }

    #[test]
    fn gains_and_peaks() {
        let mut mixer = Mixer::default();
        let mut settings = MixerSettings::default();
        settings.set_level(Channel::Speaker, 50);
        settings.set_level(Channel::Master, 200);
        mixer.set(settings);
        let mut peaks = [0.0; CHANNELS];
        let mut mix = MixFrame::default();
        mixer.add(&mut mix, &mut peaks, Channel::Speaker, (1000.0, -1000.0));
        mixer.add(&mut mix, &mut peaks, Channel::Fm, (100.0, 300.0));
        assert_eq!(mix.dry, (600.0, -200.0));
        assert_eq!(mixer.finish(mix, &mut peaks), (1200.0, -400.0));
        assert_eq!(peaks[Channel::Speaker.index()], 500.0);
        assert_eq!(peaks[Channel::Fm.index()], 300.0);
        assert_eq!(peaks[Channel::Master.index()], 1200.0);
        mixer.add_peaks(peaks);
        let taken = mixer.take_peaks();
        assert_eq!(taken[Channel::Master.index()], 1200.0 / 32768.0);
        assert_eq!(mixer.take_peaks(), [0.0; CHANNELS]);
    }

    #[test]
    fn a_silenced_source_shows_on_its_scope_but_isnt_heard() {
        let mut mixer = Mixer { scopes: Some(Box::default()), silenced: 1 << Channel::Fm.index(), ..Mixer::default() };
        let mut peaks = [0.0; CHANNELS];
        let mut mix = MixFrame::default();
        mixer.add(&mut mix, &mut peaks, Channel::Fm, (1000.0, 1000.0));
        mixer.add(&mut mix, &mut peaks, Channel::Sb, (100.0, 300.0));
        assert_eq!(mixer.finish(mix, &mut peaks), (100.0, 300.0));
        let scopes = mixer.scopes.as_ref().unwrap();
        assert_eq!((scopes.at, scopes.frames[Channel::Fm.index()][0], scopes.frames[Channel::Sb.index()][0]), (1, 1000.0, 200.0));
        assert_eq!(scopes.frames[Channel::Master.index()][0], 200.0);
    }

    #[test]
    fn presets_send_the_synthesizers_and_line_out_changes_sides() {
        let mut mixer = Mixer::default();
        let mut settings =
            MixerSettings { reverb: ReverbPreset::Large, chorus: ChorusPreset::Light, ..Default::default() };
        mixer.set(settings);
        assert_eq!(mixer.reverb_send(Channel::Fm), 0.70);
        assert_eq!(mixer.reverb_send(Channel::Gus), 0.70);
        assert_eq!(mixer.reverb_send(Channel::Midi), 0.70);
        assert_eq!(mixer.reverb_send(Channel::Sb), 0.0);
        assert_eq!(mixer.chorus_send(Channel::Gus), 0.33);
        assert_eq!(mixer.chorus_send(Channel::Midi), 0.33);
        // Sends set by hand stay while the preset does.
        mixer.set_reverb_send(Channel::Sb, 0.2);
        settings.set_level(Channel::Sb, 50);
        mixer.set(settings);
        assert_eq!(mixer.reverb_send(Channel::Sb), 0.2);

        let mut peaks = [0.0; CHANNELS];
        let mut mix = MixFrame::default();
        mixer.set_reverse(Channel::Gus, true);
        mixer.add(&mut mix, &mut peaks, Channel::Gus, (100.0, 0.0));
        assert_eq!(mix.dry, (0.0, 100.0));
        let mut mix = MixFrame::default();
        mixer.set_reverse(Channel::Gus, false);
        mixer.set_crossfeed(Channel::Gus, 1.0);
        mixer.add(&mut mix, &mut peaks, Channel::Gus, (100.0, 0.0));
        assert_eq!(mix.dry, (50.0, 50.0));
    }

    #[test]
    fn the_mixes_trade_the_sources_for_their_effects() {
        assert_eq!(parse_mix("30"), Ok(30));
        assert_eq!(parse_mix(" 100 % "), Ok(100));
        assert!(parse_mix("101").is_err());
        assert_eq!(dry_wet(0), (1.0, 0.0));
        assert_eq!(dry_wet(DEFAULT_MIX), (1.0, 1.0));
        assert_eq!(dry_wet(75), (0.5, 1.0));
        assert_eq!(dry_wet(MAX_MIX), (0.0, 1.0));

        let mut mixer = Mixer::default();
        let mut settings = MixerSettings { reverb: ReverbPreset::Small, reverb_mix: 100, chorus_mix: 0, ..MixerSettings::default() };
        mixer.set(settings);
        let mut peaks = [0.0; CHANNELS];
        let mut mix = MixFrame::default();
        // All wet: the FM synthesizer is only heard through the reverb; the
        // Sound Blaster, which isn't sent to it, stays.
        mixer.add(&mut mix, &mut peaks, Channel::Fm, (100.0, 100.0));
        mixer.add(&mut mix, &mut peaks, Channel::Sb, (10.0, 10.0));
        assert_eq!(mix.dry, (10.0, 10.0));
        assert_eq!(mix.reverb, (40.0, 40.0));
        assert_eq!(peaks[Channel::Fm.index()], 100.0, "the meter shows the source");
        // A chorus that is off takes nothing away, however dry its mix.
        settings.chorus_mix = MAX_MIX;
        settings.reverb_mix = 0;
        mixer.set(settings);
        let mut mix = MixFrame::default();
        mixer.add(&mut mix, &mut peaks, Channel::Fm, (100.0, 100.0));
        assert_eq!(mix.dry, (100.0, 100.0));
        assert_eq!(mixer.reverb_wet, 0.0);
        // A send set by hand counts too.
        settings.chorus = ChorusPreset::Light;
        mixer.set(settings);
        assert_eq!(mixer.dry[Channel::Sb.index()], 1.0);
        mixer.set_chorus_send(Channel::Sb, 0.5);
        assert_eq!(mixer.dry[Channel::Sb.index()], 0.0);
        assert_eq!(mixer.dry[Channel::Speaker.index()], 1.0);
    }

    #[test]
    fn filter_names_parse_back() {
        for filter in [SbFilter::Auto, SbFilter::Off] {
            assert_eq!(SbFilter::parse(filter.name()), Some(filter));
        }
        assert_eq!(SbFilter::parse("on"), Some(SbFilter::Auto));
    }
}
