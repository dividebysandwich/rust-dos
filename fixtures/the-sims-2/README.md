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
