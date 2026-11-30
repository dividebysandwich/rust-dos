# OpenGL's polygon offset on the host's OpenGL

`offset.c` draws with `glPolygonOffset` through the built-in Windows'
OPENGL32, on a ToadForce that the host's OpenGL draws. It shows whether
the depth moves as OpenGL 1.3, section 3.5.5, says. The program is our
own, and no game is needed. No test checks the results.

Each of the 12 rows in `rows.py` is drawn twice, in two cells of 16x16
pixels. Both cells are drawn in red, whatever the depth buffer holds.
Then quads without an offset turn a pixel blue if its depth is nearer
than the cell's range, and yellow if it's farther. So the color of one
pixel in each cell shows where its depth is, and no depth is read back.

- Cell A's range is 3.5.5's result, with 2 steps of room on each side.
- Cell B's range is the result of main's formula at 0a645d16, with the
  same room. It shows that main draws what its code says, so a cell A
  that isn't red isn't just "not drawn". Yellow can also mean that.
- Row 12 is a control with every switch off. Its cell B has a wrong
  range, and both builds have to miss it. That shows in each run that
  the check finds a wrong depth.

## Files

- `offset.c`: the program. `rows.h` has its rows, and is what
  `python -I -B rows.py header` prints.
- `rows.py`: the rows, and how their expected values are worked out.
- `expected.txt`: the expected results, as `python -I -B rows.py` prints
  them.
- `check.py`: compares a run with the expected results. It needs the
  Pillow package.
- `toadforce.conf`, `offset.plan.json` and `files.json`: the scene.
- `pe4.py`: for the build.

## Building the program

It needs 32-bit Visual C++ tools, Python 3, and a Windows SDK, for
`windows.h` and `GL/gl.h`. Run the commands in a new folder outside the
repository, because builds aren't committed. `<here>` is the path of
this README's folder:

    cl /nologo /W4 /O1 /arch:IA32 /GS- /Gs65536 /Zl /Feoffset.exe <here>\offset.c /link /NODEFAULTLIB /ENTRY:start /SUBSYSTEM:WINDOWS,5.01 kernel32.lib user32.lib gdi32.lib opengl32.lib
    python -I <here>\pe4.py offset.exe

Then copy `offset.exe` to a new folder as `OFFSET.EXE`. The recorded
build used Visual C++ 2019's tools (cl 19.29.30147), other paths, and
`/Fo` for the folder of the object file. The other options were the
same. There were no warnings. The linker can't set a version below 5.01,
and Windows 98 only runs 4.x. `pe4.py` sets the version to 4.0.

The recorded `OFFSET.EXE`'s XXH3-128 is
`ceb7a88402e4cc28f98fe24f2fbaf7f9`, as in `files.json`. A new build can
have another hash, which hasn't been checked. The runner refuses a
program with another hash, so such a program needs its own hash in a
copy of this folder, and isn't the one that gave the results below.

**Never start the program on the host.** It ends at once unless
`GetVersionExA` gives the platform of Windows 95, 98 and Me. A
compatibility mode on a newer Windows may give that too, which wasn't
tested.

## Running it

    python fixtures/run.py <here>/offset.plan.json --setup toadforce \
        --exe RUST-DOS --work WORK --name NAME --arg game=GAME
    python -B -E -P <here>/check.py WORK/NAME main

- `RUST-DOS` is the emulator's program, `WORK` is the folder for the
  runs, and `GAME` is a folder that holds only `OFFSET.EXE`. The second
  command's last word says what to expect. It's `main` for 0a645d16, and
  `branch` for 5e917538.
- `fixtures/run.py` is main's runner at
  `1e2848b6f799f6602d4dcb8115a5d1ecc9ab8af7`. The branch that adds this
  folder has no runner until it's merged with main. From reading its
  code, that runner accepts this plan. The results below come from
  another runner, so they don't show that this one plays the plan.
- **Setup:** `toadforce.conf`, the built-in Windows 98 SE, a ToadForce
  drawn with OpenGL (checked at every stop), `pentium_ii`, 128 MB, and
  a copy of `GAME` as C:. 100000 cycles, from 1999-06-01 12:00:00, with
  no input. The stops are at 4 and 5 s.
- **What it reaches:** polygon offsets in OPENGL32 and the ToadForce's
  OpenGL renderer, for filled polygons, polygons drawn as lines and
  points, and `GL_LINES`.
- **What judges it:** `check.py`. The two builds draw different pictures
  on purpose, and only the branch has the count `offset` in `gl_draws`.
  So `compare.py` finds differences between them.

