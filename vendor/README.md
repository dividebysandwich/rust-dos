# Vendored crates

## oxideav-indeo

`oxideav-indeo/` is release 0.0.5 of the
[oxideav-indeo](https://github.com/OxideAV/oxideav-indeo) crate, as
crates.io serves it (its `Cargo.toml`, `LICENSE`, `README.md`,
`CHANGELOG.md`, `src/` and `examples/`), with one change in
`src/indeo3/cell_decoder.rs`: Indeo 3's cell families C and D.

The release decodes Indeo 3 cells of families A, B, E and F, and
answers `UnsupportedFamily` for C and D, the 4 by 8 cells (mode bytes
`3x`/`4x` without motion compensation, `Bx`/`Cx` with it), which its
fixtures don't have. A Fork in the Tale's films use them in nearly
every frame (issue 3317). C and D are E and F without the horizontal
doubling: each code gives a row of four pixels stored as a row pair,
the first row the average with the row above, the second the row, and
for D the deltas go onto both rows of the motion-compensated content.
The change makes `body_8x8` a `body_pairs` that takes a `wide` flag,
which picks 8 or 4 pixel wide blocks, and passes it to its helpers,
which lose `doubled` from their names. The crate's own `README.md` is
the release's, and still lists C and D as reported unsupported.

Checked against FFmpeg's `indeo3` decoder as a reference, picture for
picture (`-pix_fmt yuv410p`, the crate's planes against FFmpeg's): all
frames of 13 of the 14 films of the game's first disc are byte for byte
the same, 59,285 frames. In the 14th, which restarts its frame numbers
at its third frame, FFmpeg's pictures go wrong from the fifth frame on
(a picture of torn blocks), where the crate's, which follows Intel's
driver in choosing the reference after such a restart, give the scene.
No FFmpeg code was read or used for the change; FFmpeg's output was
only compared with.

The crate is under the MIT licence (`oxideav-indeo/LICENSE`, copyright
Karpelès Lab Inc.), which allows the copy as long as that file stays
with it. THIRD-PARTY-NOTICES carries its licence, the entry naming the
folder (`tools/third_party_notices.py` lists the crates in `vendor/`).
The change is upstream as [pull request
12](https://github.com/OxideAV/oxideav-indeo/pull/12), whose two commits
are this change to `src/indeo3/cell_decoder.rs` (the file is the same as
at the pull request's head, de4d2dcc7) and a test of families C and D in
the crate's `tests/`, which the copy leaves out, as the crate's packages
do. The pull request is on the crate's master, which has commits after
0.0.5; the copy stays 0.0.5 with this change, and the tree carries it
until a release has the pull request, then goes back to the registry's
(below). The rust-dos test `indeo_3_decodes_its_4_by_8_cells`
(`src/win32/vfw/codec.rs`) decodes cells of families C and D, built by
hand, and checks them against families E and F.

The root `Cargo.toml` names the folder as a path dependency and keeps it
out of the workspace, so `cargo test --workspace`, clippy and rustfmt
leave it alone. The libretro and web manifests get the crate through
their dependency on `rust-dos`, and the code names it `oxideav_indeo`
as it would the registry's.

### Going back to the registry's

When a release has families C and D:

1. Record the pictures the vendored decoder gives for an Indeo 3 movie
   with them, such as one of A Fork in the Tale's films:

   ```
   RUST_DOS_AVI=movie.avi cargo test --lib vfw::codec -- --ignored --nocapture
   ```

2. In the root `Cargo.toml`, replace
   `oxideav-indeo = { path = "vendor/oxideav-indeo" }` with the release,
   pinned (`oxideav-indeo = "=0.0.N"`), and shorten the comment above
   it.
3. In the same file, take `"vendor/oxideav-indeo"` out of `exclude` under
   `[workspace]`.
4. `git rm -r vendor/oxideav-indeo`, and delete its section here.
5. Update the lock files:

   ```
   cargo update --workspace
   cargo update --workspace --manifest-path libretro/Cargo.toml
   cargo update --workspace --manifest-path web/Cargo.toml
   ```

6. Run `python tools/third_party_notices.py`, which names the release
   in THIRD-PARTY-NOTICES without the folder.
7. Run `cargo test --lib vfw::` and the command of step 1 again, which
   must print the same line.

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
