# Benchmarks

`benches/` holds microbenchmarks of the emulator's hot paths, run by
[Criterion](https://github.com/criterion-rs/criterion.rs). They build the
scenarios they measure at start-up (a game folder of a few hundred files,
for example) in the target directory, so they need no game files and run
the same on Windows, Linux and macOS.

```sh
cargo bench                          # every benchmark
cargo bench --bench dos              # one subsystem
cargo bench --bench dos -- find      # the benchmarks whose name contains "find"
```

Criterion prints its estimate of the time per iteration (the mean, or the
slope of a linear fit when it times growing batches) with a confidence
interval, and the change from the previous run on the same machine.
Results go to `target/criterion/`.

## Before and after a change

Save a baseline on the unchanged code, then compare the changed code with
it:

```sh
git switch main
cargo bench --bench dos -- --save-baseline main
git switch my-branch
cargo bench --bench dos -- --baseline main
```

Criterion reports each benchmark as improved, regressed or within noise.
Close other programs while it runs, and run it twice when a result is
borderline: a laptop's power management, a virus scanner or a build in
another terminal moves file system numbers by 10% or more.

`cargo test --benches` runs each benchmark once, in the test profile's
build (opt-level 1, with debug assertions), as a quick check that it
still works.

## In CI

The regular CI doesn't build or run the benchmarks. The Benchmarks
workflow (`.github/workflows/benchmarks.yml`) runs them on demand, on a
Linux runner:

- On a PR with the `performance` label. Adding the label starts it, and
  every push to the PR runs it again while the label is on. It benchmarks
  the base commit, saves that as a baseline, benchmarks the PR merged
  into the base, and puts a table of both times and the change in the
  run's summary. When the base has no benchmarks it shows the PR's times
  only.
- By hand, with "Run workflow" on the Actions tab: it benchmarks the
  chosen branch and puts the times in the summary.

Shared runners are noisy: treat a difference of a few percent as noise,
and confirm a large one on a quiet machine before relying on it.

The same runs also count the instructions of `benches/icount.rs` on the
base and on the PR, in a job of their own, and put the change of each
benchmark in the summary ("Instruction counts", below).

## Instruction counts

`benches/icount.rs` runs scenarios of the Criterion benchmarks under
Valgrind's Callgrind, through [gungraun](https://crates.io/crates/gungraun),
and counts the host instructions each one executes, without its setup.
The count repeats exactly from run to run on the same build, so a
difference between two builds is the code's own, however small. It says
how much work the code does, which is what a change contained in one
function or one flow changes. It doesn't say how long that work takes
(caches, branch prediction), nor how much of a program's time the code
takes. It covers:

- `cpu/slice`: one slice of `benches/cpu.rs`'s guest loop (200,000
  guest instructions) on the interpreter and on the recompiler, and on
  the recompiler with a Voodoo3 in the machine, whose memory it asks
  about each time it enters translated code;
- `memory`: XMS moves of 64 KB into conventional memory and of 1 MB
  between blocks, and an EMS move of 64 KB;
- `audio/awe32_frame`: one video frame of the AWE32's 32 voices, with
  each filter preset of `benches/audio.rs`;
- `video`: a sprite drawn a step on and the frame rendered, in modes
  0Dh, 12h and 13h, and the Voodoo 3's 800x600 desktop drawn into the
  display's picture at 8 and 16 bits a pixel;
- `voodoo/glide_triangles`: a slice of a Win32 program drawing small
  Gouraud-shaded, depth-tested triangles through the built-in Glide on
  a Voodoo3, without the card's worker threads, drawn in software
  (`gouraud`) and recorded for an OpenGL renderer that takes every
  triangle (`recorded`);
- `voodoo/voodoo_scanlines`: the scanlines of one triangle, about 38,000
  pixels, through the pipeline the Voodoo software rasterizer picks for
  Hardcore 4x4's registers, as a raster worker draws them;
