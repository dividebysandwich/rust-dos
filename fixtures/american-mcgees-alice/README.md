# American McGee's Alice 1.0

## Release and setup

`alice.exe` has the file version 1.0.0.0 and the product version
1.0.0.1. Its XXH3-128, and those of the game's libraries and disc image,
are in `files.json`. The install that the scene was recorded with has
133 files (652,474,882 bytes) and no `config.cfg`, and the scene adds
none. `files.json` doesn't check that, because where the game would
look for one isn't confirmed: look for it before a run.

- `--arg game=DIR` is the folder that the install is in: C: in the
  machine, with `EA GAMES\AMERICAN MCGEE'S ALICE` in it.
- `--arg disc=FILE` is the game's disc image (`.iso`), which is D:, with
  the label `ALICE`.

## Scene: garden1

    python fixtures/run.py \
        fixtures/american-mcgees-alice/garden1.plan.json \
        --setup toadforce --exe RUST-DOS --work WORK --name NAME \
        --arg game=DIR --arg disc=FILE

- **What it runs:** `ALICE.EXE +set com_maxfps 0 +map garden1` at
  640x480, with no input. The stops are from 20 to 165 s. The older
  run that ends at 165 s (`run-final`, see below) didn't keep its own
  plan. The stops here are from a saved plan whose times are that
  run's, and its counts at 165 s are the older results'. The results
  below are this plan's own.
- **Setup:** `toadforce.conf`, the built-in Windows 98 SE, a ToadForce
  drawn with OpenGL (checked at every stop), `pentium_ii`, 128 MB, and
  the install as C: with an overlay. 100000 cycles, from 1999-06-01
  12:00:00.
- **What it reaches:** the map of the world with a progress bar at 20
  and 40 s, the opening sequence from 60 to 90 s, and Alice in the
  garden from 95 to 165 s. By 150 and 165 s the card counts 139,247 and
  160,816 draws, 5,156,756 and 6,021,242 primitives, and 1,994 and 2,190
  blits (`video.toadforce.commands`).
- **Limits:** nothing is pressed, so nobody moves Alice, though the view
  still changes at some stops. `[autoexec]` starts with `CLS`, and the
  results depend on it: see below.

### Results

Build: main at 405c7409. Two runs gave the same results, with the
runner at 39032634, which didn't set `RUST_DOS_VOODOO_THREADS`. One run
from a fresh checkout of 8754a728, with its runner, which sets it to
`0`, gave them too.

