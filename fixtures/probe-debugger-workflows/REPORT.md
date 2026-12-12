# rust-dos debugger performance: DS benchmark rerun

**Runs:** 5 December 2026 (rust-dos 1.9.5, retained) and 7 December 2026
(rust-dos 1.10.0 rerun), macOS 27.2, Apple M1 Max (arm64).  This is a
rerun of the performance workloads in DeepSeek's `MAINTAINER_REPORT.md`,
using the same fDisBull DOSBox-X agent binary.  The retained 1.9.5 raw
samples and runnable harness are in this folder; the 1.10.0 samples are
under `data/1.10.0/`.  The GOG Doom files stayed in a private working
directory.

## Verification of the packaged runner

The corrected harness completed from a fresh checkout on
7 December 2026 UTC, with exit code 0.  It used the same executable
and game-file hashes as the retained run, macOS 27.2 arm64, and
Python 3.13.18.  Preparation held the shared native run lock;
measurement stages held it exclusively.  The source tree and
input/result hashes are in [the verification record].

| Check | Fresh-run result |
| --- | --- |
| Paused inspection | 32 step/register/4 KiB sequences per emulator passed |
| Guest-time advance | All 9 runs reached the 5,000 ms threshold |
| B100 | All 15 runs wrote the exact completion marker |
| Rust Doom | 3 batch and 3 debug runs reported 1,710 gametics |
| Native-agent Doom | 3 exit observations; explicitly unverified and excluded from the verified summary |
| GFX | All 6 complete-gradient checks and 30 screenshot captures passed |
| Separate memory sampling | All 9 runs completed with RSS samples |

The 13 focused harness tests passed on Linux with Python 3.12.16 and
on macOS with Python 3.13.18.  Additional real-emulator cancellation
checks sent TERM to the native shared wrapper around a Rust SPIN run
and HUP around the agent run.  Both stopped their owned children and
returned the expected cancellation status before their holds ended.

The native agent returned no `debug.output.read` messages after Doom
exit and rejected output-redirection arguments.  Exit code 1 therefore
remains an exit observation, not proof of the completed timedemo.  The
runner now says so explicitly and omits those rows from `medians_ms`.
Rust's positive checks read batch stdout or debug text-screen output
after the timing window.  GFX reads back all 64,000 authored pixels
before timing screenshots.

This rerun is functional verification.  All 33 sampled execution
windows exceeded the half-core background-load limit: the lower-bound
other-process load ranged from 1.578 to 3.125 cores.  Its wall times
are not substituted into the historical tables below and support no
optimization or current-main performance claim.  The original JSON
remains unchanged; private logs and game copies remain outside the
repository.

[the verification record]: data/verification-2026-12-07.json

