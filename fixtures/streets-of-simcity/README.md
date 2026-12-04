# Streets of SimCity

## Release and setup

The version of `STREETS.EXE` is unknown: it wasn't confirmed. Its
XXH3-128, and those of the other files the scene depends on, are in
`files.json`.

- `--arg game=DIR` is the folder that the install is in: C: in the
  machine, with `PROGRAM FILES\MAXIS\STREETS OF SIMCITY` and the
  install's `REGISTRY.REG` in it.
- `--arg disc=FILE` is the game's disc, an .iso, which is D:.

## Scene: menu

    python fixtures/run.py fixtures/streets-of-simcity/menu.plan.json \
        --setup voodoo3 --exe RUST-DOS --work WORK --name NAME \
        --arg game=DIR --arg disc=FILE

- **What it runs:** `STREETS.EXE` from power-on, with no input. The
  intro plays (Smacker films drawn through WinG) and the main menu
  shows at about 82 s. The stops with pictures are at 20, 40, 60 and
  80 s in the intro and at 90 and 100 s in the menu.
- **Setup:** `voodoo3.conf`, the built-in Windows 98 SE, `svga_voodoo3`
  drawn in software (`video.voodoo.opengl` is false at every stop),
  `pentium_ii`, 64 MB, and the install as C: with an overlay. 150000
  cycles, from 1999-06-01 12:00:00.
- **What it reaches:** the menu draws in a loop with no wait: a
  `Surface_Blt` through a source key onto its 640x480 8-bit back buffer
  in system memory (at 0051AF39), a `Surface_Blt` of the back buffer
  onto the primary (at 00539FF1), and a look for messages. The log's
  `[W32]` lines count both calls for each emulated second (#834).
- **Limits:** nothing is pressed, so the menu stays as it is, and
  the pictures at 90 and 100 s are the same.

### Results

Build: #834's branch at 017741a1 (XXH3-128 of the program
`9c3d73718989503b0810eceae09140d4`), with the runner at 19076c3d. One
run from power-on.

| Stop (ms) | Emulated time (ns) | Instructions | Picture | Named answers |
|---|---|---|---|---|
| 20000 | 20000000003 | 2907294084 | `b9070d5062b799157fa8a6c321c67c6c` | `3a5828c3f5b36bef9f8dded29897f2d4` |
| 40000 | 40000000003 | 5853846336 | `493e0a85d9831c8c368083f2525c983f` | `3a5828c3f5b36bef9f8dded29897f2d4` |
| 60000 | 60000000003 | 8748249183 | `1aa7a6ec998c916a44b0e3d0fc365a01` | `3a5828c3f5b36bef9f8dded29897f2d4` |
| 80000 | 80000000003 | 11619588650 | `d956ac4d8a122c536d43b47a54634933` | `3a5828c3f5b36bef9f8dded29897f2d4` |
| 90000 | 90002318543 | 12040364957 | `b9a04c3ad086938f0ffb941f0b81f8c0` | `3a5828c3f5b36bef9f8dded29897f2d4` |
| 100000 | 100005257076 | 12042005561 | `b9a04c3ad086938f0ffb941f0b81f8c0` | `3a5828c3f5b36bef9f8dded29897f2d4` |

The menu makes 157 calls a second at each of the two sites. The stops
at 90 and 100 s come 2.3 and 5.3 ms late: a blit to the primary takes
5.8 ms of emulated time there.

