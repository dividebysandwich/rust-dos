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

    python fixtures/run.py fixtures/streets-of-simcity/drive.plan.json \
        --setup voodoo3gl --exe RUST-DOS --work WORK --name NAME \
        --arg game=DIR --arg disc=FILE

- **What it runs:** `STREETS.EXE` from power-on into the first drive
  of a new career. At 100 s it clicks the main menu's new game, at
  110 s types a name and confirms it, at 125 s picks the first
  mission, at 130 s leaves the garage, and at 140 s holds the
  accelerator for 20 s. The stops with pictures are at 20 and 60 s
  (intro), 100 s (menu), 110 s (name), 125 s (missions), 130 s
  (garage), 140 s (the drive's start) and every 5 s to 170 s while
  the car drives.
- **Setups:** `voodoo3`, as the menu scene's, drawn in software; and
  `voodoo3gl`, the same with `renderer=opengl`, where the OpenGL
  renderer records the card's drawing in a deterministic run too
  (`video.voodoo.opengl` is true at every stop). The pictures of both
  come from the card's own rasterizer, and the drawing reads nothing
  back from the GPU (`video.voodoo.gpu_read_backs` stays 0). 150000
  cycles, from 1999-06-01 12:00:00.
- **What it reaches:** the drive draws its 3D view with Direct3D on
  the Voodoo3 and its dashboard with writes to the linear frame buffer
  through the pixel pipeline, about 200 frames in the first 5 s of
  driving (`activity.flips`).
- **Limits:** the inputs are at fixed times, so a build that loads the
  game faster or slower can click another screen. Record waits for the
  menus before comparing such a build.

### Results

Build: main at dd5c8f0d1, with the runner at dd5c8f0d1, setup
`voodoo3gl`. One run from power-on.

| Stop (ms) | Emulated time (ns) | Instructions | Picture | Named answers |
|---|---|---|---|---|
| 20000 | 20000000003 | 2907288672 | `b9070d5062b799157fa8a6c321c67c6c` | `0c7f48591788c1a0f661044114c4e9d1` |
| 60000 | 60000000003 | 8748243771 | `1aa7a6ec998c916a44b0e3d0fc365a01` | `0c7f48591788c1a0f661044114c4e9d1` |
| 100000 | 100005281036 | 12042003743 | `b9a04c3ad086938f0ffb941f0b81f8c0` | `0c7f48591788c1a0f661044114c4e9d1` |
| 110000 | 110003832496 | 12045138081 | `48e6879d26e538d590c9bf5ca0ecfe01` | `0c7f48591788c1a0f661044114c4e9d1` |
| 125000 | 125001655450 | 12431338671 | `fec2f8ffefa08280301198656acb60a2` | `0c7f48591788c1a0f661044114c4e9d1` |
| 130000 | 130005669243 | 12941579357 | `7be445830075498261e5382f8267dd50` | `0c7f48591788c1a0f661044114c4e9d1` |
| 140000 | 140000000003 | 14076809362 | `c143a7d958c23690ff6c4db102508fdf` | `f5935f1b69423c2170a46e9933b5841b` |
| 145000 | 145000000003 | 14749173687 | `b6ec7add9e1661e654813fce0da52637` | `54ac9cb13f6bb1d67423fd2d0e60b9dd` |
| 150000 | 150007029863 | 15191755405 | `ebbdc3da8e2b1834881af09aa9fb8b71` | `66c252ed5aee4139616fe374f43a3eaf` |
| 155000 | 155000001370 | 15543993558 | `084b23d1d963efc2cfb7ca6c67d86685` | `2ebe5a3eda00aac166135438248376f2` |
| 160000 | 160000000003 | 15951610334 | `53aa573f539b5647138442980b9d8787` | `92184ec897149655ee952a7f302582d5` |
| 165000 | 165004507196 | 16527081692 | `df9e498602e7dc77b6756ce9e847fa2b` | `a2e7126554cfd7d5ceef576cb90a4937` |
| 170000 | 170009227350 | 17016589613 | `19f50df6b210ab85a088c0a799286c6f` | `7bc765353b9703889787123fcb4c9cb5` |
