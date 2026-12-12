# Debugger performance: diagnostic comparison and priorities

This is a proposal for investigation, not an implementation or a
regression threshold. On 5 December 2026, we reran debugger workflows
on macOS arm64 with rust-dos 1.9.5 (`dbd336288`) and a locally patched
DOSBox-X 2026.10.01 agent. A separate 6 December reviewer package used
the same executables and reported similar gaps. The source paths
discussed below were checked again at rust-dos 1.10.0 (`34f144bbf`);
the timing measurements were **not** repeated on 1.10.0.

The corrected packaged harness has since completed a fresh-checkout
macOS run with the same 1.9.5 and agent executables. Its [verification
record] covers positive completion, full-gradient capture readiness,
process cleanup, and the native Doom result that remains unverified.
The host exceeded the timing-load limit, so this validates the harness
and does not update the performance comparisons below.

[verification record]: ../fixtures/probe-debugger-workflows/data/verification-2026-12-07.json

The rust-dos executable SHA-256 was
`10c27a145976150ef6c38d881926c20e10d0398f1d6fd3a43af49f6730515629`;
the patched DOSBox-X executable SHA-256 was
`df2080bcd2e65aa8a8511ca0692d45d9b9f5355d673a83967c4abdab9672c47e`.

The comparison agent uses fDisBull's RPC extension to DOSBox-X. It is
not stock DOSBox-X. The Mac transport uses inherited POSIX pipes with
newline-delimited JSON. No result here measures Windows pipes.

## Measured workflows

All numbers are medians of wall-clock samples. In each cell, the first
value is the 5 December rerun and the second is from the 6 December
reviewer package. Its hashes and arithmetic were checked, but its
sample origin was not independently reproduced. Lower is faster.

| Workflow | rust-dos | DOSBox-X agent | Interpretation |
| --- | ---: | ---: | --- |
| Paused `step` + registers + 4 KiB read, 32 triplets | 49.763; 49.918 ms | 3.803; 3.832 ms | About 13 times slower for this interactive sequence |
| Advance `SPIN.COM` by at least 5,000 ms guest time, 3 rounds | 5.005; 5.005 s | 0.190; 0.192 s with fast-forward | About 26 times slower for the threshold workflow |
| GOG Ultimate Doom `-timedemo demo1 -nosound`, 3 rounds, debug path | 19.923; 20.771 s | 9.534; 9.567 s | Historical exit observations; completion unverified |
| Same Doom timedemo, rust-dos `--batch` | 2.078; 2.062 s | — | Shows why the debug path merits separate profiling |
| `B100.COM`, about 200 million instructions, 5 rounds, debug path | 2.236; 2.218 s | 1.364; 1.493 s | Smaller gap than the paced Doom workflow |
| Mode 13h `GFX.COM` screenshot RPC, 15 calls | 16.416; 16.289 ms | 1.481; 1.640 ms | Different image sizes and response work |

The 5 December paused-call medians were 16.757 ms for one step,
16.010 ms for registers, and 16.650 ms for a 4 KiB read on rust-dos;
the agent's calls were 1.128, 1.250, and 1.401 ms, respectively.
Every step and readback in that run passed its checks. Both dates used
the same `EB FE` spin fixture. The Doom runs reported a guest exit;
the 5 December audit separately checked the requested exit code. Neither
establishes the positive timedemo completion marker for both debug
paths, so the Doom cross-emulator ratio is excluded. The current runner
requires the marker for both Rust paths and records native-agent Doom
exits as unverified diagnostics outside its timing summary.

For the 5 December rerun, individual elapsed samples were:

| Workload/path | Wall-clock samples |
| --- | --- |
| B100 rust-dos batch | 1.396, 1.379, 1.502, 1.374, 1.386 s |
| B100 rust-dos debug | 2.236, 2.304, 2.203, 2.222, 2.239 s |
| B100 DOSBox-X agent | 1.440, 1.240, 1.384, 1.364, 1.325 s |
| Doom rust-dos batch | 2.168, 2.078, 2.055 s |
| Doom rust-dos debug | 19.923, 19.998, 19.852 s |
| Doom DOSBox-X agent | 9.184, 9.662, 9.534 s |
| SPIN rust-dos debug | 5.005, 5.019, 5.002 s |
| SPIN DOSBox-X fast-forward | 0.190, 0.200, 0.188 s |

These are **workflow** comparisons, not emulator-core throughput
comparisons. Rust-dos batch time includes process launch; its debug
time starts at program entry. DOSBox-X agent time starts after its
session is set up. The cycle settings and audio setups differ. The
fast-forward path can overshoot the 5,000 ms target: the 6 December
agent landed at 5,770–5,871 ms, versus 5,036–5,064 ms for rust-dos.
Do not read the 26-times ratio as equal guest work per second. The host
was not quiet during either run; these measurements select profiling
targets, not a release speed claim.

## Suggested order of investigation

### 1. Paused request wake-up and response latency

