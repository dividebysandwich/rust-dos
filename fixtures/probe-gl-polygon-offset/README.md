# Faults for the tests of OpenGL's polygon offset

These files check what the tests of `glPolygonOffset` can catch. They put
faults into the code, one at a time, and run the tests with each. No
game or other program is needed, and there's no emulator scene.

There are two sets, each for its own commit. The first has 29 faults.
Everything after this list and before "Faults for the split offsets" is
about it and its commit only. That section is about the second, which
has 40.

- `faults.patch` (made with `git diff`) applies to commit
  `23f4d84bda0c257bf164ccb90c3a136f16072715`. A build with it has every
  fault in it. `RD_OFFSET_FAULT=n` turns on fault `n`, and with the
  variable unset none is on. This build is for this check only, and
  shows nothing about speed.
- `tests.txt` numbers the tests by line. Each line has the result
  expected without a fault, the test target and the test's name.
- `run_faults.py` has the predictions, which were written before the
  build with the faults was made. It runs the tests and compares them.
- `split-faults.patch`, `split-tests.txt` and `run_split_faults.py` are
  the second set.
- `probe.patch` only counts, and has no faults. Its section is the last.

## Running it

Run this in a separate worktree at the commit above, with nothing else
changed there. The patch puts faults in the code, so never commit it.
The paths stand for this folder and for an output folder that doesn't
exist yet:

    git apply <this folder>/faults.patch
    cargo test --lib --test win32 --no-run
    python -I <this folder>/run_faults.py <output folder> 2

The last argument is cargo's number of jobs. A run doesn't count if cargo
compiles anything during it. Tests 36 and 37 draw with the host's OpenGL,
so they need a desktop OpenGL context, and other hosts can give other
results. Take the faults out afterwards with
`git apply -R <this folder>/faults.patch`.

## Rules

- The run with no fault has to pass tests 1 to 37 and 40 to 54. Otherwise
  no other run counts.
- Tests 1 to 35 and 40 to 54 run with each fault. Tests 36 and 37 also
  run with faults 1, 3, 19 and 20. Tests 38 and 39 don't run. Test 38 is
  a guard of how the Voodoo cards add their bias to the vertices' depth,
  and 39 is one of Direct3D's `ZBIAS` on lines and points.
- The tests that fail have to be the ones in the table, and no others.
- The script compares which tests fail, not their messages. With fault
  20, test 37 also has to fail on the depth of the second square of the
  batch with two slopes. Its message shows that.

## Results

Every run was as predicted, by the script's checks. Only one output was
also read in full: the library tests' with fault 20. The build was:

- commit `23f4d84bda0c257bf164ccb90c3a136f16072715` with `faults.patch`
  (SHA-256
  `4e91249477fa1f028aa240c168212f30ee5c3c74b3440c8eacd0f1062dc638d8`)
- built on Windows with
  `cargo test --lib --test win32 --no-run -v -j 2`
- XXH3-128 of the library's tests: `e6637f55d7dbb7cec94c6046902e65e1`
- XXH3-128 of `tests/win32`: `97cdd1e763b66b65783595c0d6393a74`

Both hashes were taken after the build and again right before the runs.
The computer has an NVIDIA GeForce RTX 4080 (driver 32.0.16.2101) and an
AMD Radeon(TM) Graphics (driver 32.0.11024.2). The output names the
renderer, "NVIDIA GeForce RTX 4080/PCIe/SSE2", only for the library's
tests with faults 1, 3 and 19, where test 36 fails. For the runs of tests
36 and 37 with no fault and with fault 20, it isn't recorded.

