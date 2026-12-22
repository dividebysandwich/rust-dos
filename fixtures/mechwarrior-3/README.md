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
  starts by `cockpit`. From `quiet` the 'Mech turns to the enemies,
  targets the nearest one and walks. At `crest` it stops, with the
  enemies about 300 m away in front of it, and fires until `fight-8`. On
  the Voodoo3 one enemy is destroyed by `fight-4` and another by
  `fight-6`. On the ToadForce the fight goes another way: one enemy is
  destroyed by `fight-4`, and the player's 'Mech is down at the end.
- **Setups:** `voodoo3` and `toadforce` draw in software, the same on
  every host. `voodoo3-opengl` and `toadforce-opengl` draw on the host's
  GPU, as in play, and are the ones to profile. The pictures waited for
  are 2D ones, the same on both renderers.
- **What it reaches:** a fight at 640x480 through Direct3D, with eight
  'Mechs. The game locks each finished frame and blends its compass and
  crosshair into it. On a Voodoo3 with OpenGL, main then draws the whole
  fight in software too, so that these reads don't wait for the GPU
  (#4962): the read backs all come by `cockpit`.
- **Limits:** the game acts on the pixels it reads, so where those come
  from OpenGL the instructions can differ from the software setups' and
  between two GPUs, as `toadforce-opengl`'s do in the fight. The menus'
  small text lacks its thin strokes (#4956), and the film before the menu
  doesn't play (#4829). From the map on, the input comes at fixed times,
  since the pictures move.

### Results

Build: main at b80ed71ac. One run of each setup, from power-on without the
state cache.

`voodoo3`:

| Stop | Emulated time (ns) | Instructions | Picture | Flips | Triangles |
|---|---|---|---|---|---|
| `menu` | 6737107390 | 861056484 | `13125462ae8ed83eede7d408081c834e` | 65 | 0 |
| `pilot` | 7512907376 | 883751532 | `6da99061eafbb8e4b06c740bfd60a79b` | 110 | 0 |
| `pilot-name` | 7961037170 | 903045437 | `f14f3d14ef9c13d02cf76e3f5c8020eb` | 135 | 0 |
| `instant-action` | 8789171850 | 929240487 | `ee0b9db8e6ec40d63f743c8209336ba7` | 183 | 0 |
| `mechs` | 14694918670 | 1014397389 | `914f3c0d0364c7eef8a9b9e7a88590af` | 537 | 0 |
| `map` | 22401503610 | 1492886528 | `f3187c58b3a2d324ea9ec4e8e79efae1` | 880 | 0 |
| `cockpit` | 34401000003 | 2865557981 | `fab3835b1bb772776c4903899671f3c9` | 1280 | 300345 |
| `quiet` | 38401000003 | 3445035871 | `4f199fbf919a6508959d9cccf32c859e` | 1394 | 437159 |
| `walk` | 44401000003 | 4315650174 | `858b9b5d2b92e51a79c1701fd0bc571d` | 1550 | 695924 |
| `crest` | 51401000003 | 5331745875 | `3c81828e539ff0ba50becc4515b78232` | 1728 | 967066 |
| `fight-1` | 58401000003 | 6350532643 | `e1e165bea2fb2ac84ab0ebefea79ee66` | 1894 | 1239550 |
| `fight-2` | 65401000003 | 7369737762 | `75762a819d7046859de84ef9d63db45b` | 2056 | 1538745 |
| `fight-3` | 72401000003 | 8392397741 | `5407f9f593cbf07ead83a4093c6cbd38` | 2200 | 1806986 |
| `fight-4` | 79401000003 | 9412721356 | `53d63a21fe5b7eee70d39be66dc93e5d` | 2362 | 2110930 |
| `fight-5` | 86401000003 | 10430398330 | `403c53d05b6122589b57dc382c719d8c` | 2540 | 2415845 |
| `fight-6` | 93401000003 | 11449862375 | `a9cd2e7263def6bfe90fc8265c06ac9e` | 2705 | 2716624 |
| `fight-7` | 100401000003 | 12465816948 | `f853ee55360d2e286c9c329a0256b816` | 2887 | 3073537 |
| `fight-8` | 107401000003 | 13485531102 | `5c941ea05db7db9c1c0a87ab0c55c77e` | 3049 | 3395022 |

`toadforce`:

| Stop | Emulated time (ns) | Instructions | Picture | Flips | Primitives |
|---|---|---|---|---|---|
| `menu` | 6747270970 | 861244368 | `13125462ae8ed83eede7d408081c834e` | 66 | 0 |
| `pilot` | 7522618376 | 883939418 | `6da99061eafbb8e4b06c740bfd60a79b` | 111 | 0 |
| `pilot-name` | 7970748170 | 903233323 | `f14f3d14ef9c13d02cf76e3f5c8020eb` | 136 | 0 |
| `instant-action` | 8797350823 | 929428361 | `ee0b9db8e6ec40d63f743c8209336ba7` | 184 | 0 |
| `mechs` | 14697386863 | 1014590257 | `914f3c0d0364c7eef8a9b9e7a88590af` | 538 | 0 |
| `map` | 22363184230 | 1492351079 | `f3187c58b3a2d324ea9ec4e8e79efae1` | 879 | 0 |
| `cockpit` | 34356000296 | 2864583354 | `1cc890d73d11449e4f6823050c290a51` | 1278 | 299925 |
| `quiet` | 38356000003 | 3443949086 | `279670e47bbaac5b61c711b8670236ad` | 1393 | 436328 |
| `walk` | 44356000003 | 4314095528 | `752046bc2b8f6bf253983e10ebe145fc` | 1552 | 682946 |
| `crest` | 51356000003 | 5329866066 | `3678f931007c6fec2780c111a31aaead` | 1730 | 945583 |
| `fight-1` | 58356000003 | 6346663410 | `fbe67c276b786e2d7cfae644ab44c55e` | 1906 | 1215389 |
| `fight-2` | 65356000136 | 7365014838 | `3b2023d3883a63cbdca39876cca1c373` | 2075 | 1512106 |
| `fight-3` | 72356000003 | 8388102509 | `2a6eede15471109825df74b10be70852` | 2218 | 1772564 |
| `fight-4` | 79356000003 | 9408581306 | `acae8b39d7b908bbf22c740c202adf8e` | 2375 | 2056457 |
| `fight-5` | 86356000003 | 10426306679 | `2890c7bc2b9134d7bd96399b504079b7` | 2546 | 2341895 |
| `fight-6` | 93356000003 | 11443703754 | `28c2cfa37a35f7128ab24f6892b7f9d6` | 2719 | 2624233 |
| `fight-7` | 100356000003 | 12463964334 | `9bc68900247adf0300458781e4db8d39` | 2875 | 2878973 |
| `fight-8` | 107356000003 | 13488248280 | `c0d6c2ebc6f0030375c8de5f902e089a` | 3009 | 3070667 |

`voodoo3-opengl`, on a GeForce RTX 4080. Its pictures are the GPU's, so
no hashes are given:

| Stop | Emulated time (ns) | Instructions | Flips | Triangles | Left to the GPU | Read backs |
|---|---|---|---|---|---|---|
| `menu` | 6737107390 | 861056484 | 65 | 0 | 0 | 0 |
| `pilot` | 7512907376 | 883751532 | 110 | 0 | 0 | 0 |
| `pilot-name` | 7961037170 | 903045437 | 135 | 0 | 0 | 0 |
| `instant-action` | 8789171850 | 929240487 | 183 | 0 | 0 | 0 |
| `mechs` | 14694918670 | 1014397389 | 537 | 0 | 0 | 0 |
| `map` | 22401503610 | 1492886528 | 880 | 0 | 0 | 0 |
| `cockpit` | 34401000003 | 2865557981 | 1280 | 300345 | 8 | 720 |
| `quiet` | 38401000003 | 3445035871 | 1394 | 437159 | 8 | 720 |
| `walk` | 44401000003 | 4315650174 | 1550 | 695924 | 8 | 720 |
| `crest` | 51401000003 | 5331745875 | 1728 | 967066 | 8 | 720 |
| `fight-1` | 58401000003 | 6350532643 | 1894 | 1239550 | 8 | 720 |
| `fight-2` | 65401000003 | 7369737762 | 2056 | 1538745 | 8 | 720 |
| `fight-3` | 72401000003 | 8392397741 | 2200 | 1806986 | 8 | 720 |
| `fight-4` | 79401000003 | 9412721356 | 2362 | 2110930 | 8 | 720 |
| `fight-5` | 86401000003 | 10430398330 | 2540 | 2415845 | 8 | 720 |
| `fight-6` | 93401000003 | 11449862375 | 2705 | 2716624 | 8 | 720 |
| `fight-7` | 100401000003 | 12465816948 | 2887 | 3073537 | 8 | 720 |
| `fight-8` | 107401000003 | 13485531102 | 3049 | 3395022 | 8 | 720 |

`toadforce-opengl`, on the same card:

| Stop | Emulated time (ns) | Instructions | Flips | Primitives |
|---|---|---|---|---|
| `menu` | 6747270970 | 861244368 | 66 | 0 |
| `pilot` | 7522618376 | 883939418 | 111 | 0 |
| `pilot-name` | 7970748170 | 903233323 | 136 | 0 |
| `instant-action` | 8797350823 | 929428361 | 184 | 0 |
| `mechs` | 14697386863 | 1014590257 | 538 | 0 |
| `map` | 22363184230 | 1492351079 | 879 | 0 |
| `cockpit` | 34356000296 | 2864583354 | 1278 | 299925 |
| `quiet` | 38356000003 | 3443949086 | 1393 | 436328 |
| `walk` | 44356000003 | 4314095528 | 1552 | 682946 |
| `crest` | 51356000003 | 5329866066 | 1730 | 945583 |
| `fight-1` | 58356000003 | 6346663410 | 1906 | 1215389 |
| `fight-2` | 65356000083 | 7365014830 | 2075 | 1512106 |
| `fight-3` | 72356000003 | 8388102509 | 2218 | 1772564 |
| `fight-4` | 79356000003 | 9408581306 | 2375 | 2056457 |
| `fight-5` | 86356000003 | 10426306679 | 2546 | 2341899 |
| `fight-6` | 93356000003 | 11443703754 | 2719 | 2624237 |
| `fight-7` | 100356000003 | 12463964334 | 2875 | 2878977 |
| `fight-8` | 107356000003 | 13488400801 | 3008 | 3070101 |
