# Vendored crates

## oxisynth and soundfont

`oxisynth/` and `soundfont/` are two of the crates of
[OxiSynth](https://github.com/PolyMeilex/OxiSynth), the synthesizer that
plays General MIDI with a SoundFont (`crates/mpu401/src/soundfont.rs`),
from its repository at 151b2be, where they are the releases 0.1.0 with
small clean-ups. `oxisynth-chorus` and `oxisynth-reverb`, unchanged, come
from the registry. Each folder has the crate's `src/` and `LICENSE`, and a
`Cargo.toml` that works outside of OxiSynth's workspace. Its test fonts and
the tests in `tests/` are left out.

The copy was changed in December 2026. Each change is a pull request there:

- [52](https://github.com/PolyMeilex/OxiSynth/pull/52): instruments with a
  scale tuning play at the right pitch;
- [53](https://github.com/PolyMeilex/OxiSynth/pull/53): soft notes aren't
  darkened, as in FluidSynth;
- [54](https://github.com/PolyMeilex/OxiSynth/pull/54): the modulation
  envelope's attack is convex, as in FluidSynth;
- [55](https://github.com/PolyMeilex/OxiSynth/pull/55): a damaged SoundFont
  or another file gives an error, where it ended the program, samples with
  the same name are told apart, and SF3 files whose sample data has an odd
  length load;
- [56](https://github.com/PolyMeilex/OxiSynth/pull/56): the drums' channel
  keeps its drums after a reset, which comes whenever a program ends;
- [57](https://github.com/PolyMeilex/OxiSynth/pull/57): a coarse
  tuning below 64 lowers the pitch and a SoundFont parameter (NRPN) out of
  range is ignored, where both could end the program, and All Sound Off
  ends the notes that the pedal holds;
- [58](https://github.com/PolyMeilex/OxiSynth/pull/58): a zone that
  forces a key number ends with the key that was played;
- [59](https://github.com/PolyMeilex/OxiSynth/pull/59): an
  instrument can move the points of its sample back, and the end's fine
  offset counts;
- [60](https://github.com/PolyMeilex/OxiSynth/pull/60): a file loads
  with data after the SoundFont, or with a sample type that the format
  doesn't define;
- [61](https://github.com/PolyMeilex/OxiSynth/pull/61): an SF3 sample
  keeps a loop that spans all of it.

`oxisynth` is under the LGPL 2.1 and `soundfont` under the MIT licence.

When a release has them all, name it in `crates/mpu401/Cargo.toml` in place
of the path, with the feature `sf3`, delete both folders and their entries
in the root `Cargo.toml`'s `exclude`, update the lock files, and run
`python tools/third_party_notices.py` and `cargo test -p rust-dos-mpu401
--features midi`.
