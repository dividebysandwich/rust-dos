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
- **Limits:** the opening only. `airport` goes on into the game.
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

## Scene: airport

    python fixtures/run.py fixtures/hell-cab/airport.plan.json \
        --setup color256 --exe RUST-DOS --work WORK --name NAME \
        --arg installed=DIR --arg disc=CUE

- **What it runs:** SKIP INTRO in place of the opening, then the game: the
  airport hall and the driver's greeting, the cash machine, the exit, the
  cab, the taximeter, the inventory, the back seat, and the front and the
  side window from there.
- **What it reaches:** the game fix `hell-cab-win31-palette`. The film player
  closes a window whose palette was in front before the hall, so the shim
  `Win31PaletteAtDestroy` runs (`[W32]` `USER32.RestoreDefaultPalette` with
  the desktop as its first argument), and each place's palette is realized
  in the background.
- **Limits:** the airport. The cab doesn't drive off.
- **Results** (`compare.py --table`), of the code this table came with.
  Two runs were identical. On 58bfac682, without the shim, the six stops
  from 60 to 130 s are black with white specks, and the pictures of the
  title and of the stops from 140 s on are the same as here.

| Stop (ms) | Emulated time (ns) | Instructions | Picture | Named answers | Audio peak |
|---|---|---|---|---|---|
| 15000 | 15000000000 | 683430877 | none | `37674041c525c3d10f65691f7a460657` | 0 |
| 25000 | 25000000166 | 1215329954 | none | `6ba65299f42c104a84b0a1e078e795bb` | 0 |
| 48000 | 48000000000 | 2567165415 | `ca2e795e3574c1f1e83e31bd41bb3846` | `d37988cbab504a2ade7050ff50a6b343` | 28672 |
| 60000 | 60000000000 | 3276372379 | `85ca745c098fb35e4179ce4dee8d948d` | `4a53ef81d1c1a9d5a1b7c443c53d8d83` | 27489 |
| 78000 | 78000000000 | 4318515987 | `692263c0018c2b588f7a2ee5d50d2f0c` | `14cf9b467cc17fb9a0953c54cfcc032f` | 28672 |
| 90000 | 90000000000 | 4969787667 | `397458d32216a56cce9b83a30b0395d3` | `3291c740dc6b60f529d3fa0c9c8805f2` | 28672 |
| 102000 | 102000000000 | 5663050388 | `3722fbd214f51753b6bc5d18dc2bc779` | `855d16bdecda4099bb292c6ff264e113` | 27520 |
| 110000 | 110000000000 | 6134491402 | `c58b5e6c11e197fd415d1c5286dadf63` | `ffb4cf00c6afe89c1e612e1da78d36d9` | 25810 |
| 130000 | 130000000000 | 7312558334 | `f3b2013b93e38178f9df384b8e1c10c6` | `878304c8323e7d8a844cb166097fb0eb` | 27547 |
| 140000 | 140000000000 | 7904906802 | `3018777b8b0831d71fe8b975ec301228` | `cd229de91d79101b287bb42793695b60` | 4016 |
| 146000 | 146000000016 | 7914936435 | `04d0410488d116ce5ec6ceb71f414fea` | `c8aec1efe87fa5a2503390fecd8aaf3c` | 0 |
| 151000 | 151000000000 | 8202994826 | `c38a08cf873352c785d64b4a09ae7fa5` | `cb5ed1eb10c1e114c224ad9b5374c3db` | 0 |
| 163000 | 163000000000 | 8908182867 | `29dd4b7348677f01e98d593a07577eda` | `34903fac7df742fc87da31912dbec68e` | 28672 |
| 171000 | 171000000000 | 9379180747 | `fa014477f7742519208ae4c00a9cba23` | `7f17d47b4529d5ab3078a57fa6bf0e1f` | 28672 |
| 177000 | 177000000000 | 9732803505 | `da466a72f12c5ecf5c2c7620eba62fad` | `5592392c8f535275a1490abd3cf8a749` | 0 |
| 182000 | 182000000000 | 10027298317 | `479bab6d56e4c81954b6747a8d55ab7e` | `0933c6b7b53a802a879b059efd4fb831` | 0 |
| 194000 | 194000000000 | 10733072891 | `c154536cb82178a4fda260696f42d3c7` | `eabd60194064f354f1fdae8d52b2dfc6` | 14693 |
| 203000 | 203000000000 | 11262995254 | `dff4a5f1d03803bf870350de9f7e2fcb` | `eb73de8ce7181d53012088a6ea2eec95` | 14693 |
| 216000 | 216000000000 | 12028847550 | `c66b287ef785d24e935cd795fa39f12b` | `91903ddffe61d7b60c28fd6b8914a4d9` | 14693 |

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

With SKIP INTRO the same machine shows the airport hall, the driver and the
cash machine in black and white: the colors of the film player's closed
window stay on the screen there (`fixtures/probe-close-palette`).
