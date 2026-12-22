# Reproduce the debugger benchmark

Read [REPORT.md](REPORT.md) for the measured result and its limits.
The retained 5 December JSON files contain that run's timing samples;
the 7 December 1.10.0 rerun is under `data/1.10.0/`.
The scripts use
one local GOG Ultimate Doom target plus the included synthetic B100,
GFX, and generated SPIN COM programs.  B100 and GFX are assembled into
private output by `run.sh`.  Game files are never included here.

## Requirements

- macOS arm64, Python 3.13, a rust-dos release binary, and a fDisBull
  patched DOSBox-X agent binary.  The observed versions and SHA-256
  hashes are in the report and JSON metadata.  Stock DOSBox-X does not
  expose the `DOSBoxRPC` agent API used here.  The public
  [fDisBull backend build instructions] explain how to build an agent;
  a new build is a new comparison baseline, so record its identity.
- The fDisBull Python package, with Pillow and psutil available to the
  same Python interpreter.  Set `BENCH_FDISBULL_SITE` to the package's
  `site-packages` directory or its `src` root.
- `nasm`, `clang`, `pkg-config`, and SDL2 (the local run used sdl2-compat
  2.32.74).  `run.sh` compiles the included CoreAudio interposer.
- A private GOG Ultimate Doom DOS directory containing `DOOM.EXE` and
  `DOOM.WAD`.  The run used `DOOM.EXE` SHA-256
  `4970b0d1fefa45836a5723777d2bb41e7932965782678aca6c2bbeec705b38d4`
  and `DOOM.WAD` SHA-256
  `6fdf361847b46228cfebd9f3af09cd844282ac75f3edbb61ca4cb27103ce2e7f`.

## Run

Set the five paths below, choosing a **new private output directory**
on a mounted drive.  The runner copies Doom into its isolated drives.
Do not publish that private directory.  The runner uses
`tools/run-lock.sh` from this checkout by default; `BENCH_RUN_LOCK` can
select another compatible lock wrapper.  Preparation takes the shared
lock; every timing takes the exclusive lock.  Use the native
`rust-dos-lock` on `PATH` when other jobs on the host use that lock.

```bash
export BENCH_RUST_BIN=/path/to/release/rust-dos
export BENCH_DOSBOX_BIN=/path/to/fdisbull/dosbox-layers
export BENCH_FDISBULL_SITE=/path/to/fdisbull/site-packages
export BENCH_DOOM_DIR=/path/to/private/gog-ultimate-doom
export BENCH_PRIVATE_OUT=/path/to/private/new-ds-benchmark-run
./run.sh
```

The full run takes a few minutes.  It runs SPIN/inspection, five B100
rounds, three Doom rounds, 15 GFX screenshots per emulator, then three
separate RSS sampling rounds.  Each subdirectory has `results.json`,
per-run logs, and isolated DOS drives.  The RSS run's elapsed times
are not part of the speed comparison.

`run.sh` requires the chosen output directory to be new.  It does not
delete or overwrite a prior run, and refuses output under the repository
or an unmounted `/Volumes` path.  It makes private output with mode 0700.
The scripts check guest completion, screenshot dimensions and stability,
and the headless DOSBox-X log's `Audio coreaudio` line.  Before timing
GFX captures, both paths must read back all 64,000 gradient bytes.
Rust Doom samples require the `timed 1710 gametics` completion marker
in addition to the expected exit.  The installed DOSBox-X agent cannot
return that marker after exit: its Doom rows are explicitly unverified
diagnostics and are excluded from `medians_ms`.  An exit code of 1
alone does not establish that the timedemo completed.

The runner builds a local DYLD interposer to
change the agent's forced `SDL_AUDIODRIVER=dummy` call to `coreaudio`;
the installed agent binary itself is unchanged.  If macOS ignores the
interposer, the run stops rather than silently measuring dummy audio.

Run on a quiet host for a release-quality speed comparison.  The
included measurements were made while other desktop processes used
more than the rust-dos project's half-core limit, so they are
diagnostic.  The scripts report a lower bound on other-process CPU
time for B100, Doom, and guest-time lookahead.

## Fixtures and data

The generated `B100.COM` is the 73-byte file used in the run, SHA-256
`8d58ff9805ea5dcaa1c6acf7b09f886cc9a721929487e42839014bb4e923391a`.
Its source is `fixtures/BENCH.ASM`; `run.sh` rebuilds it with
`nasm -f bin -DOUTER=10000 -o B100.COM BENCH.ASM`.  The default in the
source is only 1000 outer iterations, so the define matters.

The generated `GFX.COM` is the 36-byte mode-13h gradient program, SHA-256
`5f3a5f4e1ab152b454203c347599bc35932a7bd2e5bb4afc0c21e1288581d7e8`.
Its source is `fixtures/GFX.ASM`.  SPIN.COM is generated as bytes
`EB FE`, an infinite short jump.

The timing data is in `data/spin.json`, `data/b100.json`,
`data/doom.json`, and `data/gfx.json`.  The separate sampled-memory
run is `data/b100-rss.json`.  `data/doom-exit-audit.json` and
`data/doom-stop.json` capture a fourth Doom run that checked the
DOSBox-X guest exit code.  The first-round rust-dos debug statistics
are in `data/b100-debug-stats.json` and
`data/doom-debug-stats.json`.  These JSON files contain hashes,
timing, and debugger state only; they contain no game binary or save
data.

The retained three-round Doom timing data records guest exit but not
positive completion for both debug paths.  `data/doom-exit-audit.json`
and `data/doom-stop.json` retain the separate earlier one-round agent
exit-code check.  Those files are unchanged historical observations;
do not treat their debug-path times as verified equal-work samples.
The current runner's positive Rust Doom checks happen after the timed
operations.  The complete gradient check happens before screenshot
timing, so a partial but stable frame cannot pass.

## Harness checks

The corrected package completed a fresh-checkout macOS run on
7 December 2026 UTC, using the original executable and game hashes.
The [verification record] contains the input hashes, workload counts,
completion checks, cancellation results, and private result-file hashes.
The original timing JSON is unchanged.  All 33 sampled execution
windows exceeded the half-core background-load limit; this rerun
verifies the harness and is not a performance acceptance result.

The standard-library tests use short-lived Python children and authored
data.  They need neither an emulator nor game files:

```bash
bash tools/run-lock.sh heavy debugger-probe-tests 60 -- \
  python3 -B fixtures/probe-debugger-workflows/scripts/test_harness.py -v
```

Run this command from the repository root.  The focused workflow also
runs it on Linux and macOS with Python 3.13 when the harness changes.
The checks cover cancellation during startup and shutdown, compiler
descendant cleanup, incomplete Doom/GFX results, and exclusion of
unverified Doom rows from timing summaries.  The shell runner forwards
cancellation and waits; the Python runners stop and reap their owned
children before releasing the lock.  Rust debug launches also use
`--exit-with-parent`.

[verification record]: data/verification-2026-12-07.json
[fDisBull backend build instructions]: https://github.com/seeker-cyber-maker/fDisBull/blob/90a7ba8e549b6d8c50a0dce86071a2578e407fde/experimental/dosbox-x/layers/README.md
