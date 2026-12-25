//! General MIDI with a SoundFont, played by OxiSynth (`vendor/oxisynth`),
//! a Rust version of FluidSynth.

use std::io::BufReader;
use std::path::Path;

use oxisynth::{
    ChorusParams, GeneratorType, LoadError, MidiEvent, ReverbParams, SoundFont, Synth,
    SynthDescriptor,
};

/// Frames rendered at a time.
const BLOCK: usize = 64;
/// Bank Select's second controller.
const BANK_LSB: u8 = 32;
/// The sustain pedal.
const PEDAL: u8 = 64;
/// Reset All Controllers, a channel mode message that comes as one.
const RESET_CONTROLLERS: u8 = 121;

pub struct SoundFontSynth {
    synth: Synth,
    /// A block of rendered frames and how many were used.
    block: ([f32; BLOCK], [f32; BLOCK], usize),
    /// Whether it has had a note since the last reset: until then all it
    /// renders is silence.
    played: bool,
}

impl SoundFontSynth {
    /// Load the SoundFont at `path`, an SF2 file or a compressed SF3.
    pub fn new(path: &Path) -> Result<Self, String> {
        let error = |e: String| format!("{}: {}", path.display(), e);
        let file = std::fs::File::open(path).map_err(|e| error(e.to_string()))?;
        let font = SoundFont::load(&mut BufReader::new(file)).map_err(|e| error(why(e)))?;
        let mut synth = Synth::new(SynthDescriptor {
            sample_rate: rust_dos_audio_core::RATE as f32,
            // Beside the other sound cards as loud as FluidSynth's own
            // default of 0.2 would be at half their volume.
            gain: 0.4,
            polyphony: 128,
            ..Default::default()
        })
        .map_err(|e| format!("{e:?}"))?;
        set_effects(&mut synth);
        synth.add_font(font, true);
        Ok(Self {
            synth,
            block: ([0.0; BLOCK], [0.0; BLOCK], BLOCK),
            played: false,
        })
    }

    /// Silence everything and go back to the defaults.
    pub fn reset(&mut self) {
        self.send(MidiEvent::SystemReset);
        set_effects(&mut self.synth);
        self.block.2 = BLOCK;
        self.played = false;
    }

    /// Whether `render` gives silence, and only the phase of the chorus
    /// would move on.
    pub fn is_idle(&self) -> bool {
        !self.played
    }

    /// A channel message: status and data bytes.
    pub fn message(&mut self, status: u8, d1: u8, d2: u8) {
        let channel = status & 0x0F;
        self.played |= status & 0xF0 == 0x90 && d2 > 0;
        let event = match status & 0xF0 {
            0x80 => MidiEvent::NoteOff { channel, key: d1 },
            0x90 => MidiEvent::NoteOn {
                channel,
                key: d1,
                vel: d2,
            },
            0xA0 => MidiEvent::PolyphonicKeyPressure {
                channel,
                key: d1,
                value: d2,
            },
            // A SoundFont's variations are in the banks that the first
            // controller names, as on a Roland GS module, which takes no
            // notice of the second.
            0xB0 if d1 == BANK_LSB => return,
            0xB0 if d1 == RESET_CONTROLLERS => return self.reset_controllers(channel),
            0xB0 => MidiEvent::ControlChange {
                channel,
                ctrl: d1,
                value: d2,
            },
            0xC0 => MidiEvent::ProgramChange {
                channel,
                program_id: d1,
            },
            0xD0 => MidiEvent::ChannelPressure { channel, value: d1 },
            0xE0 => MidiEvent::PitchBend {
                channel,
                value: u16::from(d2) << 7 | u16::from(d1),
            },
            _ => return,
        };
        self.send(event);
    }

