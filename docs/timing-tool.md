# The timing tool

`tools/timing.py` times two builds of rust-dos, main and a branch, on
one Windows machine, from save states that each build made itself. It
plays a scene's plan, saves a state for each build, fixes the hashes of
everything the runs use, and then times pairs of runs under the run
lock ([run-lock.md](run-lock.md)). When to time and what a pull request
needs from it are in "Timing runs" in
[comparing-builds.md](comparing-builds.md). This page describes the
tool: its folders, the scene's files, its steps and its rules.

It needs Python 3.11 on 64-bit Windows, PowerShell 7 (`pwsh`) and an
installed `rust-dos-lock` on `PATH`. Run it with `python -I -B -X utf8`.
`python tools/test_timing.py` tests it with made-up runs.

## Folders

```sh
T="python -I -B -X utf8 tools/timing.py --work D:/timing"
```

`--work DIR`, or `RUST_DOS_TIMING_DIR`, names a work folder with three
folders in it:

- `scenes/`: one folder for each scene, described below.
- `live/`: the folder of the run in progress, one at a time. It is empty
  between runs.
- `out/`: one folder for each session, with what its runs kept.

`--scenes`, `--live` and `--out` (or `RUST_DOS_TIMING_SCENES`,
`RUST_DOS_TIMING_LIVE` and `RUST_DOS_TIMING_OUT`) put one of them
elsewhere. An option comes before the step's name and wins over its
variable. The three folders have to exist, and the tool makes none of
them. `live/` and `out/` have to be on one drive, since a run's folder is
renamed from one to the other. A session records them, and its jobs use
the recorded ones.

## A scene's folder

SCENE and SESSION names use a-z, 0-9 and `-`, and start with a letter or
a digit. Each session needs a new name.

- `scene.json`: exactly the fields below.
- `plan.json`: a plan in the format of `fixtures/run.py`. Only `cycles`,
  `start_time` and `stops` are used. Its shots aren't taken, and nothing
  at or after `save_ms` is played. A `break` before that, Caps Lock, Num
  Lock and `scancode` are refused. All input has to be delivered, and
  every key and button up, by `save_ms`. Use the same name for a key's
  `down` and `up`. A stop can be at most 200 ms late.
- `save.conf`: the configuration for playing the plan from power-on.
- `time.conf`: the configuration for loading the state. It mustn't start
  the game.
- `seed/`: the starting files, such as `seed/overlay/` (it can be
  empty). It is copied to the run's live folder before each run. Don't
  name anything in it `run.conf`, `run.log`, `stdout.txt`, `saved.png`,
  `end.png`, `scene.state`, `scene.*.overlay` or `loaded-*`.

In both `.conf` files, every writable drive uses `{live}/overlay`, and
`{live}` becomes the run's folder, `live/SCENE`. Game folders and disc
images are only read. A scene has no links or junctions.

