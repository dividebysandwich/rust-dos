# MechWarrior 3 (1999)

## Release and setup

The USA CD (MicroProse, version 1.00; `Mech3.exe` has the file version
1.0.0.8), installed with its own setup on the built-in Windows 98 SE.
No patch is installed, and none was found on the disc or in the patches
bucket. `files.json` has the XXH3-128 of `Mech3.exe`, `Mech3Msg.dll`,
`Uninst.dll`, the install's `REGISTRY.REG`, and the disc's CUE sheet and
tracks.

- `--arg game=DIR` is the installed C: drive's folder, with
  `MicroProse\MechWarrior3` and `REGISTRY.REG`, and no pilot. It is C:
  in the machine, with an overlay.
- `--arg disc=FILE` is the disc's CUE sheet, which is D:, with its audio
  tracks.

## Scene: Big Lake

    python fixtures/run.py \
        fixtures/mechwarrior-3/big-lake-voodoo3.plan.json \
        --setup voodoo3 --exe RUST-DOS --work WORK --name NAME \
        --arg game=DIR --arg disc=FILE

`big-lake-toadforce.plan.json` is the same scene for the two ToadForce
setups. The built-in Windows 98 SE at 800x600 in 16 bits, `pentium_ii`,
128 MB, 150000 cycles, from 1999-06-01 12:00:00.

- **What it runs:** `MECH3.EXE` from power-on. At the menu, a pilot named
  A, then Instant Action: Big Lake, Battle, the player and three
  lancemates against four enemies, all of them Annihilators. The mission
  starts by `cockpit`. From `quiet` the 'Mech turns right for a moment,
  and from `turned` it fires for a minute. The enemies are in the fight
  at `fight-1` and `fight-2`.
- **Setups:** `voodoo3` and `toadforce` draw in software, the same on
  every host. `voodoo3-opengl` and `toadforce-opengl` draw on the host's
  GPU, as in play, and are the ones to profile. The pictures waited for
  are 2D ones, the same on both renderers.
- **What it reaches:** a fight at 640x480 through Direct3D, with eight
  'Mechs. The game locks each finished frame and blends its compass and
  crosshair into it, which on a Voodoo3 with OpenGL reads the frame back
  from the GPU.
