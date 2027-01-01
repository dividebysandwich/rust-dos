# The Sims 2 (2004)

## Release and setup

The release is the US one of 2004, `Sims2.exe` 1.0.0.932, checked by
the hashes in `files.json`. `--arg game=` is a folder with the game
installed in `PROGRAM FILES\EA GAMES\THE SIMS 2`, used as C: with an
overlay, and `--arg disc=` is the cue sheet of disc 1, mounted as a
read-only CD-ROM on D:, which the game needs to start. `files.json`
checks `Sims2.exe`, `ijl15.dll` and the disc image. The game runs on
the built-in Windows 98 SE, through its D3D9.DLL.

The game reads the first track's pregap when it starts, which the image
doesn't keep. Read as zeros, it ends with a page fault before its first
window (#2925). The plans set nothing for it: the default
`cd_pregap=auto` fails those reads for the game's SafeDisc (#5779). The
results below come from builds that failed them too, by that default's
predecessors: for every program, or with `-pregap unreadable`.

## Scene: neighborhood

    python fixtures/run.py fixtures/the-sims-2/neighborhood.plan.json \
        --setup software --exe RUST-DOS --work WORK --name NAME \
        --arg game=INSTALLED --arg disc=CUE

- **What it runs:** `SIMS2.EXE` from power-on. Escape at 40 s and 60 s
  skips the films. At 80 s it clicks Pleasantview on the chooser, and
  at 100 s Play in its dialog. The neighborhood is loaded and shows its
  welcome by 150 s. At 160 s it clicks the welcome's tick, and at
  180 s it holds the right arrow for 1.5 s, which moves the camera over
  the trees east of the town. Stops at 20, 40, 60, 80, 100, 130, 160,
  170, 180, 185 and 190 s.
- **Setups:** `software.conf` and `opengl.conf`, the same but for the
  `renderer`: the built-in Windows 98 SE, a ToadForce, `pentium_iii`, 256
  MB. The `software` setup draws the ToadForce in software and `opengl` with
  the OpenGL renderer, which each checks at every stop. 300000 cycles, from
  2004-09-15 12:00:00.
- **What it reaches:** the neighborhood view, whose terrain is drawn in
  passes at an equal depth test, with texture matrices, and whose
  trees and houses have shadows of `A8` textures (#3156).
- **Limits:** it doesn't enter a lot.

### Results

Build: main at a8f70909e, a release build. The OpenGL run executes
2,698 fewer instructions than the software run by 60 s and draws other
pictures: the two renderers' depths differ (#1132). Two runs of this
build have diverged between 40 and 60 s when the host was busy (#3206):
run a build twice with `compare.py --repeat` before comparing it with
another. The hashes of the `opengl` setup's named answers below are of
the plan when it named all of the OpenGL renderer's counts. It now
leaves out those of the window's own work, which the host's speed
decides, so its hashes are others.

Setup `software`:

| Stop (ms) | Emulated time (ns) | Instructions | Picture | Named answers |
|---|---|---|---|---|
| 20000 | 20000000000 | 4236456068 | `1eae70c472687687c49bbfe38125671d` | `d957a46658c02c0dc47593a86f90b624` |
| 40000 | 40000000000 | 9691687169 | `66ea18e5d04d7cdebf5e532276e003e7` | `50687c964304ceddb8dee8ce76ed6ea2` |
| 60000 | 60000000000 | 14641959219 | `f85dd003f5ddc971364659b460204036` | `37f2d5e318dac9a2fa9c8b6c8944d071` |
| 80000 | 80000000000 | 16742809059 | `a63ffdaa13f92a2f33deee7ec03eaf62` | `8f2b2145df1d243ab7f5d1a802ec89cf` |
| 100000 | 100000000000 | 18410323814 | `abb19adc90a443e7051638aa8ac3c6e8` | `bb93b6340fb5e0e59504d344f1bc21f2` |
| 130000 | 130000000000 | 26398680864 | `d4cb5f22268217c2459600af7f493bab` | `a57888e035c12ee4ea301db9e723101f` |
| 160000 | 160000000000 | 35056697683 | `59a46503db541d55eb411969e5eb07fa` | `d6a12108ae42e6ab3da04942b6f1cc8d` |
| 170000 | 170000000000 | 37939109103 | `79338823005ae0675993f79797e9602f` | `fe4441996726d24b221ce2a5b91a516e` |
| 180000 | 180000000000 | 40821381348 | `6a529b177807280fa89c163ad4bc9000` | `08dbb9d29000dffd86e61db7d515fd59` |
| 185000 | 185000000000 | 42261344740 | `a40927bd41c042bd89d8085e21b224c7` | `45142b0186d0499c53b4d2bd2bb10fd3` |
| 190000 | 190000000000 | 43693998418 | `4d5f1dd6c15189a98ff2ae9eb173ca86` | `21b3055bd94cc86b969fdb8f4661f52c` |

Setup `opengl`:

| Stop (ms) | Emulated time (ns) | Instructions | Picture | Named answers |
|---|---|---|---|---|
| 20000 | 20000000000 | 4236456068 | `1eae70c472687687c49bbfe38125671d` | `d15675896aa1a6f865281415bde721ad` |
| 40000 | 40000000000 | 9691687169 | `18e91e0a09b345601f02db65b6c2e104` | `7f1190e4e1943cf5268d9c63d3ff1f9f` |
| 60000 | 60000000000 | 14641956521 | `f85dd003f5ddc971364659b460204036` | `8ccddc45da398e3986afc3a519ac34f8` |
| 80000 | 80000000000 | 16742806361 | `1eee8d994bf42e6e039c5143c224232c` | `5dc8a4ff8f2b0e0e5ff0c7bb6e556975` |
| 100000 | 100000000000 | 18410321116 | `cf9343a05b99ca92a84784b517863fb3` | `1dd9dc03c49ecddb3acd27a3eadb7b46` |
| 130000 | 130000000000 | 26398678166 | `6af40b0684df04c3eb5b2a12e6db0833` | `a31d1b6ac43e49facb248ef0e3d95abe` |
| 160000 | 160000000000 | 35056694985 | `ce1c0f577f9d7239827ad42152995dc8` | `57238a083d244fa435d75432013edc22` |
| 170000 | 170000000000 | 37939106405 | `1bd6ef69916955fb7a6279e31ffcd74c` | `c9fde7086d497031705e983df290526b` |
| 180000 | 180000000000 | 40821378650 | `75abe717424a03ed0c695b14ed0e12e9` | `a30f453cdf46f21b69b834bb3facc8e6` |
| 185000 | 185000000000 | 42261342042 | `5fe7d90d32c25d087abe9033cf0973bc` | `1d0572e28d78287f1a32ec283791c1ae` |
| 190000 | 190000000000 | 43693995720 | `aefdeb09ec84e09e98cc9bcfdad3630e` | `a9ad177b6b1c245d50856125f8abe604` |

## Scene: lot

    python fixtures/run.py fixtures/the-sims-2/lot.plan.json \
        --setup software --exe RUST-DOS --work WORK --name NAME \
        --arg game=INSTALLED --arg disc=CUE

- **What it runs:** `SIMS2.EXE` from power-on, in an install whose
  game options are set to 1024x768: the clicks are at that size. Escape
  at 40 s and 60 s skips the films. At 80 s it clicks Pleasantview on
  the chooser, and at 90 s Play in its dialog. At 150 s it clicks the
  welcome's tick, at 160 s the Goths' house, and at 170 s the button
  of its dialog that enters the lot, which has loaded and shows its
  first hint by 230 s.
  Stops at 20, 40, 60, 80, 90, 100, 130 and 150 to 170 s every 10 s,
  then every 5 s from 180 to 230 s.
- **Setup:** `software` only, as in the neighborhood scene.
- **What it reaches:** the lot load, with the game's three calls each of
  VERSION's GetFileVersionInfoSizeA and GetFileVersionInfoA on its own
  `Sims2.exe` (#3401), and the lot's first frames. Between 170 and
  180 s, the game's one GetDiskFreeSpaceExA on C: counts the free space
  of a folder drive with an overlay (#3400): `free_space` in
  `/api/stats` counts the host folders read and the files statted.
- **Limits:** it plays nothing on the lot.

### Results

Builds: #3420's branch at 0a89b2a0b, and main at 0f118d04c with only
its counters (0b2d32f8d, dc1f8bbb4 and 275b69cde), release builds. The
two ran the same instructions and drew the same pictures at every stop.
The game's one count of C:'s free space, between 170 and 180 s, lists
and counts 256 host folders and stats 309 files on both. The host calls
that count made (`free_space.host_stats` and `host_listings`) are
1,634 path stats and 295 listings on the branch, and 2,373 and 295 with
main's overlay code. That is the only named answer that differs, from
180 s on.

`host_files` counts every call on the machine's thread, and isn't in
the answers: its count for a scene depends on the host's speed, through
the folder cache's `RECENT` window.

Setup `software`, the branch:

| Stop (ms) | Emulated time (ns) | Instructions | Picture | Named answers |
|---|---|---|---|---|
| 20000 | 20000000003 | 4240183812 | `e5f4620d7208bb980cd9fa7bc2cfa1dc` | `d08f7068ab35c7bda93d6d53bb27e922` |
| 40000 | 40000000000 | 9693972730 | `8b71305bcee859588d2057c5df08da4a` | `52d9f85195e6614b1eddef0283fa43ef` |
| 60000 | 60000000000 | 14642854134 | `ad2622eb4648144a4099f12884818479` | `a9d4fdf7abd1952b07ed193d518d70f6` |
| 80000 | 80000000003 | 16763299139 | `371713767f30595cafb823e29e129963` | `fa243e6eeae40fb107a8f288418c636b` |
| 90000 | 90000000000 | 17726117798 | `e6c568d2aacace37f80b0c9f6ff969bb` | `7a74fd27466a7bc1042dc5ea87bba4b0` |
| 100000 | 100000000000 | 19836573314 | `f2eb15cc7b78960c79fc1096dfba0a37` | `8854c2db0819554e1a274d5dee834e04` |
| 130000 | 130000000000 | 28592571972 | `54f68c1288a87b7aee835f04222636e7` | `84bb1c0f9b4e93f4f1712e3c405ab039` |
| 150000 | 150000000000 | 34377001355 | `346d490444572ddf04abbb50a0ad2f80` | `bbaa694de9705118bd2f28a77b747397` |
| 160000 | 160000000000 | 37260714703 | `de863359d08c0ea698849a199571769b` | `93702548283254e0c9e4a8b7967f230b` |
| 170000 | 170000000000 | 40157720845 | `696a232484fdf2d15c6158008912816c` | `ca09f93109029dda2014d1cac8492f83` |
| 180000 | 180000000000 | 42939189358 | `822133675d703a8a2fabdb412ce61906` | `e6100899b5715462953b7a05b8416375` |
| 185000 | 185000000000 | 44369775224 | `f7403d241e8f68cd2e6c1bd8141ee2b6` | `a269b6db690c2061a1f5f0033b85bc5b` |
| 190000 | 190000000000 | 45861082629 | `6fe4acdce7ccb788a5d19a5d7bc09270` | `cc7b7b95cf0ad717f36683173fd0ede7` |
| 195000 | 195000000000 | 47136945731 | `55104c75de5dd4ae242ec94292b16f0a` | `2bb53497f366d2ca65147557a3d8d39e` |
| 200000 | 200000000000 | 48631675819 | `aff080dda4ced0c655508e2d4e370d6b` | `8102ee8489f89357fe7514ea3234282d` |
| 205000 | 205000000000 | 50012155046 | `3c8507087b1486253365ae2d243ec587` | `fa30a7c87d5f7d93e8621d8f2eb33d07` |
| 210000 | 210000000000 | 51292358624 | `3c43a56d5611c08bba46b479eaa2e1fa` | `aad8db16156bf631c99afe92344b808a` |
| 215000 | 215000000000 | 52739602821 | `a2929a71fb4ef108bcf55df56eb9be98` | `7923e7096bb2e0bd3520c8ac352eeddd` |
| 220000 | 220000000000 | 54226652511 | `7ae509fbcf3548bd4007f9d9c1caec4b` | `32cfe45e8bea0129f1509814c38f9377` |
| 225000 | 225000000000 | 55715268030 | `371ba72ae92efb7cfb8e4fb34a05fd5f` | `58a8886dbb2cd1a5b0392027e5f1572e` |
| 230000 | 230000000000 | 57136849447 | `d7258819ae0ca9cde1d808eac7f69efe` | `3c45b3acbe6c6eab366b782161a0734f` |

