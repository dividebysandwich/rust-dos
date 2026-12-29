# Flying Heroes

## Release and setup

Take 2's Flying Heroes of 2000, UK English, from its CD, with the
publisher's patch 1.10 for the UK release. `files.json` gives the
XXH3-128 of the loader `FH.EXE`, the game `FH.ICD`, its data files, its
settings `fh.cfg`, the install's `REGISTRY.REG`, and of the disc's cue
sheet and image.

- `--arg game=DIR` is the folder that is C: in the machine, with the
  install under `Program Files` and the install's `REGISTRY.REG`. It has
  no pilot yet: `files.json` refuses a folder with a `pilots.dat`.
- `--arg disc=FILE` is a cue sheet beside the disc's raw image (2352
  bytes a sector), which is D:. The game checks its disc for about 10 s
  before its launcher shows.

## Scene: mountains

    python fixtures/run.py fixtures/flying-heroes/mountains.plan.json \
        --setup voodoo3 --exe RUST-DOS --work WORK --name NAME \
        --arg game=DIR --arg disc=FILE

- **What it runs:** `FH.EXE` from power-on: "Singleplayer game" in the
  launcher, Escape twice for the films, a new pilot with the name the
  game offers, and a single match against one opponent on the map
  Mountains. The match starts at 71 s of emulated time, and from 73 s
  there is a picture every 2 s, with the mouse turning the player between
  them.
- **Pointer:** the game's menus take the mouse's relative moves and go
  two pixels for one, so each click is a row of small moves from the
  last place.
- **Setups:** `voodoo3.conf` and `toadforce.conf`, the built-in Windows
  98 SE, `pentium_ii`, 128 MB, C: with an overlay, 500000 cycles, both
  cards drawn in software. They differ only in `machine`.
- **What it shows:** objects that the game puts through Direct3D 7's
  `ProcessVertices` with `D3DVOP_CLIP` and `D3DVOP_TRANSFORM`, some with
  `D3DVOP_LIGHT` too (operations 5 and 405), into a buffer of XYZRHW,
  DIFFUSE, SPECULAR and TEX2, and then draws with fog on: the chest on the
  bridge at the lower left, a barrel under a parachute and others. A card
  takes the fog of such vertices from their specular color's alpha.
- **The cycles matter:** the game picks its level of detail by the speed
  it measures at the start, and draws these objects in the plain way at
  a low one. At 300000 cycles it does so, and no draw has the buffer's
  format. `--trace-3d` shows it as
  `fvf=XYZRHW|DIFFUSE|SPECULAR|TEX2`.