- **Limits:** the game acts on the pixels it reads, so where those come
  from OpenGL the instructions can differ from the software setups' and
  between two GPUs, as `toadforce-opengl`'s do in the fight. The menus'
  small text lacks its thin strokes (#4956).

### Results

Build: main at b80ed71ac. One run of each setup, from power-on without the
state cache.

`voodoo3`:

| Stop | Emulated time (ns) | Instructions | Picture | Flips | Triangles |
|---|---|---|---|---|---|
| `menu` | 6737107390 | 861056484 | `13125462ae8ed83eede7d408081c834e` | 65 | 0 |
| `pilot` | 9737000003 | 979683247 | `6da99061eafbb8e4b06c740bfd60a79b` | 235 | 0 |
| `instant-action` | 14744788850 | 1091513122 | `ee0b9db8e6ec40d63f743c8209336ba7` | 529 | 0 |
| `mechs` | 23737000010 | 1223766842 | `914f3c0d0364c7eef8a9b9e7a88590af` | 1068 | 0 |
| `map` | 39737000010 | 1783580517 | `f3187c58b3a2d324ea9ec4e8e79efae1` | 1908 | 0 |
| `cockpit` | 51737000003 | 3156695337 | `e5945fbe23d55d33adeb83fdea317062` | 2308 | 300339 |
| `quiet` | 61737000003 | 4604318009 | `528335aff637c317674394de13e3481d` | 2600 | 649622 |
| `turned` | 71737000003 | 6052700787 | `8f1d2c46522d63d04e113a2ca7998c5b` | 2888 | 1025221 |
| `fight-1` | 101737000003 | 10416107947 | `88fdcb5e5fb55cf826d6d90c28b8f1f0` | 3651 | 2131629 |
| `fight-2` | 131737000003 | 14781363407 | `6aee8696133a5268958545dd857af73f` | 4393 | 3248054 |

`toadforce`:

| Stop | Emulated time (ns) | Instructions | Picture | Flips | Primitives |
|---|---|---|---|---|---|
| `menu` | 6747270970 | 861244368 | `13125462ae8ed83eede7d408081c834e` | 66 | 0 |
| `pilot` | 9741637223 | 979281029 | `6da99061eafbb8e4b06c740bfd60a79b` | 235 | 0 |
| `instant-action` | 14747207590 | 1091701046 | `ee0b9db8e6ec40d63f743c8209336ba7` | 530 | 0 |
| `mechs` | 23747168870 | 1224251818 | `914f3c0d0364c7eef8a9b9e7a88590af` | 1070 | 0 |
| `map` | 39746098150 | 1783919996 | `f3187c58b3a2d324ea9ec4e8e79efae1` | 1911 | 0 |
| `cockpit` | 51736000003 | 3157911946 | `87fe20fbbf0114bc5889475cb2f50983` | 2310 | 299925 |
| `quiet` | 61736000003 | 4605533646 | `9eb60db44bbd18a9bc90fd35ef80f0f3` | 2602 | 649197 |
| `turned` | 71736000003 | 6053923608 | `e06de5e713b346bf99772a5894f542ae` | 2890 | 1024398 |
| `fight-1` | 101736000003 | 10416540888 | `4698dd76a2d75a2c2ecd3f51200ad1dd` | 3657 | 2135114 |
| `fight-2` | 131736000003 | 14772800424 | `f0b2d9965ffcecebb23ebd7f449514a5` | 4452 | 3305873 |

`voodoo3-opengl`, on a GeForce RTX 4080. Its pictures are the GPU's, so
no hashes are given:

| Stop | Emulated time (ns) | Instructions | Flips | Triangles | Left to the GPU | Read backs |
|---|---|---|---|---|---|---|
| `menu` | 6737107390 | 861056484 | 65 | 0 | 0 | 0 |
| `pilot` | 9737000003 | 979683247 | 235 | 0 | 0 | 0 |
| `instant-action` | 14744788850 | 1091513122 | 529 | 0 | 0 | 0 |
| `mechs` | 23737000010 | 1223766842 | 1068 | 0 | 0 | 0 |
| `map` | 39737000010 | 1783580517 | 1908 | 0 | 0 | 0 |
| `cockpit` | 51737000003 | 3156695337 | 2308 | 300339 | 8 | 717 |
| `quiet` | 61737000003 | 4604318009 | 2600 | 649622 | 8 | 717 |
| `turned` | 71737000003 | 6052700787 | 2888 | 1025221 | 8 | 717 |
| `fight-1` | 101737000003 | 10416107947 | 3651 | 2131629 | 8 | 717 |
| `fight-2` | 131737000003 | 14781363407 | 4393 | 3248054 | 8 | 717 |

`toadforce-opengl`, on the same card:

| Stop | Emulated time (ns) | Instructions | Flips | Primitives |
|---|---|---|---|---|
| `menu` | 6747270970 | 861244368 | 66 | 0 |
| `pilot` | 9741637223 | 979281029 | 235 | 0 |
| `instant-action` | 14747207590 | 1091701046 | 530 | 0 |
| `mechs` | 23747168870 | 1224251818 | 1070 | 0 |
| `map` | 39746098150 | 1783919996 | 1911 | 0 |
| `cockpit` | 51736000003 | 3157911946 | 2310 | 299925 |
| `quiet` | 61736000003 | 4605533646 | 2602 | 649197 |
| `turned` | 71736000003 | 6053923608 | 2890 | 1024398 |
| `fight-1` | 101736000003 | 10421159598 | 3629 | 2080612 |
| `fight-2` | 131736000170 | 14787904450 | 4364 | 3173257 |