- `voodoo/voodoo_texture`: the levels of a 256x256 texture made into the
  bytes OpenGL uploads, with texels of 8 bits and a palette (`palette`),
  of 16 bits (`rgb565`), and of 8 bits of alpha and 8 bits with a palette
  (`alpha_palette`);
- `voodoo/voodoo_texture_hash`: the hash of the bytes of the first two of
  those, which tells whether the OpenGL renderer has a texture already;
- `render`: a 640x480 frame's rows handed out to three raster threads
  and waited for, all 480 at once and in 64 bands of 7 (448 rows), on
  the 3dfx cards' pool and on the ToadForce's. Only the calling thread
  counts: the dispatch, the wait and, on the ToadForce, the caller's
  own share of the rows;
- `direct3d/pipeline_draw`: a draw of OPENGL32's on a card with two
  texture units through Direct3D's pipeline, 1024 vertices with a
  color and two sets of texture coordinates transformed and 1922
  triangles made screen vertices, for a rasterizer that only counts
  them;
- `direct3d/clip_status`: the extents of a 4096-vertex transformed range
  that a draw uses 64 vertices of, for the clip status;
- `direct3d/com_lookup`: every vtable of the built-in DLL with the
  most of them looked up by its address, as each COM call looks up
  its interface (`com::interface_of`);
- `direct3d/texture_levels`: a 256x256 texture's eight mipmap levels
  walked 64 times, as the HALs walk a texture's levels for each draw
  (`ddraw::d3d::texture::next_level`);
- `direct3d/decl_vertices`: the vertices of a Direct3D 8 declaration
  without a vertex program read for a draw (`d3d8::draw::decl_vertices`):
  4,096 of four elements in three buffers, 4,096 of ten elements in one
  buffer, and 200 draws of 12 vertices;
- `win32/heap_churn`: 4,000 blocks allocated and 4,000 freed in turn
  in a Win32 heap of thousands of small blocks with holes among them,
  as MSVCRT's malloc and free use the process heap (`heap::Heap`): in
  a heap of one range, and in one with five full ranges in front;
- `win32/film_blit`: one picture of a film, 320x240 with 24 bits a pixel,
  stretched over a 640x480 screen with 16 bits, as the MCI drivers draw
  it;
- `win32/dynamic_cast`: 400 of MSVCRT's `__RTDynamicCast` of an object
  whose class has 12 bases, with the target the eighth, as Star Wars:
  Force Commander casts its materials;
- `win32/opengl_triangles`: a slice of a Win32 program drawing small
  triangles through OPENGL32 on a ToadForce, without the card's worker
  threads, each with a glBegin and a glEnd of its own and 32 between
  changes of the state.

Valgrind runs on Linux only. On Windows, `tools/icount.py` runs the
benchmarks in WSL, and prints each benchmark's count on a base commit
and on the working tree, uncommitted changes included, with the change:

```sh
python tools/icount.py                   # against the merge base with main
python tools/icount.py --base main~3     # against another commit
python tools/icount.py "icount::cpu::*"  # some of them (a gungraun pattern)
```

It copies both trees into `~/cargo-targets/icount` on the Linux side
(`--work`), which keeps a target directory for each, so a later run
builds only what changed. On Linux it runs the same without WSL. The
benchmarks build without the default features, so they need neither
SDL3 nor ALSA.

It needs Valgrind 3.22 or later. Older ones, such as Ubuntu 22.04's
3.18, can't demangle the v0 symbol names that stable Rust now writes,
so the count never starts and every benchmark counts 0, which the
script reports as an error. On Ubuntu 24.04, `sudo apt install
valgrind` is enough. On 22.04, unpack 24.04's package into the work
folder, where the script finds it (no sudo needed):

