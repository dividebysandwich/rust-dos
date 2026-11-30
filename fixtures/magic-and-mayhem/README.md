# Magic and Mayhem (CD)

## Release and setup

The scene runs the menu on the game's disc, and nothing has to be
installed. The disc's release is unknown. Its data track's XXH3-128 is
in `files.json`.

- `--arg empty=DIR` is an empty folder, which is C: in the machine.
  `files.json` only checks that it has no `WINDOWS`, so look at the
  folder before a run.
- `--arg disc=FILE` is the disc's data track (track 1) as an `.iso`,
  which is D:. `files.json` has that `.iso`'s hash, so the run refuses
  the disc's CUE sheet. The image that the `.iso` was made from is
  `MODE1/2352`: each 2352-byte sector of the track has its 2048 bytes of
  data from byte 16 on, and the `.iso` is those bytes, one sector after
  the other. The disc's audio tracks aren't in it.

## Scene: menu

    python fixtures/run.py fixtures/magic-and-mayhem/menu.plan.json \
        --setup voodoo3 --exe RUST-DOS --work WORK --name NAME \
        --arg empty=DIR --arg disc=FILE

- **What it runs:** `BROWSER2.EXE` in the disc's root folder, with no
  input. The stops are at 8, 14 and 20 s.
- **Setup:** `voodoo3.conf`, the built-in Windows 98 SE, a Voodoo3
  drawn in software (checked at every stop), `pentium_ii`, and the
  empty folder as C: with an overlay. 100000 cycles, from 1999-06-01
  12:00:00.
- **What it reaches:** `FreeLibrary`, for built-in DLLs and DLL files.
  The emulator's log has six calls. Three are for the built-in COMCTL32
  (`BFC40000`), and three are for DLL files (`01FE0000`, `10000000` and
  `01FB0000`). InstallShield's engine, which the emulator starts in
  place of `BROWSER2.EXE`, makes those last three before it ends. A line
  `FreeLibrary x2 more` stands for two more calls at the address that
  frees COMCTL32. The menu also sets two hooks on its own thread
  (`WH_MSGFILTER` and `WH_CBT`), both with module 0. The log has five
  `CallNextHookEx` calls for the `WH_CBT` hook, and a line
  `CallNextHookEx x4 more`. `compare.py` doesn't compare logs, so count
  those calls in both runs.
- **Limits:** nothing is pressed, so nothing is installed and the menu
  stays on the screen. The three pictures are the same. The named
  answers (`video.voodoo.triangles` and `activity.flips`) are 0 at
  every stop. The menu sets no hook on another process's thread, and no
  hook's DLL is freed. Nothing in the log shows the `WH_MSGFILTER`
  procedure running.

### Results

Build: main at bed989ed. The log saved with the build shows all 22 of the
workspace's packages compiled from one checkout, and none reused. Two
runs gave the same results, with the runner at 51554a18, which sets
`RUST_DOS_VOODOO_THREADS` to `0`. Both runs' logs have the same numbers
of those calls.

| Stop (ms) | Emulated time (ns) | Instructions | Picture | Named answers |
|---|---|---|---|---|
| 8000 | 8000000010 | 90835583 | `b38f7a28f07ffe441bf40629a65aab8b` | `3e3e0df62fc26b4fc8cd965b541c5469` |
| 14000 | 14000000010 | 90849436 | `b38f7a28f07ffe441bf40629a65aab8b` | `3e3e0df62fc26b4fc8cd965b541c5469` |
| 20000 | 20000000010 | 90863306 | `b38f7a28f07ffe441bf40629a65aab8b` | `3e3e0df62fc26b4fc8cd965b541c5469` |

## Scene: installed/battle

The scene is in `installed/`, which has its own `files.json` and
configuration, because it runs the installed game and the disc's CUE
sheet, and the menu scene takes the disc's `.iso` and an empty folder.

The version of `CHAOS.EXE` is unknown: it wasn't confirmed. Its
XXH3-128, and those of the disc image's sheet and tracks, are in
`installed/files.json`.

- `--arg game=DIR` is the folder that the install is in: C: in the
  machine, with `PROGRAM FILES\MAGIC & MAYHEM` in it.
- `--arg disc=FILE` is the game's disc image, a CUE sheet with its
  tracks beside it, which is D:.

```
python fixtures/run.py fixtures/magic-and-mayhem/installed/battle.plan.json \
    --setup s3 --exe RUST-DOS --work WORK --name NAME \
    --arg game=DIR --arg disc=FILE
```

- **What it runs:** `CHAOS.EXE` from power-on. Escape at 6 s, clicks at
  10, 13, 17 and 31.8 s through the menus into a battle, and a mouse
  move at 44 s. From 47.7 s the pointer stays 10 s at each of the
  screen's right edge, bottom right corner, bottom left corner, top
  left corner, top right corner and bottom right corner again, which
  scrolls the map that way. The stops with pictures are every 2.5 s
  from 47.7 to 107.7 s.
- **Setup:** `s3.conf`, the built-in Windows 98 SE, `svga_s3` (checked
  at every stop by `video.adapter`), `pentium_ii`, 64 MB, and the
  install as C: with an overlay. 150000 cycles, from 1998-11-01
  12:00:00.
- **What it reaches:** the game's 640x480 16-bit plain system-memory
  surface, which it reads 4 bytes at a time up to the last pixel
  (#2425). While the pointer is at the top left corner, the map has
  scrolled past its edge.

### Results

RESULTS