`prepare` adds `states/SIDE/` for each build: the state, the seed as the
run left it, the drives' overlays that the state keeps beside it
(`scene.C.overlay`, in states saved since #2597), the stops it reached
and the inputs it was made from. `pin` adds `pins.json`. A load checks
each overlay's copy against the state's record and copies it into a
folder that the drive then writes to. A trial or a timed run names that
folder in its live folder (`loaded-C`), so the scene's copies don't
change, the run's folder in `out/` keeps what it wrote, and nothing is
left in the system's temporary folder when the run's emulator is ended.

### scene.json

Every field has to be there. The comments here aren't part of the file.

```
{
 "builds": {"main":   {"exe": "C:/.../rust-dos.exe", "exe_sha256": "<64 hex digits>",
                       "sdl3_sha256": "<64 hex digits>"},
            "branch": {"exe": "...", "exe_sha256": "...", "sdl3_sha256": "..."}},
 "cycles": 150000,                      the timed speed; prepare uses the plan's cycles
 "start_time": "2000-12-01 12:00:00",   the same as the plan's
 "mode": "check",                       or "series"
 "measure": "cpu",                      or "speed", chosen before any figure
 "warm_ms": 5000, "window_ms": 60000,   emulated time from the load; no input after the save
 "save_ms": 250000,                     where the plan stops and the state is saved
 "limit_s": 900,                        the most host time of one run: prepare's whole plan,
                                        or a timed run
 "status": {"video.voodoo.opengl": false},
                                        /api/status paths and their exact values, chosen
                                        to show the renderer
 "work": {"icount": 1, "video.voodoo.triangles": null},
                                        counters that move in the window, icount among
                                        them. Each is the most that the two builds' rates
                                        may differ in % (over 0, at most 1), or null: not
                                        compared
 "differences": [],                     the load reply's "differences", exactly and in
                                        order
 "frame_limit": {"what": "what limits its frames", "below": null},
                                        "speed" needs "below": how it's known that the
                                        host holds the frames below that limit
 "reaches": "the counter or log that shows that it runs the changed code",
 "env": {}, "env_reason": null,         only RUST_DOS_ variables, not the lock's;
                                        RUST_DOS_VOODOO_THREADS needs a reason
 "files": ["D:/.../game.exe"]           the game's files and images; only their sizes
                                        and times are pinned
}
```

`SDL3.dll` is beside each program. The emulator gets only the run lock's
and the scene's own `RUST_DOS_` variables, no `SDL_` variable but
`SDL_AUDIO_DRIVER=wasapi` in a trial or a timed run, and the program's
folder first on `PATH`.

## The steps

```sh
$T prepare x-main-1 NAME main
$T prepare x-branch-1 NAME branch
rust-dos-lock shared --name x-pin -- $T pin NAME
$T trial x-trial-1 NAME
$T run x-run-1 NAME [NAME...]
$T run --first-pair x-first-1 NAME [NAME...]
```

1. `prepare` plays the plan from power-on with `--deterministic` and
   saves `states/SIDE/`, in one shared hold. `out/SESSION/00-SIDE/` has
   the run's `saved.png`. `limit_s` has to cover the whole plan, and the
   host can't take over 590 s between two stops.
2. `pin`, once both states are there, records the hash of every file of
   the scene, the states and both programs, with the sizes and times of
   `files`. Every later step stops when one of them has changed. It is
   the only step to wrap in the lock yourself. Don't wrap the others:
   each takes its own holds, and a wrapped one stops. A scene is pinned
   once: `pin` stops when it has `pins.json` already. A new build of
   either side, or a changed file of the scene, is timed on a new scene:
   a folder of its own, prepared and pinned. The old one is kept.
3. `trial` loads both states and runs each build for 2 s of emulated
   time and a 3 s window, in one shared hold, with the checks of a timed
   run but the other processes' limit, and no figures. Look at both
   `end.png`.
4. `run` times the scenes, one exclusive hold for each pair. A `check`
   takes 1, 4, 6 or 8 counted pairs, and a `series` 12. It prints the
   verdicts and their limits at the end. `run --first-pair` times one
   counted pair of each scene instead, whatever its `mode` (below).

A session's folder in `out/` has `session.json`, `results.json`
(`"complete": true` once every check passed), each hold's
`job-NN.json` and `job-NN.out`, and each run's folder `NN-SIDE/` with its
`run.conf`, `run.log`, `stdout.txt` and `end.png`. A session that
stopped has `stopped.txt`. A failed check ends the session. Nothing is
moved after a failure, and no process is ended but the tool's own
emulators.

A timed run records the window's `host_seconds` and
`host_cpu_seconds`. Its `cpu` is host CPU seconds per emulated
second, not the main thread's sampled `frame.cpu_use` percentage.
Its `guest_frames_drawn` is the change in `activity.frames_drawn`,
and `guest_fps` divides that change by the same window's host
seconds. That is game-drawn FPS, not monitor refresh or host frame
loop FPS. With no frames drawn, an unavailable counter, or a counter
reset, `guest_fps` is null. No scene field is needed for either metric.

The printed verdict's "performance by build" section shows the
median CPU and game-drawn FPS for main and branch over counted real
runs, excluding control and discarded pairs. It shows null FPS for
both builds if any of the counted real runs lacks FPS, so their
medians never compare different sets of pairs. These figures are
for reporting. They do not change the measure or verdict.

### A first pair

`run --first-pair` is the first session on the program a speed change
is for ("The program a speed change is for comes first" in
[comparing-builds.md](comparing-builds.md)). It runs one pair of each
scene, the branch first, and stops. Later runs in a session tend to read
slower, so this order makes the drift count for the branch: a branch
that isn't ahead even so has lost its gain, while a pair that the drift
put ahead goes on to the series, whose order and control pairs catch it.
A pair over the other processes' limit is run again, as in any session.

Its verdict is only the pair's figure and whether it shows the branch
ahead, which is a figure above 0: "the branch is ahead in the first
pair: +3.10%" or "the branch isn't ahead in the first pair: -0.40%".
`results.json` has the figure under `"first pair (%)"`, and both the
verdict and `session.json` have `"first_pair": true`. "Can't tell: a
run was at full speed" and "can't tell: the work differs" replace the
figure's verdict, and a `flag` says that the measure that isn't judged
is over 2 % worse, as in a check or a series.

The option changes nothing of the scene, its states or its pins, so the
scene, pinned once, takes `run --first-pair` and then a plain `run`, in
two sessions.

## What a run checks

Each timed run checks the lock (the job has to be the lock's child, and
a run takes it exclusive), the host's clocks (a sleep of the machine or
a change of its wall clock stops the session), the audio driver
(`wasapi`), the frame cap (off), the scene's status values, the load's
reply and the cycles. The two builds' work rates have to agree within
the scene's limits for the verdict to count.