```sh
mkdir -p ~/cargo-targets/icount/valgrind && cd ~/cargo-targets/icount/valgrind
curl -fsSLO https://archive.ubuntu.com/ubuntu/pool/main/v/valgrind/valgrind_3.22.0-0ubuntu3_amd64.deb
dpkg -x valgrind_3.22.0-0ubuntu3_amd64.deb root
cat > vg.sh <<EOF
#!/bin/sh
export VALGRIND_LIB=$PWD/root/usr/libexec/valgrind
exec $PWD/root/usr/bin/valgrind "\$@"
EOF
chmod +x vg.sh
```

Rust goes in once with
`curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh`, and a
C compiler (`gcc`) has to be there. The script installs the
`gungraun-runner` that `Cargo.lock` names into the work folder the first
time.

The Benchmarks workflow runs the same script on the base and on the PR
when the `performance` label is on it, or on a branch against its merge
base with main when run by hand, and puts the table in the job's
summary. The local run comes first: it answers whether the change makes
the code cheaper in minutes, and the workflow's run then shows the same
counts on the pull request's commit, where a reviewer can see them.

### A whole program

`tools/icount.py program` counts the emulated machine's work over a run
of rust-dos. It builds the program from the base and from the tree,
with the `sdl` and `gravis-patches` features alone, runs each under
Callgrind to the same emulated time, and prints both totals and the
functions whose own counts changed most:

```sh
python tools/icount.py program --until-ms 3000 -- --cycles 20000 \
  -d 'D:\rust-dos-games\DOOM (1993)\installed\DOOM' \
  --input-script 'C:\work\doom.json'
```

The arguments after `--` go to rust-dos. On Windows, one that starts
with a drive letter becomes the path WSL sees (`D:\x` is `/mnt/d/x`).
The script adds `--no-config --hidden --audio-output null
--deterministic --debug-server 127.0.0.1:0 --no-run-lock` and
`SDL_VIDEO_DRIVER=dummy`, so the run starts at power-on, paused, and
runs on emulated time alone ("Deterministic comparisons" in
[comparing-builds.md](comparing-builds.md)): `--cycles` has to be a
number. It resumes the machine to `--until-ms` of emulated time through
the debug server, then quits it. Input, such as the command that starts
the program, comes from an `--input-script`: `doom.json` above holds
`[{"type":"type","text":"DOOM\n"}]`.

A program that needs a configuration of its own, such as a Windows game
on the built-in Windows 98 with a Voodoo3, runs from the file that
`--config FILE` names, which takes the place of `--no-config`. Its paths
are the ones WSL sees (`/mnt/d/...`). A drive with an `-overlay` writes
to that folder, so name the folder with `--fresh DIR` too, once for each
folder: the script empties it before each build's run, and the tree's
run starts from the same drives as the base's. Give `--fresh` a folder
on the Linux side. The script refuses a folder fewer than three levels
below `/` or below a drive in `/mnt` (`/home/NAME` and
`/mnt/c/Users/NAME` are homes), and one that holds the home folder, the
work folder or the checkout. From Git Bash, a path under `/mnt`,
`/home` or `/root` arrives as Git Bash's Windows path and the script
turns it back. Give any other Linux path from PowerShell or cmd.

Callgrind counts only inside `Deterministic::step`
(`src/deterministic.rs`), which runs the machine to the next emulated
millisecond: the CPU, the devices it drives, the display's latch and the
sound mixed at each tick. It runs once per emulated millisecond, so
every run calls it the same number of times. What the front end does
once per host frame (drawing and presenting the screen, pumping the
sound, the debug server, the input delivered between steps) depends on
how fast the host ran, and isn't counted: it made two builds of the same
source differ by 0.1 % on DOOM. Work that the machine hands to other
threads (the Voodoo's workers, PowerVR's renderer) isn't counted
either, as Callgrind turns the count on for the thread that enters the
function alone.

The program needs SDL3 3.4.20 built in WSL (docs/building.md), with
`libSDL3.so` in `~/sdl3/lib` or the folder `--sdl3-lib` names. Under
Callgrind it runs many times slower than on its own, so a few emulated
seconds take minutes. The base's `rust-dos` is built in the base's
target directory, beside its benchmarks.

