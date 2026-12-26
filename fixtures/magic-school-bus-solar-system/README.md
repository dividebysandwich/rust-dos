# The Magic School Bus Explores the Solar System

## Release and setup

The CD release for Windows 3.1 (Microsoft Home, 1994). `MSBSOLAR.EXE` and
`MSPAM.DLL` have the file version 1.0.0.0. `files.json` has the XXH3-128
of the CUE sheet, of the one file it names, and of installed files of
the game and of its `WINDOWS\SYSTEM`. It also says that there is no
`MSVIDEO.DLL` and no `AVIFILE.DLL` in `WINDOWS\SYSTEM`. `MSBSOLAR.DLL`
isn't listed, because a few bytes of it differ from one install to
another, so the runner doesn't check it.

- `--arg game=DIR` is C:, with `MSKIDS\MSBSOLAR` and `WINDOWS` in it: a
  new install by the CD's own SETUP on the built-in Windows (98 SE),
  with a build of main at bed989ed.
- `--arg disc=FILE` is the CD's CUE sheet, which is D:.

## Scene: moon-notebook

    python fixtures/run.py \
        fixtures/magic-school-bus-solar-system/moon-notebook.plan.json \
        --setup win98se --exe RUST-DOS --work WORK --name NAME \
        --arg game=DIR --arg disc=FILE

- **What it runs:** `[autoexec]` starts the game. The plan clicks the bus
  in the classroom, skips the rest of the cockpit's introduction, flies
  to the Moon, goes outside and opens the notebook there.
- **Setups:** `win98se` is the built-in Windows 98 SE on the default
  card, `svga` (checked at every stop), with 8 bits a pixel, a Pentium II
  and its default memory (64 MB), without a window. C: has an overlay.
  `win98se-noskip` is the same with `idle_skip=false`. `compare.py`
  refuses to compare runs of the two, because their configurations
  differ: compare their `--table` outputs. Both have 20000 cycles, from
  1995-04-11 12:34:56.
- **What it reaches:** the narration of the notebook, at the stops at
  355, 360 and 365 s. From 355 to 365 s, the game calls `PeekMessage` and
  `GetCurrentTask` in a loop (#2436). In the run this plan was recorded
  from, on main at bed989ed, the profiler counted 2,523,496 calls of
  PeekMessage and 2,523,007 of GetCurrentTask. No proof came through in
  that time, and all 16 that failed did so at a service.
- **Limits:** in the recording, the machine was idle at 375 s, so the
  plan stops before that. It takes its pictures and counts only at its
  stops.

### Results

Build: main at bed989ed, `--setup win98se`. Two runs from power-on gave
this table:

| Stop (ms) | Emulated time (ns) | Instructions | Picture | Named answers |
|---|---|---|---|---|
| 120000 | 120000000000 | 264432885 | `b7fe3517ed67cfb342d78fbfc07468ef` | `67b0e026e501b86e2663f91f2042ca2a` |
| 160000 | 160000000000 | 1057225445 | `845bcadd3ff296bc2badbb09db74cbab` | `5e1707b39ca781e490cb904f25ebc94e` |
| 190000 | 190000000050 | 1157622192 | `1fd2064df07a8c1db7520c892fdaedf8` | `50ba9bcf06a74cd9b2e129c19624d493` |
| 240000 | 240000000050 | 1160118666 | `f50009df94a8e653d681e1c20e2e7855` | `6de25af39e02556e9462e2fef6978ed6` |
| 260000 | 260000000000 | 1340633214 | `e6e23d9a452046e3d62063e6d22b5bc6` | `2c435561b4c351dc33bf98a036894c0d` |
| 268000 | 268000000000 | 1496436410 | `d2af2f8b31a4ededc85489a42b807cc1` | `60fab3a37695ff47183361f04274c1d4` |
| 273000 | 273000000000 | 1595792066 | `e086aa2374f0c4fe6213513180b8c870` | `30d33f557ebd4f90ec139b6d54fbac6e` |
| 325000 | 325000000000 | 2264863112 | `cb552fb55436fa8d3535ad42cc955429` | `fd37792f66f0024a1cf57657e3f2d7ef` |
| 345000 | 345000000000 | 2654745821 | `595b30ef5347ad911f2e74caf8dbf373` | `5876ac6f14f436201fa3ad9320e25650` |
| 355000 | 355000000000 | 2851106829 | `7d805fa237c2488b1e2f40c0316ceb3e` | `d892ca2f9ba4d30fc9a68c2794c1f04f` |
| 360000 | 360000000000 | 2950980226 | `8985e41ac979986dd0dc6b72eccaa2e6` | `ce9af23cd3a8d0dcc468201510d8fc1a` |
| 365000 | 365000000000 | 3050850925 | `7d805fa237c2488b1e2f40c0316ceb3e` | `e282ecba089ed0818ed992d375cec308` |

One run with `--setup win98se-noskip` had the same emulated times,
instruction counts and pictures at all 12 stops, and its `idle_skip`
counts were 0. Its named answers differ, since they hold those counts.