A separate 7 December run used the released rust-dos 1.10.0 binary with
the same harness and agent; its results are in the
[1.10.0 section](#rust-dos-1100-rerun).

## Result for maintainers

The measurements suggest investigating the **interactive debug path**,
especially advancing guest time, servicing individual debugger commands,
and returning screen images.  B100 batch execution is close to DOSBox-X.
These results do not establish a general rust-dos instruction-throughput
deficit.  The historical Doom debug times below are exit observations;
positive completion was not retained, so their cross-emulator ratio is
excluded from the verified comparison.

A separate 1.10.0 rerun, below, did not materially change these conclusions.

| Workload (lower wall time is better) | rust-dos batch | rust-dos debug | DOSBox-X agent | Debug / DOSBox-X |
| --- | ---: | ---: | ---: | ---: |
| B100, about 200.02 million instructions, 5 rounds | 1.386 s | 2.236 s | 1.364 s | 1.64× |
| GOG Ultimate Doom `-timedemo demo1 -nosound`, 3 rounds; historical debug exits | 2.078 s | 19.923 s | 9.534 s | Excluded: completion unverified |
| Advance SPIN.COM by at least 5,000 ms guest time, 3 rounds | — | 5.005 s | 4.985 s normal; **0.190 s fast-forward** | **26.4× vs fast-forward** |
| Paused single-step + registers + 4 KiB read, 32 triplets | — | 49.763 ms | 3.803 ms | **13.1×** |
| Paused GFX.COM screenshot RPC, 15 captures per emulator | — | 16.416 ms | 1.481 ms | **11.1×** |

These are medians.  `data/` has every per-run wall time and the 32
per-command samples.  The B100 and Doom batch numbers include launching
rust-dos; their debug and DOSBox-X numbers start at the target's entry
and end at target completion.  The table is a reproduction of DS's
workflow comparison, not a normalized emulator-core benchmark.  The
`cycles` settings have different meanings in the two emulators.

### B100 and Doom

B100 wrote the exact `BENCH_DONE\r\n` marker in every run.  The debug
server reported about 200.02 million instructions each time.  The B100
wall-time samples, in milliseconds, were:

| Path | Samples | Median |
| --- | --- | ---: |
| rust-dos batch | 1396, 1379, 1502, 1374, 1386 | 1386 |
| rust-dos debug | 2236, 2304, 2203, 2222, 2239 | 2236 |
| DOSBox-X agent | 1440, 1240, 1384, 1364, 1325 | 1364 |

The Doom samples, in seconds, were rust-dos batch **2.168, 2.078,
2.055**; rust-dos debug **19.923, 19.998, 19.852**; and DOSBox-X
agent **9.184, 9.662, 9.534**.  The batch stdout printed `timed 1710
gametics` and exited with code 1 in every round.  The rust-dos debug
log recorded guest exit code 1; a separate DOSBox-X audit observed the
agent's `guest_exit.requested_exit_code = 1`.  The three timing rounds
recorded guest exit, but did not retain that exit-code field.  An exit
code alone cannot distinguish timedemo completion from an error.  The
current runner requires the positive marker for both Rust paths and
excludes native-agent Doom rows from its verified summary.  Doom's
own `realtics` are a guest-visible timer value and are not the host wall
times in the table.

### The interactive gaps

For the 5,000 ms guest-time test, DOSBox-X fast-forward took **189.830,
200.332, 188.460 ms**; DOSBox-X normal took **4981.328, 5000.644,
4985.148 ms**; and rust-dos debug took **5004.967, 5019.427,
5002.320 ms**.  Polling and pause overshot the 5,000 ms target.  The
observed guest times after pause are in `data/spin.json`.  Both normal
paths ran at about real time; the DOSBox-X fast-forward path was about
26 times faster on this test.

The stopped-loop inspection used SPIN.COM in real mode and the normal
DOSBox-X core.  Median latency per call was:

| Call | rust-dos HTTP | DOSBox-X agent RPC |
| --- | ---: | ---: |
| Single step | 16.757 ms | 1.128 ms |
| Registers | 16.010 ms | 1.250 ms |
| 4 KiB memory | 16.650 ms raw | 1.401 ms base64 RPC, plus 0.009 ms decode |

All 32 steps, register comparisons, and 4 KiB reads passed their checks.
The latency is close to one 60 Hz frame **for each rust-dos call**.  In
the tested source, `src/debug/server.rs` lines 421–442 sends a request
to the emulator loop and waits for its reply; `src/debug/run.rs` lines
101–123 drains that queue once per frame.  The B100 debug stats reported
60 fps, a 16.63 ms median frame, and `emulated_speed = 0.99` with
`--fps-cap off`.  This is a concrete place to investigate lower
debugger throughput and the high per-command round-trip cost.  The
tested main build has no debug-server fast-forward API endpoint.

The GFX.COM frame was identical across each emulator's 15 captures.
rust-dos returned a **640×400, 181,942-byte RGBA PNG**; DOSBox-X
returned a **320×200, 4,191-byte RGBA PNG**.  The image area is four
times larger and the PNG is 43.4 times larger in this gradient case.
Both PNGs decoded as RGBA in the current rerun.  DS's original report
called the DOSBox-X PNG indexed; that description does **not** match
this installed agent's current output.  Screenshot latency timed the
RPC only; DOSBox-X base64 decoding and image validation were outside
the clock.  The rust-dos route encodes a full RGBA PNG in
`src/debug/server.rs` lines 950–972 and
`src/capture/png.rs` lines 7–13.  Native-size or compact capture is a
specific follow-up; test both wire size and capture latency after a
change.

### Areas that are already competitive

In three GFX startup rounds, median launch-to-target-entry was **202
ms** for rust-dos debug and **394 ms** for the DOSBox-X agent.  This
includes different setup paths, so it is a user-flow measure rather
than a pure process-start comparison.  Startup does not explain the
slower debug workload.

In a separate B100 memory-sampling run (5 ms sampling interval), median
sampled peak RSS was **26.5 MB** rust-dos batch, **48.4 MB** rust-dos
debug, and **140.8 MB** DOSBox-X agent.  Three samples per path are in
`data/b100-rss.json`.  The sampler perturbed elapsed time, so its wall
times are excluded from the speed table.  RSS is process resident
memory, not total system memory or a game-suite memory qualification.

## rust-dos 1.10.0 rerun

On 7 December 2026 the same harness was run with rust-dos **1.10.0**
(commit `34f144bbf`, binary SHA-256
`fd570c3f0bc29dd90388acc42b736cd97f701310237a9efb29159b2875ac61cc`)
and the same DOSBox-X agent.  The samples are in
[`data/1.10.0/`](data/1.10.0/); the 1.9.5 samples remain in `data/`.

One earlier 1.10.0 attempt was discarded because an unrelated background
filesystem scan was active.  The retained run followed after that scan
ended, but other desktop processes still exceeded the project's
half-core limit: the lower-bound other-process load was **2.2–5.0 CPU
seconds** during roughly 1.4-second B100 runs and **38–50 CPU seconds**
during roughly 20-second Doom debug runs.  These are still diagnostic
timings, not quiet-host release measurements.

| Workload (lower wall time is better) | rust-dos 1.10.0 | DOSBox-X agent | 1.10.0 / DOSBox-X | 1.9.5 reference |
| --- | ---: | ---: | ---: | ---: |
| B100, about 200.02 million instructions, 5 rounds | 1.410 s batch; 2.236 s debug | 1.258 s | 1.12× batch; 1.78× debug | 1.386 / 2.236 / 1.364 s; 1.64× debug |
| GOG Ultimate Doom `-timedemo demo1 -nosound`, 3 rounds; debug exits unverified | 2.080 s batch; 19.837 s debug | 9.253 s* | 0.225× batch; 2.14× debug* | 2.078 / 19.923 / 9.534 s; 2.09× debug* |
| Advance SPIN.COM by at least 5,000 ms guest time, 3 rounds | 5.017 s | 4.986 s normal; **0.197 s fast-forward** | 1.01× normal; **25.5× vs fast-forward** | 5.005 / 4.985 / 0.190 s; 26.4× vs fast-forward |
| Paused single-step + registers + 4 KiB read, 32 triplets | 50.161 ms | 3.804 ms | 13.2× | 49.763 / 3.803 ms; 13.1× |
| Paused GFX.COM screenshot RPC, 15 captures per emulator | 16.165 ms | 1.492 ms | 10.8× | 16.416 / 1.481 ms; 11.1× |

\* The DOSBox-X Doom rows are exit observations, not verified timedemo
completions; the 9.253 s value and its ratio are excluded from the
verified comparison.  The Rust batch and debug routes completed the
`timed 1710 gametics` check in all six runs.  B100 wrote its marker in
15/15 runs, and GFX decoded all 30 captures.

The 1.10.0 run did not remove the frame pacing: B100 debug remained at
60 fps with 139–142 frames and a 16.61–16.65 ms median frame; Doom debug
remained 1,024 frames at 16.63 ms.  Median startup-to-entry was **190 ms**
rust-dos vs **414 ms** DOSBox-X.  Median sampled peak RSS was **28.4 MB**
batch, **49.8 MB** debug, and **141.6 MB** DOSBox-X.

Against 1.9.5, B100 debug was unchanged, Doom debug was 0.4% faster,
paused inspection was 0.8% slower, GFX was 1.5% faster, and SPIN normal
was 0.3% slower — all within run-to-run noise.  The B100 batch gap
widened to 1.12× from 1.02×, but the rust batch was only 1.7% slower than
its 1.9.5 value while the DOSBox-X agent was 7.8% faster; treat that
change as host/run variance.  The interactive-debug recommendation is
unchanged.

## Conditions and interpretation

- rust-dos **1.9.5**, commit `dbd3362886cf7a43e02e4b8698cbc361f5d20ba3`,
  binary SHA-256 `10c27a145976150ef6c38d881926c20e10d0398f1d6fd3a43af49f6730515629`.
- rust-dos **1.10.0**, commit `34f144bbf`, binary SHA-256
  `fd570c3f0bc29dd90388acc42b736cd97f701310237a9efb29159b2875ac61cc`.
- DOSBox-X **2026.10.01**, fDisBull agent **0.33.0-bdd096f**,
  binary SHA-256 `df2080bcd2e65aa8a8511ca0692d45d9b9f5355d673a83967c4abdab9672c47e`.
  This is the patched agent, not stock DOSBox-X.  It used
  `cycles=max`, dynamic core for execution and normal core for the
  stopped inspection.  rust-dos debug used `--cycles max --core auto
  --fps-cap off` for B100/Doom, and a normal core for SPIN/GFX.
- All measurements held the rust-dos **exclusive run lock**.  The
  installed headless DOSBox-X agent normally forces SDL dummy audio.
  The small source interposer in `scripts/` changed only that call to
  **CoreAudio**; every DOSBox-X log recorded `Video dummy, Audio
  coreaudio`.  rust-dos used its null audio output.  The interposer
  SHA-256 in the raw data identifies the exact local build.  The
  DOSBox-X mixer had `nosound=true`, matching the `-nosound` game run.
- The host was **not quiet** for either run.  Other processes consumed
  more than the rust-dos project's half-core timing limit during
  measured windows.  The 1.9.5 run had 2.5–4.8 CPU seconds during
  roughly 1.4-second B100 runs and 41–57 CPU seconds during roughly
  20-second Doom debug runs; the 1.10.0 rerun had 2.2–5.0 and 38–50
  CPU seconds respectively.  These are lower bounds from process-time
  snapshots, not a complete system load trace.  The consistent large
  gaps are useful for directing profiling, but these are **diagnostic
  timings**, not quiet-machine release or regression-acceptance
  numbers.  Rerun the package on a quiet host before claiming an
  optimization gain.

DS's original 1.9.4 report gave different absolute times (for example
3.82 s B100 debug and 46.2 s Doom debug).  Those values came from an
earlier build and incomplete retained logs.  The 1.9.5 table contains
only that rerun's measurements; the 1.10.0 section reports the separate
release check.  The original DinoPark visual
comparison was not reproduced; GFX.COM covers the synthetic screenshot
performance case.  Quake was not in DS's original matrix.  No sound,
input latency, save/restore, or broad compatibility claim follows from
these runs.

## Reproduce

This folder has `run.sh`, four benchmark scripts, the CoreAudio
interposer source, B100/GFX assembly and the sanitized JSON data.
`run.sh` builds the exact COM fixtures and needs one private GOG Doom install;
SPIN.COM is generated by the harness.  It copies Doom into each private
run directory, so set `BENCH_PRIVATE_OUT` outside this repository.
See `README.md` for the command and prerequisites.  The package does
not contain DOOM.EXE, DOOM.WAD, saves, or other proprietary game data.