| Fault | What it changes | Tests that fail |
| ---: | --- | --- |
| none | | none of 1 to 37 and 40 to 54 |
| 1 | `DEPTHBIAS` counts 16-bit steps on a 24-bit buffer | 19, 20, 36 |
| 2 | `ZBIAS` and `DEPTHBIAS` are limited together to ±32767 | 19, 51, 52 |
| 3 | the slope's part is limited before the steps are added | 20, 21, 36 |
| 4 | the depth range check includes the slope's part | 22 |
| 5 | the software renderer gives lines a slope's part | 23 |
| 6 | the host's runs of points and lines have a slope | 25 |
| 7 | the host's runs join whatever their slopes are | 25 |
| 8 | a cut triangle has no slope's part | 26 |
| 9 | m of screen vertices is \|dz/dx\| + \|dz/dy\| | 27 |
| 10 | m of screen vertices is the first triangle's | 27 |
| 11 | vertices are limited before the constant is added, and again after it | 9 to 11, 28, 44 to 48 |
| 12 | polygons that are drawn as lines or points get no offset on the vertices | 14, 15, 29, 53, 54 |
| 13 | those polygons get the slope's part on the vertices without the constant | 29, 53, 54 |
| 14 | the card's state 175 is the Direct3D device's | 7, 10, 11, 16, 17, 31 |
| 15 | a factor or units that are no number aren't made 0 | 32 |
| 16 | opposite signs are found by a product | 33 |
| 17 | the card takes triangles drawn as lines or points with a factor | 15, 35 |
| 18 | the slope's part is rounded by itself | 20 |
| 19 | the host gets no factor | 36, 37 |
| 20 | the host's offset isn't turned off after a run | 37 |
| 21 | the units are limited to 16 bits | 32, 43, 45 to 54 |
| 22 | the vertices get an offset only if there is a factor | 44, 49 to 54 |
| 23 | the card takes units that its bias can't hold | 43, 47, 51, 54 |
| 24 | such units are checked first in `tnl::checks`, but still after the reasons found before it | 43, 48, 52, 54 |
| 25 | such units are checked for lit draws only | 43, 47, 51, 54 |
| 26 | such units are checked for unlit draws only | 43 |
| 27 | such units aren't moved from the card's bias to the vertices | 41, 49 to 54 |
| 28 | a waiting draw saves its units limited to -32768 to 32767, still as an `f32` | 42 |
| 29 | an older waiting draw's units are read as an `f32` | 34 |

Fault 12 leaves out only the vertices' part. If the signs are the same
or one value is 0, and the bias can hold the units, the card still adds
them. Fault 17 covers separate triangles, strips, fans and polygons with
one triangle. Quads and larger polygons still go to the processor.

With fault 20, test 37's message is "depth at 3161: software 26227, host
26315". That is the pixel (25, 49), the first one that the second square
covers. Its corner is at (24.25, 48.25), and a pixel's centre is on whole
numbers. Its depth is 26230.38 steps, which rounds to 26230. The first
square's slope adds 4 x 0.004 x 65535 / 12 = 87.38 steps, which gives
26317.76, and that rounds to 26318. The scene's bias of -3 steps then
gives the two depths in the message. The colours and the stencil values
don't differ.

## Limits

- Each row says something about its own fault only. Another fault in the
  same code can go unseen.
- Tests 1 to 6, 8, 12, 13, 18, 24, 30 and 40 failed with none of these
  faults, and tests 38 and 39 didn't run. So nothing here shows that any
  of them catches a fault.
- A test stops at its first check that fails. So a test that fails with a
  fault shows nothing about its later parts, such as another card's.
- Test 26 can't tell the slope of the whole triangle from the slope of
  its cut piece. They are the same to within rounding.

## Faults for the split offsets

`split-faults.patch`, `split-tests.txt` and `run_split_faults.py` are
for commit `5e91753872a8d61394be74541b6a2a39a62aba21`. That code splits
some offsets between the card's bias and the vertices, for each triangle
or for what clipping leaves of it. "Case" below is one of the three that
`docs/toadforce-spec.md` has for polygons with screen vertices, in their
order there. Faults 1 to 29 are the older ones, some of them changed for
this code, and 30 to 40 are new. Tests 1 to 54 keep their numbers,
though 11, 32, 33 and 42 have other names, and 55 to 67 are new. 59 to
64 check the pipeline's split, 65 the ToadForce's commands, and 66 which
units are split. 67 checks the depths on the screen, without an offset,
of vertices that other tests use. The patch was made with `git diff`.

Run them in the same way, at that commit, with these files:

    git apply <this folder>/split-faults.patch
    cargo test --lib --test win32 --no-run
    python -I <this folder>/run_split_faults.py <output folder> 2

- The run with no fault has to pass tests 1 to 37 and 40 to 67.
  Otherwise no other run counts.
- Tests 1 to 35 and 40 to 67 run with each fault. Tests 36 and 37 also
  run with faults 1, 3, 19 and 20. Tests 38 and 39 don't run.
- The script compares which tests fail. Its predictions were written
  before the split was first built, at
  `e72c251dc191596838dd715753fdaeb5243e7741`.

