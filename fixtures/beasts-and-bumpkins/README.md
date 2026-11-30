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

### Results

Build: main at 31a96938 (XXH3-128 of the program
`b28b0d9dc4ac051cb8e0f812f40471c5`), with the runner at 05056ef5. The
log saved with the build shows rust-dos compiled from one checkout.
One run from power-on.

| Stop (ms) | Emulated time (ns) | Instructions | Picture | Named answers |
|---|---|---|---|---|
| 8000 | 8000000000 | 1291866607 | none | `cab28078030543321a536bf306d331ae` |
| 14000 | 14000000000 | 2473111352 | none | `684acc2dafb6da8d06d81ba0c59f5158` |
| 20000 | 20000000005 | 2554103378 | none | `c01b7dda20f3e1066bdda4bfd743e320` |
| 26000 | 26000000005 | 2622611370 | none | `46070c4e25f1b76b0940a6e5c8ca521d` |
| 32000 | 32000000005 | 2691025217 | none | `9c9128db8563f343dc94c19c3444d6ab` |
| 56000 | 56000000005 | 4217167445 | `d25e752c546e5db5e3dd7c5b2583e10c` | `649e2c3aa5c66cc4ba86a8e9160304f8` |
| 58000 | 58000000005 | 4328650047 | `ee6dc11943625f5e6bdf07f6e7c4f6d4` | `722a282bd2f1c4c519485d91be868d87` |
| 60000 | 60000000005 | 4429956089 | `22a5f00868095c9aa68434cab33a271a` | `978a740b5994e64958213fa43dd53878` |
| 64000 | 64000000000 | 4629851020 | `956f7500cdb8dab77ad43f19bc2bac47` | `3eaf3fa0ead4e36a2d635d2c82275aa9` |
| 68000 | 68000000005 | 4826345886 | `64f455211f727189d5cebf943bae2f83` | `b7cb63366994f9590ca131453fcade72` |
| 72000 | 72000000005 | 5021253866 | `accd50d288d5ecc2dec762d662a691bf` | `79c97982513cf46a88d0d4bc99a00c56` |
| 76000 | 76000000005 | 5212523856 | `ee85d32278b5e36d0c71bc4cc7c85b0d` | `d7fed110b87faaf2025734125d6123c0` |
| 80000 | 80000000000 | 5417392284 | `897dea50292a758dbf17a598dcf91c5d` | `6091547ee14ad5a68e239702376dad44` |
| 90000 | 90000000005 | 5904242209 | `f5502de854350c26a6363549356e508d` | `e87f8f0b87b13d1e435822a13e4939e3` |
| 100000 | 100000000005 | 6387843502 | `55eb2f36c77ef87fc355827aaa3d8e14` | `54ce799c6e02e04ce2032ecf6c6a27e7` |
| 110000 | 110000000005 | 6881116272 | `f5bfe3675f1993fa03aad58c69e83b86` | `bfa40e17619d89a1104f11a3fbfad3c3` |
| 120000 | 120000000005 | 7381590099 | `0373c3023ea0cf16eb625fe22bbcce06` | `5f16cc08835f1851cbb249f24a8ceae3` |

The named answers are the flips and the surface list, whose
addresses a change to where surfaces' pixels are kept changes.
