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

## Scene: play

    python fixtures/run.py fixtures/the-sims/play.plan.json \
        --setup toadforce --exe RUST-DOS --work WORK --name NAME \
        --arg game=DIR --arg disc=FILE

- **What it runs:** the `live` scene's plan up to 260 s, then play at
  normal speed. At 263 s it clicks OK on Mortimer's promotion, and the
  stop at 264 s shows the sofa's menu open under the pointer. With that
  menu open, it presses 1 at 264 s, but the clock stays fast (3:05 PM
  at 264 s, 4:24 PM at 272 s), so at 290 s it clicks the normal speed
  button. From 268 to 281 s it queues actions: Sit in the sofa's menu,
  Serve Dinner at the fridge, No to the adoption service's call, OK on
  Bella's skill point, View on a painting. No stop shows what the click
  at 276 s hits. The Sims cook, walk and sit, and the clock shows
  7:54 PM at 300 s and 8:10 PM at 320 s. At 320 s it opens buy mode and
  holds each arrow key for 3 s from 322 to 334 s, which scrolls the
  view past the lot's edge and back. At 338 s it opens build mode and
  holds left for 1 s, up for 0.8 s and right for 1 s, and at 346 s goes
  back to live mode. The Sims go on with the evening. The holds of up
  and left at 410 and 412 s don't move the view, which is the same at
  350, 390, 420 and 470 s. The car pool's notice comes at 9:00 PM and
  its OK is clicked at 414 s, and the last stop at 470 s shows 9:45 PM.
- **Setup:** `toadforce.conf`, as in `live`.
- **What it reaches:** the lot redrawn as Sims walk, and redrawn whole
  as the view scrolls in buy and build mode: the game draws on the
  processor into its 800x600 surface and blits it to the back buffer.
- **Limits:** nothing is bought or built, and the clicks on objects and
  notices are at fixed times after the `live` scene's: a build that
  runs the game's start or its lot load to another emulated time
  shifts them.

### Results

Build: main at 8198bc738, a release build.

