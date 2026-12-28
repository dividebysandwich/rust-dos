# Team Apache (CD)

## Release and setup

The European rerelease of the 1998 game by Simis and Mindscape, in
English. The game's version is unknown, and no patch was found. The
disc's setup installed it on the emulator's built-in Windows 98 SE
(Typical, the default folder), into
`C:\Program Files\Mindscape\Team Apache`. `files.json` has the XXH3-128 of
the launcher, the programs and the data files, of the `REGISTRY.REG` that
the setup left at the root of C:, and of the disc's image. It also says
that `apexe.dat`, the launcher's choice of a driver, isn't there yet.

- `--arg game=DIR` is that C: drive, as the setup left it, before the
  game was first started. The run puts an overlay on it.
- `--arg disc=FILE` is the disc's image, which is D:.

## Scene: crash

    python fixtures/run.py fixtures/team-apache/crash.plan.json \
        --setup voodoo3-sw --exe RUST-DOS --work WORK --name NAME \
        --arg game=DIR --arg disc=FILE

- **What it runs:** `LAUNCHER.EXE` from `[autoexec]`. A click at 8 s
  starts the game, and the plan waits for its 640 by 480 mode (`film`).
  Esc at `film`+8, +11 and +14 s skips the films. Clicks pick Instant
  Action at `film`+24 s and Latvia at `film`+29 s. E starts the engines at
  `film`+49 s, `=` raises the throttle, and 8 on the number pad noses the
  helicopter down. F5 shows it from outside at `film`+70 s. It hits the
  ground at about `film`+98 s, and the last stop is at `film`+116 s.
- **Setups:** `voodoo3-sw` and `voodoo3-gl` have a Voodoo3 drawn in
  software and with OpenGL, `toadforce-sw` and `toadforce-gl` a ToadForce.
  Each run checks its renderer at every stop. All have the built-in
  Windows 98 SE, `pentium_ii` and 128 MB, and 200000 cycles, from
  1998-07-14 12:00:00.
