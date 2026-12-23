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
- **What it reaches:** `WIN` in a batch file, LoadModule of GDI, the game
  fix `hell-cab-win31-heap` with Windows 3.1's GDI heap, PACOPLAY.DLL's
  animations, and masks made by a blit from 256 colors to a monochrome
  bitmap.
- **Limits:** the opening only. It doesn't play the game itself.
- **Results** (`compare.py --table`), of the commit that adds this scene.
  Two runs were identical. At 407b0836c every stop is the DOS prompt with
  "Bad command or file name.". With `game_fixes_off=hell-cab-win31-heap`
  the game ends with a general protection fault as the opening starts, and
  every stop from "intro-4" on is the DOS prompt. The white picture in the
  stops up to "intro-36" is a fault of the masks (#5057).

| Stop (ms) | Emulated time (ns) | Instructions | Picture | Named answers | Audio peak |
|---|---|---|---|---|---|
| 15000 | 15000001666 | 683431996 | `3e7dcea49d9f853c12e21ceba6783bcd` | `eb51bb36753afeec17c865941bcb249c` | 0 |
| 25000 | 25000000000 | 1216040098 | `4a0cf1310d1d93d826a2086777be5405` | `ccd05e4f7e8ab8d4762871b001c5d851` | 0 |
| 48000 | 48000000000 | 2568831389 | `ca2e795e3574c1f1e83e31bd41bb3846` | `384fcae6cd50e42d1e92cec14ca7ac21` | 28672 |
| 52000 | 52000000000 | 2790485269 | `fa1f2f48dfb4ed75eede76d8663d3f08` | `631b40017f44e6282a0a8180c1e25826` | 10760 |
| 56000 | 56000000000 | 3030416212 | `fa1f2f48dfb4ed75eede76d8663d3f08` | `bd002dd7fc85f66e428f911f086b51cb` | 19026 |
| 60000 | 60000000000 | 3270347155 | `fa1f2f48dfb4ed75eede76d8663d3f08` | `f904106f3003b9f2d76d772405fa97b4` | 11419 |
| 64000 | 64000000000 | 3510278098 | `fa1f2f48dfb4ed75eede76d8663d3f08` | `7f78764cfc679e7f7b9c5b3b6bf2b417` | 28672 |
| 68000 | 68000000000 | 3750209419 | `fa1f2f48dfb4ed75eede76d8663d3f08` | `34540b314ea635a5b2fa251beeb95c96` | 28672 |
| 72000 | 72000000000 | 3990140407 | `fa1f2f48dfb4ed75eede76d8663d3f08` | `fe7340eee6359d3ec39406f8eaeb4aed` | 28672 |
| 76000 | 76000000000 | 4230071350 | `fa1f2f48dfb4ed75eede76d8663d3f08` | `a6a30241eb91ffb1f8643f1632cc9e78` | 28672 |
| 80000 | 80000000000 | 4470001241 | `9f02db81c27bf0b7fcb0a67361bcdad6` | `9f5bf261da4a6c8dfa7761cd6bfc442d` | 28672 |
| 84000 | 84000000000 | 4709932184 | `9f02db81c27bf0b7fcb0a67361bcdad6` | `9003bc6e6fe9c415beffc998645e7b91` | 28672 |
| 88000 | 88000000000 | 4947454707 | `7b3c041472d675c10d808b920c552c39` | `c06b742cc92220e7c10071f9549a2e74` | 14560 |
| 92000 | 92000000000 | 5186436909 | `973450ad76f208084c6ad4dd9d848ce1` | `de7fe26f5c57a2ad48ae648dd5ead6a9` | 28559 |
| 96000 | 96000000000 | 5425419507 | `98e291f33e349316ef42821e62188b4a` | `d914f8bd0b48d48b71176d774b1fa471` | 28559 |
| 100000 | 100000000000 | 5664380241 | `2d86fa8b361ff5fa77f4a9442b2ec194` | `15596eeda5d207ef8bcc05637f4067af` | 28762 |
| 104000 | 104000000000 | 5903340912 | `8a24b3ef97624c6ae954deb1abc883ca` | `38157b8a61f1a6da2063d066d084a279` | 28784 |
| 108000 | 108000000000 | 6142301646 | `43114a38aaa484842c7b3a22cf53da0f` | `1a749eefaae26c8c52a9f55fc26db127` | 28784 |
