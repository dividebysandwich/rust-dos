# Wages of War (CD)

## Release and setup

The scene runs the setup on the game's disc, and nothing has to be
installed. The disc's release is unknown. Its image's XXH3-128 is in
`files.json`.

- `--arg empty=DIR` is an empty folder, which is C: in the machine.
  `files.json` only checks that it has no `WINDOWS`, so look at the
  folder before a run.
- `--arg disc=FILE` is the game's disc image (`.iso`), which is D:.

For the intro scene, `--arg game=DIR` is a folder with the game
installed from that disc, in `PROGRAM FILES\WAGES OF WAR`. `files.json`
checks only `WOW.EXE`'s hash, so look at the rest of the folder before
a run.

## Scene: setup

    python fixtures/run.py fixtures/wages-of-war/setup.plan.json \
        --setup voodoo3 --exe RUST-DOS --work WORK --name NAME \
        --arg empty=DIR --arg disc=FILE

- **What it runs:** `SETUP\SETUP.EXE` on the disc, with no input.
  The stops are at 8, 14 and 20 s.
- **Setup:** `voodoo3.conf`, the built-in Windows 98 SE with
  `win32_depth=8`, a Voodoo3 drawn in software (checked at every
  stop), `pentium_ii`, and the empty folder as C: with an overlay.
  100000 cycles, from 1999-06-01 12:00:00.
- **What it reaches:** the built-in Windows starts InstallShield's
  32-bit engine in place of its 16-bit launcher. The emulator's log has
  "is InstallShield's setup launcher: its engine runs" for the setup,
  and the pictures show the setup's Welcome page. `compare.py` doesn't
  compare logs, so look for the line in both runs.
- **Limits:** nothing is pressed, so the setup stays on that page and
  installs nothing. The three pictures are the same. The named answers
  (`video.voodoo.triangles` and `activity.flips`) are 0 at 20 s and the
  same at every stop, so they show nothing about the launcher. The
  launcher is started from the DOS prompt, so the scene doesn't cover
  one that a Win32 program, a RunOnce command or a Windows 3.1 program
  starts.

### Results

Build: main at bed989ed, going by the commit that is built into the
program. The log saved with the build shows all 22 of the workspace's
packages compiled from one checkout, and none reused. Two runs gave the
same results, with the runner at 51554a18, which sets
`RUST_DOS_VOODOO_THREADS` to `0`. Both runs' logs have the line.

| Stop (ms) | Emulated time (ns) | Instructions | Picture | Named answers |
|---|---|---|---|---|
| 8000 | 8000000000 | 798158292 | `011293578e4925a1d1c4db9747835840` | `3e3e0df62fc26b4fc8cd965b541c5469` |
| 14000 | 14000000000 | 1398150117 | `011293578e4925a1d1c4db9747835840` | `3e3e0df62fc26b4fc8cd965b541c5469` |
| 20000 | 20000000000 | 1998141867 | `011293578e4925a1d1c4db9747835840` | `3e3e0df62fc26b4fc8cd965b541c5469` |

## Scene: intro

    python fixtures/run.py fixtures/wages-of-war/intro.plan.json \
        --setup installed --exe RUST-DOS --work WORK --name NAME \
        --arg game=DIR --arg disc=FILE

- **What it runs:** `WOW.EXE` from the installed game, with no input.
  The intro's movies play, and the main menu is up by 80 s. The stops
  are every 10 s from 10 to 90 s.
- **Setup:** `installed.conf`, the machine of `voodoo3.conf` with 128
  MB, the installed game as C: with an overlay and the disc as D:.
  100000 cycles, from 1999-06-01 12:00:00. The Voodoo3 is drawn in
  software, checked at every stop.
- **What it reaches:** while a movie plays the game waits in a loop of
  LoadCursorA, SetCursor, timeBeginPeriod, timeGetTime, timeEndPeriod
  and PeekMessageA (#2615). The named answers are the instructions run,
  `idle_skip.skipped`, `dynrec.executed` and `activity.presents`: a
  build whose idle skip follows that loop skips most of the intro's
  instructions and draws the same.
- **Limits:** nothing is pressed, so the scene ends at the main menu.
  It plays no movie in the office.

### Results

PENDING
