# The Sims 2 (2004)

## Release and setup

The release is the US one of 2004, `Sims2.exe` 1.0.0.932, checked by
the hashes in `files.json`. `--arg game=` is a folder with the game
installed in `PROGRAM FILES\EA GAMES\THE SIMS 2`, used as C: with an
overlay, and `--arg disc=` is the cue sheet of disc 1, mounted as a
read-only CD-ROM on D:, which the game needs to start. `files.json`
checks `Sims2.exe`, `ijl15.dll` and the disc image. The game runs on
the built-in Windows 98 SE, through its D3D9.DLL.

The disc is mounted with `-pregap unreadable`: the game reads the first
track's pregap when it starts, which the image doesn't keep, and with
that pregap read as zeros it ends with a page fault before its first
window (#2925). The results below come from a main that failed those
reads, as the option does.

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
- **Setups:** `software.conf` and `opengl.conf`, the same settings: the
  built-in Windows 98 SE, a ToadForce, `pentium_iii`, 256 MB. The
  `software` setup draws the ToadForce in software and `opengl` with
  the OpenGL renderer, which each checks at every stop. 300000 cycles,
  from 2004-09-15 12:00:00.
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
another.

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

- **What it runs:** `SIMS2.EXE` from power-on, as in `neighborhood`
  up to the chooser. At 80 s it clicks Pleasantview, and at 90 s Play
  in its dialog. At 150 s it clicks the welcome's tick, at 160 s the
  Goths' house, and at 170 s the move-in button of the family's
  dialog. The lot loads from 170 s and is on screen by 240 s, with the
  aspiration tutorial's first page. Stops at 20, 40, 60, 80 and 90 s,
  100, 130 and 150 s, then every 10 s from 160 to 330 s.
- **Setups:** as in `neighborhood`. The `software` setup also records
  the recompiler's `dynrec.blocks`, `dynrec.flushes` and
  `dynrec.live_blocks` from `/api/stats` at each stop.
- **What it reaches:** a lot load, which translates more code than any
  other scene of the game: with 128 MB of code memory it filled and was
  flushed 6 times from 170 to 240 s (#3292).
- **Limits:** it doesn't play the lot.

### Results

Build: main at 62d7e736e, a release build, setup `software`. The
instructions differ from those of the branch of #3382 by 2,131 from 60
s, as two runs of one build can (#3206).

| Stop (ms) | Emulated time (ns) | Instructions | Picture | Named answers |
|---|---|---|---|---|
| 20000 | 20000000003 | 4240047853 | `e5f4620d7208bb980cd9fa7bc2cfa1dc` | `2018480a6ca01d4364f290e6560d8c27` |
| 40000 | 40000000000 | 9698140185 | `ee1833f76365081358923a029b8c1f41` | `d02166acaedea8beb1ce23b18fe53a63` |
| 60000 | 60000000000 | 14646479881 | `ad2622eb4648144a4099f12884818479` | `78cae4c1717eade32a6e27bc089fe2dd` |
| 80000 | 80000000000 | 16727315589 | `5125bce072191ea6057e9cd963b970a4` | `e1b486f4735ff2c40528819d2e034c80` |
| 90000 | 90000000000 | 17703820148 | `c7f81a5e4d488e5aac6b0b5656977fa3` | `cb0d99da7ac1b0f60fead4d988bdcb14` |
| 100000 | 100000000000 | 19814328452 | `f2eb15cc7b78960c79fc1096dfba0a37` | `93b0e5bfc75968b96cb22a8ed1ca2f38` |
| 130000 | 130000000000 | 28567826237 | `2ccaecf26fad3005fb61943f47749b92` | `409eacc2aa68bbc7f568007683143f3a` |
| 150000 | 150000000000 | 34352659012 | `f9aee2c7d5610e0da4748606f690db97` | `eae55902f325c3872a5417f45ae51972` |
| 160000 | 160000000000 | 37236184255 | `0f2169f8230d0078b4e4235c9b3bbc78` | `f42ab84cb352c90fb563f691e13989b3` |
| 170000 | 170000000000 | 40130326551 | `c44bbddc036df85267d1cef5c6401e1c` | `22bf7e5638bc6b5343823299576f2364` |
| 180000 | 180000000000 | 42906557117 | `93b042a6a63584cb81d9946e2149b878` | `e9d4b3bcc645161666814894cb81c149` |
| 190000 | 190000000000 | 45829281531 | `9d715531d372454b1cd478e0334dc9aa` | `a13a5ad7d9158b1b8c409b406e98f3dc` |
| 200000 | 200000000000 | 48602832720 | `2db404f4a049e0230a3cac3d08154c65` | `c0d253b4c60501e15a116803b3cb6c9c` |
| 210000 | 210000000000 | 51269505736 | `70fc650bbc0064abecb8f02c36a88852` | `c34e9baeb1e2aff9427a17189b27c3ca` |
| 220000 | 220000000000 | 54200850049 | `7ae509fbcf3548bd4007f9d9c1caec4b` | `dca78a9510f7008e84442e5f325b2c3e` |
| 230000 | 230000000000 | 57104809015 | `bc8c2386108503379ed60dc59df13b1c` | `86377634b483d6f005dfd94eb394d6d0` |
| 240000 | 240000000000 | 59783523610 | `eca5fbf995fd2b0c49cfe5696f7b09cb` | `c1e5a6fdab7cf84afa8856a5e9a2fe4e` |
| 250000 | 250000000000 | 62473036280 | `36eebb3539068c34c428ee8d81eed928` | `701e1eae191f929eb6fb84acaf21f4f2` |
| 260000 | 260000000000 | 65147967346 | `45daaab2afc856bc64778b44497b7455` | `019589db72fb63bce093b369eae038dd` |
| 270000 | 270000000000 | 67820995781 | `9c3e968a39a96d06679ee4e98c1bb69d` | `02c9c1657c72b65c4674f6c6fe067dde` |
| 280000 | 280000000000 | 70493430611 | `b64d77220257eb20a3fc149daadc0c05` | `1c740409c11e7196fe29e0141bc84e13` |
| 290000 | 290000000000 | 73164922402 | `010930dd8704950be2b40953327e78aa` | `e2fae49babd92664bd5eaf410f313a20` |
| 300000 | 300000000000 | 75837827004 | `2e458f9000cce64b27fc1472f7481d5a` | `f1fdcac28c6ae7041d1d12344eb2efd3` |
| 310000 | 310000000000 | 78512060244 | `e55baa3f9789867015896372f7a76a2d` | `e2107cf283d2274f1d39e4dab2befbb1` |
| 320000 | 320000000000 | 81187120235 | `7b0f9c192eae80dce69c478c5ef8977d` | `a27860909801d91f14dcad7bdfb94888` |
| 330000 | 330000000000 | 83861174660 | `eb5d101267a9c50543b444ac44c77466` | `23fbe2e4184feb78f1fbcbfd0c6ab039` |
