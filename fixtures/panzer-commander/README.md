# Panzer Commander (1998, CD, version 1.0)

## Release and setup

The CD, installed with its own setup on the built-in Windows 98 SE, into
the folder that the setup offers. The XXH3-128 of `Panzer.exe`, of
`Config.ini` and of the disc image are in `files.json`. Nothing else in
the install is, so another install can give other results.

- `--arg game=DIR` is the folder that the install is in: C: in the
  machine, with `Panzer Commander` in it and the registry file
  `REGISTRY.REG` that the built-in Windows reads at the root.
- `--arg disc=FILE` is the game's CUE sheet, which is D:.

Every setup has a `pentium_ii`, 128 MB, the install as C: with an
overlay, and the disc as D:. 150000 cycles, from 1998-12-01 12:00:00.

- `voodoo3` (`voodoo3.conf`): a Voodoo3 drawn in software.
- `toadforce` (`toadforce.conf`): a ToadForce drawn in software.
- `toadforce-gl` (`toadforce-gl.conf`): a ToadForce drawn with OpenGL.

The renderer is checked at every stop. Deterministic runs always draw
the Voodoo3 in software, so its OpenGL drawing needs a live run.

## Scene: training

    python fixtures/run.py \
        fixtures/panzer-commander/training.plan.json \
        --setup voodoo3 --exe RUST-DOS --work WORK --name NAME \
        --arg game=DIR --arg disc=FILE

- **What it runs:** `PANZER.EXE`. Escape goes past the two films, and
  three clicks go through Single Mission to the first mission,
  1-Training, which starts with the tank driving.
- **What it reaches:** the tank from behind at 60 and 64 s, the gunner's
  sight at 66 s, the commander's hatch at 68 s, a shot at 68.6 s, a
  vision slit at 71 s, and the tank from behind again at 80 and 90 s.