    /// Reset All Controllers. It lifts the pedal, which ends the notes that
    /// the pedal holds, and the channel keeps its tuning. OxiSynth would let
    /// those notes play on and forget the tuning.
    fn reset_controllers(&mut self, channel: u8) {
        let tuning = [GeneratorType::CoarseTune, GeneratorType::FineTune]
            .map(|part| (part, self.synth.r#gen(channel, part).unwrap_or_default()));
        for ctrl in [PEDAL, RESET_CONTROLLERS] {
            self.send(MidiEvent::ControlChange {
                channel,
                ctrl,
                value: 0,
            });
        }
        for (part, value) in tuning {
            let _ = self.synth.set_gen(channel.into(), part, value);
        }
    }

    /// An event that the synthesizer refuses, such as a note on a channel
    /// for which the SoundFont has no instrument, plays nothing.
    fn send(&mut self, event: MidiEvent) {
        let _ = self.synth.send_event(event);
    }

    /// One stereo frame, at the mixer's rate and level.
    pub fn render(&mut self) -> (f32, f32) {
        let (left, right, at) = &mut self.block;
        if *at == BLOCK {
            self.synth.write((&mut left[..], &mut right[..]));
            *at = 0;
        }
        let frame = (left[*at] * 32767.0, right[*at] * 32767.0);
        *at += 1;
        frame
    }
}

/// Set the reverb and the chorus to FluidSynth's newer defaults, which
/// turned both down (`FLUID_REVERB_DEFAULT_*` and `FLUID_CHORUS_DEFAULT_*`
/// in its fluid_synth.h). OxiSynth has the older ones, with a chorus louder
/// than the instruments. Its reset goes back to that chorus, and leaves the
/// reverb without its room and damping, so they are set again after each
/// one.
fn set_effects(synth: &mut Synth) {
    synth.set_reverb_params(&ReverbParams {
        roomsize: 0.5,
        damp: 0.2,
        width: 0.8,
        level: 0.7,
    });
    synth.set_chorus_params(&ChorusParams {
        nr: 3,
        level: 0.6,
        // FluidSynth's is 0.2 Hz, which is slower than OxiSynth's chorus
        // goes: this is its slowest.
        speed: 0.29,
        depth: 4.25,
        ..Default::default()
    });
}

/// What is wrong with a file, for the user.
fn why(error: LoadError) -> String {
    match error {
        LoadError::Io(e) if e.kind() == std::io::ErrorKind::UnexpectedEof => {
            "the file is cut short, or isn't a SoundFont".to_string()
        }
        LoadError::Io(e) => e.to_string(),
        LoadError::Parsing(_) => "not a SoundFont, or a damaged one".to_string(),
        LoadError::SampleNotFound { .. } | LoadError::InstrumentNotFound { .. } => {
            format!("a damaged SoundFont ({error})")
        }
        LoadError::Version { version, .. } => format!(
            "a SoundFont of version {}.{}, which isn't supported",
            version.major, version.minor
        ),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const DRUMS: u8 = 9;
    const ALL_SOUND_OFF: u8 = 120;

    /// A chunk of a RIFF file.
    fn chunk(id: &[u8; 4], body: &[u8]) -> Vec<u8> {
        let mut chunk = id.to_vec();
        chunk.extend((body.len() as u32).to_le_bytes());
        chunk.extend(body);
        chunk.resize(chunk.len().next_multiple_of(2), 0);
        chunk
    }

    fn list(id: &[u8; 4], kind: &[u8; 4], chunks: &[Vec<u8>]) -> Vec<u8> {
        chunk(id, &[kind.to_vec(), chunks.concat()].concat())
    }

    fn words(words: &[u16]) -> Vec<u8> {
        words.iter().flat_map(|w| w.to_le_bytes()).collect()
    }

    fn name(name: &str) -> Vec<u8> {
        let mut field = name.as_bytes().to_vec();
        field.resize(20, 0);
        field
    }

    /// A SoundFont whose presets, each a bank and a program, play a square
    /// wave: the first of 100 Hz on every key, the second of 200 Hz, and so
    /// on.
    fn soundfont(presets: &[(u16, u16)]) -> Vec<u8> {
        soundfont_with(presets, &[])
    }

    /// The same with more generators in each instrument: pairs of a
    /// generator and its amount.
    fn soundfont_with(presets: &[(u16, u16)], more: &[u16]) -> Vec<u8> {
        const RATE: u32 = 44100;
        let gens = 3 + more.len() as u16 / 2;
        let (mut samples, mut headers) = (Vec::new(), Vec::new());
        let (mut phdr, mut pbag, mut pgen) = (Vec::new(), Vec::new(), Vec::new());
        let (mut inst, mut ibag, mut igen) = (Vec::new(), Vec::new(), Vec::new());
        for (n, &(bank, program)) in presets.iter().enumerate() {
            let period = RATE / (100 * (n as u32 + 1));
            let start = (samples.len() / 2) as u32;
            for at in 0..period * 4 {
                let level: i16 = if at % period < period / 2 {
                    9000
                } else {
                    -9000
                };
                samples.extend(level.to_le_bytes());
            }
            let end = (samples.len() / 2) as u32;
            samples.extend([0; 92]);
            headers.extend(name("square"));
            for field in [start, end, start + period, start + period * 3, RATE] {
                headers.extend(field.to_le_bytes());
            }
            headers.extend([60, 0, 0, 0, 1, 0]);

            let n = n as u16;
            phdr.extend(name("preset"));
            phdr.extend(words(&[program, bank, n, 0, 0, 0, 0, 0, 0]));
            pbag.extend(words(&[n, 0]));
            pgen.extend(words(&[41, n]));
            inst.extend(name("instrument"));
            inst.extend(words(&[n]));
            ibag.extend(words(&[n * gens, 0]));
            // Looped, the same pitch on every key, the sample.
            igen.extend(words(&[54, 1, 56, 0]));
            igen.extend(words(more));
            igen.extend(words(&[53, n]));
        }
        let count = presets.len() as u16;
        phdr.extend(name("EOP"));
        phdr.extend(words(&[0, 0, count, 0, 0, 0, 0, 0, 0]));
        pbag.extend(words(&[count, 0]));
        pgen.extend(words(&[0, 0]));
        inst.extend(name("EOI"));
        inst.extend(words(&[count]));
        ibag.extend(words(&[count * gens, 0]));
        igen.extend(words(&[0, 0]));
        headers.extend(name("EOS"));
        headers.extend([0; 26]);

        let info = [
            chunk(b"ifil", &words(&[2, 1])),
            chunk(b"isng", b"EMU8000\0"),
            chunk(b"INAM", b"test\0\0"),
        ];
        let hydra = [
            chunk(b"phdr", &phdr[..]),
            chunk(b"pbag", &pbag),
            chunk(b"pmod", &[0; 10]),
            chunk(b"pgen", &pgen),
            chunk(b"inst", &inst),
            chunk(b"ibag", &ibag),
            chunk(b"imod", &[0; 10]),
            chunk(b"igen", &igen),
            chunk(b"shdr", &headers),
        ];
        let lists = [
            list(b"LIST", b"INFO", &info),
            list(b"LIST", b"sdta", &[chunk(b"smpl", &samples)]),
            list(b"LIST", b"pdta", &hydra),
        ];
        list(b"RIFF", b"sfbk", &lists)
    }

    /// `load` of a file with `contents`.
    fn load(test: &str, contents: &[u8]) -> Result<SoundFontSynth, String> {
        let file = format!("rust-dos-{}-{test}.sf2", std::process::id());
        let path = std::env::temp_dir().join(file);
        std::fs::write(&path, contents).unwrap();
        let synth = SoundFontSynth::new(&path);
        std::fs::remove_file(&path).unwrap();
        synth
    }

    /// The highest level of the next 20,000 frames.
    fn loudest(synth: &mut SoundFontSynth) -> f32 {
        let frames = (0..20_000).map(|_| synth.render());
        frames.fold(0.0f32, |top, f| top.max(f.0.abs()).max(f.1.abs()))
    }

    /// The pitch that a note on `channel` plays, in Hz.
    fn pitch(synth: &mut SoundFontSynth, channel: u8) -> usize {
        // No reverb or chorus.
        synth.message(0xB0 | channel, 91, 0);
        synth.message(0xB0 | channel, 93, 0);
        synth.message(0x90 | channel, 60, 127);
        let frames: Vec<f32> = (0..rust_dos_audio_core::RATE / 2)
            .map(|_| synth.render().0)
            .collect();
        synth.message(0xB0 | channel, 120, 0);
        let rises = frames.windows(2).filter(|w| w[0] < 0.0 && w[1] >= 0.0);
        // To the nearest of the test's pitches.
        (rises.count() * 2 + 50) / 100 * 100
    }

    /// The drums' channel has the standard kit from the start, after a reset
    /// (rust-dos resets the synthesizer when a program ends) and for a kit
    /// that the SoundFont lacks.
    #[test]
    fn the_drums_stay_drums() {
        let font = soundfont(&[(0, 0), (128, 0), (128, 8)]);
        let mut synth = load("drums", &font).unwrap();
        assert_eq!((pitch(&mut synth, 0), pitch(&mut synth, DRUMS)), (100, 200));
        synth.message(0xC0 | DRUMS, 8, 0);
        assert_eq!(pitch(&mut synth, DRUMS), 300);
        synth.reset();
        assert_eq!((pitch(&mut synth, 0), pitch(&mut synth, DRUMS)), (100, 200));
        synth.message(0xC0 | DRUMS, 25, 0);
        assert_eq!(pitch(&mut synth, DRUMS), 200);
    }

    /// A GS file selects a variation with the bank's first controller and
    /// sends 0 for the second. One that the SoundFont lacks plays the
    /// program itself.
    #[test]
    fn a_bank_is_the_first_controllers() {
        let font = soundfont(&[(0, 0), (0, 4), (8, 4)]);
        let mut synth = load("banks", &font).unwrap();
        for (bank, hz) in [(0, 200), (8, 300), (16, 200)] {
            synth.message(0xB1, 0, bank);
            synth.message(0xB1, BANK_LSB, 0);
            synth.message(0xC1, 4, 0);
            assert_eq!(pitch(&mut synth, 1), hz, "bank {bank}");
        }
    }

    /// The same messages after a reset give the same sound as before it, to
    /// the bit, with the same reverb and chorus.
    #[test]
    fn a_reset_starts_over() {
        let mut synth = load("reset", &soundfont(&[(0, 0), (128, 0)])).unwrap();
        // The first time from the loaded file, the second after a reset.
        let mut play = || {
            for controller in [91, 93] {
                synth.message(0xB0, controller, 127);
            }
            synth.message(0xE0, 0, 0x50);
            synth.message(0x90, 60, 100);
            synth.message(0x99, 40, 90);
            let frames: Vec<_> = (0..20_000).map(|_| synth.render()).collect();
            synth.reset();
            frames
        };
        let first = play();
        assert!(first.iter().any(|f| f.0.abs() > 100.0));
        assert!(first == play());
    }

    /// Until its first note, and from a reset to the next one, the
    /// synthesizer counts as idle, and what it doesn't render then is
    /// silence: no reverb or chorus is left over from before.
    #[test]
    fn it_is_silent_while_idle() {
        let mut synth = load("idle", &soundfont(&[(0, 0)])).unwrap();
        assert!(synth.is_idle());
        assert!(loudest(&mut synth) < 0.5);
        for controller in [91, 93] {
            synth.message(0xB0, controller, 127);
        }
        assert!(synth.is_idle());
        synth.message(0x90, 60, 127);
        assert!(!synth.is_idle());
        assert!(loudest(&mut synth) > 100.0);
        synth.reset();
        assert!(synth.is_idle());
        assert!(loudest(&mut synth) < 0.5);
    }

    /// A note that only the pedal holds ends with All Sound Off, and with
    /// Reset All Controllers, which lifts the pedal.
    #[test]
    fn a_held_note_ends() {
        let mut synth = load("held", &soundfont(&[(0, 0)])).unwrap();
        for controller in [ALL_SOUND_OFF, RESET_CONTROLLERS] {
            synth.reset();
            synth.message(0xB0, PEDAL, 127);
            synth.message(0x90, 60, 127);
            synth.message(0x80, 60, 0);
            loudest(&mut synth);
            assert!(loudest(&mut synth) > 100.0, "{controller}: not held");
            synth.message(0xB0, controller, 0);
            // Its release.
            loudest(&mut synth);
            assert!(loudest(&mut synth) < 0.5, "{controller}: still plays");
        }
    }

    /// The tuning that a program gives a channel outlasts Reset All
    /// Controllers, and ends with the program.
    #[test]
    fn a_tuning_stays() {
        let mut synth = load("tuning", &soundfont(&[(0, 0)])).unwrap();
        // Registered parameter 2, the coarse tuning: an octave up.
        for (controller, value) in [(101, 0), (100, 2), (6, 76)] {
            synth.message(0xB0, controller, value);
        }
        assert_eq!(pitch(&mut synth, 0), 200);
        synth.message(0xB0, RESET_CONTROLLERS, 0);
        assert_eq!(pitch(&mut synth, 0), 200);
        synth.reset();
        assert_eq!(pitch(&mut synth, 0), 100);
    }

    /// The coarse tuning goes down as well as up.
    #[test]
    fn a_tuning_goes_down() {
        let mut synth = load("down", &soundfont(&[(0, 0), (0, 1)])).unwrap();
        synth.message(0xC0, 1, 0);
        for (controller, value) in [(101, 0), (100, 2), (6, 52)] {
            synth.message(0xB0, controller, value);
        }
        assert_eq!(pitch(&mut synth, 0), 100);
    }

    /// No controllers that a program sends end rust-dos: SoundFont's own
    /// parameters are counted up, here past what the counter holds.
    #[test]
    fn a_parameter_out_of_range_is_ignored() {
        let mut synth = load("range", &soundfont(&[(0, 0)])).unwrap();
        synth.message(0xB0, 99, 120);
        for lsb in [102, 102, 102, 102, 0] {
            synth.message(0xB0, 98, lsb);
        }
        synth.message(0xB0, 6, 0);
        assert_eq!(pitch(&mut synth, 0), 100);
    }

    /// A zone that sounds as another key than the one played ends with the
    /// key that was played.
    #[test]
    fn a_zone_with_its_own_key_ends() {
        let font = soundfont_with(&[(0, 0)], &[46, 72]);
        let mut synth = load("key", &font).unwrap();
        synth.message(0x90, 60, 127);
        assert!(loudest(&mut synth) > 100.0);
        synth.message(0x80, 60, 0);
        loudest(&mut synth);
        assert!(loudest(&mut synth) < 0.5);
    }

    /// An instrument can move its sample's loop back: here the loop starts
    /// 330 points later and ends 331 earlier, which leaves a wave of 221.
    #[test]
    fn a_loop_can_move_back() {
        let font = soundfont_with(&[(0, 0)], &[2, 330, 3, (-331i16) as u16]);
        let mut synth = load("loop", &font).unwrap();
        assert_eq!(pitch(&mut synth, 0), 200);
    }

    /// Data after the SoundFont, inside the file's length or cut off, is no
    /// reason to refuse it.
    #[test]
    fn data_after_the_soundfont_is_ignored() {
        let mut font = soundfont(&[(0, 0)]);
        font.extend(chunk(b"junk", &[0; 6]));
        let whole = font.len() as u32 - 8;
        for length in [whole, whole + 100] {
            font[4..8].copy_from_slice(&length.to_le_bytes());
            let mut synth = load("after", &font).unwrap();
            assert_eq!(pitch(&mut synth, 0), 100);
        }
    }

    /// A file that is no SoundFont, or a part of one, is refused with the
    /// reason.
    #[test]
    fn a_wrong_file_is_refused() {
        let font = soundfont(&[(0, 0)]);
        let wave = [b"RIFF\x24\0\0\0WAVEfmt ".as_slice(), &[0; 40]].concat();
        let files = [
            ("empty", &b""[..]),
            ("text", b"Not a SoundFont, but the notes about one."),
            ("wave", &wave),
            ("cut", &font[..font.len() / 2]),
        ];
        for (test, contents) in files {
            let error = load(test, contents).err().expect(test);
            assert!(error.contains("SoundFont"), "{test}: {error}");
            assert!(error.contains(".sf2: "), "{test}: {error}");
        }
    }
}
