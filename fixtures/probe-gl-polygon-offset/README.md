# Faults for the tests of OpenGL's polygon offset

These files check what the tests of `glPolygonOffset` can catch. They put
29 faults into the code, one at a time, and run the tests with each. No
game or other program is needed, and there's no emulator scene.

- `faults.patch` (made with `git diff`) applies to commit
  `23f4d84bda0c257bf164ccb90c3a136f16072715`. A build with it has every
  fault in it. `RD_OFFSET_FAULT=n` turns on fault `n`, and with the
  variable unset none is on. This build is for this check only, and
  shows nothing about speed.
- `tests.txt` numbers the tests by line. Each line has the result
  expected without a fault, the test target and the test's name.
- `run_faults.py` has the predictions, which were written before the
  build with the faults was made. It runs the tests and compares them.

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