A run counts only if `run.py` exits with 0 and `check.py` doesn't exit
with 2. At both stops, `check.py` needs all of these:

- the renderer "OpenGL", host `runs` above 0, and no declined draw or
  refused batch
- the same picture at both stops, as large as the screen
- no OpenGL error, a 16-bit depth buffer and a successful `SwapBuffers`
- the same color for each cell's pixel in the picture and from
  `glReadPixels`. That only shows that the checker looks at the
  program's pixels, because `glReadPixels` is the emulator's own code.

Then each of the 24 cells needs its color in `expected.txt` for that
build. On main, `gl_draws` has no `offset` count. On the branch,
`offset` has to be 4: rows 6 and 7 are each drawn twice, and each
`glBegin` adds 1. `check.py` exits with 0 if everything is as expected,
and with 1 if a cell or that count isn't.

## Expected values

- **3.5.5:** o = m * factor + r * units, with a switch for each polygon
  mode, and no offset for `GL_LINES`. m is formula 3.5, or 3.6 in its
  place. r is one step of the 16-bit depth buffer (1/65535). This is our
  reading of the specification, and `check.py` doesn't check it. The
  branch's expected values come from this and not from its code.
- **main (0a645d16):** `src/win32/opengl32/draw.rs` 539-543 and
  `src/win32/ddraw/d3d/hal/toadforce.rs` 997. If FILL's switch is on,
  the sum of the factor and the units, limited to 0 to 16, is taken off
  the depth, whatever the mode or the kind of primitive. Main also
  rounds the sum, but every sum here is whole.

The expected values and the rules for a result were fixed before the
program was compiled and before any run of it. None of them comes from a
run. By then, both builds' code and the branch's own tests had been
read, and the colored cells come from those tests. `check.py` prints the
expected depth, and not a measured one.

## Results

Each build ran once in the first check, main first, with the same
`OFFSET.EXE`. In both runs, all 24 cells were as expected, and so was
everything else that `check.py` checks. The other counts below had no
expected values.

- **main:** 0a645d16cfa0dcf3823a582569529d5ac7026186, built with `cargo
  build --release --locked --bin rust-dos -v -j 4`. XXH3-128 of its
  program: `58e4e16c4c19d7adfb550a429f0847d4`.
- **branch:** 5e91753872a8d61394be74541b6a2a39a62aba21, the same command
  with `-j 2`. XXH3-128 of its program:
  `df10567ea915291e92e00a11fe5ac1c3`. The commit that adds this folder
  has the same Rust code. Between the two, only files in `fixtures/`
  have changed.
