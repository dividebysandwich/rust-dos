# The Sims (CD)

## Release and setup

The release is the US CD (Rev 1, English and Spanish), with no patch.
`Sims.exe` is its SafeDisc loader and `Sims.icd` the game, and
`files.json` has their XXH3-128 with those of the disc's CUE sheet and
its one track.

- `--arg game=DIR` is the C: drive of the built-in Windows 98 SE, under
  an overlay: Windows' files and the game as the disc's own setup
  installed it to `C:\Program Files\Maxis\The Sims`, with Windows Media
  Player 6.4 from the same setup.
- `--arg disc=FILE` is the disc's CUE sheet, which is D:. The game
  checks for it at its start.

## Scene: live

    python fixtures/run.py fixtures/the-sims/live.plan.json \
        --setup toadforce --exe RUST-DOS --work WORK --name NAME \
        --arg game=DIR --arg disc=FILE

- **What it runs:** `SIMS.EXE` from `[autoexec]`. The game loads to its
  title screen by 120 s and opens the neighbourhood by 170 s. At 175 s
  the plan clicks the Goths' house, which loads by 220 s, and "3" at
  225 s sets the fastest speed. The day's notices (the car pool at
  7:00, the school bus, a skill point) stop the clock until their OK is
  clicked: the plan clicks it at 230, 240, 250, 260 and 280 s. At 285 s
  "1" sets the normal speed, at which the next notice is hours of the
  game's time away, and the Sims go on with their day to the last stop
  at 345 s.
- **Setup:** `toadforce.conf`, the `svga_toadforce` machine, 128 MB,
  the built-in Windows 98 SE. The plan takes the ToadForce's software
  renderer with no OpenGL window. 200000 cycles, from 2000-02-04
  12:00:00.
- **What it reaches:** the game draws everything on the processor into
  a system-memory surface at 800x600 in 16 bits a pixel, its Sims with
  Direct3D's RGB software device (`IDirect3D3_CreateDevice` with the
  RGB device's GUID), and blits that surface to the back buffer of a
  flipping primary, so the card shows a VESA mode and flips its pages
  once a frame. `video.scanout` is `{"bpp": 16, "device": "vga"}` and
  `video.toadforce.commands` counts no draws at every stop after the
  lot loads; at 345 s, 13,778 flips and 53,682 blits.
- **Why the RGB device:** the game lists the HAL device and passes it
  over. Its `-3dhardware` option would choose the HAL, but the retail
  game takes only the options of a fixed list, and that one isn't on
  it, so the game draws its Sims in software on any card.
- **Limits:** one day on one lot, at the fastest speed and then the
  normal one, with the camera still. Nothing is bought or built.

### Results

Build: main at c89a3ac16, the kept release build of that commit. The
branch that added the scene, at 1a3523033, draws the same picture at
every stop.

