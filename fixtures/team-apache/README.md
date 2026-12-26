# Team Apache (CD)

## Release and setup

The European rerelease of the 1998 game by Simis and Mindscape, in
English. The game's version is unknown, and no patch was found. The
disc's setup installed it on the emulator's built-in Windows 98 SE
(Typical, the default folder), into
`C:\Program Files\Mindscape\Team Apache`. `files.json` has the XXH3-128 of
the launcher, the programs and the data files, of the `REGISTRY.REG` that
the setup left at the root of C:, and of the disc's image. It also says
that `apexe.dat`, the launcher's choice of a driver, isn't there yet.

- `--arg game=DIR` is that C: drive, as the setup left it, before the
  game was first started. The run puts an overlay on it.
- `--arg disc=FILE` is the disc's image, which is D:.

## Scene: crash

    python fixtures/run.py fixtures/team-apache/crash.plan.json \
        --setup voodoo3-sw --exe RUST-DOS --work WORK --name NAME \
        --arg game=DIR --arg disc=FILE

- **What it runs:** `LAUNCHER.EXE` from `[autoexec]`. A click at 8 s
  starts the game, and the plan waits for its 640 by 480 mode (`film`).
  Esc at `film`+8, +11 and +14 s skips the films. Clicks pick Instant
  Action at `film`+24 s and Latvia at `film`+29 s. E starts the engines at
  `film`+49 s, `=` raises the throttle, and 8 on the number pad noses the
  helicopter down. F5 shows it from outside at `film`+70 s. It hits the
  ground at about `film`+98 s, and the last stop is at `film`+116 s.
- **Setups:** `voodoo3-sw` and `voodoo3-gl` have a Voodoo3 drawn in
  software and with OpenGL, `toadforce-sw` and `toadforce-gl` a ToadForce.
  Each run checks its renderer at every stop. All have the built-in
  Windows 98 SE, `pentium_ii` and 128 MB, and 200000 cycles, from
  1998-07-14 12:00:00.
- **What it reaches:** smoke and fire made of dozens of faint `ONE`/`ONE`
  layers on a 16-bit target, through the Direct3D HAL. Each layer adds
  less than a step of 5-6-5 in most pixels, so an error in the dithering
  or in how a blend reads the target adds up to a false colour (#2090).
- **What to look at:** the `crash` shots. The smoke is white and the fire
  orange. Main at a630c71d4 shows a rainbow on the Voodoo3.
- **Limits:** the input after `film` comes at fixed times, since the game
  stays in one mode from there on. The mission isn't flown.

### Results

The branch of #5439 at 9aadc8376, setup `voodoo3-sw`.

| Stop (ms) | Emulated time (ns) | Instructions | Picture | Named answers |
|---|---|---|---|---|
| 8000 | 8000000005 | 77801 | `90fa820536ac89ec19975c99c1ada88b` | `cb3499586609ad5bdadae098269e4b4c` |
| film+8000 | 16410000000 | 1586717084 | `ddc0512bb3061c930350fdd506c07676` | `cb3499586609ad5bdadae098269e4b4c` |
| film+11000 | 19410000000 | 2170544996 | `f1b7b1c2c863c3a57eb9531b29db6fde` | `cb3499586609ad5bdadae098269e4b4c` |
| film+14000 | 22410000000 | 2756646787 | `0659fa3e6a52f33a52ab540b5c2e8a19` | `cb3499586609ad5bdadae098269e4b4c` |
| film+24000 | 32410000000 | 4751532388 | `7f273a26795956b402ecad451b9f180a` | `cb3499586609ad5bdadae098269e4b4c` |
| film+29000 | 37410000000 | 5749534722 | `65b7d7da72db1c9309b0a2914d74a6e9` | `cb3499586609ad5bdadae098269e4b4c` |
| film+49000 | 57410000000 | 7750854013 | `b81a10c7b1c627e25e483359ada13658` | `cb3499586609ad5bdadae098269e4b4c` |
| film+58000 | 66410000005 | 8980566191 | `67787b8652c2bb6f99caccfb30c10a8a` | `cb3499586609ad5bdadae098269e4b4c` |
| film+66000 | 74410000000 | 10081189340 | `d406432939c9e2a1ff6596271974967e` | `cb3499586609ad5bdadae098269e4b4c` |
| film+70000 | 78410000000 | 10603832154 | `95e785df3ba92fe185b4ebea4a555a37` | `cb3499586609ad5bdadae098269e4b4c` |
| film+82000 | 90410000000 | 12158819879 | `1e66abba038b0ff4c0bdd850894c4399` | `cb3499586609ad5bdadae098269e4b4c` |
| film+90000 | 98410000000 | 13148744289 | `1b9c76711192bc813150961576558f05` | `cb3499586609ad5bdadae098269e4b4c` |
| film+94000 | 102410000005 | 13671197619 | `e4750710ed30e666a2b195e5f985b013` | `cb3499586609ad5bdadae098269e4b4c` |
| film+96000 | 104410000005 | 13898403352 | `e0c21d418bc19a754e8bfb57054af814` | `cb3499586609ad5bdadae098269e4b4c` |
| film+98000 | 106410000005 | 14105606677 | `737e253cd1da846caf69df5172858907` | `cb3499586609ad5bdadae098269e4b4c` |
| film+100000 | 108410000000 | 14333797815 | `f3bb365dd76ee6347a7f189b7cfc93f7` | `cb3499586609ad5bdadae098269e4b4c` |
| film+102000 | 110410000000 | 14569769907 | `2d30c1422f9e27d2d956b1e339a10bd7` | `cb3499586609ad5bdadae098269e4b4c` |
| film+104000 | 112410000000 | 14892897749 | `1651284c267c7ea79305a24591ed5f4a` | `cb3499586609ad5bdadae098269e4b4c` |
| film+106000 | 114410000000 | 15187386981 | `a116eac2950083a5d2db25c546d9f7d8` | `cb3499586609ad5bdadae098269e4b4c` |
| film+108000 | 116410000000 | 15478476912 | `678d70c5a1ec46cdcfd595f2028052d6` | `cb3499586609ad5bdadae098269e4b4c` |
| film+110000 | 118410000005 | 15729235680 | `2cac04fbae6c0c13d38be11666a5fa20` | `cb3499586609ad5bdadae098269e4b4c` |
| film+112000 | 120410000005 | 15978071136 | `978cfd9b4a4deafde194d28c7adf804f` | `cb3499586609ad5bdadae098269e4b4c` |
| film+114000 | 122410000005 | 16225000675 | `192eca3877751ffb2cd5c1eed7653936` | `cb3499586609ad5bdadae098269e4b4c` |
| film+116000 | 124410000000 | 16465579116 | `f408c60d96c95350c87f6b9e5f2d7a90` | `cb3499586609ad5bdadae098269e4b4c` |

| Wait | Event | Emulated time (ns) | Instructions | Waited (ms) |
|---|---|---|---|---|
| film | wait_mode | 8410000000 | 2111013 | 229 |
