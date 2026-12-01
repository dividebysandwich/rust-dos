# Wages of War (CD), installed

## Release and setup

The scene runs the game installed from its disc. The disc's release is
unknown. Its image's XXH3-128 is in `files.json`, the same disc as in
[`../wages-of-war`](../wages-of-war/README.md).

- `--arg game=DIR` is a folder with the game installed from that disc,
  in `PROGRAM FILES\WAGES OF WAR`, which is C:. `files.json` checks
  only `WOW.EXE`'s hash, so look at the rest of the folder before a
  run.
- `--arg disc=FILE` is the game's disc image (`.iso`), which is D:.

## Scene: intro

    python fixtures/run.py fixtures/wages-of-war-installed/intro.plan.json \
        --setup voodoo3 --exe RUST-DOS --work WORK --name NAME \
        --arg game=DIR --arg disc=FILE

- **What it runs:** `WOW.EXE`, with no input. The intro's movies play,
  and the main menu is up by 80 s. The stops are every 10 s from 10 to
  90 s.
- **Setup:** `voodoo3.conf`, the built-in Windows 98 SE with
  `win32_depth=8`, a Voodoo3 drawn in software (checked at every
  stop), `pentium_ii` and 128 MB, the game's folder as C: with an
  overlay and the disc as D:. 100000 cycles, from 1999-06-01 12:00:00.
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
