# Biosys

## Release and setup

The version of `BIOSYS.EXE` is unknown: it wasn't confirmed. Its
XXH3-128, and those of the second disc's sheet and track, are in
`files.json`.

- `--arg game=DIR` is the folder that the install is in: C: in the
  machine, with `PROGRAM FILES\JUMPSTART SOLUTIONS\BIOSYS` in it.
- `--arg disc=FILE` is the game's second disc, a CUE sheet with its
  track beside it, which is D:.


## Scene: game

    python fixtures/run.py fixtures/biosys/game.plan.json \
        --setup voodoo3 --exe RUST-DOS --work WORK --name NAME \
        --arg game=DIR --arg disc=FILE

- **What it runs:** `BIOSYS.EXE` from power-on. Escape at 12 s skips the
  opening, and a click at 20 s picks "new game" in the menu. The stops
  with pictures are from 16 to 90 s.
- **Setup:** `voodoo3.conf`, the built-in Windows 98 SE, `svga_voodoo3`
  drawn in software (`video.voodoo.opengl` is false at every stop),
  `pentium_ii`, 64 MB, and the install as C: with an overlay. 200000
  cycles, from 1999-06-01 12:00:00.
- **What it reaches:** the game in play from 24 to 90 s. It draws with
  DirectDraw alone and flips about 60 times a second. From 24 s on it
  has 25 plain system-memory surfaces (`DDSCAPS_OFFSCREENPLAIN |
  DDSCAPS_SYSTEMMEMORY`, in `/api/win32/ddraw`).
- **Limits:** nothing is pressed after the click, so nobody moves. The
  emulator keeps up with the game at these settings, so the scene's
  frame rate is the game's own.
