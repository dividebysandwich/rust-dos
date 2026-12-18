# Audio clock reads and mixed samples

Apply `ticks.patch` with `git apply` to 337ce9132 and separately to
f8daaec7f. Build each with `cargo build --release --bin rust-dos`.
Run the Dark Sun II and Desert Strike intros and Prehistorik 2 level 1
with the S3 setups as their READMEs describe.

Each peak reset in the runner prints a `MIX` line in `output.txt`. The
first two numbers count calls to `audio_catch_up` and all calls to
`now_ticks` inside them on the emulation thread. The SHA-256 covers
the stereo samples generated so far, in order as little-endian i16,
including silence, before queue trimming or host resampling. Compare
the hashes at corresponding resets and the reads per call. Counts and
hashes are cumulative from startup.