The roughly 16 ms cost of each rust-dos paused call resembles a 60 Hz
frame. The HTTP handler [queues a request and waits for its reply],
`DebugHub::poll` [drains requests during the main loop], and the loop
[calls the pacer's frame wait]. This is a source-backed candidate cause,
not an isolated timing attribution. First record queue wait, emulation
thread dispatch, response formatting, and client round trip separately.
Then test a wake-on-request paused loop while preserving event service.
Measure p50/p95 for `step`, registers, memory, and their sequence.

[queues a request and waits for its reply]: ../src/debug/server.rs
[drains requests during the main loop]: ../src/debug/run.rs
[calls the pacer's frame wait]: ../src/main.rs

`step` already returns registers. A client that only needs those can
avoid a second call today. A proposed composite operation should return
requested observations at the **resulting stop**; executing `step` and
reading its post-step state within one paused poll pass is not the right
execution model.

### 2. Bounded unpaced debug execution

The debug API has `resume` with `until_ms` in deterministic mode, but
does not expose the front end's fast-forward control. `--batch` and the
agent fast-forward result suggest looking at pacing before optimizing
instruction execution. Investigate an explicitly bounded unpaced
`resume`, with guest-time target, host timeout, stop reason, actual
guest time, and speed restoration specified. Check deterministic mode,
audio, breakpoints, and cleanup on timeout or transport failure.

fDisBull's [bounded fast-forward call] is an implementation example. It
reports actual guest time and documents overshoot. Its native backend
and stop semantics differ; this link is not a parity claim.

[bounded fast-forward call]: https://github.com/seeker-cyber-maker/fDisBull/blob/90a7ba8e549b6d8c50a0dce86071a2578e407fde/docs/DOSBOX_DEBUGGER.md#L70-L87

### 3. Screen capture dimensions and latency

For the same Mode 13h scene, rust-dos returned a 640×400 RGBA PNG of
181,942 bytes; the agent returned a 320×200 RGBA PNG of 4,191 bytes.
The response sizes and capture paths differ, so the 10-times RPC
ratio cannot be assigned to encoding alone. `format=raw` changes the
encoding but still uses the rendered frame. Profile queue wait and
capture/encode separately. If clients need guest-native pixels, expose
that as an explicit capture option with dimension and cursor semantics;
measure both bytes and latency after a change. Existing `/api/frame/hash`
and text-screen routes may already meet narrower needs.

### 4. Programmatic checkpoint history, with a defined unit

The frontend has a bounded, time-based `Rewinder`: it captures about
every 0.5 s of guest time, keeps compressed backward deltas, may skip
a capture while its worker is busy, and steps back destructively. The
debug API exposes disk save/load, but no history controls. Frontend
rewind cannot be invoked or timed through the headless debug API in
the tested version. On-demand snapshots or stopped-point history are
possible areas to design and measure, **not** reverse instruction
execution or arbitrary seek already provided by `Rewinder`.

Specify budgets, what invalidates history, restore events, translated
code coherence, and mounted-file behavior before comparing times.
Machine-state rewind does not itself undo writes to mounted host files.
fDisBull's [checkpoint-backed history] provides an example of bounded
next-fetch navigation, limited there to stopped real-mode sessions. It
does not establish protected-mode or general reverse execution. Its
published small-MZ benchmark illustrates the capture cost of each
recorded interval; measure any proposed per-stop policy separately in
rust-dos.

[checkpoint-backed history]: https://github.com/seeker-cyber-maker/fDisBull/blob/90a7ba8e549b6d8c50a0dce86071a2578e407fde/docs/DEBUGGER_REWIND.md#L1-L70

The 6 December Doom checkpoint data records rust-dos as
protected mode and the agent as real mode, so its Doom state
size/save/load comparison is excluded from this priority order. The
real-mode counter comparison did not isolate serialization from
transport or disk work. We have no measured case for state-size
optimization here.

### 5. Access watches and guarded memory experiments

Current watchpoints detect changes in a 1-, 2-, or 4-byte value. They
do not report every read or same-value write. Execute breakpoints,
conditional `expect` for one memory write, a write heatmap, and atomic
writes at override completion already exist. Investigate true access
watches if a target workload shows a missed read or same-value write;
report the originating instruction and access range. Separately,
guarded multi-range edits and reversible patch layers could make
debugging experiments easier, but were **not timed** in this comparison.

fDisBull's [access-watch example] and [guarded layer design] show one
approach and its limits, including normal-core and real-mode scope for
the DOS layer backend. They are references for API discussion, not
requests to transplant that implementation.

[access-watch example]: https://github.com/seeker-cyber-maker/fDisBull/blob/90a7ba8e549b6d8c50a0dce86071a2578e407fde/docs/DOSBOX_DEBUGGER.md#L344-L353
[guarded layer design]: https://github.com/seeker-cyber-maker/fDisBull/blob/90a7ba8e549b6d8c50a0dce86071a2578e407fde/docs/CODE_LAYERS.md#L1-L20

Memory search, sparse reads, exact changed ranges, GDB RSP, and local
IPC may be useful follow-ups. They have no measured performance effect
in these runs and need a concrete client or target before ranking them.
The existing screen and audio WebSockets, null audio output, hidden
window, and ephemeral localhost port should be accounted for in any
headless or transport proposal. Built-in Windows guest named-pipe
compatibility is a separate issue from the host debugger transport.

## Reproduction boundary

The 5 December rerun used authored `B100.COM` (NASM source: 10,000 outer
by 5,000 inner iterations), `SPIN.COM` (`EB FE`), and an authored Mode
13h gradient `GFX.COM`. Doom used the user's local GOG Ultimate Doom
files and `-timedemo demo1 -nosound`; no game files or states are in
this proposal. Interleaved rounds held the rust-dos exclusive run lock.
The [5 December harness and per-call JSON] are committed beside this
note. It assembles the COM programs into a private output directory and
requires the user's own Doom files. The reviewer ZIP has raw timing
JSON and authored fixtures but no runner scripts. Its manifest and
reported medians were checked; the sample provenance cannot be
established from the ZIP alone.

[5 December harness and per-call JSON]: ../fixtures/probe-debugger-workflows/README.md

For an optimization claim, rerun the same scene with main and the
candidate on a quiet host, keep response shape and guest stopping point
equal, record per-call timings and guest-time overshoot, and compare
against the baseline on that host. The main value of these two runs is
to direct that work toward the interactive debugger path.
