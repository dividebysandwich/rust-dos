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

    python fixtures/run.py fixtures/the-sims-2/lot.plan.json         --setup software --exe RUST-DOS --work WORK --name NAME         --arg game=INSTALLED --arg disc=CUE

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
  `Sims2.exe` (#3401), and the lot's first frames.
- **Limits:** it plays nothing on the lot.

### Results

Build: main at 64f9ec66a, a release build. Setup `software`:

| Stop (ms) | Emulated time (ns) | Instructions | Picture | Named answers |
|---|---|---|---|---|
| 20000 | 20000000003 | 4240047853 | `e5f4620d7208bb980cd9fa7bc2cfa1dc` | `1b945c0b08f4002de1d996f594adfdfe` |
| 40000 | 40000000000 | 9698140185 | `ee1833f76365081358923a029b8c1f41` | `8c40462f994ce5093c8cb0c0c321622e` |
| 60000 | 60000000000 | 14646480081 | `ad2622eb4648144a4099f12884818479` | `77e51ee0e4f329233da77c88cd7a8a37` |
| 80000 | 80000000000 | 16755415122 | `5125bce072191ea6057e9cd963b970a4` | `82e5f9e3d8dd0fcf8a5fff8510c73690` |
| 90000 | 90000000000 | 17718277686 | `c7f81a5e4d488e5aac6b0b5656977fa3` | `36219b1374986579cfb412715f5d74ce` |
| 100000 | 100000000000 | 19828762576 | `f2eb15cc7b78960c79fc1096dfba0a37` | `6d2a3531d491f5de402a3af018c40fa0` |
| 130000 | 130000000000 | 28577903817 | `b2917254b26bd134101d4d825f17062c` | `beea704a105bfb74fafc40560da6937c` |
| 150000 | 150000000000 | 34362286065 | `06a78de9d98b8f07b184a7cb3df51314` | `a3b6f92f5c6574fb51571861fc58a844` |
| 160000 | 160000000000 | 37245182235 | `9b9f25bc591ed775a24f7cadf075643c` | `946ef0e613e9ec2a9b01a2e7f38660e9` |
| 170000 | 170000000000 | 40139549808 | `32331934516801e058e81d45bc748a2e` | `cc28251ae805df3306acecbfde337857` |
| 180000 | 180000000000 | 42913059390 | `93b042a6a63584cb81d9946e2149b878` | `b6e14ba48a9bc169a07ae5919a3b4ca5` |
| 185000 | 185000000000 | 44343425081 | `9337dc332142483101c296e0b3b83bbe` | `366088acee46b1d097ef8d7f3c594d70` |
| 190000 | 190000000000 | 45834328528 | `9d715531d372454b1cd478e0334dc9aa` | `67f4cdd9a76176277ee018fc1edb5d7c` |
| 195000 | 195000000000 | 47108229657 | `75be96297afa773db18dd9e24cef152e` | `605672a0736cdd81ba4718e0ebb5ccac` |
| 200000 | 200000000000 | 48602549812 | `2db404f4a049e0230a3cac3d08154c65` | `a8d6524e8a8afbb352e6c273ee9e9ec8` |
| 205000 | 205000000000 | 49989259111 | `4e6b08473afb0b07ebcae27ad7f43b3e` | `8193087477409bd66077ffd85a24e835` |
| 210000 | 210000000000 | 51272955258 | `70fc650bbc0064abecb8f02c36a88852` | `b9570f20c5c9cb3d6a39ba6e894c179b` |
| 215000 | 215000000000 | 52720573840 | `5a4308e42e4daa1434794b486b773df2` | `687b1650207d7c6f7c98eb66fe857ef4` |
| 220000 | 220000000000 | 54207193190 | `7ae509fbcf3548bd4007f9d9c1caec4b` | `5ff6d9501ff4f8c312c71e265bd74b16` |
| 225000 | 225000000000 | 55696172021 | `02257d50fca3d3e8f55e4ede038b29d0` | `cb77c749efd905e62b9a5ad340ff6bda` |
| 230000 | 230000000000 | 57115230078 | `5d1b4f6d0b78a41acaccb0a2d4ddf0dd` | `aba48dc2ab1471d732d6d7a15b501333` |
