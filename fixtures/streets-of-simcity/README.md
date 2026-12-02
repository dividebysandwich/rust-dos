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