| Stop (ms) | Emulated time (ns) | Instructions | Picture | Named answers |
|---|---|---|---|---|
| 20000 | 20000000000 | 1935277160 | `add182eeea78efff53a70eae07b13cf2` | `66ded22326ff9f01ab3002decb1f1949` |
| 40000 | 40000000000 | 2967837342 | `e2ef6aecee7dc20414b23d3ba8b280ca` | `7def11a36985e1bd54233f1797b434e0` |
| 60000 | 60000000000 | 4830397321 | `ddca97d0ddce5d366fa25ff9c543145b` | `00d1c1a05c4aebd0848e0f365e5bbe6b` |
| 70000 | 70000000000 | 5820180029 | `2340a4da6dcf6066163d2f9444574844` | `7556cc53aef9ef59c85ea20531803a33` |
| 75000 | 75000000000 | 6314025133 | `6309775a249f018db56c9f817a5c20b5` | `630bf14b62e6b82cc022a1d6a9abf0bd` |
| 80000 | 80000000000 | 6807254576 | `50085d083221f89046d969502015cc14` | `2cc5bccebead4f26b3bed48dfb2d4162` |
| 85000 | 85000000000 | 7301082817 | `8d6fe8fee97832668b249c6db192c7d7` | `706c550716be04b8ad5cb1db1c9af34c` |
| 90000 | 90000000000 | 7794467659 | `46290255b52f4560413b71d7f9dece13` | `426769ff3bdca92399592ee9ab64c0d8` |
| 95000 | 95000000000 | 8287756626 | `c9a92cc8fc740373b388038ed5aab8c0` | `6c30582df53c54451ed9e89513124c6b` |
| 100000 | 100000000000 | 8780582060 | `0b0f4315e90f49de600c5766b0a81002` | `6629f93e9d88cb81cd4cf3fc6fee7021` |
| 105000 | 105000000000 | 9273091475 | `aae5d2a905ad9adc90af043b396da33a` | `a0ce5ecde4eee8f7b2a0a8c7b7f9b4ca` |
| 110000 | 110000000000 | 9765440878 | `6e8871f2e20d15bf4216ceba68ae866f` | `4f74b9322be6fb8114f99a5edd3687b5` |
| 115000 | 115000000000 | 10257689832 | `cff7d98944dfa701b527155c32fce9ee` | `6415b3c3fd3146b9688931702ff253d5` |
| 120000 | 120000000000 | 10749915986 | `b86068a0ad07d7b6ce6218b42491d8ad` | `4ef6e7da1758725b66f409e6e92f1798` |
| 125000 | 125000000000 | 11242290534 | `a68b50f0d54fbf7170d480142079ee84` | `fef1e2a04204c87c071444083b77996c` |
| 130000 | 130000000000 | 11734419485 | `eef45604342a27e3d851247073c46fb1` | `19f68d10949a6b365d2755565efca611` |
| 135000 | 135000000000 | 12225823757 | `30212a97caca399230d0e07f973ff205` | `090b2a48577f76222c6b45af87baedeb` |
| 140000 | 140000000000 | 12717572528 | `0eddb85a39eae47be5d330dc4e18a45e` | `2fa87d59ef5f7f0a26f29febf37dd278` |
| 145000 | 145000000000 | 13209091952 | `4c7503c55c9f0bbc6512541c6bea5ebd` | `827a5f48d6a46badf92116b3ff524757` |
| 150000 | 150000000000 | 13700648125 | `5f8a611c8f47157acd24f1171d4b141e` | `aaae16bb5831536656e5a07f6f0af5e6` |
| 155000 | 155000000000 | 14192249629 | `ec086c4810b84ae8b52c40c0f5468897` | `5365d66b204027abef8cb2949a8849fd` |
| 160000 | 160000000000 | 14684036037 | `51433c2b21dae527b13090645f9965a1` | `36fb382d285ffb3b7ad92bf349b65a79` |
| 165000 | 165000000000 | 15175542644 | `3e08569d40b578f94b90d899ed8a1923` | `1210c41ad5d4395587df7ce0128df0b4` |

These differ from the older results that were recorded before this scene,
on 95153c66, with a configuration that had no `CLS`. Two of their three
runs end at 150 s, and the third at 165 s. The emulated times and the
renderer are the same. The instruction count differs at every stop, and
the card's command counts and the picture at all but 20 and 40 s. For
example, the older ones have 139,616 and 161,072 draws, 5,142,695 and
6,002,447 primitives, and 1,990 and 2,185 blits by 150 and 165 s.