The count inside the machine still moves a little from run to run. On
DOOM from power-on to 3000 ms at `--cycles 20000`, about 2,650 million
instructions, two builds of the same source were 0.008 % and 0.011 %
apart in two pairs of runs, and one build's two runs 0.005 %. Nearly
all of it is in the C library's allocator (`malloc`, `calloc` and the
unnamed functions of `libc.so.6` they call), whose cost depends on how
the heap is laid out, which the front end's own allocations change. A
few hundred instructions are in rust-dos's display timing and its host
folder cache. That cache can move far more: it trusts a folder's
listing for a second of the host's time (#2706), so a program that
looks files up can read its folders a different number of times. In
one pair it put 1.5 million instructions (0.06 %) between two builds of
the same source, in `HostDirCache::reread`, `list_drive_directory` and
the `hostfs` functions under them.

So read a change of the total under about 0.02 % as noise, and read the
functions: a change in rust-dos's functions that the change touches is
the change's, and a change in the allocator's or the folder cache's
alone isn't.

A function's own count leaves out the functions it calls. Inlining
moves instructions between functions from one build to the next, so
read the changed functions together with the totals: fewer in total,
beyond the noise, with no function that the change didn't mean to touch
counting more, is the sign that the change removes work.

### What the counts can't show

An instruction count measures the work the host's CPU is given. Cache
misses, branch mispredictions, the layout of the code and memory
bandwidth all cost time that no count shows, and an instruction that
waits on memory counts the same as one that doesn't. A change that
counts fewer instructions but times slower still needs explaining, and a
change that moves work to cheaper instructions (a table lookup for a
branch, SIMD) can time faster while its count barely moves.

Gungraun turns the count on as the benchmark's function starts, and
Callgrind does that for the thread that runs it alone. A thread the
benchmark starts (the Voodoo's workers, the scoped threads of PowerVR's
renderer) counts 0, so a change to its work doesn't show. The ones here
run on one thread. Counting another thread takes a `--toggle-collect`
of its function in the benchmark's `Callgrind` arguments, and its count
can then move with the order the threads ran in.

### Adding one

Add a `#[library_benchmark]` function to `benches/icount.rs` whose
argument is built by a setup call in its `#[bench::NAME(...)]`
attribute, so the setup isn't counted, and add it to a group. It does
the work once and returns what it used, so dropping that isn't counted
either. Put a scenario that a Criterion benchmark also runs into
`benches/common/` and call it from both. The file builds on Windows too,
as a program that only says it runs on Linux, and `cargo bench`, `cargo
test --benches` and `--all-targets` leave it out (`bench = false` in
`Cargo.toml`): run it with `--bench icount`.

## What is there

| File | Measures |
|---|---|
| `benches/dos.rs` | The built-in DOS's file calls on a host folder: DIR's listing, FindFirst/FindNext over a whole folder, a pattern search, and opening a file three folders deep |
| `benches/audio.rs` | One video frame of sound: the AWE32 playing 32 voices with the filter open, fixed, swept by the modulation envelope and wobbled by LFO1 |
| `benches/video.rs` | VGA planar sprites and scrolling, a DOS mode 12h row-stress pattern and box animation, CGA composite, the Voodoo 3's desktop at 8 and 16 bits a pixel, and Voodoo triangles: identical generic/variant pipelines and 64-triangle frames with 0 or 4 workers in software or GL-backlog mode |
| `benches/xbrz.rs` | Native xBRZ preparation, isolated from unrelated video fixture setup |
| `benches/memory.rs` | XMS block moves (function 0Bh) between extended and conventional memory and between blocks, and an EMS move (function 57h) into conventional memory |
| `benches/cpu.rs` | A guest loop of arithmetic, memory accesses, calls and port writes on the interpreter and on the recompiler, each also with a profile running (`docs/profiling.md`) |
| `benches/icount.rs` | Instruction counts, under Valgrind, of scenarios from `cpu.rs`, `memory.rs`, `audio.rs`, `video.rs` and `render.rs` ("Instruction counts") |
| `benches/render.rs` | Host-side work the 3D cards share: the raster threads handing out a 640x480 frame's rows, all 480 at once and in 64 bands of 7 (448 rows), on the 3dfx cards' pool and the ToadForce's; and, with an OpenGL 3.3 context (skipped without one), reading a 640x480 buffer of each card back from OpenGL, whole and as a band of 16 rows (`render/readback/...`) |
| `benches/host.rs` | Host-side work on the emulation thread: capturing a frame of a GIF animation, a 256-colour 640x400 picture and a high-colour 640x480 one |

