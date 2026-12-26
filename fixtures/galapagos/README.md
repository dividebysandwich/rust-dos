# Galapagos

## Release and setup

The scene starts an installed copy of the game (Anark, 1997), with its
CD. The game's version is unknown. It takes two arguments:

- `--arg installed=DIR` is the folder the game's setup installed to C:,
  with `Galapagos\Galapagos.exe` and `Galapagos\Smackw32.dll` in it, and
  the `REGISTRY.REG` and `WINDOWS` folder of the built-in Windows 98 SE
  that ran the setup. It is C: in the machine, with an overlay.
- `--arg disc=FILE` is a `.cue` sheet of the CD, with its `.bin`. It is
  D:, a CD drive.

`files.json` has the XXH3-128 of the program, its Smacker DLL, the cue
sheet and the image. The setup was the CD's `SETUP.EXE`, the Standard
type to `C:\Galapagos`, with its DirectX 5 step.

## Scene: menu-open

    python fixtures/run.py fixtures/galapagos/menu-open.plan.json \
        --setup svga --exe RUST-DOS --work WORK --name NAME \
        --arg installed=DIR --arg disc=FILE

- **What it runs:** `GALAPA~1.EXE` from power-on. Its launcher, a
  dialog with a "Display Device" drop-down list inside an etched frame,
  is there at 10 s. The plan clicks Play Game, waits for the 320x200
  mode of the first level ("level"), and presses Escape 8 s later. The
  game then shows its paused window at 640x480 with a menu bar
  ("paused"). Ctrl+O, 3 s after that, opens the Open dialog, and the
  last shot is 8 s after "paused".
- **Setup:** `svga.conf`, the built-in Windows 98 SE on `svga_s3`
  (checked at every stop) and a Pentium II. 150000 cycles, from
  1997-11-01 12:00:00. The named answers are the picture's width,
  height and depth; each stop also saves the sound's peak.
- **What it reaches:**
  - The launcher's shot: the Static class's WM_ERASEBKGND of an etched
    frame (SS_ETCHEDFRAME), which comes after the list in the dialog
    (#2683). Before the fix the frame's erase covered the list.
  - The paused window's shots: SetWindowPos with SWP_FRAMECHANGED and
    the window and its client area left in place, which DrawMenuBar
    makes. The game calls it in every WM_PAINT (#2682). Before the fix
    each call asked for another WM_PAINT: the window's client area was
    erased to black over and over, and the Open dialog, which waits for
    an empty queue to show, never showed.
- **Limits:** the plan opens no menu and loads no game. The level is
  drawn in software at 320x200 (the "No Hardware Acceleration" device).

### Results

Builds: main at a228473d; the fix of #2683 at dfd9dc57; the fix of
#2682 at 42c72427. The runner was at c49f8b10. `cargo -v`'s output for
each build shows that cargo compiled rust-dos from a checkout of that
commit, with no `Fresh` line, and that it compiled `src/lib.rs` and
`src/main.rs`.

Both waits are met at the same times in all three runs: "level" at
28080000003 ns (2128903661 instructions) and "paused" at 36300000003
ns (3302698139 instructions). The level's stop is the same in all
three:

| Stop | Emulated time (ns) | Instructions | Picture | Named answers | Audio peak |
|---|---|---|---|---|---|
| level+8000 | 36080000003 | 3269707153 | `186a8b7aa80ad0c59426d6f4b795f857` | `6dcb3e3227ffbe36b920ccad5e8d00d1` | 32768 |

The launcher at 10000 ms (10000000010 ns, 5827228 instructions, named
answers `9909a1d836f628bfbc60f969036baee5`, peak 0):

| Build | Picture |
|---|---|
| main a228473d, 42c72427 | `f8c939f21983a58533cbd93700a90ad3` (the frame is empty) |
| dfd9dc57 | `65753a46c0f19664f58786adaa37519e` (the list shows) |

The paused window, named answers `f0d225d2fd5afb7bf622a1a00888ce41` at
both stops:

| Build | Stop | Emulated time (ns) | Instructions | Picture | Audio peak |
|---|---|---|---|---|---|
| a228473d, dfd9dc57 | paused+3000 | 39300000003 | 3681972170 | `dc9e880e71e3a2e29d7b2b7cb1000baf` | 12185 |
| a228473d, dfd9dc57 | paused+8000 | 44300000003 | 4313200149 | `e88d5172a123dfb0e3c49b0fa061d798` | 0 |
| 42c72427 | paused+3000 | 39300000010 | 3310946970 | `b9a82e5e59056fb49e79b713bff4d95a` | 12185 |
| 42c72427 | paused+8000 | 44300000010 | 3311008250 | `b8dbdd46a404e2fbf41ebef2827cf338` | 0 |

On main the client area is black at both stops and no dialog shows,
and the program runs 631 million instructions between them, painting.
With the fix of #2682 the window shows the level's last picture,
dimmed, the Open dialog shows at paused+8000, and the program runs
61280 instructions between the stops, waiting for input.

### Windows 98 window creation (#4256)

Main at `1ad5abebced46015c9d3a348d9f15167fd4bdf69` and the fix at
`79e62c7c8ee88a30edb0267b754d5a531a71a289` gave the same results.
The level wait ended at 28080000003 ns (2074496529 instructions) and
the pause wait at 36300000003 ns (3217800511 instructions). In the
CreateWindowExA log, the launcher and game pass the executable module.
The game window takes the menu from LoadMenuA. The Open dialog and
its controls use COMDLG32.

| Stop | Emulated time (ns) | Instructions | Picture | Named answers | Audio peak |
|---|---|---|---|---|---|
| 10000 | 10000000010 | 5829271 | `65753a46c0f19664f58786adaa37519e` | `9909a1d836f628bfbc60f969036baee5` | 0 |
| level+8000 | 36080000003 | 3185102311 | `76f75864a768e853511067bc0b5c0607` | `6dcb3e3227ffbe36b920ccad5e8d00d1` | 32768 |
| paused+3000 | 39300000010 | 3226604040 | `befadf323ec9191da158582b8b4dda07` | `f0d225d2fd5afb7bf622a1a00888ce41` | 7018 |
| paused+8000 | 44300000010 | 3226666215 | `c1037b393f661cf39282987c9a8b80fa` | `f0d225d2fd5afb7bf622a1a00888ce41` | 0 |