Every run was as predicted, by the script's checks. The build was:

- commit `5e91753872a8d61394be74541b6a2a39a62aba21` with
  `split-faults.patch` (SHA-256
  `39154bae0edbb53d069910592b4c7c9218c72e9c38cdc45b57a4c5d928d87ede`)
- built on Windows with
  `cargo test --lib --test win32 --no-run -v -j 2`
- XXH3-128 of the library's tests: `4b5f9269740bdc2afedb3e644a43a8fe`
- XXH3-128 of `tests/win32`: `0cd212a8bbf501e7fd1b93561616d6cf`

Both hashes were taken after the build and again right before the runs.
The computer is the one above. The output names the renderer, "NVIDIA
GeForce RTX 4080/PCIe/SSE2", only for the library's tests with faults 1,
3 and 19, where test 36 fails. For the runs of tests 36 and 37 with no
fault and with fault 20, it isn't recorded.

| Fault | What it changes | Tests that fail |
| ---: | --- | --- |
| none | | none of 1 to 37 and 40 to 67 |
| 1 | `DEPTHBIAS` counts 16-bit steps on a 24-bit buffer | 19, 20, 36 |
| 2 | `ZBIAS` and `DEPTHBIAS` are limited together to ±32767 | 19, 51, 52 |
| 3 | the slope's part is limited before the steps are added | 20, 21, 36 |
| 4 | the depth range check includes the slope's part | 22 |
| 5 | the software renderer gives lines a slope's part | 23 |
| 6 | the host's runs of points and lines have a slope | 25 |
| 7 | the host's runs join whatever their slopes are | 25 |
| 8 | a cut triangle has no slope's part | 26 |
| 9 | m of screen vertices is \|dz/dx\| + \|dz/dy\| | 27 |
| 10 | m of screen vertices is the first triangle's | 27 |
| 11 | case 3: the vertices are limited before the constant is added, and again after it | 28, 44 to 48, 63 |
| 12 | cases 1 and 3: polygons that are drawn as lines or points get no offset on the vertices | 14, 15, 29, 53, 54 |
| 13 | those polygons get the slope's part on the vertices without the constant | 29, 53, 54 |
| 14 | the card's state 175 is the Direct3D device's | 7, 10, 11, 16, 17, 31 |
| 15 | a factor or units that are no number aren't made 0 | 32 |
| 16 | opposite signs are found by a product | 33 |
| 17 | the card takes triangles drawn as lines or points with a factor | 15, 35 |
| 18 | the slope's part is rounded by itself | 20 |
| 19 | the host gets no factor | 36, 37 |
| 20 | the host's offset isn't turned off after a run | 37 |
| 21 | the units are limited to -32768 to 32767, without rounding | 32, 43, 45 to 54 |
| 22 | without a factor, no offset is split or put on the vertices | 44, 49 to 58 |
| 23 | the card takes units that its bias can't hold | 7, 43, 47, 51, 54, 56 |
| 24 | such units are checked first in `tnl::checks`, but still after the reasons found before it | 43, 48, 52, 54, 56 |
| 25 | such units are checked for lit draws only | 7, 43, 47, 51, 54, 56 |
| 26 | such units are checked for unlit draws only | 43 |
| 27 | such units stay in the bias (limited, and cut to whole steps), unless the factor has the opposite sign | 41, 49 to 58, 66 |
| 28 | a waiting draw saves its units limited to -32768 to 32767, still as an `f32` | 42 |
| 29 | an older waiting draw's units are read as an `f32` | 34 |
| 30 | the units are rounded to whole steps | 7, 32, 43, 55 to 58 |
| 31 | whole units of the factor's opposite sign that a bias holds go to case 3 instead of case 2 | 11, 33, 57, 58 |
| 32 | both 30 and 31, as at `23f4d84b` | 7, 11, 32, 33, 43, 55 to 58 |
| 33 | case 2: an offset below 0 is cut towards 0, not down | 57 to 59, 62 |
| 34 | case 2: no larger bias near the far end | 57, 58, 62 |
| 35 | case 2: the vertices can get all of a step | 57, 60 |
| 36 | case 2: the units aren't split before the slope's part is added | 59 |
| 37 | a batch keeps its first bias that isn't 0, though on the ToadForce it can go back to 0 | 5, 6, 8, 65 |
| 38 | the ToadForce's bias isn't put back to 0 after a batch | 7, 8, 10, 11, 56, 58, 65 |
| 39 | case 2: a triangle's bias that doesn't fit is used, limited to an `i16` | 63 |
| 40 | units whose floor a bias can't hold aren't kept out of case 2 | 41, 66 |

