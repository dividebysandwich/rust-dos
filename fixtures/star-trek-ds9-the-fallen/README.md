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
  (`GameRenderDevice=D3DDrv.D3DRenderDevice`) in 32 bits
  (`FullscreenColorBits=32`), which the game draws at 1024x768x32 on
  this desktop. The Voodoo3 draws 16 bits, so the Direct3D HAL draws
  through a 16-bit shadow of the 32-bit target
  (`src/win32/ddraw/d3d/shadow.rs`).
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
  station from 60 s on. The card counts 197,173 triangles by 60 s and
  900,052 by 120 s (`video.voodoo.triangles`).
- **Limits:** with `opengl`, the host's GPU draws, so its pictures
  compare only between runs on one host. Builds before #PRNUM drew the
  card in software beside it, with `gpu_only_jobs` and `gpu_read_backs`
  0, and the results below, pictures included, are of such builds.

### Results

Build: 24e26fba4 (#3136), setup `opengl`. One run of main at 8e5d5402f
gave the same results.

| Stop (ms) | Emulated time (ns) | Instructions | Picture | Named answers |
|---|---|---|---|---|
| 30000 | 30000000003 | 4422770573 | `b3ec41d392e60b2353e3ee26c416ce32` | `39136a82f7ebc909fdda9540cf96f5d8` |
| 45000 | 45000181503 | 6646576397 | `9d9300f1bef1aac6955c0442567faf9a` | `eb101f48882769648d75f0c2ac63bfe3` |
| 60000 | 60000000003 | 8770159373 | `ad0caebbc0109bb2eaca46b02841266c` | `94df0d5ef34f48352ca927b5da177506` |
| 75000 | 75000000003 | 10880367903 | `ed43b2fb7c4341d804675c0023bfd3ed` | `f93b890f8d317c80b0c6fac415af17ae` |
| 90000 | 90000000003 | 13014432062 | `f56e816c059cc75f5fe4e59c2765a498` | `652ee43c1779cfa366bcaee92ffc0929` |
| 105000 | 105000000003 | 15143767610 | `12335cb2fa349c052d3109905009a3f5` | `5007fd8fd285e38cfc87792fd041d80c` |
| 120000 | 120000000003 | 17288003750 | `af21a33028595070f5385ed735514566` | `46cbcf2283d922bacd23f93042343e6d` |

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

Build: e13d91ba6 (#3136), setup `opengl`. One run of main at 8e5d5402f
gave the same results.

| Stop (ms) | Emulated time (ns) | Instructions | Picture | Named answers |
|---|---|---|---|---|
| 120000 | 120000000003 | 17288003750 | `af21a33028595070f5385ed735514566` | `46cbcf2283d922bacd23f93042343e6d` |
| 135000 | 135000000003 | 19450451671 | `a6121eee9fe2915c6fc6286c5407e80e` | `a0f7499298168bb9291373b318fb9fd3` |
| 148000 | 148000434156 | 20981420021 | `ff594fdd4d29717163ec44c90dad11fb` | `2ea685179a9ab590a8d97e85bdb2b5b4` |
| 152000 | 152000000003 | 21463312696 | `99e17fb59fe9dc311df51bd8ce0d5c01` | `e45e4924a9e3672ceab1cbcc2f7a0f4f` |
| 156000 | 156000000003 | 21945781172 | `b522b2a0f8004f9e3f00d2a32acb9cb2` | `0229b117e94f6a6456d57f31aa9e5ead` |
| 175000 | 175000000003 | 24707750697 | `f1aec7728c243bb602f578962edca0b4` | `fdb69209db330e7d5b98136ae9cb26a5` |
| 215000 | 215000000003 | 30475598097 | `c92c2f81ba0f63fb099c3864d4466491` | `bc63118773c5a86300bd21a694caa4be` |
| 235000 | 235000000003 | 33307706019 | `c2fa1d52f4598a9d6ae56a484f9b1ea6` | `f38b7cbe1a8476a13d42b83674dc0286` |
| 255000 | 255000000003 | 36139432031 | `20b574b63bc4bc363f1d16bcba28703c` | `25c7649f1e7b9a05fd692ca01cfd9a9d` |