## Mode 13h scenario

`video/graphics_256_sprite/13h` measures a mode 13h screen with a patterned
background and a changing 32x32 region. Each iteration writes the region to
guest video memory and runs the normal renderer into the doubled 640x400
frame.

```sh
cargo bench --bench video -- video/graphics_256_sprite/13h
```

## Voodoo scenarios

```sh
cargo bench --no-default-features --bench video -- video/voodoo
```

`video/voodoo/pipeline` draws the same bilinear, two-unit textured
triangle with Oni's colour path through the generic pipeline and its
matching specialised variant. The `menu-*` groups do the same with the
states of Oni's main menu, and the `d3d-*` groups with the states 3dfx's
Voodoo2 Direct3D driver draws most of Omikron's pixels with. Setup
verifies that both write pixels, produce the same counters and leave the
same frame buffer. Each timed iteration draws one triangle as 240
scanlines; texture and buffer construction are outside the measurement.
The frame cases below also include edge walking and register setup.

`video/voodoo/frame` submits a full-screen clear and 64 untextured
triangles through the card's register interface. The software cases wait
for completion each frame. The GL-backlog cases consume the mirror's
commands and leave software jobs deferred, so later clears can prune
them. Both use persistent cards and either 0 or 4 persistent workers.
The final software catch-up and worker teardown are outside the timing.
These cases measure the CPU cost accompanying GL replay, including
recording and pruning; they need no GL context and do not measure host
GPU rendering, upload or readback. They do not replace a game benchmark.

## xBRZ preparation and rendering

The CPU cases measure `UpscalerInput::prepare_rows` with persistent buffers at
320x200 (a doubled VGA picture) and 640x480. They cover an unchanged
picture, one pixel, a sprite, distant edits, one changed native row, a full
change, and coverage changes in an overlay whose colour stays the same.
Sparse and full-screen overlays also cover stable content, pixel changes and
moving coverage. Producer bands cover every changed base and overlay row.
Input construction is outside the timing. These cases do not measure
rendering or texture uploads. Coverage is cached separately from alpha,
using one byte per screen pixel after an overlay first appears; buffers are
reused until the screen dimensions change.

```sh
cargo bench --locked --bench xbrz -- --save-baseline xbrz
```

The separate browser benchmark uses the real GLSL from
`src/video/shader/`, with no emulator or game files. It needs Node 22 or
later for its built-in WebSocket client, and Chrome on `PATH` (or set
`CHROME_BIN`). From the repository root:

```sh
node web/bench/run-xbrz.mjs /tmp/xbrz-webgl.json
```

It runs Chrome headlessly through a temporary localhost server, checks
experimental shaders against the current shader byte for byte, and
measures persistent RGBA8 framebuffer targets. Cases include palette
patterns and noise, minified, native, exact 2x and larger output, narrow
images, transparency, near colours, and source changes between draws.
Three rounds rotate the variant order; each has three warm-up draws and
six measured draws per variant. Set `XBRZ_SAMPLES` and `XBRZ_ROUNDS` to
change the sample counts.