- **What it reaches:** smoke and fire made of dozens of faint `ONE`/`ONE`
  layers on a 16-bit target, through the Direct3D HAL. Each layer adds
  less than a step of 5-6-5 in most pixels, so an error in the dithering
  or in how a blend reads the target adds up to a false colour (#2090).
- **What to look at:** the `crash` shots. The smoke is white and the fire
  orange. Main at a630c71d4 shows a rainbow on the Voodoo3.
- **Limits:** the input after `film` comes at fixed times, since the game
  stays in one mode from there on. The mission isn't flown.

### Results

The branch of #5439 at 9aadc8376, setup `voodoo3-sw`.

| Stop (ms) | Emulated time (ns) | Instructions | Picture | Named answers |
|---|---|---|---|---|
| 8000 | 8000000005 | 77801 | `90fa820536ac89ec19975c99c1ada88b` | `cb3499586609ad5bdadae098269e4b4c` |
| film+8000 | 16410000000 | 1586717084 | `ddc0512bb3061c930350fdd506c07676` | `cb3499586609ad5bdadae098269e4b4c` |
| film+11000 | 19410000000 | 2170544996 | `f1b7b1c2c863c3a57eb9531b29db6fde` | `cb3499586609ad5bdadae098269e4b4c` |
| film+14000 | 22410000000 | 2756646787 | `0659fa3e6a52f33a52ab540b5c2e8a19` | `cb3499586609ad5bdadae098269e4b4c` |
| film+24000 | 32410000000 | 4751532388 | `7f273a26795956b402ecad451b9f180a` | `cb3499586609ad5bdadae098269e4b4c` |
| film+29000 | 37410000000 | 5749534722 | `65b7d7da72db1c9309b0a2914d74a6e9` | `cb3499586609ad5bdadae098269e4b4c` |
| film+49000 | 57410000000 | 7750854013 | `b81a10c7b1c627e25e483359ada13658` | `cb3499586609ad5bdadae098269e4b4c` |
| film+58000 | 66410000005 | 8980566191 | `67787b8652c2bb6f99caccfb30c10a8a` | `cb3499586609ad5bdadae098269e4b4c` |
| film+66000 | 74410000000 | 10081189340 | `d406432939c9e2a1ff6596271974967e` | `cb3499586609ad5bdadae098269e4b4c` |
| film+70000 | 78410000000 | 10603832154 | `95e785df3ba92fe185b4ebea4a555a37` | `cb3499586609ad5bdadae098269e4b4c` |
| film+82000 | 90410000000 | 12158819879 | `1e66abba038b0ff4c0bdd850894c4399` | `cb3499586609ad5bdadae098269e4b4c` |
| film+90000 | 98410000000 | 13148744289 | `1b9c76711192bc813150961576558f05` | `cb3499586609ad5bdadae098269e4b4c` |
| film+94000 | 102410000005 | 13671197619 | `e4750710ed30e666a2b195e5f985b013` | `cb3499586609ad5bdadae098269e4b4c` |
| film+96000 | 104410000005 | 13898403352 | `e0c21d418bc19a754e8bfb57054af814` | `cb3499586609ad5bdadae098269e4b4c` |
| film+98000 | 106410000005 | 14105606677 | `737e253cd1da846caf69df5172858907` | `cb3499586609ad5bdadae098269e4b4c` |
| film+100000 | 108410000000 | 14333797815 | `f3bb365dd76ee6347a7f189b7cfc93f7` | `cb3499586609ad5bdadae098269e4b4c` |
| film+102000 | 110410000000 | 14569769907 | `2d30c1422f9e27d2d956b1e339a10bd7` | `cb3499586609ad5bdadae098269e4b4c` |
| film+104000 | 112410000000 | 14892897749 | `1651284c267c7ea79305a24591ed5f4a` | `cb3499586609ad5bdadae098269e4b4c` |
| film+106000 | 114410000000 | 15187386981 | `a116eac2950083a5d2db25c546d9f7d8` | `cb3499586609ad5bdadae098269e4b4c` |
| film+108000 | 116410000000 | 15478476912 | `678d70c5a1ec46cdcfd595f2028052d6` | `cb3499586609ad5bdadae098269e4b4c` |
| film+110000 | 118410000005 | 15729235680 | `2cac04fbae6c0c13d38be11666a5fa20` | `cb3499586609ad5bdadae098269e4b4c` |
| film+112000 | 120410000005 | 15978071136 | `978cfd9b4a4deafde194d28c7adf804f` | `cb3499586609ad5bdadae098269e4b4c` |
| film+114000 | 122410000005 | 16225000675 | `192eca3877751ffb2cd5c1eed7653936` | `cb3499586609ad5bdadae098269e4b4c` |
| film+116000 | 124410000000 | 16465579116 | `f408c60d96c95350c87f6b9e5f2d7a90` | `cb3499586609ad5bdadae098269e4b4c` |

| Wait | Event | Emulated time (ns) | Instructions | Waited (ms) |
|---|---|---|---|---|
| film | wait_mode | 8410000000 | 2111013 | 229 |

## Scene: mission

    python fixtures/run.py fixtures/team-apache/mission.plan.json \
        --setup voodoo3-gl --exe RUST-DOS --work WORK --name NAME \
        --arg game=DIR --arg disc=FILE

`DIR` is the same C: drive after two steps in the game: 800x600 picked in
its options, and a campaign started and saved as `save1`. Its list is
`mission.files.json`.

- **What it runs:** the start of `crash`, up to the main menu. Clicks load
  the saved campaign, skip to its next mission with the clock in the
  commander's quarters, and drag two helicopters and their crews into the
  duty roster in the operations room. The clock then goes to the mission's
  start, and the runway in the camp flies it. The mission loads from
  `film`+113 s to about `film`+146 s. The last two stops are in the
  cockpit on the ground.
- **What it reaches:** at 800x600, the game's shapes end at 799.75 and
  599.75. While the mission loads, the game writes its whole loading
  picture through Glide's frame buffer locks about 30 times a second.
- **What to look at:** the last column and row of the last two shots.
  They go on from the picture beside them. Main at cf7102832 mixes them
  with the loading picture (#5463).
- **Limits:** the clicks come at fixed times, and nothing is flown.

### Results

The branches of #5463 and #5464 together, setup `voodoo3-gl` at the
default `voodoo_scale=2`, on an NVIDIA GPU. The pictures in the cockpit
depend on the GPU.

| Stop (ms) | Emulated time (ns) | Instructions | Picture | Named answers |
|---|---|---|---|---|
| 8000 | 8000000005 | 72076 | `260240905b40d2154de93839d5c073ce` | `e5346651d162c5c40f33f2495f9e6d08` |
| film+8000 | 16210000000 | 1600122206 | `b5f8cd431df1df8e221a7d1aeadd8f59` | `e5346651d162c5c40f33f2495f9e6d08` |
| film+11000 | 19210000000 | 2199087349 | `8f1879a0bee6fa6d97ab93110394eb3e` | `e5346651d162c5c40f33f2495f9e6d08` |
| film+14000 | 22210000000 | 2797949768 | `06fbe4f190545cae45fc4ea357582dc3` | `e5346651d162c5c40f33f2495f9e6d08` |
| film+24000 | 32210000000 | 4796947249 | `d610849541f1ad21b5ffd6521073aae9` | `e5346651d162c5c40f33f2495f9e6d08` |
| film+28000 | 36210000000 | 5596883699 | `cec15223f2e2042eaada1bccdef42e60` | `e5346651d162c5c40f33f2495f9e6d08` |
| film+33000 | 41210000000 | 6596330978 | `d64631636e5d31123c8a416d3886a403` | `e5346651d162c5c40f33f2495f9e6d08` |
| film+41000 | 49210000000 | 8193464114 | `03abf5cd1f4c335de4aebd75ab5f7117` | `e5346651d162c5c40f33f2495f9e6d08` |
| film+47000 | 55210000000 | 9391746778 | `f26d9b6959dacbb8f3fac1ab8605f4e0` | `e5346651d162c5c40f33f2495f9e6d08` |
| film+51000 | 59210000000 | 10189981149 | `242afca5612f81c7f142b05488918afa` | `e5346651d162c5c40f33f2495f9e6d08` |
| film+59000 | 67210000000 | 11788153619 | `10b37ccc7fbad5d9861ba64b60105996` | `e5346651d162c5c40f33f2495f9e6d08` |
| film+62000 | 70210000000 | 12387338678 | none | `e5346651d162c5c40f33f2495f9e6d08` |
| film+67000 | 75210000000 | 13385779713 | none | `e5346651d162c5c40f33f2495f9e6d08` |
| film+73000 | 81210000000 | 14583738909 | `db4dd92fd4470d019019e0fa46912863` | `e5346651d162c5c40f33f2495f9e6d08` |
| film+78000 | 86210000000 | 15582098147 | none | `e5346651d162c5c40f33f2495f9e6d08` |
| film+78400 | 86610000000 | 15662010097 | none | `e5346651d162c5c40f33f2495f9e6d08` |
| film+78800 | 87010000000 | 15741917354 | none | `e5346651d162c5c40f33f2495f9e6d08` |
| film+79200 | 87410000000 | 15821825202 | none | `e5346651d162c5c40f33f2495f9e6d08` |
| film+79600 | 87810000000 | 15901733050 | none | `e5346651d162c5c40f33f2495f9e6d08` |
| film+80000 | 88210000000 | 15981638847 | none | `e5346651d162c5c40f33f2495f9e6d08` |
| film+80400 | 88610000000 | 16061547418 | none | `e5346651d162c5c40f33f2495f9e6d08` |
| film+80800 | 89010000000 | 16141456580 | none | `e5346651d162c5c40f33f2495f9e6d08` |
| film+81200 | 89410000000 | 16221365742 | none | `e5346651d162c5c40f33f2495f9e6d08` |
| film+81600 | 89810000000 | 16301273074 | none | `e5346651d162c5c40f33f2495f9e6d08` |
| film+82000 | 90210000000 | 16381181807 | none | `e5346651d162c5c40f33f2495f9e6d08` |
| film+82400 | 90610000000 | 16461090969 | none | `e5346651d162c5c40f33f2495f9e6d08` |
| film+82800 | 91010000000 | 16541000131 | none | `e5346651d162c5c40f33f2495f9e6d08` |
| film+83200 | 91410000000 | 16620907463 | none | `e5346651d162c5c40f33f2495f9e6d08` |
| film+83600 | 91810000000 | 16700814882 | none | `e5346651d162c5c40f33f2495f9e6d08` |
| film+84000 | 92210000000 | 16780722730 | none | `e5346651d162c5c40f33f2495f9e6d08` |
| film+84400 | 92610000000 | 16860630428 | none | `e5346651d162c5c40f33f2495f9e6d08` |
| film+84800 | 93010000000 | 16940536225 | none | `e5346651d162c5c40f33f2495f9e6d08` |
| film+85200 | 93410000000 | 17020444958 | none | `e5346651d162c5c40f33f2495f9e6d08` |
| film+85600 | 93810000000 | 17100354120 | none | `e5346651d162c5c40f33f2495f9e6d08` |
| film+86000 | 94210000000 | 17180263132 | none | `e5346651d162c5c40f33f2495f9e6d08` |
| film+86400 | 94610000000 | 17260170614 | none | `e5346651d162c5c40f33f2495f9e6d08` |
| film+86800 | 95010000000 | 17340079347 | none | `e5346651d162c5c40f33f2495f9e6d08` |
| film+87200 | 95410000000 | 17419988359 | none | `e5346651d162c5c40f33f2495f9e6d08` |
| film+87600 | 95810000000 | 17499897521 | none | `e5346651d162c5c40f33f2495f9e6d08` |
| film+88600 | 96810000000 | 17699672853 | `1962bbf591a60c59b2715e86c801a0d7` | `e5346651d162c5c40f33f2495f9e6d08` |
| film+92600 | 100810000000 | 18498081392 | none | `e5346651d162c5c40f33f2495f9e6d08` |
| film+96600 | 104810000000 | 19296297360 | none | `e5346651d162c5c40f33f2495f9e6d08` |
| film+104600 | 112810000000 | 20894473734 | `871c149d1115bd5d2403faf3fc729027` | `e5346651d162c5c40f33f2495f9e6d08` |
| film+107600 | 115810000000 | 21493660837 | none | `e5346651d162c5c40f33f2495f9e6d08` |
| film+112600 | 120810000000 | 22492082904 | `3d921f4948030b60b6075c48d39cdd06` | `e5346651d162c5c40f33f2495f9e6d08` |
| film+117600 | 125810000000 | 23489186784 | `a7cdef2986701a81945d22533a120b26` | `e5346651d162c5c40f33f2495f9e6d08` |
| film+122600 | 130810000000 | 24488980000 | `3ae47d660d4905c53df06849701f2567` | `e5346651d162c5c40f33f2495f9e6d08` |
| film+127600 | 135810000000 | 25488813181 | `1b482ef441280a7c65f57b3ee7cd9e65` | `e5346651d162c5c40f33f2495f9e6d08` |
| film+132600 | 140810000000 | 26488757064 | `132c0902deabadd0e538c9eca4be467a` | `e5346651d162c5c40f33f2495f9e6d08` |
| film+137600 | 145810000000 | 27488712955 | `ee331723d7eeb09a76039a24c0d57239` | `e5346651d162c5c40f33f2495f9e6d08` |
| film+142600 | 150810000000 | 28485230781 | `1cc6354c98d6697b008ed6dfbd74d0fc` | `e5346651d162c5c40f33f2495f9e6d08` |
| film+147600 | 155810609700 | 29352134231 | `3f242ab5d70a309c331043ac4108c849` | `f88042196e71d7fddb0bb512671e647e` |
| film+152600 | 160810000000 | 30065811705 | `ee962309a803fc299a64b6fe604a52a6` | `9c1437066f0d9a19b045466439ba77ab` |

| Wait | Event | Emulated time (ns) | Instructions | Waited (ms) |
|---|---|---|---|---|
| film | wait_mode | 8210000000 | 2298240 | 29 |
