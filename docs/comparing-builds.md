# Comparing builds

How to compare main with a branch: what each kind of change and of
comparison has to show, with reasons and examples. The short rules, and
when to read each section here, are in [AGENTS.md](../AGENTS.md),
"Checks in proportion to the change" and "Comparing what two builds
draw". This page has them in full, and replaces none of them.

## What each kind of change shows

Compare builds, timed runs included, from states each build saved
itself, or from a plan that replays from power-on. A state made by main
can carry main's state of what the change moves. If CI's step times are
enough for a claim, use them instead of a local timing. Reuse a kept
build of main's commit ("Builds of main").

- **A change that removes work and keeps the output** is shown by a
  deterministic comparison that runs the changed code: identical frames
  at equal emulated times, and a lower count of the removed work. That
  is enough to go ready if the change adds no work on a hot path, as
  "Removing work" defines it. Read that first: it also says what the
  description has to show.
- **Any other change made for speed** shows its output unchanged in the
  same way. Its instruction counts come next, since they need no quiet
  machine ("Counts come first"): `tools/icount.py program` on the
  program it is for, and for a change contained in a function or a
  flow, a benchmark of it, whose counts have to drop, unless it saves
  time that no count shows. The counts and a profile then predict its
  gain. One under the noise isn't timed for speed: "The program a speed
  change is for comes first" says what becomes of it. One over the
  noise stays a draft until it is timed. Then time the program it is
  for, alone, on a quiet machine, main against the branch on the same
  machine and scene: a first pair of `tools/timing.py`
  (`run --first-pair`) that has to show the branch ahead, then a
  `series` of the same scene, which a gain of 20 % or more may stop
  early. Report its verdicts before timing anything else. Only a clear
  win for it, as that section defines it, goes on to timing the
  programs in its "Regression check", each with a full `check` unless
  "Timing runs" asks for a series; otherwise the change is reworked for
  that program first. A regression program that stays slower is
  explained or fixed before the pull request leaves draft.
