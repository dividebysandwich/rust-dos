# Star Trek: Deep Space Nine: The Fallen (2000)

## Release and setup

The English Windows 95 CD. The game's exact version is unknown. The
XXH3-128 of the program, of the engine's libraries that draw, and of
the disc image are in `files.json`. Nothing else in the install is, so
another install can give other results.

- `--arg game=DIR` is the folder that the install is in: C: in the
  machine, with `Program Files\DS9TheFallen` in it, as the CD's setup
  laid it out, and the install's registry, `C:\REGISTRY.REG`, which
  the built-in Windows reads. Neither is in this repository, and
  `files.json` has no hash for the registry.
- The install's `System\DS9.ini` picks Direct3D
  (`GameRenderDevice=D3DDrv.D3DRenderDevice`), and in
  `[WinDrv.WindowsClient]` 1024x768 (`FullscreenViewportX=1024`,
  `FullscreenViewportY=768`) in 32 bits (`FullscreenColorBits=32`). At
  1280x1024 in 32 bits, the game's three screen buffers and its depth
  buffer need more than the Voodoo3's 16 MB, and it goes on in a window.
- The Voodoo3 draws 16 bits, so the Direct3D HAL draws through a 16-bit
  shadow of the 32-bit target (`src/win32/ddraw/d3d/shadow.rs`).
- `--arg disc=FILE` is the game's disc image (`.iso`), which is D:.

## Scene: intro

    python fixtures/run.py \
        fixtures/star-trek-ds9-the-fallen/intro.plan.json \
        --setup opengl --exe RUST-DOS --work WORK --name NAME \
        --arg game=DIR --arg disc=FILE

- **What it runs:** `DS9.EXE`, with no input: its logos and its intro,
  drawn in the engine.
- **Setups:** `game.conf` and `opengl.conf`, the built-in Windows 98 SE
  at 1024x768, a Voodoo3, `pentium_iii`, 512 MB, the install as C:
  with an overlay, and the disc as D:. `opengl.conf` adds
  `renderer=opengl` and `voodoo_scale=2`, checked at every stop with
  `video.voodoo.opengl`; `game` checks that the card is drawn in
  software. 150000 cycles, from 2000-06-01 12:00:00.
- **What it reaches:** the Collective Studios logo at 30 s, the intro's
  station from 60 s on. The card counts 202,171 triangles by 60 s and
  903,146 by 120 s (`video.voodoo.triangles`).
- **Limits:** with `opengl`, the host's GPU draws, so its pictures
  compare only between runs on one host.

### Results

Build: the branch of #5507 at 80caaeda8 (XXH3-128 of the program
`6a9f2b9d3a72a1f2ac9b49cae7a75a83`), setup `opengl`. One run.

| Stop (ms) | Emulated time (ns) | Instructions | Picture | Named answers |
|---|---|---|---|---|
| 30000 | 30000000003 | 4422480859 | `894a4a7f2d548d5aca97b23e8eb981ca` | `535d98fec2a9af13c3cf3af5cf415200` |
| 45000 | 45000000003 | 6643541246 | `b63ff9e15a4662989f33a7d3c0c0f779` | `5f3e4726a8f27632abd9341381333eb7` |
| 60000 | 60000000003 | 8762438482 | `b53efb916add36fa672ee9651d6e6b10` | `2264602bb86b2fe79033f0b07453fc66` |
| 75000 | 75000000003 | 10872527535 | `3dd0b4ffa77df469e8a29b485d24bd68` | `b21edb853e7a16606ec15b094a431833` |
| 90000 | 90000000003 | 12989092262 | `879dcb2d7a6ea207ca0c79aca5bd2b7c` | `e0c36f4cc2b25839dc4717d75831d0cf` |
| 105000 | 105000000003 | 15116894293 | `1b2a582fb33e392725e5e3a7f7c9b9f1` | `c8678a66d488c7fc88fdae985467e2cd` |
| 120000 | 120000000003 | 17253841125 | `2c5486dc25e6ee70399c3617e0853b1b` | `135619256e3cd7c53d82434eb9748970` |

## Scene: level

    python fixtures/run.py \
        fixtures/star-trek-ds9-the-fallen/level.plan.json \
        --setup opengl --exe RUST-DOS --work WORK --name NAME \
        --arg game=DIR --arg disc=FILE

- **What it runs:** the intro as in `intro`, then a new game as Captain
  Sisko: Esc at 120 s leaves the intro, Esc at 135 s the credits, a
  click on New Game at 148 s and Enter at 152 s open its menu, Enter at
  156 s picks Play Game, and Esc at 175 s leaves the opening film.
- **Setups:** as in `intro`.
- **What it reaches:** the first level, Sisko standing in the station,
  from 215 s on, drawn in the engine with the status panel.
- **Limits:** as in `intro`. The stops are at fixed times: the input
  goes in at the moments the game was seen to take it, so another
  build that runs the game differently before 215 s can miss the menu.

### Results

Build: as in `intro`, setup `opengl`. One run.

| Stop (ms) | Emulated time (ns) | Instructions | Picture | Named answers |
|---|---|---|---|---|
| 120000 | 120000000003 | 17253841125 | `2c5486dc25e6ee70399c3617e0853b1b` | `135619256e3cd7c53d82434eb9748970` |
| 135000 | 135000000003 | 19418325075 | `cffa5fc9e57dece75123134fdcdba628` | `fb7e0cdbec937a8e0f3fa523313e2445` |
| 148000 | 148000000003 | 20928486609 | `76967d5749bc38beee075beb12959eca` | `b740b763249c66b2f7ffada8c8709d64` |
| 152000 | 152000000003 | 21404920604 | `45990d4e2533b1030421c8d4772b7ac4` | `7b31f50c80bc2f3c23c8872f806a67cf` |
| 156000 | 156000445650 | 21878872616 | `e93031d00ebfe1bbdea67edeec2ce478` | `891915df6f1ff28e5a5de7427603852f` |
| 175000 | 175000000003 | 24643738031 | `38c2475bb8570ba1b78c86502ecfe2be` | `d73d5caf3e650860a4518a008f233836` |
| 215000 | 215000000003 | 30405160588 | `1ff64cfb7a49d4315cb404b4fed718ce` | `2ecef839e4461e855da4d0fd34207b97` |
| 235000 | 235000000003 | 33227960428 | `bc83d290f166cb43761019fd3ceaaab1` | `60a2aecfbbf2122ecdc58cd62a0c524d` |
| 255000 | 255000000003 | 36052325733 | `39b796dcb8f81b66b63917c358369240` | `bda8be296d173967025a0a7f5a83102c` |
