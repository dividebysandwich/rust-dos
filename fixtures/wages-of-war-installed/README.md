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
  `windows_color_depth=8`, a Voodoo3 drawn in software (checked at every
  stop), `pentium_ii` and 128 MB, the game's folder as C: with an
  overlay and the disc as D:. 100000 cycles, from 1999-06-01 12:00:00.
  `voodoo3-desktop.conf` is the same without `windows_color_depth`, so the
  desktop starts at 32 bits a pixel and the game sets 640x480 at 8 bits
  with `ChangeDisplaySettingsA` (#3342).
- **What it reaches:** while a movie plays the game waits in a loop of
  LoadCursorA, SetCursor, timeBeginPeriod, timeGetTime, timeEndPeriod
  and PeekMessageA (#2615). The named answers are the instructions run,
  `idle_skip.skipped`, `dynrec.executed` and `activity.presents`: a
  build whose idle skip follows that loop skips most of the intro's
  instructions and draws the same.
- **Limits:** nothing is pressed, so the scene ends at the main menu.
  It plays no movie in the office.

### Results

Builds: main at f4c8e5f1, and #2618 at 4483c568, whose code (`src`,
`crates`, `Cargo.toml`, `Cargo.lock`, `build.rs`) is the same as at
the head that adds this scene. Each build's `cargo -v` output shows the
`rust-dos` package compiled from its own checkout. Both runs were made
from a fresh checkout of that head. The pictures, instructions and
audio peaks are the same on both builds; the named answers differ
where the idle skip skips.

| Stop (ms) | Emulated time (ns) | Instructions | Picture | Audio peak |
|---|---|---|---|---|
| 10000 | 10000000000 | 939775893 | `edcea4241f3f1a5c195621271179b73b` | 21845 |
| 20000 | 20000000000 | 1855522323 | `76cf8754ccfbbfd45d019ac5fc1dc03d` | 15230 |
| 30000 | 30000000000 | 2771822963 | `5d99ba60f5fa37b5af424f9f18b2769e` | 20601 |
| 40000 | 40000000000 | 3705304113 | `055a041b8fa66c7eb19112a16fb07045` | 21843 |
| 50000 | 50000000000 | 4622713173 | `14a815450e357a5d79d7a0e200149a87` | 19842 |
| 60000 | 60000000000 | 5539568023 | `2ab348d603a585f60894f7f86c10ef81` | 17792 |
| 70000 | 70000000000 | 6456422873 | `1397a27e968d150b0e55f52ec1a6e699` | 16979 |
| 80000 | 80000000000 | 7390696840 | `185bb92a91de0b52974f5350614ea23f` | 22000 |
| 90000 | 90000000000 | 8390683190 | `185bb92a91de0b52974f5350614ea23f` | 20153 |

| Stop (ms) | Build | Run | `idle_skip.skipped` | `dynrec.executed` | Presents | Answers |
|---|---|---|---|---|---|---|
| 10000 | main | 939929185 | 0 | 917472614 | 109 | `d9093bdc46dab10c780c9ddce057958e` |
| 10000 | #2618 | 37091724 | 902837461 | 31019075 | 109 | `45c90fa884fc70417b0b129c99fafc7a` |
| 50000 | main | 4622866465 | 0 | 4499270153 | 684 | `d02fc8d3e5c958b040d4c690606401ae` |
| 50000 | #2618 | 118309788 | 4504556677 | 90194230 | 684 | `3e9fa711f8f154686c75c92eaf4159cf` |
| 90000 | main | 8391152085 | 0 | 8181665667 | 1103 | `3383cfdf55b73aa006814969b56d66da` |
| 90000 | #2618 | 176190328 | 8214961757 | 120450061 | 1103 | `0a42a667dd14888e808d51cf45366757` |

"Run" is the answer `instructions`, the instructions the build ran
itself; with the skipped ones it is the same total on both.

### Setup `voodoo3-desktop` (#3342)

Builds: main at a99974230, and #3342 at 35b88cde8, release builds.
On main the game's `ChangeDisplaySettingsA` call for 8 bits succeeds
but leaves the desktop at 32, and every stop from 10 s shows the
game's message box "This application must be run in 256 color mode."
On #3342 the log says "ChangeDisplaySettings: the desktop is now 8
bits a pixel", and the intro plays to the main menu, as with
`windows_color_depth=8`.

The `voodoo3` setup on the same two builds: the pictures, the
instructions and the audio peaks are the same at all nine stops. Only
how many of the instructions the idle skip skipped and how many the
build ran differs, by under 0.1 %.
