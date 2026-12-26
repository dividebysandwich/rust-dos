# Commandos 3 - Destination Berlin (2003)

## Release and setup

The GOG release, version 1.42, run with the game's own
`Commandos3.exe` and none of GOG's wrapper DLLs (its `d3d8.dll`, which
passes Direct3D 8 on to Direct3D 9, is left out). The game draws
through the built-in Windows 98 SE's Direct3D 8. `files.json` has the
XXH3-128 of the program, its Bink and Ogg libraries and its three data
packs. The disc release has a SecuROM check that the built-in Windows
can't run yet (#3300).

- `--arg game=DIR` is the C: drive of the built-in Windows 98 SE, under
  an overlay: Windows' files, and the GOG release's files in
  `C:\Program Files\Eidos\Pyro Studios\Commandos 3 - Destination
  Berlin`. The registry has the game's key
  `HKEY_LOCAL_MACHINE\Software\Pyro\Comm3\3.0` with `DirCD` set to
  `C:\` and `Version` to `142`, as the disc's setup would write them.

## Scene: menu

    python fixtures/run.py fixtures/commandos-3/menu.plan.json \
        --setup toadforce --exe RUST-DOS --work WORK --name NAME \
        --arg game=DIR --limit 1500

- **What it runs:** `COMMANDOS3.EXE` from `[autoexec]`, with no input.
  The intro films play and the main menu is up by 50 s. Stops every
  10 s from 10 s to 180 s.
- **Setup:** `toadforce.conf`, the `svga_toadforce` machine with a
  Pentium III, 256 MB, the built-in Windows 98 SE. The ToadForce draws
  with OpenGL, which the plan checks at each stop. 600000 cycles, from
  2003-10-20 12:00:00.
- **What it reaches:** the films through Bink and the menu through
  Direct3D 8.
- **Limits:** it doesn't start a mission.

## Scene: tutorial

    python fixtures/run.py fixtures/commandos-3/tutorial.plan.json \
        --setup toadforce --exe RUST-DOS --work WORK --name NAME \
        --arg game=DIR --limit 2400

- **What it runs:** as `menu` to the main menu, then clicks Single
  Player at 60 s, Select Campaign at 70 s, Tutorial at 80 s and Start
  Game at 90 s. The tutorial's first room is up by 110 s with its
  welcome text, and its orders show from 120 s. The plan leaves the
  game running there to 250 s. Stops at 30, 60, 70, 80 and 90 s, then
  every 10 s from 110 s to 250 s.
- **Setup:** as `menu`.
- **What it reaches:** the tutorial's 3D room, drawn through Direct3D
  8, which applies state blocks (ApplyStateBlock) many times a frame
  and clears every frame.
- **Limits:** no unit is moved.

## Probe builds

`probe-copies-main.patch` (on dbd336288) and `probe-copies-branch.patch`
(on b9c656861) are for #3301's count of copies, and aren't for merging.
Each gives the Direct3D 8/9 device and the inner (Direct3D 7) device a
field whose `Clone` counts a copy, and prints the counts to the
emulator's output (`output.txt` in a run's folder): main's every
10,000th copy, with state blocks counted too, the branch's each of its
first 16 copies and then every 1,000th. Make the patch's build as any
other, and play the tutorial plan with it.

## Results

From a build of b9c656861. Each table gives the emulated time, the
instruction count, and the XXH3-128 of the picture and of the named
answers at each stop.

### menu

| Stop (ms) | Emulated time (ns) | Instructions | Picture | Named answers |
|---|---|---|---|---|
| 10000 | 10000002246 | 2986704930 | `ea331f3c0146488ca2bf74aecaef6399` | `0682485ac03cc21c42600055c5ed91b2` |
| 20000 | 20000000000 | 7566161499 | `d4ddbee3de2f3ee72d831b52e478f429` | `379a139c1aeae8a1f946027be94f3419` |
| 30000 | 30000000015 | 12787968483 | `0adf07caaf0414beeba932709c6ef55f` | `1da0d36de672f7d6721b66ff0af60881` |
| 40000 | 40000000023 | 17982242271 | `05db813dff1ce7456c26393c3157732a` | `2e0ab90cb5fc4e6e6a2498f631777aab` |
| 50000 | 50000000000 | 23205997813 | `35456a02c75939cf5da06e2a9237e7a2` | `9f35b7c42625d4841ea1c8697d61af20` |
| 60000 | 60000000000 | 28427698952 | `1d6ee39321aadd06e8f1c8ab8bebfeab` | `8a3f8aba93636a81ed86fa22b9bdcd27` |
| 70000 | 70000000000 | 33622622839 | `a2cee0f890e1fbf53ba7f80e83889c6e` | `b1b773cc45907d2e45bd6ba697c7051f` |
| 80000 | 80000000000 | 38842744409 | `df8edfaa70db85731d5f9e9a1dbaffda` | `2054913ad7ff8c35e8b4757c765a6ce7` |
| 90000 | 90000000000 | 44093066425 | `680c439e59cc793d36ad05311732e7f6` | `ce3c061403b7295b64842229c05caffe` |
| 100000 | 100000000000 | 49287237755 | `1e7f5f2d3e08b6a097a6b59b4de77bed` | `40d3ea60f4b67755caab85db094772aa` |
| 110000 | 110000181090 | 54506942858 | `cf5aa34fa75d5b2f99b33c0cba07eef4` | `4a530fd145e8c681935440449b788dd0` |
| 120000 | 120000000000 | 59731151470 | `2c97a3ee467d0c1d28dc6e7b0217cb40` | `c3889705a3a5674b9241cf3f9715e79d` |
| 130000 | 130000000000 | 64930271829 | `ea571ecad0484b6842b66858819ffbf4` | `a9b68f2b2273138287150f6212c759ce` |
| 140000 | 140000000000 | 70150740766 | `d540ebea3c03d5d5332405497f69cb39` | `5b8e5bfa04147f07ed56de12949831c5` |
| 150000 | 150000000016 | 75373524302 | `caec947dbd7484621c648095eb00a772` | `c21fbbecf2b05b336f01df69dfa09cde` |
| 160000 | 160000000026 | 80595047934 | `d2e70b47fabf154509b25abe0d92ce82` | `cb33f922baf7a5aa94cfc0d551ea4787` |
| 170000 | 170000000000 | 85817702155 | `4212ae91e07481c26f586cd497231e71` | `4da2a7101765201a2a67e26ab0dd9cfd` |
| 180000 | 180000000000 | 91038497889 | `c6b04c30f96372ba70aafc0cd4278522` | `064c064d53ebb31415faf857811987ad` |

### tutorial

| Stop (ms) | Emulated time (ns) | Instructions | Picture | Named answers |
|---|---|---|---|---|
| 30000 | 30000000015 | 12787968483 | `0adf07caaf0414beeba932709c6ef55f` | `1da0d36de672f7d6721b66ff0af60881` |
| 60000 | 60000000000 | 28427698952 | `1d6ee39321aadd06e8f1c8ab8bebfeab` | `8a3f8aba93636a81ed86fa22b9bdcd27` |
| 70000 | 70000000000 | 33604275204 | `39c77ed2cd9e2097436c7bf765c2570e` | `dca7a866ee0ec1b007d0a002393380aa` |
| 80000 | 80000001053 | 38801117556 | `6d696c7412caa6aed819d5187ba9b6f5` | `f993d18101e2d2a9146b1f4142dfc291` |
| 90000 | 90000000000 | 44033506122 | `3d99cd399f295347f2224cdcd7525d7a` | `cbad6de1449bc3f0c8dd16f87db6be70` |
| 110000 | 110000001041 | 49376087616 | `a37cc8525022aef74bc044bae6b26d5d` | `7b74e01f8d170ab066b44e815d907a7e` |
| 120000 | 120000000000 | 50100453826 | `4bdb4b45608909fa65e1591d94221ac1` | `6fca7db98928acc19772973e88bc1986` |
| 130000 | 130000000000 | 50915206408 | `328fa27c70689f790bf2963657c94aa2` | `c46639f824f450349d3b16f716bc9074` |
| 140000 | 140000001076 | 51715479137 | `1f344c54f9199175ea39cb4288de512d` | `58164428cafeac5b4c14b5c2eb30d598` |
| 150000 | 150000002698 | 52458519115 | `f0a8a45b0a0fb192297b99e02b736901` | `5e202922d8ac5c69203e66c9b3f21f94` |
| 160000 | 160000000065 | 53224725987 | `376bf7f1c2a4cab63299cc4313791fb8` | `6fb5e0c783ef31f11ba901ed48fc84dd` |
| 170000 | 170000002183 | 53990542742 | `ee4d36ea75860fc21f324a08430c616f` | `2e7d14f8b65c35b66181cee480e479e8` |
| 180000 | 180000000920 | 54719637668 | `71c0690368dcdb38fe514f8834a0afb4` | `0969317faeb609df427d5ce2d86a6161` |
| 190000 | 190000000348 | 55448169768 | `3d10c347ae1b24829dedcc97e956f7db` | `ba9073ea55029080ad6e739fa704f933` |
| 200000 | 200000001240 | 56179817817 | `f660766172978ac5bb432594393e33f8` | `06e10d252db704e0cf09ebecdfa01c27` |
| 210000 | 210000124511 | 56914767557 | `7b87720fbd00f2fc5fdccda61e7a7b8d` | `7b5c17ad80a8073f9caed6f3201cd21a` |
| 220000 | 220000000326 | 57656914903 | `1b1d6aada78723e382e5d1cb0b5b7711` | `f965ab43729a79c6c9b9cd5dde6564d2` |
| 230000 | 230000002380 | 58386648118 | `78a4aebca1ae3ec8ef1fa06316c6f54a` | `395d0fd6e448ca13f11e5d0ddfd00856` |
| 240000 | 240000000480 | 59114876720 | `bee8f5fb4e29ddc1dab5d829e6e29bee` | `6fd77d97e48bdf1e7f00bfd9e95c2913` |
| 250000 | 250000000325 | 59841792966 | `98e3e3d8a838434dd379980aa8f2962e` | `5b7be4d0098ebb007bfbd1d9130e679a` |
