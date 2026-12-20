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
  (`windows_color_depth=8`), `svga_s3` (checked at every stop by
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

### Results

Build: #2486 at 025b48ae (XXH3-128 of the program
`485bec3a86df7cc5db61286cc377d456`), with the runner at 96d2f7d3. The
log saved with the build shows rust-dos compiled from one checkout.
One run from power-on.

| Stop (ms) | Emulated time (ns) | Instructions | Picture | Named answers |
|---|---|---|---|---|
| 8000 | 8000000000 | 1291866607 | none | `d78b94af7710b3e33d9f03b3aa1c1326` |
| 14000 | 14000000000 | 2473111352 | none | `0cd8ba559fa90eb342012c984f8d35e3` |
| 20000 | 20000000005 | 2554103378 | none | `44a46ec27394a1832bf13c67e4629d96` |
| 26000 | 26000000005 | 2622611370 | none | `ae21f6082e4f78d68cf5d1ef573f2005` |
| 32000 | 32000000005 | 2691025217 | none | `689352122ccd67be4e1e85bddaed6096` |
| 56000 | 56000000005 | 4217167445 | `d25e752c546e5db5e3dd7c5b2583e10c` | `954fe9f17f67f600bcdad3d73b102e88` |
| 58000 | 58000000005 | 4328650047 | `ee6dc11943625f5e6bdf07f6e7c4f6d4` | `353d3ae638c5d2bea05f4aa8019f2349` |
| 60000 | 60000000005 | 4429956089 | `22a5f00868095c9aa68434cab33a271a` | `2afb91a98615a05a822d0b9fd1c591a4` |
| 64000 | 64000000000 | 4629851020 | `956f7500cdb8dab77ad43f19bc2bac47` | `3b79933e9a8fcf270a4480441f9fc31e` |
| 68000 | 68000000005 | 4826345886 | `64f455211f727189d5cebf943bae2f83` | `4021f9a07449ab845e97d8d82b6dfede` |
| 72000 | 72000000005 | 5021253866 | `accd50d288d5ecc2dec762d662a691bf` | `6c7b463f5f97f15cf08baf137e0c4a69` |
| 76000 | 76000000005 | 5212523856 | `ee85d32278b5e36d0c71bc4cc7c85b0d` | `fbdf80c732d53121fb4443e8a854af27` |
| 80000 | 80000000000 | 5417392284 | `897dea50292a758dbf17a598dcf91c5d` | `16fa55f9dbad9b03eee22807a9dddd02` |
| 90000 | 90000000005 | 5904242209 | `f5502de854350c26a6363549356e508d` | `0077dd2bae0c233056d520d6ad9e9c91` |
| 100000 | 100000000005 | 6387843502 | `55eb2f36c77ef87fc355827aaa3d8e14` | `3b50c1f81093f60afbf2b272fa9e14f1` |
| 110000 | 110000000005 | 6881116272 | `f5bfe3675f1993fa03aad58c69e83b86` | `8761293050d7fc2e2cdd7c1767939d89` |
| 120000 | 120000000005 | 7381590099 | `0373c3023ea0cf16eb625fe22bbcce06` | `791c06f0f3b85583c28581b2d8d12dde` |

Main at 31a96938 (`b28b0d9dc4ac051cb8e0f812f40471c5`) gives the same
pictures, emulated times and instruction counts. Its named answers
differ in 34 surfaces' addresses, which are at a page's start there.
