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

- **What it runs:** `SIMS2.EXE` from power-on, as the neighborhood scene
  up to the welcome. At 80 s it clicks Pleasantview, at 90 s Play, at
  150 s the welcome's tick, at 160 s the Goths' house and at 170 s the
  button on the family's card that enters the lot. The lot loads from
  180 s and shows by 240 s, with the first page of the aspirations
  tutorial. Stops every 10 s from 160 to 330 s, and at 20, 40, 60, 80,
  90, 100, 130 and 150 s.
- **Setups:** `software.conf`, as the neighborhood scene. The plan has
  the neighborhood's `opengl` setup too, which hasn't been run on it.
- **What it reaches:** the game's GetDiskFreeSpaceExA on C: as the lot
  loads, which counts the free space of a folder drive with an overlay
  (#3400): `free_space` in `/api/stats` counts the host folders and the
  stats of that count. Then the lot itself, drawn in software.
- **Limits:** it sends no input in the lot.

### Results

Build: #3404's branch at 6d8b523fa, a release build. Its one count of
C:'s free space, between 170 and 180 s, reads 255 host folders and
stats 309 files, all `.package` files and a temporary file that the
game has open for writing. Its first commit, a632bc3eb, which adds only
the counter, stats 2,371 and runs the same at every stop.

Setup `software`:

| Stop (ms) | Emulated time (ns) | Instructions | Picture | Named answers |
|---|---|---|---|---|
| 20000 | 20000000003 | 4240047853 | `e5f4620d7208bb980cd9fa7bc2cfa1dc` | `f44bc6ef9d5a91b4e57ac32a990fcee9` |
| 40000 | 40000000000 | 9698140185 | `ee1833f76365081358923a029b8c1f41` | `50eff4335ae55ef0d5ad1efe79636369` |
| 60000 | 60000000000 | 14646480081 | `ad2622eb4648144a4099f12884818479` | `1a250a8968748c821bb3ef370a464dee` |
| 80000 | 80000000000 | 16755415122 | `5125bce072191ea6057e9cd963b970a4` | `10f6343facde37de931ffd60eda3a4f0` |
| 90000 | 90000000000 | 17718277686 | `c7f81a5e4d488e5aac6b0b5656977fa3` | `7ff781759fe3fe9f7546c37300cc9365` |
| 100000 | 100000000000 | 19828762576 | `f2eb15cc7b78960c79fc1096dfba0a37` | `8edc2ea85a97175cf5ba414761212ca0` |
| 130000 | 130000000000 | 28577903817 | `b2917254b26bd134101d4d825f17062c` | `87e2b801e9adc614f0e11eb922dc52cc` |
| 150000 | 150000000000 | 34362286065 | `06a78de9d98b8f07b184a7cb3df51314` | `3948d83e6c9fa9f4752490abafeab4b6` |
| 160000 | 160000000000 | 37245182235 | `9b9f25bc591ed775a24f7cadf075643c` | `0a22f8b3b2a52082bf1b0acbde56ff12` |
| 170000 | 170000000000 | 40139549808 | `32331934516801e058e81d45bc748a2e` | `114556aa33dd808afbbb4b0cf024546c` |
| 180000 | 180000000000 | 42913059390 | `93b042a6a63584cb81d9946e2149b878` | `da3dcac9c4fcf53b0599a107e2be00ed` |
| 190000 | 190000000000 | 45834328528 | `9d715531d372454b1cd478e0334dc9aa` | `04491eda1f8992ad03b9f7b2a95005e4` |
| 200000 | 200000000000 | 48602549812 | `2db404f4a049e0230a3cac3d08154c65` | `cec809cbf05bdf4add0703efb8c4f57e` |
| 210000 | 210000000000 | 51272955258 | `70fc650bbc0064abecb8f02c36a88852` | `553396713a65ee00f717c9b39507e8eb` |
| 220000 | 220000000000 | 54207193190 | `7ae509fbcf3548bd4007f9d9c1caec4b` | `efff38153fdc62f959c32c42a1ff2149` |
| 230000 | 230000000000 | 57115230078 | `5d1b4f6d0b78a41acaccb0a2d4ddf0dd` | `a359e6a88ebfa5b261bc60d974e82168` |
| 240000 | 240000000000 | 59813346147 | `f78b2ec49c4574e323d501f6743242a3` | `bcec391ddbec2015adfe10d1c17d4cef` |
| 250000 | 250000000000 | 62522021949 | `16ef387dd7d99f6b5c6f0b3b26bb1420` | `caae99191b912e53f189f9f556d1831f` |
| 260000 | 260000000000 | 65216731527 | `db7270c53be70190958af9feac0a3e2b` | `7925098d49c00f59c68d2c627900fed1` |
| 270000 | 270000000000 | 67906501492 | `3bfbcf0bfe2006fd25c91b9c8a2e7fe4` | `8a8f5ebc06a7bcd2c12640ee6ff67f31` |
| 280000 | 280000000000 | 70596419086 | `ef72beded6c543868de8eccdc8eea1df` | `df35dbc106cfe3cf4ea4c3532f056196` |
| 290000 | 290000000000 | 73284543467 | `a9a917ad849e21f2ca178cb2f686c984` | `5a524b2e7140aafafbf681c255ef9fbc` |
| 300000 | 300000000000 | 75974006511 | `847447ea666f0abecd6787a7916f1d03` | `abd949fb3654c56199aac548876d833f` |
| 310000 | 310000000000 | 78665767459 | `200e4e529456c24bf4825c5bbbc3f546` | `09a5b472b1e83fd838e43231d38a1d3f` |
| 320000 | 320000000000 | 81357653826 | `da1d7e2c647f42a770fd486dbe84de61` | `cb542be61eeb85a30a3a91f16733937e` |
| 330000 | 330000000000 | 84049048213 | `6e25b481561321d6061b641c301e4818` | `11eac2889f6ac86274d14daa027b9e10` |
