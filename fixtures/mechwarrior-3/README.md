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

- **What it runs:** `MECH3.EXE` from power-on. Escape at 5 s ends the film
  before the menu. There, a pilot named A, then Instant Action: Big Lake,
  Battle, the player and three lancemates against four enemies, all of them
  Annihilators. The mission starts by `cockpit`. From `quiet` the 'Mech
  turns to the enemies, targets the nearest one and walks. At `crest` it
  stops, with the enemies about 300 m away in front of it, and fires until
  `fight-8`. On the Voodoo3 one enemy is destroyed by `fight-3`, and the
  player's 'Mech is knocked over by `fight-8`. On the ToadForce it is
  knocked over by `fight-3` and up again by `fight-4`, where one enemy is
  destroyed.
- **Setups:** `voodoo3` and `toadforce` draw in software, the same on
  every host. `voodoo3-opengl` and `toadforce-opengl` draw on the host's
  GPU, as in play, and are the ones to profile. The pictures waited for
  are 2D ones, the same on both renderers.
- **What it reaches:** a fight at 640x480 through Direct3D, with eight
  'Mechs. The game locks each finished frame and blends its compass and
  crosshair into it. On a Voodoo3 with OpenGL, the GPU alone draws the
  frames, and gets their triangles in batches while the game builds them, so
  that these reads wait less (`gpu_batches`, #4962). Builds before that
  change draw nearly the whole fight in software too.
- **Limits:** the game acts on the pixels it reads, so where those come from
  OpenGL the instructions can differ from the software setups' and between
  two GPUs, as `voodoo3-opengl`'s do in the fight. The menus' small text
  lacks its thin strokes (#4956). From the map on, the input comes at fixed
  times, since the pictures move.
- **The film:** the game opens `intro.avi` on the disc twice at once, for
  its sound and for its pictures. Builds before #5175 refused the second
  open and went straight to the menu. Windows 98 SE doesn't check a CD's
  files for sharing (`fixtures/probe-cd-change`), so it plays there too.

### Results

Build: main at 0dd64c1e0. Two runs of each setup, from power-on without the
state cache, gave the same results.

`voodoo3`:

| Stop | Emulated time (ns) | Instructions | Picture | Flips | Triangles |
|---|---|---|---|---|---|
| `menu` | 6803840710 | 732418833 | `b5da52c0ffc2b87e61c50e42efd5fe3c` | 139 | 0 |
| `pilot` | 7580000003 | 755158448 | `87e853ad95c2258c1cea01cedc0d3adb` | 185 | 0 |
| `pilot-name` | 8010000003 | 773653370 | `56c9e8fd3928a0bf03c173dcb805a5b3` | 209 | 0 |
| `instant-action` | 8827000003 | 799735029 | `8910a341290f6af3000ce575d1eb45a3` | 256 | 0 |
| `mechs` | 14744972223 | 884985140 | `78d538bae4ae4cce835fb597e186b547` | 610 | 0 |
| `map` | 22451555490 | 1363538557 | `b9fb54cdb602f83de8736d455ecd0447` | 953 | 0 |
| `cockpit` | 34451000003 | 2738310608 | `eabc494649d356c1c30a598b6e1b720a` | 1352 | 300334 |
| `quiet` | 38451000003 | 3317665859 | `da6d81bee5fcc172378551421e825aef` | 1467 | 437939 |
| `walk` | 44451000003 | 4187813032 | `af94ef5e77da96f60768e9b92aea25c0` | 1626 | 684678 |
| `crest` | 51451000003 | 5203623802 | `83c88461cf5598e07023f67067616db9` | 1804 | 946502 |
| `fight-1` | 58451000003 | 6220375180 | `4b97ac1e8dcd25140798e53f50b81ad9` | 1980 | 1217539 |
| `fight-2` | 65451000003 | 7238770503 | `cf803eb54683dabd72dc9b00250833cc` | 2149 | 1511737 |
| `fight-3` | 72451000003 | 8262157888 | `56bc98143c1229e1cae531e9de062cc1` | 2290 | 1772290 |
| `fight-4` | 79451000003 | 9280333356 | `6616375b555463a6b42325a6ebf5eb17` | 2459 | 2077476 |
| `fight-5` | 86451000003 | 10298333773 | `d6586d5c63eb670b54a6a8e68cf53483` | 2629 | 2375395 |
| `fight-6` | 93451000003 | 11316079570 | `95af205d75115fe9e1ce50e808ad0051` | 2800 | 2670634 |
| `fight-7` | 100451000003 | 12335886325 | `97d282b8ccbc50c624cc98bb2c5d43c4` | 2960 | 2947413 |
| `fight-8` | 107451000003 | 13360174340 | `a0430f5dc5a3055b11e0ea2dbfc1384e` | 3093 | 3128333 |

`toadforce`:

| Stop | Emulated time (ns) | Instructions | Picture | Flips | Primitives |
|---|---|---|---|---|---|
| `menu` | 6797274236 | 732431995 | `b5da52c0ffc2b87e61c50e42efd5fe3c` | 139 | 0 |
| `pilot` | 7572623330 | 755127045 | `87e853ad95c2258c1cea01cedc0d3adb` | 184 | 0 |
| `pilot-name` | 8020733510 | 774418008 | `56c9e8fd3928a0bf03c173dcb805a5b3` | 209 | 0 |
| `instant-action` | 8847354090 | 800613046 | `8910a341290f6af3000ce575d1eb45a3` | 257 | 0 |
| `mechs` | 14747390970 | 885774924 | `78d538bae4ae4cce835fb597e186b547` | 611 | 0 |
| `map` | 22396521136 | 1363218220 | `b9fb54cdb602f83de8736d455ecd0447` | 951 | 0 |
| `cockpit` | 34388000003 | 2737064900 | `3757c21b9e69597d12de682c4c685ff1` | 1350 | 298415 |
| `quiet` | 38388000003 | 3316420287 | `619d0822ca9df6f8caf8ba67b0615a12` | 1465 | 435891 |
| `walk` | 44388000003 | 4186563798 | `cd19f333f322795b75f8acdb5543bbaf` | 1624 | 682293 |
| `crest` | 51388000003 | 5202377646 | `6fdf1ce441dc024b3db89f7ca0801532` | 1802 | 943103 |
| `fight-1` | 58388000003 | 6219229003 | `ef011ba8655747cd67780c61b57d905e` | 1977 | 1214002 |
| `fight-2` | 65388000003 | 7237730252 | `be42bb6e06fb728cbebadc330e3767f9` | 2146 | 1506377 |
| `fight-3` | 72388000003 | 8263603128 | `4bf6e05188d4f8822dcc42232d0299ab` | 2272 | 1679824 |
| `fight-4` | 79388000003 | 9283242390 | `5c6e5439cb6ba892c2ef54057168777f` | 2432 | 1780253 |
| `fight-5` | 86388000003 | 10306505860 | `62abfb4320e1d91b4f360832451dd2dc` | 2576 | 2028918 |
| `fight-6` | 93388000003 | 11325371070 | `5a478d232f49b3a936b157348a849904` | 2743 | 2314130 |
| `fight-7` | 100388000003 | 12349194689 | `4bf73d2f8c1de91e69fc6fdd416524d3` | 2881 | 2549171 |
| `fight-8` | 107388000003 | 13370733945 | `599b45603e2f3df1a54c48b9ee91590c` | 3030 | 2851074 |

`voodoo3-opengl`, on a GeForce RTX 4080, from the commit that leaves whole
frames to the GPU (#4962), before main was merged into it. Its pictures are
the GPU's, so no hashes are given:

| Stop | Emulated time (ns) | Instructions | Flips | Triangles | Left to the GPU | Read backs | Batches |
|---|---|---|---|---|---|---|---|
| `menu` | 6803840710 | 732418833 | 139 | 0 | 0 | 0 | 0 |
| `pilot` | 7580000003 | 755158448 | 185 | 0 | 0 | 0 | 0 |
| `pilot-name` | 8010000003 | 773653370 | 209 | 0 | 0 | 0 | 0 |
| `instant-action` | 8827000003 | 799735029 | 256 | 0 | 0 | 0 | 0 |
| `mechs` | 14744972223 | 884985140 | 610 | 0 | 0 | 0 | 0 |
| `map` | 22451555490 | 1363538557 | 953 | 0 | 0 | 0 | 0 |
| `cockpit` | 34451000003 | 2738310638 | 1352 | 300340 | 299678 | 1014 | 1430 |
| `quiet` | 38451000003 | 3317666431 | 1467 | 437943 | 437510 | 1359 | 2043 |
| `walk` | 44451000003 | 4187812582 | 1626 | 684570 | 684567 | 1836 | 3198 |
| `crest` | 51451000003 | 5203615528 | 1804 | 946391 | 946923 | 2370 | 4427 |
| `fight-1` | 58451000003 | 6220373084 | 1980 | 1217316 | 1218375 | 2898 | 5679 |
| `fight-2` | 65451000003 | 7238945652 | 2148 | 1510035 | 1511598 | 3402 | 7023 |
| `fight-3` | 72451000003 | 8265116384 | 2271 | 1699662 | 1701595 | 3771 | 7903 |
| `fight-4` | 79451000003 | 9281435752 | 2449 | 1804450 | 1806917 | 4305 | 8296 |
| `fight-5` | 86451000003 | 10302172541 | 2606 | 2041377 | 2044315 | 4776 | 9423 |
| `fight-6` | 93451000003 | 11321905449 | 2771 | 2317366 | 2320799 | 5271 | 10743 |
| `fight-7` | 100451000003 | 12342920586 | 2925 | 2576572 | 2580466 | 5733 | 11975 |
| `fight-8` | 107451000003 | 13371722678 | 3033 | 2762250 | 2766468 | 6057 | 12843 |

`toadforce-opengl`, on the same card:

| Stop | Emulated time (ns) | Instructions | Flips | Primitives |
|---|---|---|---|---|
| `menu` | 6797274236 | 732431995 | 139 | 0 |
| `pilot` | 7572623330 | 755127045 | 184 | 0 |
| `pilot-name` | 8020733510 | 774418008 | 209 | 0 |
| `instant-action` | 8847354090 | 800613046 | 257 | 0 |
| `mechs` | 14747390970 | 885774924 | 611 | 0 |
| `map` | 22396521136 | 1363218220 | 951 | 0 |
| `cockpit` | 34388000003 | 2737064900 | 1350 | 298415 |
| `quiet` | 38388000003 | 3316420287 | 1465 | 435891 |
| `walk` | 44388000003 | 4186563798 | 1624 | 682293 |
| `crest` | 51388000003 | 5202377646 | 1802 | 943103 |
| `fight-1` | 58388000003 | 6219229003 | 1977 | 1214002 |
| `fight-2` | 65388000003 | 7237730252 | 2146 | 1506377 |
| `fight-3` | 72388000003 | 8263603128 | 2272 | 1679824 |
| `fight-4` | 79388000003 | 9283242390 | 2432 | 1780253 |
| `fight-5` | 86388000003 | 10306505860 | 2576 | 2028920 |
| `fight-6` | 93388000003 | 11325371070 | 2743 | 2314132 |
| `fight-7` | 100388000003 | 12349194689 | 2881 | 2549173 |
| `fight-8` | 107388000003 | 13370733945 | 3030 | 2851080 |