The experiments isolate a corner-classification pass, calculation of
only the selected block pixel, a fixed 2x intermediate, their
combinations, and reuse of unchanged intermediates. The former
four-pixel calculation remains behind `XBRZ_REFERENCE` in the shared
GLSL. `production_fresh` runs the real page renderer, including its
source upload and cache invalidation; `production_reuse` retains the
unchanged base. Both must match the reference and issue the expected
number of passes. No texture storage may be allocated during timing.

Set `XBRZ_INCREMENTAL=1` for pixel, 32x16 sprite, distant 16x8 edits
and full-frame updates. `production_partial` includes bounded source
uploads and dependent cache updates; `production_fresh` forces a full
upload and rebuild, and `production_reuse` measures an unchanged source.
The pixels change during reference validation; timing forces the same
candidate regions without measuring fixture generation. To compare a
saved renderer with identical fixtures, set `XBRZ_RENDERER` to its full
path. The report hashes the renderer actually served.

The production renderer caches corner flags until source pixels or tint
change. Consecutive revisions carry at most 16 source rectangles;
neighboring kernels receive a two-pixel halo. Classify all affected corners
before resolving affected 2x pixels. Each cache accumulates its own damage
until used, including across native-sized and minified output. Missed
revisions or geometry changes rebuild the full cache. Output at least 2x in
both axes uses a reusable 2x base; smaller output resolves directly.
Minification skips the source-sized prepass. Targets must fit both the
texture and viewport limits; unsupported sizes retain the direct shader. The
corner texture includes a top and left halo to preserve the boundary rules.
Shader captures use the same pipeline. Renderer marker changes require
updating the benchmark's extraction of `makeGlScreen`.

When GPU timer queries are available, `gpuMs` contains their elapsed
time. Disjoint samples are null and excluded from the printed medians.
`wallMs` then measures CPU submission and is not rendering completion.
Without timer queries, the wall measurement includes a synchronous
one-pixel readback to wait for completion. These two metrics are not
interchangeable. Queries follow the
[Khronos timer extension](https://registry.khronos.org/webgl/extensions/EXT_disjoint_timer_query_webgl2/).

Allocation, compilation, normal readback, overlays, the emulator,
compositing and vsync are outside the steady-state draw timings.
`upload_nearest` also includes a full source upload followed by a nearest
draw, so its transfer is consumed before the query ends. Reuse cases
assume the base has not changed. The JSON retains individual samples,
source hashes, renderer, browser, command flags and logical intermediate
storage. Shader selection time and the first production frame per
workload are recorded separately; the latter can include target
allocation and uses shaders already warmed by the edge checks. In
incremental mode the first partial validation may already have allocated
the targets before the first forced full refresh is recorded.

To measure the software fallback explicitly, add `--swiftshader`.
`--no-sandbox` is available for isolated environments that require it.
Software-renderer timings do not predict integrated-GPU frame times.
Repeat on target hardware before making hardware frame-rate claims.
These benchmarks set no wall-time CI gate.

## Adding benchmarks

One file per subsystem (`benches/video.rs`, `benches/audio.rs`, ...), each
registered in `Cargo.toml`:

```toml
[[bench]]
name = "video"
harness = false
```

Shared helpers are in `benches/common/mod.rs` (scratch folders, a machine
with C: mounted, INT 21h calls), and the scenarios that more than one
bench file runs in its submodules; a bench file takes them with
`mod common;`.
Name benchmarks `subsystem/scenario[/size]` so a filter on the subsystem
picks them all.

Benchmarks see the `rust-dos` library's public API only, as the tests in
`tests/` do. Most modules and their types are public; for something
private, prefer a small public entry point that a test could use as well
over a benchmark-only feature.

Build what the scenario needs outside `b.iter`. Criterion takes 100
samples unless told otherwise, and never fewer than ten samples of one
iteration each, so give a benchmark that takes over about 50 ms an
iteration `group.sample_size(10)`; one of a second an iteration still
runs for about half a minute (`dos/find_first_next/218` on main). Fixtures
are generated at run time; commit a file only when it can't be generated,
and record its source and licence in a README beside it.