| Stop (ms) | Emulated time (ns) | Instructions | Picture | Named answers |
|---|---|---|---|---|
| 30000 | 30000000000 | 4111256500 | `ab52ded049bdb89b761e180d450cbc55` | `d3a7234fd0e288971eb80625f579b34e` |
| 90000 | 90000000000 | 15735504777 | `51908376cc2cebd11455cd6be2dcfe06` | `559d3e207143c014dc535fd6c2d0ed42` |
| 150000 | 150008697145 | 19691064612 | `30458b3a0c460dcf4a8f38667b8239af` | `a1201c6a5547c734b5e17ef202ceef23` |
| 175000 | 175000968800 | 22128166941 | `5277673d7bc53d7aa5251efb5f655c5b` | `f0bd66da18ebd60f17433ad638054ab0` |
| 220000 | 220000000000 | 24947019107 | `49c627ca8e4cd88f2ff3d9c1a0b80ae1` | `5b6661aed07e641371841e7735083f8d` |
| 225000 | 225000000000 | 25330122102 | `0813c2e0daacac108e1986f21bd7d06b` | `2c5ce035d89294452bd523c05ca41af6` |
| 230000 | 230000000000 | 26234351253 | `d8ad35240f9c9972ca4f92baba89275d` | `ddbb132df276c07b09faba0b4fb095a4` |
| 240000 | 240000000000 | 28130110718 | `a42e383d9783473b24173bfabde72c76` | `97e346deb3041203b65cf962abc0d43c` |
| 250000 | 250000000000 | 29772792145 | `fcc903f8dae73d504f4eba06461e6d1b` | `f6f1d6e8f4669d7638151b909bba0db7` |
| 255000 | 255000000000 | 30715237644 | `81aa980bac356445054e7fd6e2e48616` | `de5db108936fd352bc1c35af75a9a74c` |
| 260000 | 260000003570 | 31552772556 | `3c1edacd3712b7fc1d636846c4dd64a8` | `0deedf889c9901443c7956fe144b7531` |
| 263000 | 263000316330 | 31976402999 | none | `5b9e4b9093ebc9c18e207cf957722199` |
| 264000 | 264000000000 | 32162695037 | `b0011c5e7b9862de713b033e6ee237a1` | `88580798ed1887f1c5ef388a337b6ac7` |
| 268000 | 268000000000 | 32937597212 | none | `291bea13c94132a6870388277291e28f` |
| 270000 | 270000000000 | 33322416542 | none | `7097ce031d851dda1b4a8fc8d0001021` |
| 271000 | 271000000000 | 33505489538 | none | `921f7aaeb7a2d48f2b5b6a8fe812091c` |
| 272000 | 272000000000 | 33691539895 | `becc44db1608831d6ac240c76ed4bd63` | `2aba88d894017dd5ae2ed6ab8ff7183c` |
| 276000 | 276000000000 | 34310933645 | none | `8f5b89dbb3f27a9713a104d418490559` |
| 277000 | 277000000000 | 34392175835 | none | `3b041d10cc71e11855b5fee43746b4d5` |
| 280000 | 280000000000 | 34972168049 | none | `5eee1d1ac5648c9f71ec39d4725525c4` |
| 281000 | 281000000000 | 35166050785 | none | `f7f992fcb4da92599ca15ad6523d748a` |
| 290000 | 290000000000 | 36911626648 | none | `f76c89eceae1ac9d13c503e148edc4ca` |
| 300000 | 300000000000 | 37874299289 | `4bcebd4328195db4f2e0d0e75b866f6b` | `8845a6dcd7983a0b68e625dff87ed4ab` |
| 320000 | 320000000000 | 39830572834 | `11d1343eb273a1ee14e28513992d0dbb` | `65437dfebaad152f81766db7f47c8da5` |
| 322000 | 322000000000 | 40050436609 | `d97ae8097c9cdf736d0fb6bad7d3bbcf` | `cab0e8b98f68de929d0c88dc09fb36b7` |
| 326000 | 326000000000 | 40692164338 | none | `6fa188012553e9bece39731ddc288299` |
| 330000 | 330000000000 | 41251897768 | `ddf37aab016823440560b80d0db970fb` | `69d83143a07b44786696a548ba7d8043` |
| 334000 | 334000000000 | 41812638384 | none | `2692a29c936ca7fea8ae7211ba6dff1e` |
| 338000 | 338000000000 | 42488991736 | none | `d08d3ec3daf39e28582298441a33cfde` |
| 340000 | 340000000000 | 42681508260 | `9a10081e7ed612706c5f209595c55e58` | `7ea5ab68a99e66cc183241caeef4504f` |
| 342000 | 342000000000 | 43000987799 | none | `247ac6bac40f57c4aae8ff701d0eeb73` |
| 344000 | 344000000000 | 43291778119 | none | `fa0837a8d3c52f5fc9e508c68f9deaec` |
| 346000 | 346000000000 | 43606033730 | none | `412a6226750721a0d30e0a49368c4af3` |
| 350000 | 350000496740 | 44070028906 | `eb25f9b0cf061f27b30924cbd14a1c66` | `dbe5e970bd53989c1313efce900ebd40` |
| 390000 | 390000000000 | 48426109475 | `1b36225d2d3f7eb32bf073c8edbbe964` | `1ade6bc7c918bcb18fbd213e5593c3b9` |
| 410000 | 410000000000 | 50420344290 | none | `16b769f8f5979e49325716230960e458` |
| 412000 | 412000000000 | 50571204121 | none | `cb44d8e533986f75f8e4db959e18a9e1` |
| 414000 | 414000000000 | 50719857520 | none | `417dab1d03c075653cca0288dd5f5c2e` |
| 420000 | 420000000000 | 51435447283 | `86240831f5404d5535617303458eafaa` | `5766c7f1c5616d97828c15ba70c0e8a4` |
| 470000 | 470000000000 | 57108429507 | `4716e5c2d011f01e10956aaa7b1f83a9` | `8c624d07081b3450809a167743787a7a` |