One private run on 405c7409, with this scene's plan, left out only `CLS`
(and the runner's check that requires it). It gave the older results at
all 23 stops: the emulated times, instruction counts, command counts,
renderer and pictures. So taking out `CLS` is enough to get them back in
this scene. It was run once. `run-final` didn't keep its own plan, so
there is none to compare with this scene's.

- That doesn't show which part of `CLS` changes the game, or why the
  game reacts to it. Each batch line takes emulated time, but no run put
  another line in place of `CLS`.
- It says nothing about the difference that #2419 describes between the
  older results and #2374's earlier run on 56b960b0, a build with
  temporary counters, with a `config.cfg`. Its cause isn't known.
- These runs don't show which result is closer to a real PC. That a
  result repeats doesn't show that it's right.

## Scene: garden1 on a Voodoo3

    python fixtures/run.py \
        fixtures/american-mcgees-alice/voodoo3/garden1.plan.json \
        --setup voodoo3 --exe RUST-DOS --work WORK --name NAME \
        --arg game=DIR

- **What it runs:** the same command line as `garden1`, with no input and
  no disc in the machine. The stops are from 20 to 165 s.
- **Setup:** `voodoo3/voodoo3.conf`, as `toadforce.conf` but for a Voodoo3
  drawn in software. 100000 cycles, from 1999-06-01 12:00:00.
- **What it reaches:** what `garden1` does, through the built-in OPENGL32
  on a 3dfx card: 3,237,252 triangles by 165 s (`video.voodoo.triangles`).
  From 95 s on Alice stands in the garden, and the game draws her shadow
  on the ground with `glPolygonOffset(-1, -2)`.
- **Limits:** nothing is pressed.

### Results

Build: this scene's pull request at ad37ac10b. One run, from power-on.

| Stop (ms) | Emulated time (ns) | Instructions | Picture | Named answers |
|---|---|---|---|---|
| 20000 | 20000000000 | 1936669686 | `37a9d28f4603894e6d11d1fcd8e82916` | `23f6770682fe083f9cefb29bcd54756b` |
| 60000 | 60000000000 | 4832273644 | `7f98a6b34233cef5bfd0b2f8ee0b75ae` | `142347e3c97ea20a1b7dbd586b137ffb` |
| 75000 | 75000000000 | 6315957959 | `3c1fcfc7cba981520a688ce9e3dad9e7` | `c33bffd2412a5d02b5ee084825762941` |
| 90000 | 90000000000 | 7796385717 | `80b27217048ac486363030d7ad48ae9f` | `d0aaf21e1d5e0f540258a881df8ccad7` |
| 95000 | 95000000000 | 8289813841 | `cf58dee50af8c8ec0c6073c3eb40a234` | `db2c821609b02d9f492d9b61dad89f6f` |
| 100000 | 100000000000 | 8782717112 | `046ae64ba7b5ee943467292ba102915a` | `1b12f73a2df8b5e882a38ae754cc0172` |
| 105000 | 105000000000 | 9275035152 | `83e9c7d0f5fa13cac4ff1d1c5a713d9b` | `4522ed0e37435028276169f317f6f227` |
| 110000 | 110000000000 | 9767304623 | `ced66e3a6286ac648a75eb5c1c10fb16` | `a5e88d4de8733d7893a9e7d28aa89c43` |
| 115000 | 115000000000 | 10259620177 | `55607514ca12d9c88716d4bebfe8f35e` | `a19346bf8286d775f19565bfacf5bac4` |
| 120000 | 120000000000 | 10751957250 | `07570561df48c03d9bc284e5378f5dee` | `502bdbe50a201769e30452e9c3052d94` |
| 125000 | 125000000000 | 11244281521 | `cf9d18ae5010cdc87603c2c2872970e7` | `ad6865ef41106cdaad33ef6093763ac7` |
| 130000 | 130000000000 | 11736480674 | `a1b1d25787c5e697f75dd8dec1109e4b` | `44d02a9f3e96f087a2975f8abdb5d61b` |
| 135000 | 135000000000 | 12227994373 | `fb1b3612977d3949ff1c6719a2262221` | `01d9e5c3a0622f820b81fdc31eab298d` |
| 140000 | 140000000000 | 12719852907 | `944251d354585039ca8fdb3c9c7391e0` | `668b3ace07a4afffab412e18e70743cd` |
| 145000 | 145000000000 | 13211387546 | `581de500ed47d5c45151456344fcd72e` | `a5e24b42d161ee06d5c69e7e1f74054a` |
| 150000 | 150000000000 | 13702867257 | `77e07ecb677711bb098beba7eb115ca4` | `d4b337bb11a12d44542100ffeaaf9968` |
| 155000 | 155000000000 | 14194436416 | `1cd88143e4970e7320ee48c490b7feb0` | `184a4e09f6cfbaf7865b24420bd2ac31` |
| 160000 | 160000000000 | 14686130971 | `26c7552dc81fbb7038cff388df31ec27` | `d3b43bf8eb565ce15bae0b3cd386aa13` |
| 165000 | 165000000000 | 15177704159 | `e642a7f1507735fa2431e3511f7aa45e` | `cc51d4273f6830192ee1e6919811df3e` |