- **Host:** both runs' logs have `OpenGL 3.2.0 NVIDIA 621.01 on NVIDIA
  GeForce RTX 4080/PCIe/SSE2 (NVIDIA Corporation), Gl150`. The logs
  aren't committed. From reading the code, the ToadForce is drawn in the
  OpenGL context that this line describes. This is one GPU and one
  driver version.
- Both logs also say: "the host's 5-6-5 targets don't hold what the
  card's do (a blend isn't rounded to the nearest value): 16-bit targets
  are drawn with 8 bits a channel". This plan's screen has 32 bits, and
  the program doesn't turn on blending.
- **Runner:** these runs used another runner, which isn't committed.
  Its XXH3-128 is `14fb035c195ef862266cb64bf5a8de00`. The runner set
  `RUST_DOS_VOODOO_THREADS=0` and
  `RUST_DOS_TOADFORCE_GL_DETERMINISTIC=1`.

main:

| Stop (ms) | Emulated time (ns) | Instructions | Picture | Named answers |
|---|---|---|---|---|
| 4000 | 4000000010 | 30735 | `2fec6cac0fc81d3ab8d554d1b59886dd` | `d70bef3ee3d63f10750ef51eec767c38` |
| 5000 | 5000000010 | 33058 | `2fec6cac0fc81d3ab8d554d1b59886dd` | `d70bef3ee3d63f10750ef51eec767c38` |

branch:

| Stop (ms) | Emulated time (ns) | Instructions | Picture | Named answers |
|---|---|---|---|---|
| 4000 | 4000000010 | 30735 | `9502cfd1d6aec8a2d2a36e7e0c5bae6f` | `f278730c7908da4195736d1c2b105129` |
| 5000 | 5000000010 | 33058 | `9502cfd1d6aec8a2d2a36e7e0c5bae6f` | `f278730c7908da4195736d1c2b105129` |

The counts are the same at both stops. In `gl_draws`, the counts that
aren't listed are 0 in both runs. The other ones are in
`video.toadforce.commands` and `video.toadforce.host`:

| Count | main | branch |
|---|---|---|
| `gl_draws`: `card`, `card_vertices`, `edges`, `refused` | 66, 260, 6, 0 | 62, 244, 6, 0 |
| `gl_draws`: `offset` | not there | 4 |
| `commands`: `draws`, `primitives`, `transformed`, `level1` | 14, 170, 11, 49 | 14, 170, 9, 46 |
| `commands`: `blt`, `fill` | 1, 1 | 1, 1 |
| `host.counts`: `runs`, `transformed_runs`, `program_lookups` | 17, 10, 17 | 15, 8, 14 |
| `host`: `declined_draws` | 0 | 0 |

`OFFSET.TXT` says that the screen is 640x480 with 32 bits, the pixel
format is 2 with a 16-bit depth buffer, and the OpenGL version is 1.1.0.
Its vendor and renderer are the emulated card's: "Rust-DOS" and
"ToadForce/64 MB".

The moves are in steps, and a plus is farther away. Cell A's range is
3.5.5's move, and cell B's is main's, each with 2 steps of room. The
control's cell B has a wrong range instead. The colors are for cells A
and B:

| Row | 3.5.5's move | main's move | main | branch |
|---|---|---|---|---|
| 1. units 40 | +40 | -16 | blue, red | red, yellow |
| 2. units -40 | -40 | 0 | yellow, red | red, blue |
| 3. slope of 10 along x, factor 4, units 60 | +100 | -16 | blue, red | red, yellow |
| 4. slope of 10 along y, factor -4, units -60 | -100 | 0 | yellow, red | red, blue |
| 5. slope of 6 along x and 8 along y, factor 10 | +80 to +100 | -10 | blue, red | red, yellow |
| 6. units 40000 | +40000 | -16 | blue, red | red, yellow |
| 7. units -40000 | -40000 | 0 | yellow, red | red, blue |
| 8. units 40, a polygon as lines, only FILL on | 0 | -16 | blue, red | red, yellow |
| 9. units 40, a polygon as lines, only LINE on | +40 | 0 | blue, red | red, yellow |
| 10. units 40, a polygon as points, only POINT on | +40 | 0 | blue, red | red, yellow |
| 11. units 40, `GL_LINES`, all three on | 0 | -16 | blue, red | red, yellow |
| 12. control: factor 4, units 40, every switch off | 0 | 0 | red, blue | red, blue |

## Limits

What the check relies on:

- The depth comparisons and writes (`GL_ALWAYS`, `GL_GREATER`, `GL_LESS`
  and `glDepthMask`). The host's OpenGL does them, as our OPENGL32, card
  and shaders ask for them.
- Where the check's own quads put their depth. An error that moves the
  shapes and these quads alike can't be seen.
- 2 steps of room on each side, which is an estimate. So a depth that's
  1 or 2 steps off passes.
- It doesn't read depths back, and doesn't use the card's states 175 and
  195 or our software renderer.
- A yellow cell can also mean "not drawn".

What it can't show:

- Anything on another GPU or driver, or outside deterministic mode.
- Units between two steps. With 2 steps of room, a fraction can't be
  told from its rounding, and main would fail only because of its sign
  or range. So there's no such row.
- Main's 16-bit limit on its sum. In rows 6 and 7, main is already wrong
  because of its sign and its range of 0 to 16. These rows test how the
  branch handles such units, not that limit.
- Which m is used: row 5 takes any m from 8 to 10 steps a pixel. A
  cell's color gives a range for its depth, not its exact depth.
- Opposite signs of the slope's part and the units (the split), the ends
  of the depth range, the branch's 127/128 cap (#2504), narrow triangles
  (#2504), and different modes for the two faces (#2499). Rows 3 and 4
  have a slope and units with the same sign.
- Each switch alone with the other modes, or several polygons in one
  batch. Rows 8 to 11 each look at one pixel of a line or a point, and
  their depth is flat. So no slope is tested with lines or points.
- Which way a row is drawn, except that the count shows that rows 6 and
  7 go to the processor. It counts only draws that go there because of
  their units. Nothing counts the other rows' offsets, so only the colors
  show them.
- The 3dfx cards. With the host's OpenGL on a Voodoo, the offset is **not
  proven**. Main moves the depth the right way there, so that check would
  need its own expected values, its own cells B and a live run by hand.
- That the branch is nearer to a real card, or nearer in every case.
