# Faults for the tests of OpenGL's polygon offset

These files check what the tests of `glPolygonOffset` can catch. They put
20 faults into the code, one at a time, and run the tests with each. No
game or other program is needed, and there's no emulator scene.

- `faults.patch` (made with `git diff`) applies to commit
  `6bda8afd8661a5f925754596bbe65d0354608a4a`. A build with it has every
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

- The run with no fault has to pass tests 1 to 37. Otherwise no other run
  counts.
- Tests 1 to 35 run with each fault. Tests 36 and 37 also run with faults
  1, 3, 19 and 20. Test 38 doesn't run: it's a guard of how the Voodoo
  cards add their bias to the vertices' depth.
- The tests that fail have to be the ones in the table, and no others.
  Test 37 has no prediction with fault 20: its result is only recorded.

## Results

Commit `6bda8afd8661a5f925754596bbe65d0354608a4a` with `faults.patch`, on
Windows 11 with an NVIDIA GeForce RTX 4080. Every run failed exactly the
tests in the table. Test 37 passed with fault 20, so none of the tests
run with that fault catches it.

| Fault | What it changes | Tests that fail |
| ---: | --- | --- |
| none | | none of 1 to 37 |
| 1 | `DEPTHBIAS` counts 16-bit steps on a 24-bit buffer | 19, 20, 36 |
| 2 | `ZBIAS` and `DEPTHBIAS` are limited together to ±32767 | 19 |
| 3 | the slope's part is limited before the steps are added | 20, 21, 36 |
| 4 | the depth range check includes the slope's part | 22 |
| 5 | the software renderer gives lines a slope's part | 23 |
| 6 | the host's runs of points and lines have a slope | 25 |
| 7 | the host's runs join whatever their slopes are | 25 |
| 8 | a cut triangle has no slope's part | 26 |
| 9 | m of screen vertices is \|dz/dx\| + \|dz/dy\| | 27 |
| 10 | m of screen vertices is the first triangle's | 27 |
| 11 | vertices are limited before the constant is added | 9, 10, 11, 28 |
| 12 | polygons of screen vertices that are drawn as lines or points get no offset | 14, 15, 29 |
| 13 | those polygons get the slope's part without the constant | 29 |
| 14 | the card's state 175 is the Direct3D device's | 7, 10, 11, 16, 17, 31 |
| 15 | a factor that is no number isn't made 0 | 32 |
| 16 | opposite signs are found by a product | 33 |
| 17 | the card takes polygons drawn as lines or points with a factor | 15, 35 |
| 18 | the slope's part is rounded by itself | 20 |
| 19 | the host gets no factor | 36, 37 |
| 20 | the host's offset isn't turned off after a run | none of 1 to 37 |

## Limits

- Each row says something about its own fault only. Another fault in the
  same code can go unseen.
- Tests 24, 30 and 34 failed with none of these faults, and test 38
  didn't run, so nothing here shows that any of the four catches a
  fault. Test 24 checks that values that aren't finite are refused, 30
  is a guard of Direct3D's `ZBIAS`, and 34 reads an older save state.
- Test 26 can't tell the slope of the whole triangle from the slope of
  its cut piece. They are the same to within rounding.
- The test of `ZBIAS` on lines and points was added after that commit,
  and no fault was run against it.
- The XXH3-128 of the test programs wasn't recorded.