Main at 19076c3d (`b3d0deecaa77e0e2591b43a146d926de`) draws the same
pictures at every stop. Its blits take no emulated time: its
instruction counts are about 1.88 million higher at 20 to 80 s (the
blits of the game's start take about 12.5 ms on the branch),
13112748639 at 90 s and 14612728255 at 100 s, and the menu makes
141,776 or 141,777 calls a second at each site.

## Scene: drive

    python fixtures/run.py fixtures/streets-of-simcity/drive.plan.json         --setup voodoo3 --voodoo-workers default --exe RUST-DOS         --work WORK --name NAME --arg game=DIR --arg disc=FILE

- **What it runs:** `STREETS.EXE` from power-on to the first drive.
  Esc at 30 s skips the intro. Clicks at 35, 41 and 50 s, A at 40 s,
  Esc at 52 s and a click on the car lot's exit at 56 s lead through
  the menus to the drive. The up arrow is held from 61 to 64 s, and the
  car rolls on with no key down to 80 s. The stops with pictures are
  from 50 s on.
- **Setup:** `voodoo3.conf`, as for the menu, drawn in software on the
  Voodoo's raster threads (`--voodoo-workers default`). 150000 cycles,
  from 1998-06-01 12:00:00. The answers add `/api/status`, whose
  `video.voodoo.triangles` is compared.
- **What it reaches:** the drive is drawn through the built-in
  GLIDE2X: triangles, and between them the game's sprites and
  dashboard written through the linear frame buffer with the pixel
  pipeline on (#2932), each `rep movs` a run of writes (`Job::Lfb`).
  By 80 s a build with that job counts 517,398 of them
  (`video.voodoo.lfb_jobs`) and 740,531 triangles.
- **Limits:** the drive's picture depends on the time the throttle is
  held, so the inputs keep their times; the pictures at 68 and 70 s
  are the same.

### Results

Build: #2932's branch at ac99c21b (XXH3-128 of the program
`fb6f9cbc29ad1c544211ead70a3b3d88`), with the same runner. One run
from power-on.

| Stop (ms) | Emulated time (ns) | Instructions | Picture | Named answers |
|---|---|---|---|---|
| 30000 | 30000000003 | 4378659056 | none | `4e95d6a727173acd2a311177acad22ec` |
| 35000 | 35001264563 | 4595295750 | none | `4e95d6a727173acd2a311177acad22ec` |
| 40000 | 40001237056 | 4597035244 | none | `4e95d6a727173acd2a311177acad22ec` |
| 41000 | 41003655176 | 4597317019 | none | `4e95d6a727173acd2a311177acad22ec` |
| 50000 | 50000000003 | 4858497208 | `46f16b177548916b31ed3b3e00116251` | `4e95d6a727173acd2a311177acad22ec` |
| 52000 | 52000000003 | 5003320997 | `27663eac27045c3816b2a35489b3cf4c` | `4e95d6a727173acd2a311177acad22ec` |
| 56000 | 56000000003 | 5430735121 | `e5b5d9016375d8e56e46f6865a9edafb` | `4e95d6a727173acd2a311177acad22ec` |
| 61000 | 61000000003 | 6051246451 | `b991f7adb46a96839cc0a5d33a0e9847` | `346797091632d5b4e72a56c0fd2355d1` |
| 64000 | 64000000003 | 6396257288 | `441ab93ede87b9d0b2eb4e210c6ffab4` | `b5887fa176cf22e3b3ed4cf8fff9dd55` |
| 66000 | 66000000003 | 6594121293 | `8b50b294eef1d49a2cc76d3d52a09334` | `7a290cf324604be4ff2d00929d3bf6ea` |
| 68000 | 68000000003 | 6711921737 | `91da4f0be6ccd649af86fb3b62d29361` | `b7cad512e5b329a25dbedbec4c08291a` |
| 70000 | 70000000003 | 6995489559 | `91da4f0be6ccd649af86fb3b62d29361` | `b7cad512e5b329a25dbedbec4c08291a` |
| 72000 | 72000127310 | 7237576455 | `9639a4bc219bfa251073c80046a87fb0` | `67183024576d24a3c6ab25436493e1a7` |
| 75000 | 75000000003 | 7537384060 | `bdeabc3b3fc76a0c7f79c13a0563d4a0` | `60e36f04af7dd3009f6a37f1a9beb08a` |
| 80000 | 80000000003 | 7990745947 | `17114ef67a705361ab4685a653736a99` | `21647927bef0834bf9d1ac6ed57baa84` |

The commit before #2932's change (fde99c0c, XXH3-128
`a9e04a5e52eca9f74ec8d76a79fab936`) gives the same at every stop:
pictures, instruction counts and named answers. It waits for the raster threads 1,525 times by 80 s
(`video.voodoo.drains`), the branch twice.
