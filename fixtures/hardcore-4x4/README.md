# Hardcore 4x4 (1997)

## Release and setup

TNN Motor Sports Hardcore 4x4 (Gremlin Interactive), the European CD.
The game's exact version is unknown. The XXH3-128 of the program, of
its settings file and of the disc image are in `files.json`. Nothing
else in the install is, so another install can give other results.

- `--arg game=DIR` is the folder that the install is in: C: in the
  machine, with `Program Files\Gremlin Interactive\Hardcore 4x4` in
  it.
- `--arg disc=FILE` is the game's CUE sheet, with its eight tracks
  beside it, which is D:.

The plan sets the game's screen mode to 3DFX ACCELERATOR in its options
each time, so the race draws through the built-in GLIDE2X.DLL.

## Scene: race

    python fixtures/run.py \
        fixtures/hardcore-4x4/race.plan.json \
        --setup game --exe RUST-DOS --work WORK --name NAME \
        --arg game=DIR --arg disc=FILE

- **What it runs:** `4X4.EXE`. From the title menu it opens Options,
  Game Setup and Screen Resolution, picks 3DFX ACCELERATOR, goes back to
  the title menu, picks 1 Player Game and starts a race with the
  defaults. From 95 s the plan holds Up for 14 s. The stops go to 110 s.
- **Setup:** `game.conf`, the built-in Windows 98 SE, a Voodoo3 drawn in
  software (checked at every stop), `pentium_ii`, 64 MB, the install as
  C: with an overlay, and the disc as D:. 150000 cycles, from 1998-06-01
  12:00:00.
- **What it reaches:** the title menu at 20 s, the options from 36 s to
  64 s, the title menu again at 70 s, the main menu of a one-player game
  at 78 s, and the starting line at 95 s. The truck drives from 95 s,
  and stops at a rock face before 105 s. The card counts 1,071,098
  triangles by 95 s and 1,577,807 by 110 s (`video.voodoo.triangles`).
  The game draws every triangle of the race with one state: fbzMode
  `0x0009_4779`, fbzColorPath `0x0C00_2425`, alphaMode `0x0004_511D`,
  fogMode 0 and TMU 0's textureMode `0x0C26_1BCF`, with one texture
  unit. On a Voodoo Graphics (`machine=svga` and `voodoo=true` in place
  of `svga_voodoo3`) it draws with the same registers.

### Results

Build: df6d0243 (main). One run.

| Stop (ms) | Emulated time (ns) | Instructions | Picture | Named answers |
|---|---|---|---|---|
| 20000 | 20000000003 | 592209179 | `100ca46c5bf26b2da1de7d6aec76c261` | `3e3e0df62fc26b4fc8cd965b541c5469` |
| 36000 | 36000000003 | 2250747307 | `10e365f41110e0823f08dbb2bffc01a4` | `3e3e0df62fc26b4fc8cd965b541c5469` |
| 44000 | 44000000003 | 3025414341 | `ef4a794415174f8c3a7cee210bf2ab80` | `3e3e0df62fc26b4fc8cd965b541c5469` |
| 49000 | 49000000003 | 3525753951 | `0462534d4d63760acae6761ebf1f3020` | `3e3e0df62fc26b4fc8cd965b541c5469` |
| 58000 | 58000000003 | 4440520795 | `aac0ec6d5008d4df1cc631a696d96468` | `3e3e0df62fc26b4fc8cd965b541c5469` |
| 64000 | 64000569776 | 5007097143 | `6c48273f43c2b362c3c6383bdd491951` | `3e3e0df62fc26b4fc8cd965b541c5469` |
| 70000 | 70000000003 | 5684616493 | `df60ff8204069bde8e0f47237455206b` | `3e3e0df62fc26b4fc8cd965b541c5469` |
| 78000 | 78000000003 | 6712889581 | `d866f91b9c208e9e47cb96c9f69e6b20` | `3e3e0df62fc26b4fc8cd965b541c5469` |
| 95000 | 95005156723 | 8966426471 | `544a12543649dfea5e84208d38c1840a` | `bdd30d5a6fc78b250cfa9e3fce65e43e` |
| 100000 | 100000000003 | 9423701888 | `3084ead21d8e59ddd0512e2a4a84f178` | `643a739ba9b8d9baed6403f70109916f` |
| 105000 | 105000000003 | 9860297410 | `c565145cd894e0f51d939f7be05b4bd8` | `fb1d5c67106552a58ff2b38d4f26e456` |
| 110000 | 110002634890 | 10192286644 | `7fdc3ebd74a97eb2c519e9471d88a0e0` | `da8891ae65355da70a7970c22ca88a4d` |
