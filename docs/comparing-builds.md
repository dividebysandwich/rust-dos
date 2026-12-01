# Comparing builds

How to compare main with a branch: what each kind of comparison has to
show, with reasons and examples. The rules that always apply, and when
to read each section here, are in [AGENTS.md](../AGENTS.md), "Checks in
proportion to the change" and "Comparing what two builds draw". This
page adds to them and replaces none of them.

## Builds of main

A build of main made for a comparison is kept and shared by its commit.
Another task that compares against the same commit, with the same
profile and features, runs that build instead of building main again.
It lives in a folder named `main-<full commit hash>`, in the machine's
one directory of kept builds, outside every worktree and target
directory. The folder holds the program, its debug symbols, `SDL3.dll`
on Windows, and the build log: the `-v` output that AGENTS.md's checks
under "Several agents on one machine" read.

Whoever makes the build runs `tools/build_origin.py`
([cargo-targets.md](cargo-targets.md)) on that log while the worktree
is still there, as the script reads its manifests, and copies the
program out of the target directory right after the build, as the log
can't show which program on disk it made. The folder is filled under
another name and renamed once it is whole, and nothing is written into
it after that. A build whose log is missing, or fails those checks,
isn't shared. Phase 0 of the `game-polish` skill shows the steps.

## Deterministic comparisons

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

A change to the ToadForce's OpenGL renderer is compared with
`RUST_DOS_TOADFORCE_GL_DETERMINISTIC=1`. "The ToadForce card" in
[llm-debugging.md](llm-debugging.md) describes it and the `renderer` to
check.

A save state made by main can carry main's state of the thing the change
moves into the branch's run, such as a texture's placement in the card's
memory.

The Voodoo cards' OpenGL path, which no deterministic run reaches, is
compared in the form for runs that can't be deterministic (AGENTS.md,
end of "Comparing what two builds draw"). With `--deterministic` those
cards draw and take their screenshots in software, and their 2D
operations stay on the CPU, because the GPU's pixels depend on the
host's GPU. Timing measurements can't be deterministic because they
measure how fast the host runs the emulator.

## Removing work

A change that removes work and keeps the output (a read-back, an upload
or a copy no longer made, fewer calls or hand-offs) is compared
deterministically, as above, and the count of the removed work has to be
lower on the branch. The counts are in `/api/stats`, and for a card and
its renderer under `video` in `/api/status`. A change to the Voodoo
cards' OpenGL path takes the form for runs that can't be deterministic
instead (AGENTS.md, end of "Comparing what two builds draw"), and can go
ready on that and the count in the same way.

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
hot. A timing run then only puts a number on the gain. One run per build
on one scene that shows it is enough, main first and at a fixed
`--cycles`, and the description calls the figure indicative. On a busy
machine, the figure joins the description once the machine is quiet, and
the pull request doesn't wait for it.

Any other change made for speed is timed (below). That includes one that
moves work to cheaper code, trades one cost for another, or adds a
check, a lookup or a larger table on a hot path.

## Timing runs

`tools/timing.py` runs such timings ([timing-tool.md](timing-tool.md)).

Time main and the branch on the same machine and scene, with the machine
quiet. One run per build is enough for each program, main first. Later
runs in a session tend to read slower whatever the build, so main first
makes that drift count against the branch.

A program that reads more than about 2 % slower on the branch gets pairs
of runs with the order alternated until the means settle, at most three
more pairs, and the description gives them and their spread. If they
haven't settled by then, the result is unclear.

### Timing series

A series is several runs per build, with the order alternated and the
spread given. It is for claims whose truth is the timing itself:

- a change that does the same work faster, with no counter to show it;
- a gain close to the spread of the runs;
- a change to how `cycles=auto` picks its speed;
- a figure that the description claims as a size.

A change whose claim is the timing itself stays a draft until its series
is run.

### The exclusive lock

Keep timing short, a series included: a fixed window of a minute or so
after a fixed warm-up. Prepare the builds and states under the shared
lock first. Ask for the exclusive lock only when no emulator holds the
lock, and with `--wait`, so that a long holder makes the run give up and
retry. A waiting exclusive request already keeps new shared jobs out, so
without `--wait` a measurement queued behind a long run holds up every
build and test that comes after it.

### Programs at their cap

A frame rate at the program's cap is no result: both builds read 60. Nor
is one at a fixed `--cycles` the host keeps up with (`emulated_speed`
near 1 in `/api/stats`), where the emulated processor's speed sets the
frame rate. Time scenes where the host is what holds the frame rate
below the cap.

For a capped program, turn the emulator's cap off (`--fps-cap off`),
since it holds 3dfx swaps and the built-in Windows' presents whatever
the game does. Turn off the game's own limit too, where it has one, such
as with Quake's `timedemo demo1`, or a frame limit or vsync setting.

Otherwise measure what the cap can't hide:

- the emulator process's CPU time a wall second in cores, from the OS
  (#2347: 2.68 against 2.38 at 60 fps);
- the main thread's busy share (`frame.cpu_use` in `/api/stats`);
- or `mips` in `/api/stats` at `cycles=max` ("Measuring speed" in
  [llm-debugging.md](llm-debugging.md)).

The cap's own counts (`fps_cap` in `/api/stats`) don't serve: the cap
keeps emulated time, so they read the same however fast the host runs.

## Regression check

### Choosing a tier

- **Tier 1** (two to four other programs) covers the CPU, the recompiler
  and the FPU, timers and the pacing of `cycles` (`auto`, `max` and
  their tuning), the heap, DOS's file calls, a card's setup or a
  renderer's common path, and any change made for speed. These changes
  can break or slow other programs without any test showing it. Runs are
  deterministic where the path allows. On the Voodoo cards' OpenGL path,
  or at `cycles=max` or `auto`, they take the form for runs that can't
  be deterministic. The tier alone doesn't ask for timing: AGENTS.md's
  "Checks in proportion to the change" says which changes are timed.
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

CI's Windows and macOS jobs run the recompiler's and the deterministic
mode's tests, and Windows a start of the debug build. None of them runs
`tests/win32`, so their passing says nothing about it. #2024 was merged
with the Linux jobs red.

## What the real system does

A probe on real Windows, or on an emulated real PC, settles what the
real system does sooner and more surely than reasoning from
documentation, as one did for #2046 in #2076.