- **What it shows:** the ground up to the horizon. The game makes the
  levels of each ground texture as separate mipmap surfaces, attaches
  them to each other with `AddAttachedSurface`, loads them with
  `IDirect3DTexture2::Load`, and draws the ground with TEXTUREMIN
  MIPLINEAR. Where a build doesn't attach or load them, the ground is
  black past the nearest metres (#4398).
- **Calls to count:** 30 `AddAttachedSurface` calls between mipmaps and
  18 `IDirect3DTexture2::Load` calls in a `--trace-3d` file.

## Scene: turn

The same start with `turn.plan.json`. From 64 s on the tank turns left
and right while it drives, seen from behind at two distances, then from
three places inside the tank (92 to 103 s), and from behind again up to
118 s.

The game's Texture Filtering option is on in both scenes, its default.
To run them with it off, copy the install and set `TextureFilter = FALSE`
in its `Config.ini`. The runner reads the `files.json` beside the plan, so
copy this folder too, put the changed file's hash in the copy's
`files.json`, and run the copy's plans. The game then draws with
TEXTUREMIN NEAREST, which takes no lower level.

### Results

Builds: main at 8a1fed406 and #4402 at b55c04542, both `cargo build
--release` on Windows. Instructions and named answers are the same on
both at every stop. The hashes are the XXH3-128 of each picture's RGB
bytes.

Scene turn, setup `voodoo3`:

| Stop (ms) | Instructions | main | #4402 |
|---|---|---|---|
| 12000 | 1789741278 | `0ff893b646b07899fdcb93f47aae263f` | `0ff893b646b07899fdcb93f47aae263f` |
| 24000 | 3585588318 | `43ab0aa37dbdcfb36028a8f686bfb75d` | `43ab0aa37dbdcfb36028a8f686bfb75d` |
| 32000 | 3889219814 | `aa2e1b8d4b728374a11d9d1d1e6f3448` | `aa2e1b8d4b728374a11d9d1d1e6f3448` |
| 36000 | 3905829341 | `5874b17675d1ae98a17c0738469ae429` | `5874b17675d1ae98a17c0738469ae429` |
| 40000 | 3935028795 | `0b33f516a0d5b67865461e4cf1e2a767` | `0b33f516a0d5b67865461e4cf1e2a767` |
| 60000 | 6899425209 | `b013f836060e81e57555eb7b4e608765` | `13bc8d90bd7a0d31974651cbfdb9de26` |
| 64000 | 7497286711 | `b563d7e1c83a88a878bbdcd0fe610afa` | `f5fa168915bcf037c84da82b4a58fdd3` |
| 66000 | 7796235835 | `9fd82fccf53295fa5f4384e46d43285b` | `f0965ecef8380a754d24d12f9da4d721` |
| 70000 | 8394134601 | `f3f55be2ec9dc6f09a5bda37e22f5450` | `7eb03e9dd9a6d3edb1866f8ab718292b` |
| 73000 | 8842186294 | `43fda050aba1d07d8ba962cadee7c707` | `a92488ef09210a844bc74cb942cf927c` |
| 78000 | 9589921312 | `52e84b947aa237b7bd4ab2a45a35e337` | `c17fa314b3d2025959a52167e72b5cc6` |
| 84000 | 10487957450 | `6d342f3e76822e839cb53bbfec98542a` | `d16be9d918bab3464e18a28b3762172c` |
| 86000 | 10786661297 | `24be349a85f0c0a7552e57a56006cd3d` | `28e9ed207c8d8cf3ff0709eeb4433ee4` |
| 90000 | 11384452592 | `df982e8b011b06cd3d5630c41a0bd96b` | `8ee5d206981dd52b0f8da8d290083868` |
| 92000 | 11663230782 | `77b2002d53e3d347a61a7f4c6a8df386` | `43af98b043b699907b5a7b00c58d9ef3` |
| 94000 | 11933254666 | `a66ca498d3a13b370234cb1662614a81` | `328d482edd1efa2eea714b71e37483a9` |
| 98000 | 12441705054 | `3d220dc41e97cdacbe716e4bfafeb96e` | `15ed36f6fc03ce0561fccf30b0d70a2a` |
| 100000 | 12688466816 | `df0e52824b97dcedc7ab1dbe1c71b4d2` | `803273d93bcec621fc7694c05190752d` |
| 103000 | 13035270772 | `51bdc1f0e78b9b051dac53ec08e8acd5` | `d5bbbc15db208543f06c8575fdcd3118` |
| 106000 | 13483023401 | `c97651ba4cbf065f27b1ca37e71769fa` | `a771b578252ec99b8b64d8efc7de20da` |
| 110000 | 14080382400 | `1b8501e637a903c2d6c7860182ae5174` | `e444c5b10efbeaffad83eb44e499cbb9` |
| 118000 | 15277011054 | `fe5ed19bf7a9c1c621158df958d073ab` | `bade1cfd2f0097338537ba4bc6eaa0dc` |

Scene turn, setup `toadforce`:

| Stop (ms) | Instructions | main | #4402 |
|---|---|---|---|
| 12000 | 1789754473 | `0ff893b646b07899fdcb93f47aae263f` | `0ff893b646b07899fdcb93f47aae263f` |
| 24000 | 3585601522 | `43ab0aa37dbdcfb36028a8f686bfb75d` | `43ab0aa37dbdcfb36028a8f686bfb75d` |
| 32000 | 3889298283 | `aa2e1b8d4b728374a11d9d1d1e6f3448` | `aa2e1b8d4b728374a11d9d1d1e6f3448` |
| 36000 | 3905882881 | `a479dcedb4eef36e52aafdadffd56151` | `a479dcedb4eef36e52aafdadffd56151` |
| 40000 | 3935091509 | `671f9bb0fc3a69a8cc6f99f42ea1d4d3` | `671f9bb0fc3a69a8cc6f99f42ea1d4d3` |
| 60000 | 6901978206 | `635ecd20c275fc6ed5ae8f434c4286b2` | `51040103d90dfcfd80bff0bc79645bf2` |
| 64000 | 7499832760 | `15bdb3ad2f5b94a97f34d328c2c43e99` | `f774da3a38ef2d4e9d0bafafad1019de` |
| 66000 | 7798774213 | `c7e284567f92be4412fb3c7b36db9a06` | `b481719d36f29dc01bc1797688f46ba1` |
| 70000 | 8396737846 | `68c1bdc367f03a3cde19c274fa4f30ad` | `2d2e54abeaba3992703369819f8998ae` |
| 73000 | 8844647347 | `00b30d41d5cc3034fcb08b8d85822da0` | `de3f554b09f88f276e7978958d359d1e` |
| 78000 | 9592307204 | `370a536e645816d78b8dfa156462cd70` | `eccf3cf911daa558461c3e51976d4858` |
| 84000 | 10490327604 | `a06013ff78fe8116f796e8f29c876d03` | `f5fbc542b53ce62afc86b2a58cc158fc` |
| 86000 | 10789165628 | `e0a046ab24a34152fec7d4f752c452d9` | `0a5ff438226419c931d01b047e06a3ee` |
| 90000 | 11387344328 | `50e5bdd02173fcc68d8a827727b9d97f` | `7774fea84ddafbc8316b045650629b29` |
| 92000 | 11664960297 | `d751d3dc03ae8e721187e231ad531362` | `f57f1a80782fadb194ac4523e5fa7048` |
| 94000 | 11935238425 | `b70a261becb5a2c5d26b069e875ec7eb` | `8a0e010e3f41653fa1e93dfbaa54fe24` |
| 98000 | 12440725960 | `9e2f85d71ebaf7000e8a6285525bbdae` | `db04f6c7e641e9c3f3350029c3cd97f1` |
| 100000 | 12686486731 | `dcd3c7857c8a0a6bea666c1c063097cf` | `6cc84ab0aa04de43e9cb4ca32b898a4f` |
| 103000 | 13033277730 | `028ba0038560d2ea2c7099aa785227f7` | `35d04395571860d45ab8faa693462a82` |
| 106000 | 13481186928 | `c7b49463d9dd37ad39acdc5cb80dd392` | `9a04541d2646619cff69736c73768304` |
| 110000 | 14078595193 | `44421859cf7fd0b4959b6e55a1205b2c` | `cd61295cb36cc05aed0cba7e29e02781` |
| 118000 | 15275240330 | `ee2e8f8ff26127b6639bfd7ae5821847` | `755179a3edb20d54761ec1364e53e745` |

The pictures differ from 60 s on, when the ground shows: black past the
nearest metres on main, textured up to the horizon with #4402.

## Scene: setup

    python fixtures/run.py \
        fixtures/panzer-commander/setup.plan.json \
        --setup install --exe RUST-DOS --work WORK --name NAME \
        --arg empty=DIR --arg disc=FILE

- `--arg empty=DIR` is an empty folder, which is C:. `setup.files.json`
  only checks that it has no `WINDOWS`, so look at the folder before a
  run. `--arg disc=FILE` is the CUE sheet, as above.
- `install` (`install.conf`) is `voodoo3` with the prompt of D: in place
  of the game.
- **What it runs:** `SETUP.EXE` from the CD. Enter goes through the
  welcome, the folder that it offers and the question whether to make
  that folder. The files are copied by 120 s, where a click on No skips
  DirectX 5, and a click on Yes at 125 s opens the readme. The readme
  is Rich Text of 1.4 MB in `Readme.txt`, which the setup gives to
  Notepad. Enter at 131 s answers the question that comes then.
- **What it shows:** Notepad's window full of RTF code at 131 s where
  Notepad opens the file. Where it asks whether WordPad should open it,
  as on Windows 98 SE, the question at 131 s and the readme as text in
  WordPad at 137 s (#4401).

### Results

Builds: main at 774accb3b (`--release`) and #4454 at 416e87f61
(`--profile quick`). Instructions and named answers are the same up to
125 s, and the pictures up to 125 s too.

| Stop (ms) | main | #4454 |
|---|---|---|
| 131000 | `d03d3fc15152795539033e35c18d7c48` | `23043d191f4c95fba11f6bb8df0bde1c` |
| 137000 | `d03d3fc15152795539033e35c18d7c48` | `0a6d977c09b439490675e6f6da9e6ea1` |
