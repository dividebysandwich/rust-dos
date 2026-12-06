# Demolition Racer (1999)

## Release and setup

Demolition Racer (Pitbull Syndicate / Infogrames), the European CD (En,
Fr, De, Es, It), installed with the disc's own setup on the built-in
Windows 98 SE (Typical, no DirectX 7.0a). The game's exact version is
unknown, and no patch is applied. The setup of the Windows Media Audio
runtime that the game installs fails on the built-in Windows, so its
files (`wmaudsdk.dll`, `msaud32.acm`, `DRMClien.dll`, `asfsipc.dll`,
`DrmStor.dll`, `strmdll.dll`) were put in `WINDOWS\SYSTEM` by hand and
its ACM driver's key added to the install's `REGISTRY.REG`. In the
game's properties dialog, 800x600 and fog were chosen, and the install
has one player profile (`players\player00.sav`).

The XXH3-128 of the program, of the film library `binkw32.dll`, of the
player profile, of the runtime's files, of `REGISTRY.REG` and of the
disc image are in `files.json`. Nothing else in the install is, so
another install can give other results.

- `--arg game=DIR` is the folder that the install is in: C: in the
  machine, with `Program Files\Infogrames\Demolition Racer`, the
  runtime's files in `WINDOWS\SYSTEM` and `REGISTRY.REG` in it.
- `--arg disc=FILE` is the game's CUE sheet, with its BIN beside it,
  which is D:.

## Scene: race

    python fixtures/run.py \
        fixtures/demolition-racer/race.plan.json \
        --setup opengl --exe RUST-DOS --work WORK --name NAME \
        --arg game=DIR --arg disc=FILE

- **What it runs:** `DR.exe`, from power-on to the first seconds of a
  single race. The game opens its properties dialog first: a wait for
  the program's code just before it (the code after its call of
  `ShowCursor`, at 0040B068) and Enter 2 s later close it. Then three
  films play from the CD (Infogrames, Pitbull Syndicate, the intro):
  Esc at 28 s skips the second and Esc at 40 s the third, and Esc at
  46 s leaves the legal screen. A wait for the main menu's first frame
  (the code after its keyboard read, at 0040A679) times the menus:
  Enter 5, 10, 15, 22, 27 and 33 s after it picks Single Race, the
  player's name, the game, the circuit (USS Demolition), the car, and
  Race in the car's menu. A wait for the race's first drawing (the code
  after its first `DrawIndexedPrimitiveVB`, at 00402837) times the
  race's pictures, 2, 7, 15 and 25 s after it, with no input: the
  start lights, then the other cars driving off.
- **Setup:** `opengl.conf`, the built-in Windows 98 SE, a Voodoo3 drawn
  with OpenGL, `pentium_ii`, 128 MB, the install as C: with an overlay,
  and the disc as D:. 60000 cycles, from 1999-11-01 12:00:00. The
  renderer is checked, and the Voodoo's counters saved, at every stop.
- **What it reaches:** Direct3D 7 on the Voodoo3: the menus' 3D
  backgrounds and car, the loading screen and the race at 800x600, with
  the GPU's read-backs counted in the answers (`gpu_read_backs`,
  `gpu_partial_reads`, `gpu_read_rows`).
- **Limits:** the films' Esc and the legal screen's Esc are at fixed
  times: a film takes Esc whenever it plays, and the legal screen waits
  for a key, so they land in the same place unless a build is many
  seconds faster or slower there. The waits are on the game's code, so a
  build where the game takes another path doesn't meet them, and the
  run ends as incomplete. A `wait_address` that stays queued for long
  changes how this game runs (#3327), so the plan keeps its waits
  short: changing where they are changes the results.

### Results

RESULTS