- **A change not made for speed**, such as a fix, needs the evidence in
  step 4 of AGENTS.md's lifecycle. It is timed too if it changes
  performance-sensitive code: code that runs for each instruction,
  memory access, vertex, pixel or triangle (a rare opcode's or format's
  own code doesn't count), or that decides what hot work is skipped or
  cached, as `idle_skip` does, what is recompiled, or how `cycles` is
  paced. Time only the programs in its "Regression check" that reach
  that code, as "Timing runs" says. If none does, time the program the
  work is for, except in tier 3. A slowdown that those runs confirm is
  explained or fixed. One that stays unclear is reported and doesn't
  hold the change back. A change there that keeps the work the same, a
  refactor such as sharing code between two cards, shows that first
  with the counts above, taken on the programs it would be timed on,
  and is timed only where they rise or can't see its cost. A change not
  made for speed that isn't in performance-sensitive code isn't timed,
  and its description makes no claim about how fast the host runs it.
- **On a busy machine** (the user says so, or `rust-dos-lock status`
  shows others' emulators running for long), take no timings, and go on
  with the deterministic evidence. A change that needs timings stays a
  draft until they are taken.
- **A question of what the real system does** is answered by a small
  probe program on real Windows or on an emulated real PC (86Box), on
  real Windows booted in rust-dos where
  [real-behaviour.md](real-behaviour.md) allows that, or by
  documentation where it says that is enough. A probe's source and
  output go in the pull request, where
  [test-resources.md](test-resources.md) says.

## Builds of main

A build of main made for a comparison is kept and shared by its commit.
Another task that compares against the same commit, with the same
features, runs that build instead of building main again.
It lives in a folder named `main-<full commit hash>`, in the machine's
one directory of kept builds, outside every worktree and target
directory. The folder holds the program, its debug symbols, `SDL3.dll`
on Windows, and the build log: the `-v` output that AGENTS.md's checks
under "Several agents on one machine" read. It is always a `--release`
build, never `--profile quick`: the folder's name doesn't say how it was
built, and a timing can use it later.

Whoever makes the build runs `tools/build_origin.py`
([cargo-targets.md](cargo-targets.md)) on that log while the worktree
is still there, as the script reads its manifests, and copies the
program out of the target directory right after the build, as the log
can't show which program on disk it made. The folder is filled under
another name and renamed once it is whole, and nothing is written into
it after that. A build whose log is missing, or fails those checks,
isn't shared. Phase 0 of the `game-polish` skill shows the steps.

## Deterministic comparisons

Compare the pictures or the behaviour of two runs (main and a branch,
OpenGL and the software renderer, two settings) with `--deterministic`:

- Start both runs with the same `--cycles` (a number), the same
  `--start-time`, and the same configuration apart from what is
  compared.
- Send every key, click and command, and take every screenshot, while
  the machine is paused at a fixed emulated time.
- Compare the frames of equal emulated times. Where the change should
  draw the same, they are identical: explain every pixel that differs,
  from the difference image, before calling the change exact. Two
  renderers may differ by rounding: see below for what to report.
- Check that the changed code runs (`/api/status` tells which renderer
  draws) before trusting identical pictures. In a window with OpenGL,
  shown or hidden, the host's GPU draws the 3D cards, as in play
  ("OpenGL in a deterministic run", below). `renderer=software` draws
  them on the CPU, and so does SDL's dummy video driver, which has no
  OpenGL: the pictures are then the same on every host. A golden, a
  frame hash written down and a `wait_frame` hash need that, so a
  configuration for them says `renderer=software`, whatever window its
  runs have. A scene made for OpenGL can have them too if its README says
  that they hold on one host only. A plan whose window is hidden has to
  name its renderer.

Only timing measurements, and code that deterministic mode never runs,
such as the picking of `cycles=auto`'s speed, can't be deterministic.
A comparison that can't be deterministic keeps as much of this as it
can: a fixed `--cycles` rather than `auto`, input sent at the same
points of the program, and many shots close together. Match each shot
with the other run's closest one, and log both emulated times. Say in
the result that the runs weren't in step, and explain each match that
still differs, from the difference image: a different moment of the
animation, or a different picture.

To send input at a fixed emulated time, resume with `until_ms`, wait for
the pause, send the input, and resume. "Deterministic runs" in
[llm-debugging.md](llm-debugging.md) has the requests.

Without `--deterministic`, the runs reach each scene at a different
emulated moment: input sent after waits on the wall clock, screenshots
taken on a wall-clock timer, and `cycles=auto` changing the speed with
the host's. Their pictures then differ whether the change drew anything
differently or not, and matching each shot with the closest one of the
other run hides real differences among those that timing makes.

Where two renderers differ by rounding, give the differing pixels and
the largest channel difference for each frame. Compare main's pair of
renderers at the same frames too, which tells what the change added.

### OpenGL in a deterministic run

With `renderer=opengl` or `auto`, a deterministic run draws the Voodoo
cards and the ToadForce as a player's run does: on the host's GPU, with
the cards' 2D operations there too. What play draws in software or reads
back, this run does as well. Start it with `--hidden` or a window, since
the dummy video driver has no OpenGL. A change to an OpenGL renderer, or
to what a card hands to it, is compared this way, and so is the work of
a scene that is profiled with OpenGL. Name `renderer=opengl` in a
configuration made for that: where OpenGL can't draw, the log then says
why.

- **What repeats:** the program's execution. Two runs take the same
  input at the same instruction, run the same instructions and give the
  card the same triangles. Nothing tells the program how fast the GPU
  is.
- **What depends on the GPU and its driver:** the pixels, so compare
  pictures, states and hashes only between runs on one host. A program
  that reads the card's pixels back and acts on them can then run
  differently on another GPU, or between a build of main and one that
  draws differently. For such a program,
  `voodoo_readback=exact` gives a Voodoo card's reads the software
  rasterizer's pixels, which costs its drawing.
- **What differs in every run's saved states:** the last section, `OWNS`,
  has a code that only the run that saved the state can make
  (`savestate/owners.rs`). Compare two runs' states without that section.
- **What asks for a picture costs a read-back:** a screenshot, the
  screen stream, `/api/frame/hash`, and a `wait_frame` for as long as
  it waits. All of them show OpenGL's picture. A frame hash is of the
  picture in the card's memory, at the card's resolution, and a
  screenshot is of the picture shown. Leave them out of a window that
  is profiled.
- **What both runs have to do alike:** the stops and the requests at
  them. A 3dfx card's drawing into rows the program read lately goes to
  the software rasterizer, whose pixels differ a little from OpenGL's,
  and a stop, a picture, a frame hash or a saved state can change which
  rows those are. So give both runs the same stops, with the same
  requests at each, and leave `rewind` off, since it saves states by the
  host's clock. On a host that draws a ToadForce's 16-bit targets in 8
  bits a channel (`packed_565` is false), a picture read back can change
  what is blended after it. The settings window, the performance overlay
  and a recording have a Banshee's or Voodoo3's 3D drawn in software for
  as long as they are there, as in play.
- **Runs from a state:** a loaded state has the card's pixels at the
  card's resolution, and no rows count as read. Such a run can differ
  from the one that saved the state, so start both runs from a state, or
  both from power-on.

While OpenGL draws a 3D card, the window's frames come at fixed emulated
times, 60 a second, on every host. A host that can't keep up runs the
machine slower than real time, and fast forward draws each of those
frames too. A paused machine still gets frames at the host's pace, so
don't compare counters of the window's own work, such as a ToadForce's
`presents` and `overlay_rows` (`video.toadforce.host.counts`). With a
debug server, the window shows no messages over a 3dfx card's picture,
since the server's pictures are read back from what the window shows.

Run each build twice before trusting a difference between two builds.

A save state made by main can carry main's state of the thing the change
moves into the branch's run, such as a texture's placement in the card's
memory.

Timing measurements can't be deterministic because they measure how fast
the host runs the emulator.

## Removing work

A change that removes work and keeps the output (a read-back, an upload
or a copy no longer made, fewer calls or hand-offs) is compared
deterministically, as above, and the count of the removed work has to be
lower on the branch. The counts are in `/api/stats`, and for a card and
its renderer under `video` in `/api/status`. A change to an OpenGL
renderer is compared with OpenGL drawing ("OpenGL in a deterministic
run").

The lower count and that comparison are enough to mark the pull request
ready only when the change adds no work on a hot path:

- The counter counts each instance of the removed work (a bus call, a
  read-back, an upload).
- Nothing new runs per instruction, per memory access, per pixel or per
  triangle, or on a path that programs the change isn't for go through.
- A test that decides when to skip the work (a dirty flag, a comparison
  with what was sent last) is allowed where the removed work used to
  run, once a call, an upload, a frame or a message. It costs a few
  instructions against the thousands it saves.

The description says why the change meets these conditions: what the
counter counts, and where the change adds code and why that path isn't
hot. A timing then only puts a number on the gain: a `check` of
`tools/timing.py` on one scene that shows it is enough. When the check
ends after its first pair, the description calls that pair's figure
indicative. On a busy machine, the figure joins the description once the
machine is quiet, and the pull request doesn't wait for it.

A count of the host's instructions over the same deterministic scene
backs a count of removed work, including a gain too small for a timing
to see. `tools/icount.py program` runs main's build and the branch's
under Valgrind's Callgrind to the same emulated time, counting only the
emulated machine's work, and prints both totals and the functions whose
own counts changed ("A whole program" in
[benchmarks.md](benchmarks.md)). That count moves by about 0.01 % from
run to run, nearly all in the C library's allocator, so it isn't exact:
a drop in the functions the change touches, a total lower by more than
that, and no function that the change didn't mean to touch counting
more back the change's own counter. Instructions aren't time: a change
that counts fewer but times slower still needs explaining.

Any other change made for speed is timed (below). That includes one that
moves work to cheaper code, trades one cost for another, or adds a
check, a lookup or a larger table on a hot path.

## Counts come first

Take instruction counts before any timing. A quiet machine is scarce,
and the counts barely move with the other work the machine runs: by
the noise that "A whole program" in [benchmarks.md](benchmarks.md)
gives, the host folder cache's included. `tools/icount.py` builds and
runs rust-dos in WSL without the run lock, and that load counts against
another agent's timed pair, so run it under a shared hold:
`rust-dos-lock shared --name NAME -- python tools/icount.py ...`.

A change made for speed, other than one that "Removing work" lets go
ready on its counter, and a change to performance-sensitive code that
is meant to keep the work the same (a refactor, code shared between two
cards), each show:

- `tools/icount.py program`, main against the branch, from power-on to
  a point in the scene of its deterministic comparison (`--until-ms`,
  with an `--input-script` for the input that gets there), on the
  program a speed change is for, or on each program that "What each
  kind of change shows" would time for a refactor;
- for a change contained in a function or a flow, a benchmark of it in
  `benches/icount.rs`, committed before the change, so that
  `tools/icount.py --base` with that commit compares the old code with
  the new. The default base, the merge base with main, doesn't have the
  benchmark, so the script counts the branch's side alone.

A change that removes work goes ready as "Removing work" says, where a
program's count backs its counter. A refactor isn't timed when no count
rises beyond the noise and the threads it changes are counted ("What
the counts can't show" in [benchmarks.md](benchmarks.md) says which
aren't). It still needs the evidence of step 4 of AGENTS.md's
lifecycle. Everything else waits for a timing, and the counts don't
replace it: a speed change's own program still shows its gain in a
first pair and a series ("The program a speed change is for comes
first"), and a refactor's timing looks for what the counts can't see:
cache misses, waits between threads, the GPU's time, and work moved to
cheaper instructions.

## Timing runs

Time main and the branch with `tools/timing.py` on a quiet Windows
machine. [timing-tool.md](timing-tool.md) describes its folders, a
scene's files, its steps and the checks that each run makes. This
section says how to use it for a pull request and what its answers
mean.

### A scene

A program that uses a 3dfx card or the ToadForce is timed with OpenGL on
the host's GPU, unless the change is about the software renderer or the
user asks for it: see "OpenGL first" in [profiling.md](profiling.md).

A scene is a plan from power-on to the point where each build saves its
state, and a window of emulated time, after a warm-up, that each timed
run measures. Choose a place where the program runs the changed code,
and name what shows that in `reaches`, with its counters in `work`. A
program in the "Regression check" that doesn't reach the code isn't
timed. Keep the window to a minute or so after a few seconds of
warm-up, since each pair holds the lock exclusive. The scene's `mode`
is `check`, or `series` for the claims that "Pairs, checks and series"
lists.

Choose `measure` before any figure is seen:

- `speed`, emulated seconds per host second, where the host holds the
  emulator below full speed at the scene's `cycles`. `frame_limit` says
  how that is known. A run at full speed makes the verdict "can't tell".
- `cpu`, the emulator's processor time per emulated second, where the
  host keeps up: a program at its frame cap, or a `cycles` that the host
  runs at full speed. A frame rate at the cap reads the same for both
  builds, and so do the cap's own counts (`fps_cap` in `/api/stats`),
  since the cap keeps emulated time.

Each run turns the emulator's frame cap off. Turn the game's own limit
off too, where it has one, such as with Quake's `timedemo demo1`, or a
frame limit or vsync setting.

### The steps

1. `prepare` the state of main and of the branch. Each build plays the
   plan from power-on and saves its own state, in a shared hold, so this
   runs beside other agents' builds and tests.
2. `pin` the scene once. After that, a change to any of its files, a
   state or a program stops every step.
3. `trial` the scene, and look at both runs' `end.png`. It makes each
   run's checks but the other processes' limit. It doesn't compare the
   two builds' work or look for full speed, so compare the two runs'
   `work` rates in its `results.json` against the scene's limits. Fix
   what it finds first: a timed session stops at the first failed
   check.
4. `run` the session when the machine is quiet (AGENTS.md, "On a busy
   machine"). Don't wrap it in the lock. It takes one exclusive hold for
   each pair, with `--wait`, so other agents' jobs run between pairs. A
   session can time several scenes, one after another.

### The program a speed change is for comes first

A change made for speed, other than one that "Removing work" lets go
ready on its counts, is timed first on the program it is for, before
any regression program. Its scene there is a `series`, prepared and
pinned once, and it takes two sessions: `run --first-pair`, then `run`.
Whoever times it reports that program's verdicts, with their figures,
before timing anything else.

Before any timing, the change's deterministic counts and a profile of
its program give the gain to expect: the share of the program's host CPU
on main that the change saves, which is all that the removed work took,
or the part of the cheaper work's time that goes. A gain under about 2 %
is within the noise of a session, so a series is unlikely to tell it
from main against itself. Such a change isn't timed for speed. It is
still worth having when its counts show that it removes work and adds no
meaningful work of its own: if it meets "Removing work", it goes ready
on those counts, and may give a benchmark's instruction counts (below)
with them. Otherwise the pull request says whether it is worth keeping
for another reason. If it is, it is checked as a change not made for
speed ("What each kind of change shows"); if not, it is closed.

A change contained in a function or a flow (a renderer's row loop, a
block move, a group of opcodes) adds a benchmark of that code to
`benches/icount.rs`, or extends one, and its instruction counts have to
drop ("Instruction counts" in [benchmarks.md](benchmarks.md)). They
repeat exactly, so any drop is the change's. Run `tools/icount.py`
locally first: it checks the idea in minutes, before any timing or CI.
The Benchmarks workflow's run for the `performance` label then shows the
counts on the pull request's commit, where a reviewer can see them. The
description quotes the local counts and links that run once it has
one, and the work never waits for it. The benchmark's drop, as a share
of its count, times the share of the program's profile on main that the
benchmarked code takes, is the gain to expect above. A smaller count
shows that the code does less work. Whether the program runs faster is
still for its first pair and series to show: the counts don't replace
them, and a change whose counts don't drop isn't timed until they do.
The exception is a change that saves time no count shows, such as a
layout with fewer cache misses or fewer mispredicted branches ("What
the counts can't show" in [benchmarks.md](benchmarks.md)): its
description names that cost, which a profile of the program on main
shows, and gives the counts it has. It goes on to its first pair.

The timing then fails fast. The first session, `run --first-pair`,
times one pair of the scene, the branch first, and stops ("A first
pair" in [timing-tool.md](timing-tool.md)). Its verdict says only
whether the branch is ahead, which is a figure above 0. A first pair
that doesn't show the branch ahead means that the expected gain isn't
there and something is wrong: the series isn't run, and the change is
looked into with counts and a profile. A cause that the look finds is
fixed, and the program is timed again from a first pair, on a new scene
for the new build (a pinned scene keeps its builds: step 2 of "The
steps" in [timing-tool.md](timing-tool.md)). If it finds none, the
change is treated as one whose series isn't a clear win (below). Only a
first pair that shows the branch ahead goes on to the series, a `run`
of the same scene.

A large gain doesn't need the whole series. When the first pair shows
the branch ahead by 20 % or more, with the work matched, the series may
be stopped once it has 3 counted pairs and 2 control pairs, if every
counted pair shows the branch ahead by 20 % or more, and by at least 5
times the largest distance of a control pair from 0 (control pairs of a
quiet session differ by a few percent). The stopped series counts as a
clear win, as "faster" with no flag would (below). Stop it only between
pairs, ending only the tool's own processes. The description gives each
counted and control pair's figure, and says that the series was stopped
under this rule. A gain that size is many times a session's noise, and
the 12 pairs a series takes would hold the machine for half an hour or
more without changing the verdict. The regression programs are timed in
full all the same: a large gain on the program the change is for says
nothing about the others.

- With `measure` `cpu` at fixed `cycles`, "faster" means less host CPU
  for the same emulated work. A change that lowers the program's CPU
  use without moving its frame rate either way is a win as much as one
  that raises the frame rate.
- A clear win is a series' verdict "faster" with no flag, or a series
  stopped under the large-gain rule above, and only that goes on to the
  regression programs. A first pair can't show one, as
  it has no spread, and nor can a `check`: it asks only whether the
  branch is over 2 % slower, and its first pair at -2 % or better ends
  it with no interval, so a gain of any size reads "not over 2% slower
  in one pair (indicative)".
- Any other verdict of the series stops the timing there: "can't tell",
  "not over 2% slower", a slower verdict, or "faster" with a flag. The
  regression programs aren't timed: a change that doesn't help its own
  program isn't worth their cost, whatever they show. The pull request
  stays a draft, the result goes in it, and the change is reworked until
  its program gains, or the pull request is closed. A reworked change is
  timed on its program again first.
- "Can't tell: a run was at full speed", from the first pair or the
  series, says the scene's `measure` or `cycles` is wrong, and "can't
  tell: the work differs" that the builds didn't do the same work. Fix
  the scene, or the change where it changed the work, and time the
  program again from a first pair, on a new scene, before reworking it
  for speed.

### Pairs, checks and series

A pair is one timed run of each build from its own state, in one hold.
Its figure is the branch's change against main in %, where a plus is
better: more `speed`, or less `cpu`. The two builds' work counters have
to agree within the scene's `work` limits, or the verdict is "can't
tell: the work differs".

Later runs in a session tend to read slower whatever the build, so the
tool alternates the order of the builds. A scene's first pair runs main
first, which makes that drift count against the branch. A check swaps
the order for each pair after it, and a series every two pairs. The one
pair of `run --first-pair` runs the branch first, so that the drift
counts for the branch: one that isn't ahead even so has lost its gain,
while a pair that the drift put ahead goes on to a series, which
catches it.

A `check` asks whether the branch is over 2 % slower. It starts with
one pair, and a pair at -2 % or better ends it: "not over 2% slower in
one pair (indicative)". A worse one takes it to 4 pairs, then to 6 and
8 while the 95 % interval of the mean still spans -2 %:

- "over 2% slower": the whole interval is below -2 %.
- "slower, but not over 2%": the interval lies between -2 % and 0.
- "not over 2% slower, but the mean is slower" and "not over 2%
  slower": the interval is above -2 % and reaches 0 or lies above it,
  with the mean below 0 or not.
- "can't tell": the interval still spans -2 % after 8 pairs.

A `series` takes 12 pairs: 6 of main against the branch, and 6 of main
against main, which show how far main reads from itself. The two kinds
take turns, and every four pairs the one that goes first changes. It
answers "faster" when the interval of the 6 real pairs lies above 0 and
above the size of the control pairs' mean, and otherwise as a check
does, or "can't tell". A series is for claims whose truth is the timing
itself:

- a change that does the same work faster, with no counter to show it;
- a gain close to the spread of the runs;
- a figure that the description claims as a size;
- the gain of a change made for speed on the program it is for ("The
  program a speed change is for comes first").

A change whose claim is the timing itself stays a draft until its
series is run.

Either kind adds a flag when the measure that isn't judged is over 2 %
worse on average. Explain that as a slower result.

### The limits of one pair

One pair is an indication. It runs in one order, and has no spread to
judge it by. That is why a check goes on when its first pair is worse
than -2 %, a first pair only decides whether a series is run, and a
claim of a gain's size takes a series.

In an idle scene, where the emulator uses a small share of a core, the
figure is small, so the same disturbance from the host moves it by more
in %. A pair there can rule out only a large change, and the
description says so. Time a scene where the program works hard when the
change allows a choice.

### Other processes

A pair is judged by the processor time that other processes used during
it, whichever they were. A pair counts only if, in each run's window,
the other processes used at most half a core (`--other-cpu`). No
process stops a run by its name, Windows servicing included. A pair over
the limit is run again in the same order, at most three times a scene,
and a fourth stops the session: the machine isn't quiet, so try later.

Each run's result records which processes started and ended in its
window, and the processor time of each that used 0.05 s or more. When
two runs read apart, compare their `processes` and `other_cpu` in
`results.json` to see whether another process moved the figures.

Before its first pair, a session waits for 120 s in which the other
processes use little processor time: no process that started in that
time uses 1 s or more, and all of them together stay under half the
other processes' limit. Short commands and a loop's `sleep` pass. A
disturbance starts the 120 s again, and a session that finds no quiet
120 s within 10 more minutes stops, naming the last disturbance with its
parents' command lines ("The settle time" in
[timing-tool.md](timing-tool.md)). Stop what it names, or ask its owner
to, and start a new session. Every loop that agents start ends on the
quiet flag that a session raises ("Poll loops" in
[run-lock.md](run-lock.md)).

### In the pull request

The description gives each scene's verdict, the figure of each counted
pair, the interval where there is one, the scene, `measure` and
`cycles`, the builds' commits, the other processes' limit and the most
they used, the pairs that weren't counted, and the limits that the tool
prints. A slower result, a flag included, is explained or fixed, even
when it isn't over 2 %. "Can't tell" and "not over 2% slower, but the
mean is slower" are unclear results: they are reported, and "What each
kind of change shows" says whether they hold the change back.

### Timings the tool doesn't make

The tool runs on Windows, at a fixed `cycles`, from save states. A
timing it can't make, such as of how `cycles=auto` picks its speed, of a
game's own benchmark score, or on another system, keeps its rules by
hand: the same scene and settings for both builds, states each build
saved itself or a plan from power-on, pairs with the order alternated
and main first (the branch first in the first pair of a speed change's
own program, as `run --first-pair` runs it), one exclusive hold for
each pair, taken with `--wait` and only when no emulator holds the
lock, and the other processes' processor time in each run's window kept
with the figures. A pair whose other processes used over half a core
is run again, as the tool does. The pairs are counted and judged as a
check's or a series' are, and a change to how `cycles=auto` picks its
speed takes a series. The description says how it was measured.

## Regression check

### Choosing a tier

- **Tier 1** (two to four other programs) covers the CPU, the recompiler
  and the FPU, timers and the pacing of `cycles` (`auto`, `max` and
  their tuning), the heap, DOS's file calls, a card's setup or a
  renderer's common path, and any change made for speed. These changes
  can break or slow other programs without any test showing it. Runs are
  deterministic where the path allows, with `renderer=opengl` for an
  OpenGL path. At `cycles=max` or `auto` they take the form for runs
  that can't be deterministic. The tier alone doesn't ask for timing:
  AGENTS.md's "Checks in proportion to the change" says which changes
  are timed.
- **Tier 2** (one other program) covers Win32 or Win16 behaviour that
  working programs already rely on: USER's messages, focus and
  activation, GDI's palette and bitmaps, DirectDraw's blits and
  surfaces, the registry, resources. The test of the real system's
  behaviour and the conformance results
  (`tests/win32/conformance_tests.rs`) carry the rest. They caught what
  game runs missed in #2160.
- **Tier 3** (no other program) covers a function, interface or DLL that
  didn't exist, an error path where main crashed, page-faulted or
  returned "not implemented", or a flag or format no working program
  passes, such as `DDSD_LPSURFACE` in #2152. No program that works on
  main can reach such a change, so a run of another program shows
  nothing. The "Regression check" section says which call failed on
  main, and the tests and the game check carry it.
- **Tier 3 with a part in tier 2:** an ACM that now loads installable
  drivers (#2178) also changes what a program gets for a format no
  driver took, which on main failed at once and let it fall back.

### Choosing programs

- Tier 1 starts with two programs. Add a third or fourth only for a part
  of the changed path that the others don't reach. In tiers 1 and 2,
  stop searching after about a quarter of an hour in all, not counting
  the time to record plans. If that finds too few programs, use those it
  found and say so.
- Each program takes two runs, the branch and main, with the same
  settings. If the first run shows that the program doesn't reach the
  changed path, skip the other. Use other settings, or turn a feature
  off, only to reach another part of the change or to explain a
  difference. Timing runs and probe builds' runs, where needed, are
  extra.
- The description's "Regression check" section names the tier and says
  why the change is in it. Then it lists the programs, why each fits,
  their settings, the builds and what each showed. For tier 3, it says
  which call failed on main. The reviewer checks the tier too. The
  program the work is for doesn't count as one of the others.
- Pick programs by fit from
  [regression-programs.md](regression-programs.md). When your check
  finds a program that a row doesn't list as reaching it or not, add it
  there in the same pull request.
- A run counts only if a counter, a log or a probe build shows that it
  reached the changed code. When the programs the tier asks for reach
  the code and draw the same, stop.

The start of [regression-programs.md](regression-programs.md) says what
makes a program fit. For the built-in Glide's `draw_triangle` (#2380),
Leadfoot's Glide race (7 million triangles) and GLQuake through 3dfx's
MiniGL fit. A light Direct3D racer whose one rare trait the change
doesn't touch doesn't.

Of five games run for a change to the ToadForce's depth fills (#2066),
one reached it. The others showed only that nothing else moved, and
don't count. Once the programs that the tier asks for reach the code and
draw the same, searching for more scenes that reach it adds little.

### Tests and CI

Whatever the tier, every test file that covers the changed code passes,
locally or in CI, before the pull request is merged ("Where the tests
run" in [writing-tests.md](writing-tests.md) says which CI jobs run
which tests).

CI's Windows and macOS jobs run the recompiler's and the deterministic
mode's tests, and Windows a start of the debug build. None of them runs
`tests/win32`, so their passing says nothing about it. #2024 was merged
with the Linux jobs red.

## What the real system does

A probe on real Windows, or on an emulated real PC, settles what the
real system does sooner and more surely than reasoning from
documentation, as one did for #2046 in #2076.

[real-behaviour.md](real-behaviour.md) says what counts as evidence of
the real system's behaviour, and how to probe it.
