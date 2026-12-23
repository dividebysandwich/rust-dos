# Hell Cab

## Release and setup

The 1993 release on one CD (Time Warner Interactive), a Macromedia
Director program for Windows 3.1, installed by the CD's own
`INSTALL.BAT` on the built-in Windows 98 SE. No patch for it is in the
R2 patches bucket or on the CD. `files.json` gives the XXH3-128 of the
game's files on the hard disk and of the CD's CUE sheet and image.

- `--arg installed=DIR` is the folder the setup installed to C:, with
  `HELLCAB` in it. It is C: in the machine, with an overlay.
- `--arg disc=CUE` is the CD's CUE sheet, in drive D:.

The scene uses `color256.conf`: the built-in Windows 98 SE on a desktop of
640x480 and 256 colors, which the game asks for, a Pentium and 32 MB,
with `[autoexec]` starting `GAME.BAT`, which runs `WIN HELLCAB`. 60000
cycles, from 1993-12-01 12:00:00. The named answers are the running
program and the instruction count, and each stop saves the sound's peak.

## Scene: intro

    python fixtures/run.py fixtures/hell-cab/intro.plan.json \
        --setup color256 --exe RUST-DOS --work WORK --name NAME \
        --arg installed=DIR --arg disc=CUE

- **What it runs:** `GAME` at the DOS prompt. The game asks for the CD's
  drive letter ("setup", 15 s), and START and PLAY INTRO start its
  opening (from 48 s): Times Square at sunset, with the title's film on
  the big screen from 88 s.
- **What it reaches:** `WIN` in a batch file, LoadModule of GDI,
  PACOPLAY.DLL's animations, which it draws into a bitmap it finds in
  GDI's data segment, and masks made by a blit from 256 colors to a
  monochrome bitmap.
- **Limits:** the opening only. It doesn't play the game itself.
- **Results** (`compare.py --table`), of the code this table came with.
  Two runs were identical. At 407b0836c every stop is the DOS prompt with
  "Bad command or file name.".

| Stop (ms) | Emulated time (ns) | Instructions | Picture | Named answers | Audio peak |
|---|---|---|---|---|---|
| 15000 | 15000000000 | 683430618 | `3e7dcea49d9f853c12e21ceba6783bcd` | `47720f355757e63b7ffa0c7d61ee0892` | 0 |
| 25000 | 25000000000 | 1216038818 | `4a0cf1310d1d93d826a2086777be5405` | `a5585e15a8c950f430fdea2d681b7613` | 0 |
| 48000 | 48000000000 | 2568830109 | `ca2e795e3574c1f1e83e31bd41bb3846` | `792aeb12f1502ba382ece1d377ea940d` | 28672 |
| 52000 | 52000000000 | 2790483988 | `7f609e2fe8f747f043e481cc881c515d` | `616c8034756b100e414d1a513170ce85` | 10760 |
| 56000 | 56000000000 | 3030414931 | `7f609e2fe8f747f043e481cc881c515d` | `f67570e3f023fa4b714bcfb8e5ecbad8` | 19026 |
| 60000 | 60000000000 | 3270345874 | `7f609e2fe8f747f043e481cc881c515d` | `fae8d3b765743bc374c6fe6486c42ea2` | 11419 |
| 64000 | 64000000000 | 3510276817 | `7f609e2fe8f747f043e481cc881c515d` | `52a9fa7bba54d1b7a5cfdfe5b12eb27b` | 28672 |
| 68000 | 68000000000 | 3750208138 | `7f609e2fe8f747f043e481cc881c515d` | `85d5f8538e4e46f04e0a782c6f1f0ba0` | 28672 |
| 72000 | 72000000000 | 3990139126 | `7f609e2fe8f747f043e481cc881c515d` | `3b98c2e99ea1d9ceb80320f84b3af3c5` | 28672 |
| 76000 | 76000000000 | 4230070069 | `7f609e2fe8f747f043e481cc881c515d` | `f1b40bda7dc31f3fa8a7c25f3bbf382c` | 28672 |
| 80000 | 80000000000 | 4469999960 | `580fb1bc0712f514363c1e981fca53dc` | `e816e7499096e7e3ed29a7c485392e78` | 28672 |
| 84000 | 84000000000 | 4709930903 | `580fb1bc0712f514363c1e981fca53dc` | `a3ec988b8033a59f49595da6a9c91bb5` | 28672 |
| 88000 | 88000000000 | 4947453425 | `f4d0b4f7292a27518f6fef21f9c9d808` | `d84330485f0e82938a65ec91a47e70d1` | 14560 |
| 92000 | 92000000000 | 5186414204 | `73ae4a70aed029f1904e14c9a33f1467` | `97f52a50f7cf3e38c218a714023373db` | 28559 |
| 96000 | 96000000000 | 5425396928 | `b0a1dfcb3d0274ce73c900950d209d65` | `6ef25cde305e10a125952780f002b805` | 28559 |
| 100000 | 100000000000 | 5664357662 | `eb1361b89db9a24ca459692553df7b31` | `e5ef1ab55789e93759f22c748e78f786` | 28764 |
| 104000 | 104000000000 | 5903318333 | `8602ea52dffae57a8553c5aba1879b75` | `ae6200eafea5143f8f5151caf34cce9c` | 28784 |
| 108000 | 108000000000 | 6142278878 | `4cb7657b85f93ce741d28cef1366f650` | `9fdfa5ba3ef74882c4294f7e07ff128a` | 28784 |

## On Windows 98 SE

The installed game, started on Windows 98 SE in 86Box with the CD (S3 card,
its Windows 98 driver, 640x480, 256 colors, no sound card), plays the
title's film on the same screen, with nothing done to the game. Then its
player says "problem opening audio device", as the machine has none. Four
pictures of the film, taken from the guest's screen as BMP files of 256
colors (XXH3-128):

- `6154f3e3233b562d63436984cdad6277`
- `d2b97bcbac400b74df721141f4246ad0`
- `5a6454646015aceec4b7b89b7bb78c06`
- `ac70dca2948076cdd0c5a701d41b5888`
