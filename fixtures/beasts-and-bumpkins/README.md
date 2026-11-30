# Beasts and Bumpkins

## Release and setup

The version of `BEASTS.EXE` is unknown: it wasn't confirmed. Its
XXH3-128, and those of the disc image's sheet and tracks, are in
`files.json`.

- `--arg game=DIR` is the folder that the install is in: C: in the
  machine, with `BEASTS AND BUMPKINS` in it.
- `--arg disc=FILE` is the game's disc image, a CUE sheet with its
  tracks beside it, which is D:.


## Scene: mission1

    python fixtures/run.py \
        fixtures/beasts-and-bumpkins/mission1.plan.json \
        --setup s3 --exe RUST-DOS --work WORK --name NAME \
        --arg game=DIR --arg disc=FILE

- **What it runs:** `BEASTS.EXE` from power-on. Escape at 8, 14, 20 and
  26 s skips the opening films, a click at 32 s picks "new game" in the
  main menu, and a click at 56 s closes the first mission's briefing.
  The stops with pictures are from 56 to 120 s.
- **Setup:** `s3.conf`, the built-in Windows 98 SE at 8 bits
  (`win32_depth=8`), `svga_s3` (checked at every stop by
  `video.adapter`), `pentium_ii`, 64 MB, and the install as C: with an
  overlay. 200000 cycles, from 1997-06-01 12:00:00.
- **What it reaches:** the first mission's village from 64 to 120 s,
  with the peasants walking. The game draws with DirectDraw alone and
  flips about 60 times a second. From 56 s on it has 1,315 surfaces,
  598 of them with the caps `DDSCAPS_OFFSCREENPLAIN |
  DDSCAPS_SYSTEMMEMORY` in `/api/win32/ddraw`. A build that keeps the
  surfaces a program asks for with exactly those caps in the process
  heap has 34 of the 598 there; the other 564 keep pages of their own.
- **Limits:** nothing is built or ordered, so the village does what it
  does by itself. The emulator keeps up with the game at these
  settings, so the scene's frame rate is the game's own.
