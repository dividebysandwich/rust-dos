# Comparing builds

Reasons, examples and details for comparing main with a branch. The
rules that always apply are in [AGENTS.md](../AGENTS.md), "Checks in
proportion to the change" and "Comparing what two builds draw". This
page adds to them and replaces none of them.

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

Comparing main's pair of renderers at the same frames tells what the
change added.

For a change to the ToadForce's OpenGL renderer, "The ToadForce card" in
[llm-debugging.md](llm-debugging.md) describes
`RUST_DOS_TOADFORCE_GL_DETERMINISTIC=1` and the `renderer` to check.

A texture's placement in the card's memory is an example of what a save
state made by main can carry into the branch's run.

The Voodoo cards' OpenGL path, which no deterministic run reaches, is
compared in the form for runs that can't be deterministic (AGENTS.md,
end of "Comparing what two builds draw"). With `--deterministic` those
cards draw and take their screenshots in software, and their 2D
operations stay on the CPU, because the GPU's pixels depend on the
host's GPU. Timing measurements can't be deterministic because they
measure how fast the host runs the emulator.

## Timing runs

Later runs in a session tend to read slower whatever the build, so main
first makes that drift count against the branch.

### Programs at their cap

At the program's cap, both builds read 60. At a fixed `--cycles` the
host keeps up with, the emulated processor's speed sets the frame rate,
so both builds read the same too.

Turning off the game's own limit means, for example, Quake's
`timedemo demo1`, or a frame limit or vsync setting. The emulator's cap
has to be off as well, since it holds 3dfx swaps and the built-in
Windows' presents whatever the game does.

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

- **Tier 1:** these changes cost other programs quietly, and a timing
  claim isn't settled by tests.
- **Tier 2:** the test of the real system's behaviour and the
  conformance results caught what game runs missed in #2160.
- **Tier 3:** `DDSD_LPSURFACE` in #2152 is a flag no working program
  passes. No program that works on main can reach such a change, so a
  run of another program shows nothing.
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
don't count.

### Tests and CI

CI's Windows and macOS jobs run the recompiler's and the deterministic
mode's tests, and Windows a start of the debug build. #2024 was merged
with the Linux jobs red.