What the first set says about faults 12 and 17 is true here too, and
with fault 20, test 37's message has the same two depths.

With fault 36, test 59's message has `(-1, 0.984375)`. The bias is -1,
and the vertices get 127/128 of a step. At a depth of 0.25, the nearest
`f32` has 0.99217236 of a step. The test works this out from that `f32`
and rounds it to 1/64, which gives 0.984375. The plan for the faults had
the bias and the 127/128, but not the value in the message, which was
worked out after the message was seen.

The messages of the 144 failures were read, but shortened, and often
only a test's first groups. The first, third and fourth limits above are
true for this set too. Its tests 1 to 4, 9, 12, 13, 18, 24, 30, 40, 61,
64 and 67 failed with none of these faults, and 38 and 39 didn't run. So
nothing here shows that any of them catches a fault. Two other faults
aren't in this set: a bias that's sent only when the offset's part
changes, and one that a Voodoo batch leaves for a later batch.

## The build with counters

`probe.patch` counts how often a program reaches the code that the
offset changed, and how often it has an offset there. It's for commit
`5e91753872a8d61394be74541b6a2a39a62aba21`, and was made with
`git diff` at `e72c251dc191596838dd715753fdaeb5243e7741`. It adds 19
counters, described in the `src/probe.rs` that it adds. The debug
server's `/api/win32/ddraw` gives them as `probe`. Apply it only in a
separate worktree, and never commit the code it changes.

The build was made with
`cargo build --release --locked --bin rust-dos -v -j 2`, and the XXH3-128
of its program is `998ebfc1059b2c0d1060a74080c07a8d`. It's only for
counting. It isn't compared as the branch's build or timed.

- The counters start at 0 with the program and aren't in save states.
  Use the difference between two stops of one run. A counter that is
  still 0 at a stop has been 0 since the start.
- Seven counters say that something has an offset: `polygons_offset`,
  `tf_binds_offset`, `soft_triangles_slope`, `soft_pixels_offset`,
  `hosted_draws_slope`, `host_runs_slope` and `gl_puts_offset`.
  `gl_puts_offset` counts units on every card. `gl_modes_on` only says
  that the mode's switch is on for polygons.
- `polygons` doesn't tell Direct3D's polygons from OPENGL32's. Some of
  the new work isn't counted, such as each batch's comparison of its
  fields, the one at its end, and the `glDisable`s outside runs.

These runs are deterministic and have no Voodoo worker threads. Each
one's stops have the same pictures, times, instruction counts and named
answers as a run without the counters. For the scenes with no offset,
that's main's run (`0a645d16`). For Alice, it's this branch's, because
main's is different.

| Scene | From and to | What went up |
| --- | --- | --- |
| Giants, Voodoo3, software (a private plan) | 276 to 306 s | `polygons` 5,273,767 |
| Giants `beach-inland`, ToadForce, OpenGL | 255 to 276 s | `tf_binds` 126,321 (`tf_binds_zbias` 8,937), `host_runs` 120,380, `hosted_draws` 7,633, `soft_cut` 1,384 |
| GLQuake `timedemo`, ToadForce, OpenGL | 6 to 20 s | `gl_puts` and `tf_binds` 30,632, `host_runs` 27,081, `hosted_draws` 25,272, `polygons` 482,321, `soft_cut` 33,773, `gl_checks` 364,353, `gl_modes` 727,921 |
| the same with the software renderer (private) | 6 to 20 s | `gl_puts` and `tf_binds` 30,632, `soft_triangles` 924,532, `soft_pixels` 728,374,031, `polygons` 482,321, `soft_cut` 34,618, `gl_checks` 364,353, `gl_modes` 727,921 |

In these four, the seven counters and `gl_modes_on` are 0 up to the last
stop (306, 284, 60 and 60 s), and those not listed don't go up.

American McGee's Alice (`garden1` on the ToadForce) draws with an offset
by 165 s, both with OpenGL and in a private setup with the software
renderer. So its two runs don't show drawing without one. Each has
160,816 `gl_puts`, and 1,221 of them have an offset. They are two
scenes, so don't add their counts together.