| Stop (ms) | Emulated time (ns) | Instructions | Picture | Named answers |
|---|---|---|---|---|
| 30000 | 30000000000 | 4115851568 | `d28a80be64cc031bb18c484fa1db9d28` | `49339cb52eb483ac9e7f3b68fb916265` |
| 90000 | 90000000000 | 16114344048 | `51908376cc2cebd11455cd6be2dcfe06` | `2245fd668b226cbffeed15edd520f9b2` |
| 150000 | 150003738460 | 20116415587 | `7336e9e41f2760d66d4b28eed1a94402` | `3d32bc8fb7363b93b2544b916bf87d8a` |
| 175000 | 175000000000 | 21926396465 | `463ab9776d94a11db088c64a55bcd429` | `3601c3bee92e046e196d505fc965fcb6` |
| 220000 | 220000000000 | 25277068895 | `5e6d3123402545e2913c3a361482a832` | `f9badfcf6757dd08c413b40a65ca1ed7` |
| 225000 | 225000000000 | 25707975627 | `bf925f4d5062fabdf4c97f2fab7d6492` | `0dcba5ebcde5f1ae8dc955a15904a7ec` |
| 230000 | 230000000000 | 26306124576 | `405de334f29e91d4a43f6a2a5d712e2c` | `4a6165c46f9d426fef06a52451b8acb1` |
| 240000 | 240000000000 | 26926090152 | `8b4c71060d467237150103ab9dea19e4` | `6c4f903dbd86c2e5efd93bb2bc4d91ab` |
| 250000 | 250000000000 | 28319535176 | `6bf0a7fe661a16ddb5c272c62c4e7e16` | `704e27deb3f5e6fd2d07d95d5dd87215` |
| 255000 | 255000000000 | 29283473872 | `0661702d007db21a1a3580796ea898b0` | `bd78d0715be2d0f9cdaf2d019bf9239d` |
| 260000 | 260000000000 | 29802204990 | `eab58e11b57688e9825fe3888c10a294` | `1d03548c244c40d3048d77c398e7e36f` |
| 265000 | 265000000000 | 30757892109 | `6321464d611d6932c33059339ce6a718` | `9155fd127fdb7db039b4184394dd2bfc` |
| 270000 | 270000000000 | 31721863432 | `054c8aad528a7e00cd4053f3e0dd8a23` | `4fbcafaf51fd0096b64b0dc13911d1e2` |
| 275000 | 275000000000 | 32683586245 | `d2eb5e305f6ffee225e034fc312186c3` | `168d35066600adcf6659dfe657e244b1` |
| 280000 | 280000000000 | 33407059953 | `fc00622dbe7ce0b429b9c47e2d021344` | `5a488fe461c023efff3945ca399ad774` |
| 285000 | 285000000000 | 34375788793 | `b3b0c60221bbb51dc73698646518f36b` | `dcedd1049c3923c1933774d6497ec624` |
| 290000 | 290000000000 | 34817374589 | `06f66d2958ecbc2595db3e0604651f9c` | `e8d06efbbb3586c3b6801077db71edb2` |
| 295000 | 295000000000 | 35193219596 | `210bff9f46a6b0c9eb9f35f9b5f9910d` | `3316cad1a897507902599957a0137ec5` |
| 300000 | 300000000000 | 35568210319 | `8e7b8985e89994cf139b43512b7ce18f` | `1bc604c41d0c08ef739fb6c349d5877a` |
| 305000 | 305000043995 | 35959587980 | `687123db6336c2bd4e1aa44e5cffc03d` | `c18730c855beb2331aae44140f77cf23` |
| 310000 | 310000000000 | 36353356305 | `2887fa9278531069c99d4a0cb3d168e9` | `031620dadda8161960d9bacac3802c5b` |
| 315000 | 315000081880 | 36778458229 | `90cc955ba4d3341d791e00d6d837e69d` | `8f7b8806ac5af280a76b90814badc539` |
| 320000 | 320000007320 | 37222989184 | `b24044afbd67ee9d26f1402b11f8a81e` | `f67ba01d627b16b0f79bea0b6947422d` |
| 325000 | 325000000000 | 37658824564 | `397bbdc7a5e419a154df116730364e5d` | `42f8545e72fa3bff2dd3472fdcc3fffc` |
| 330000 | 330000000000 | 38088715379 | `3d4e26a177e27671ad8dd015aa7f0e7f` | `2d29fb9830c41f30a5fd7e2da7f7d452` |
| 335000 | 335000000000 | 38501105595 | `777ec0985bded5c420c35dfe08b37149` | `3cc5a9c4d4e7aa703d5187cfc092438b` |
| 340000 | 340000000000 | 38941494507 | `6c7a9dd4ed72c46888286dc5443b2f61` | `83fa6f141007c1344ddd6242c78c2c3c` |
| 345000 | 345000000000 | 39365881266 | `9b8daf5e03a374360f6b55e6929cbabe` | `48a9a2c67002b702368c3882e00a2877` |
