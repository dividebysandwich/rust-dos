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

- **What it runs:** the `live` scene's plan up to 260 s, with the
  pointer resting 50 ms before each click, then play at normal speed.
  At 263 s it clicks OK on Mortimer's promotion, and the stop at 264 s
  shows the sofa's menu open under the pointer. With that menu open, it
  presses 1 at 264 s, but the clock stays fast (3:05 PM at 264 s,
  4:25 PM at 272 s), so at 290 s it clicks the normal speed button.
  From 268 to 281 s it queues actions: Sit in the sofa's menu, the
  fridge, where the stop at 272 s shows its menu, Serve Dinner, No to
  the adoption service's call, OK on Bella's skill point, View on a
  painting. The Sims cook, walk and sit, and the clock shows 7:43 PM at
  300 s and 7:59 PM at 320 s. At 320 s it opens buy mode and holds each
  arrow key for 3 s from 322 to 334 s, which scrolls the view past the
  lot's edge (the stop at 330 s is black) and back. At 338 s it opens
  build mode and holds left for 1 s, up for 0.8 s and right for 1 s,
  and at 346 s goes back to live mode, with the view moved. The Sims go
  on with the evening: 8:02 PM at 350 s, 8:34 PM at 390 s, 8:57 PM at
  420 s and 9:05 PM at 470 s. The click at 414 s, on the spot where
  notices put their OK, comes before the car pool's 9:00 PM notice and
  hits nothing that a stop shows.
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
| 240000 | 240000000000 | 28124878787 | `e08bf9125646203fa0920668c9bbd58d` | `d92f8a9abf1420fd69fa80ccdad29b95` |
| 250000 | 250000000000 | 29762738968 | `fcc903f8dae73d504f4eba06461e6d1b` | `fa348f8a865ce9f793abb2b19130cd64` |
| 255000 | 255000578635 | 30703256219 | `59a010a6b82cfd0e87da951f000b32ce` | `d488c170d5e6efa5e3b7ca1cc87f71f2` |
| 260000 | 260000000000 | 31555610996 | `3c1edacd3712b7fc1d636846c4dd64a8` | `dab93f009b72c0715a296624258d2162` |
| 263000 | 263000000000 | 31978810973 | none | `55fa29d4c8ab487e579ebe3b05799da0` |
| 264000 | 264000000000 | 32161746412 | `b0011c5e7b9862de713b033e6ee237a1` | `39d724a01175a1b87e7d752093091614` |
| 268000 | 268000000000 | 32937809872 | none | `05b9f5f45bf94132ef5cf22cf9b1d016` |
| 270000 | 270000000000 | 33320085082 | none | `9baf9a311f8efe1206deb6949979f874` |
| 271000 | 271000000000 | 33498975947 | none | `1099cdd62346c4133b6b88539c83fbbd` |
| 272000 | 272000000000 | 33683660686 | `3c527ab3b356e4dfd804b32f099dd664` | `30912731d41fd6284c3b70f7b3c4fa4e` |
| 277000 | 277000000000 | 34381332325 | none | `2c583e965f66e76d285cabf2fb76b947` |
| 280000 | 280000000000 | 34952127518 | none | `6a60c4e91c6e776449bebc03605f3c3b` |
| 281000 | 281000000000 | 35145043609 | none | `1d448b00a20b6186a6dace8f2e165eda` |
| 290000 | 290000000000 | 36892402281 | none | `e0974949f395959c891d0bc28bc3e7ed` |
| 300000 | 300000000000 | 37934949466 | `a12d4454bda1e7690c12e09710c03fa8` | `c1f7ff89981a719acd92d523ae5501f8` |
| 320000 | 320000000000 | 39907048124 | `e61c9be484c7c568826719508e3d64df` | `d41514cd8ec3c0b4ae37088d5ea8c0f0` |
| 322000 | 322000000000 | 40124703142 | `4ada32df192c462bc5f1cefeb20e8381` | `5341d96bc4653f5a00cc86e694d08c2d` |
| 326000 | 326002121965 | 40766033158 | none | `8ed68ba460742685410c12782310e3b8` |
| 330000 | 330002075870 | 41322102787 | `65a4e373e25aef3b53c472a2b382a07f` | `81a63f49a9b3575051a9914592cf7cdb` |
| 334000 | 334002104565 | 41874872183 | none | `55cee9c59115d0fe37f507f5dc578fab` |
| 338000 | 338000000000 | 42562950454 | none | `c4431fb5737905e59a1642c1fddfffd6` |
| 340000 | 340000000000 | 42762382823 | `9417e7489f6e0219afe08d7ae7f3034c` | `b0c9f7e909f9b86c9134db55e53d46c2` |
| 342000 | 342000000000 | 43082382243 | none | `2f09737e20545d1977c51b6eac70c712` |
| 344000 | 344000000000 | 43363310768 | none | `9b9bd06f2250944cb92cd09ce314a5ca` |
| 346000 | 346000000000 | 43682437630 | none | `ca1bffa895e5e87e92c26c9f248ad8ed` |
| 350000 | 350000000000 | 44098086324 | `1becb1f486052569d50b64b8bdc66e2b` | `77f305120045b5789faa594d6c64cdf7` |
| 390000 | 390000000000 | 47560845033 | `638ffc85ea0c3d9bc034158a12ea3039` | `34143b8d9c20ec69a558e9980dfb5973` |
| 414000 | 414000000000 | 49745293852 | none | `576ecd08eb31151ac30fac30f4536874` |
| 420000 | 420000000000 | 50725078247 | `64f89976d7e2ebf558760f173107c977` | `896c5540f186b203580e0605d1262da5` |
| 470000 | 470000000000 | 58483490742 | `1ec9c92d566187ddaf87e99df968f79c` | `7c6486ed831e28445408f68180c529f0` |
