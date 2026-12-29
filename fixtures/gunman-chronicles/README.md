# Gunman Chronicles (2000)

## Release and setup

The English CD, installed with its setup. The game's exact version is
unknown. The XXH3-128 of the program, of the engine's libraries that
draw, of the language file and of the disc image are in `files.json`.
Nothing else in the install is, so another install can give other
results.

- `--arg game=DIR` is the folder that the install is in: C: in the
  machine, with `Sierra\Gunman` in it, and the install's registry,
  `C:\REGISTRY.REG`, which the built-in Windows reads. Neither is in
  this repository, and `files.json` has no hash for the registry.
- The registry has the video settings of a new install, in the user's
  `Software\Valve\Gunman\Settings`: the software renderer
  (`EngineType` 0) at 400x300 (`EngineModeW` 190h and `EngineModeH`
  12Ch) with 16 bits (`EngineModeBPP` 10h). The game writes
  there what a player sets under Configuration, Video modes, so an
  install that was played with other settings needs these back.
- `--arg disc=FILE` is the disc image's `GUNMAN.mds`, with `GUNMAN.mdf`
  beside it, which is D:.

## Scene: new-game

    python fixtures/run.py \
        fixtures/gunman-chronicles/new-game.plan.json \
        --setup voodoo3 --exe RUST-DOS --work WORK --name NAME \
        --arg game=DIR --arg disc=FILE

- **What it runs:** `GUNMAN.EXE`. Esc at 4, 8 and 12 s skips the films,
  a click at 22 s opens New game, and one at 26 s picks Easy. The first
  level's opening plays from about 33 s, with no more input.
- **Setup:** `voodoo3.conf`, the built-in Windows 98 SE at 800x600, a
  Voodoo3, `pentium_ii`, 128 MB, the install as C: with an overlay, and
  the disc as D:. 150000 cycles, from 2000-11-22 12:00:00. The game
  draws in software. The screen's size is saved at every stop.
- **What it reaches:** `SetDisplayMode(400, 300, 16)` (#4208), which the
  game calls as the level loads, after 640x480 for its menu. Where the
  mode is refused, the game stays at 640x480 and draws its 400x300
  picture in the corner.
- **Limits:** the input is at fixed times. The level has a view through
  a moving ship's window, so pictures of builds whose instruction counts
  differ don't have the same view.

### Results

Two runs of one program, built from 80caaeda8's code with a switch for
main's list of modes. Its XXH3-128 is
`6a9f2b9d3a72a1f2ac9b49cae7a75a83`.

| Stop (ms) | Main's list: screen | Main's list: picture | New list: screen | New list: picture |
|---|---|---|---|---|
| 14000 | 640x480 | `47616935ad4880a4357a5c80b1eb3ea8` | 640x480 | `47616935ad4880a4357a5c80b1eb3ea8` |
| 18000 | 640x480 | `c001722be40d29d7bdce0596b0df1279` | 640x480 | `c001722be40d29d7bdce0596b0df1279` |
| 21000 | 640x480 | `45c339fd1614a3c2bb2b7d760d1d2727` | 640x480 | `45c339fd1614a3c2bb2b7d760d1d2727` |
| 25000 | 640x480 | `59ec04f2402434a3f7d34bf035902664` | 640x480 | `59ec04f2402434a3f7d34bf035902664` |
| 29000 | 640x480 | `aee13e1d3a35560b0e17c31e32c1f710` | 400x300 | `3965adb220caf3a14798dea483a965d8` |
| 33000 | 640x480 | `b2d641518c2dbe29536421c255063d70` | 400x300 | `c432c4477c5422432ff757f7ab748438` |
| 38000 | 640x480 | `6f5b083f087d44ed1bdea77e1b8aa26c` | 400x300 | `a874a7daa6277afee6760e0bfb089f8c` |
| 45000 | 640x480 | `18f9f3ee1476d37bed4f642768faae14` | 400x300 | `fa0219aed5017bf4ae8f6fbd44e49ca2` |
| 55000 | 640x480 | `0e7238b1be006bd8e6dcf9d5d059d810` | 400x300 | `1643c708a42204df8eff19a775204237` |
| 65000 | 640x480 | `8c862dcf58fc88fbab3e559275367b3c` | 400x300 | `10368994190e9cdf3af5eb13cf0b1ee9` |

With the new list, the game fills the screen from 29 s on. With main's,
its picture is in the top left corner, and the desktop's colour and
what the menu left are around it.
