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
  "Bad command or file name.". The white picture in the stops up to
  "intro-36" is a fault of the masks that the game makes for its pictures.

| Stop (ms) | Emulated time (ns) | Instructions | Picture | Named answers | Audio peak |
|---|---|---|---|---|---|
| 15000 | 15000001400 | 683431989 | `3e7dcea49d9f853c12e21ceba6783bcd` | `91d925c8c87e53e7dfd3973ab2fa7e75` | 0 |
| 25000 | 25000000000 | 1216040105 | `4a0cf1310d1d93d826a2086777be5405` | `54724883a761e16fd913e6d6752455ce` | 0 |
| 48000 | 48000000000 | 2568831396 | `ca2e795e3574c1f1e83e31bd41bb3846` | `dd356cd9c76191934328abeb2dacceca` | 28672 |
| 52000 | 52000000000 | 2790485275 | `fa1f2f48dfb4ed75eede76d8663d3f08` | `aacb5680cdc5d05e8e652fc002383307` | 10760 |
| 56000 | 56000000000 | 3030416218 | `fa1f2f48dfb4ed75eede76d8663d3f08` | `286943248ee522fb05a910824afde0e2` | 19026 |
| 60000 | 60000000000 | 3270347161 | `fa1f2f48dfb4ed75eede76d8663d3f08` | `ac56c8e509d7fb229466ba81942648d6` | 11419 |
| 64000 | 64000000000 | 3510278104 | `fa1f2f48dfb4ed75eede76d8663d3f08` | `a17ca94b108baf994fa44299f9256c6c` | 28672 |
| 68000 | 68000000000 | 3750209425 | `fa1f2f48dfb4ed75eede76d8663d3f08` | `256ac0f92cc4fcbec0f9574565b2eb54` | 28672 |
| 72000 | 72000000000 | 3990140413 | `fa1f2f48dfb4ed75eede76d8663d3f08` | `ba7187fb8f0b18cd85ee99b3dff97ce5` | 28672 |
| 76000 | 76000000000 | 4230071356 | `fa1f2f48dfb4ed75eede76d8663d3f08` | `de5104200933106b76b33b8e0fcb45e8` | 28672 |
| 80000 | 80000000000 | 4470001247 | `9f02db81c27bf0b7fcb0a67361bcdad6` | `e1633b6d9a56c45ca861e0be7800b1a4` | 28672 |
| 84000 | 84000000000 | 4709932190 | `9f02db81c27bf0b7fcb0a67361bcdad6` | `03bd1faae64014d5c0143409718f86ea` | 28672 |
| 88000 | 88000000000 | 4947454712 | `7b3c041472d675c10d808b920c552c39` | `9bb7202cbcdeccf8be9353d28d1d2353` | 14560 |
| 92000 | 92000000000 | 5186415491 | `973450ad76f208084c6ad4dd9d848ce1` | `41a59470c548a33706914855c84a0911` | 28559 |
| 96000 | 96000000000 | 5425398215 | `98e291f33e349316ef42821e62188b4a` | `35850f35906520578a3f01d43d76d404` | 28559 |
| 100000 | 100000000000 | 5664358949 | `2d86fa8b361ff5fa77f4a9442b2ec194` | `78972c724f22fd5ea2912ed6b871e01c` | 28760 |
| 104000 | 104000000000 | 5903319620 | `8a24b3ef97624c6ae954deb1abc883ca` | `754103ebcb2c7b6fc738e345093e357d` | 28784 |
| 108000 | 108000000000 | 6142280165 | `43114a38aaa484842c7b3a22cf53da0f` | `3b0f5becf91193965f0e4b1df893d3fd` | 28784 |

## On Windows 98 SE

The installed game, started on Windows 98 SE in 86Box with the CD (S3 card,
its Windows 98 driver, 640x480, 256 colors, no sound card), plays the
title's film on the same screen, from PACOPLAY.DLL and with nothing done to
the game. Then its player says "problem opening audio device", as the
machine has none. Four pictures of the film, taken from the guest's screen
as BMP files of 256 colors (XXH3-128):

- `6154f3e3233b562d63436984cdad6277`
- `d2b97bcbac400b74df721141f4246ad0`
- `5a6454646015aceec4b7b89b7bb78c06`
- `ac70dca2948076cdd0c5a701d41b5888`