### Other processes

No process stops a session by its name: Windows servicing
(`TiWorker.exe`, `TrustedInstaller.exe`), builds and other programs are
judged by the processor time they take. In each run's window, the tool
reads the machine's busy time and the emulator's own processor time.
`other_cpu` is the difference, in cores. A pair counts only if both its
runs have `other_cpu` at or below the limit: 0.5 cores, or
`--other-cpu CORES` (`RUST_DOS_TIMING_OTHER_CPU`). The verdict uses only
the counted pairs.

A pair over the limit is reported as it ends, kept in `results.json`
with `"counted": false` and the side that was over, and run again in
the same order of builds, so that a check or a series keeps its order.
A scene runs at most three pairs again. A fourth pair over the limit
stops the session: the machine isn't quiet. The verdict lists the pairs
that weren't counted with only their `other_cpu`.

Each run's result also records the other processes in its window,
looked at once a host second: those that started (with their parent's
name), those that ended, each one that used 0.05 s of processor time or
more, and the sum of all of them (`processes` in `results.json`). They
have their names and process IDs only, without command lines. A trial
records them too. Leaving out a pair assumes that the build doesn't
change the load of other processes. Those records show later whether
servicing or another process moved the figures.

### The settle time

Before a `run` session's first pair, the tool waits for a quiet stretch
of 120 s, or `--settle SECONDS` (`RUST_DOS_TIMING_SETTLE`; 0 skips it).
It judges the stretch by processor time, as the pairs are judged, and
looks at the process list four times a second. A stretch is disturbed
when:

- a process that started in it has used 1 s of processor time or more,
  such as a build, a test or an emulator; or
- the other processes together, those that were running before it
  included, have used more than 0.8 of the other processes' limit over
  the stretch: 0.4 cores, 48 s of processor time in 120 s, with the
  default `--other-cpu`. This sum is the machine's busy time less the
  tool's own, so it counts processes that start and end between two
  looks too.

A process that starts and stays under 1 s doesn't disturb it, such as
other agents' short commands, a poll loop's `sleep` and Windows' own
small tasks (taskhostw, SoftLandingTask). Measured on Windows,
`git status`, `node -e 1`, `bash -c 'sleep 1'`, `gh pr list` and a
`pwsh` start took 0.02 to 0.2 s each. Under the default limit, a pair
whose window takes 60 s allows the other processes 30 s, so a process
under 1 s takes at most about 3 % of that. The sum's limit sits above
what an idle desktop uses and below the pairs' limit. A machine with
nothing else to do used 0.25 to 0.35 cores (the desktop compositor, the
antivirus' scanner, the agents' own sessions), so a limit of half the
pairs' one, 0.25 cores, let no 120 s stretch pass and few 30 s ones.
What a pair adds to the other processes' time, such as the sound and
display work that the emulator causes, is judged in the pair itself,
which runs again when the others go over the limit: in the counted
pairs of a session in a quiet night, other processes used 0.13 to 0.37
cores.

A disturbance starts the 120 s again. The tool prints a line for each
one with the processes it names: each one's name, process ID, parent
(name and process ID) and processor time in the stretch. For the sum, it
names the five that used the most. Once no quiet stretch can end within
10 minutes more than the settle time, the session stops before any pair,
naming the last disturbance and its parents' command lines. The quiet
flag stays up while the tool waits. `settle.json` in the session's
folder records the limits, whether a quiet stretch came, and each
disturbance.

The disk's load isn't judged, in the settle time or in the pairs
(#2675).

### The quiet flag

A timing window starts by creating the quiet flag, a file that each
agent's poll loop checks with a shell builtin, so that the check starts
no process, and ends on:

```sh
while :; do
  [ -e "$RUST_DOS_QUIET_FLAG" ] && break
  ...
  sleep 30
done
```

`--quiet-flag FILE` or `RUST_DOS_QUIET_FLAG` names it. A `run` session
creates it before its settle time and, if the file still holds what it
wrote, removes it at its end, even after a stop. When the file is there
already, someone else opened the window, such as a coordinator around
several sessions, and the session leaves it as it is. `session.json`
records the flag's path and whether the session made it. Without the
option or the variable, there is no flag.
