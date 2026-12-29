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

### Results

One run of each build from power-on, setup `voodoo3`: main at 81bf65ae3
and #5093 at d3d48d3b4. The pictures' hashes are the XXH3-128 of the
runner's PNG files. The emulated times, the instructions and the named
answers are the same in both, and so are the pictures up to the end of
loading. In the match only the objects above differ.

| Stop (ms) | Instructions | Picture, main | Picture, #5093 |
|---|---|---|---|
| 15000 | 2021007433 | `4c662b56d9e8bb5751e80388f2964eb5` | the same |
| 24000 | 2483010658 | `d42471341b6181cc6764e350d3df1b2a` | the same |
| 36000 | 2671970712 | `cb415be2f980762d753d8c71553971e6` | the same |
| 41000 | 2692847308 | `2d551d1ef08ba8ca76d8403c1f27538a` | the same |
| 50000 | 3089582734 | `f3440676485351ee7348fab7d9f79db2` | the same |
| 55000 | 3151969289 | `d081fbf53657df9a88b2d710027a7167` | the same |
| 71000 | 10507307708 | `4afbb29d1548dd4314baffded532871d` | the same |
| 73000 | 10658520684 | `33d5284acdff063b11433ea5996ffac4` | `6fc8e3eeca1b8464d29f43dfb9ba9eb7` |
| 75000 | 10800140927 | `7c83e88ec087cbc054bf827a0438c061` | `82769e471b5aa17fc64d0e306aace0e2` |
| 77000 | 10908903455 | `1caf806032317d8ebe48d49d1ab7333f` | `248f1dedf296165e8f6517508e4168d1` |
| 79000 | 11019755756 | `4bde74d0c3a2e51a8f10ad257aecb790` | `5124e194e2be94cfe1a628a76a48fcbe` |
| 81000 | 11166058460 | `364748adbb011cd63f8b43a85a0244b0` | `7b78898acdf95bb904384780a632905b` |
| 83000 | 11331680697 | `187839ff9ed0123c86622d88fa425f5c` | `3d3dd41581b14186791024bcbb298338` |
| 85000 | 11512774165 | `be1b5ec6b2f9c474fef54276273cf903` | `e5c7782dfb1f469b59a76add75488cc0` |
| 87000 | 11702639713 | `3693ba23e9ff34e4952ae19280d0748b` | `22a87618de83129fb71f30ffc6cb6261` |
| 89000 | 11886378102 | `13a88d671938e0d44a1909e9b46d7a12` | `d4bf7dd5d32caed84e064855232f7c69` |
| 91000 | 12064466983 | `8f19fbe289bdd34b62e9dd7e946bbb20` | `852746a005b408e180b822f94e910da5` |
| 93000 | 12239857634 | `ff286d2a30d26a38fbcd5d7d8ef5192e` | `683460807d25cbf9659c77a8ddd801ce` |
| 95000 | 12422776959 | `898de392454e3fa193d60408c2de13af` | `c1787ab71c7b767f473c999193c3bb47` |
