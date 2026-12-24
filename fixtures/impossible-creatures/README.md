# Impossible Creatures (2003)

## Release and setup

GOG's release of version 1.1, patch 3 hotfix, with GOG's own files taken
out (its launcher's DLLs and its support folder) and the `ic.ini` and
`pipeline.ini` of that folder put beside `IC.exe`, as GOG's setup does.
`files.json` has the XXH3-128 of `IC.exe`, the libraries it loads from
its folder and `Locale`, the archives and loose files it takes its data,
menus and texts from, and the films the scene plays. The game needs no
disc and no registry keys.

- `--arg game=DIR` is the C: drive of the built-in Windows 98 SE, under
  an overlay, with the game in
  `C:\Program Files\Microsoft Games\Impossible Creatures`. Its
  `Profiles` and `CACHE` folders have to be empty: the plan makes the
  first player profile, and the cache is filled by loading.

## Scene: mission-1

    python fixtures/run.py fixtures/impossible-creatures/mission-1.plan.json \
        --setup toadforce-gl --exe RUST-DOS --work WORK --name NAME \
        --arg game=DIR

- **What it runs:** `IC.exe` from `[autoexec]`. Escape at 10 and 16 s
  skips the publisher's and Relic's films. The plan makes the profile
  "Player0" (the name the game offers), and has the main menu at 58 s.
  Campaign, Accept, and No to the tutorial start mission 1 at 78 s,
  which loads until 119 s. Escape at 150 s skips the story's film. The
  mission's opening, drawn by the game's engine, plays from there.
  Escape at 170 s skips its first scene, and Escape at 220 s the rest.
  The mission is in play at 240 s. The plan selects Rex at 260 s, sends
  him to the left at 262 s, and he stands there at 270 s. The last stop
  is at 290 s.
- **What it reaches:** a heavy load of Direct3D 8 draws whose vertices
  the card transforms (the game's own setting, Hardware TnL), at 800x600
  in 32 bits: every one of the 2,223,448 draws by 290 s. The opening
  and the play after it, from 150 to 290 s, make 1,732,046 of them in
  6,053 flips. The game mixes its sound with Miles Sound System, and
  plays its films with Bink.
- **Setups:** `toadforce-gl` draws with OpenGL, `toadforce` in software.
  Both are the `svga_toadforce` machine with a Pentium III and 256 MB,
  the built-in Windows 98 SE, no sound output (`audio_output=null`) and
  no game fixes. 150000 cycles, from 2003-01-07 12:00:00.
- **Limits:** the input is at fixed times, with no waits. The game
  has slower scenes than this mission's start, such as battles and
  mission 15, but no plan reaches them.

### Results

Build: main at 05f5a97a9, from power-on. Two runs of `toadforce-gl`
were identical. `toadforce` ran once. The two setups give the same
instruction counts, sound peaks, draws and flips at every stop.

The host was Windows with a GeForce RTX 4060 Laptop GPU, driver 560.94.
The pictures of `toadforce-gl`, and so their hashes, are that GPU's and
driver's: another host gives others. Those of `toadforce` are the same
on every host.

The card's counts (`video.toadforce.commands`):

| Stop (ms) | Draws, all transformed | Flips | Primitives, `toadforce-gl` | Primitives, `toadforce` |
|---|---|---|---|---|
| 58000 | 286,204 | 2,632 | 6,462,155 | 2,363,329 |
| 150000 | 491,402 | 4,525 | 13,369,368 | 4,470,947 |
| 220000 | 1,326,460 | 7,807 | 89,313,038 | 49,666,414 |
| 260000 | 1,759,975 | 9,294 | 114,226,894 | 62,795,239 |
| 290000 | 2,223,448 | 10,578 | 136,997,056 | 74,426,345 |

The two renderers count primitives differently, so compare them only
within one setup.

`toadforce-gl`:

| Stop (ms) | Emulated time (ns) | Instructions | Picture | Named answers | Audio peak |
|---|---|---|---|---|---|
| 10000 | 10000000003 | 1399071688 | `eca6d76b126ce77876541501f911cf09` | `9bbec138b443da57773883e593f99eb8` | 6387 |
| 16000 | 16000000003 | 2262849728 | `a067aba429079ddb5126b355d18f1005` | `a172564cd541ac1afca7dc4d1860f4ed` | 16480 |
| 30000 | 30000000003 | 2896831455 | `28590e13c3118fa3829b1c624973432c` | `e8ccc0705e8cb3b96161b2f3a81a34ba` | 12503 |
| 38000 | 38000000010 | 3222102878 | `049fe40447919fcd0399749690f5852f` | `bec891c58d2d29571b38334ad0f86154` | 12527 |
| 44000 | 44000000003 | 3485790025 | `378570767c5157d44bbdcbc670664681` | `bf9130592b6b2d8fe9e685de90d5e237` | 18043 |
| 58000 | 58000000010 | 4500806653 | `2e99dfb3ab642f1970aafa5239ea1e2e` | `ae94ca7fca4be8c80ad96ea3db56ed77` | 31776 |
| 66000 | 66000000003 | 5022871483 | `291605c54b91c178fbada7b0f482d2b0` | `4298b0c3fbd5eabb060bd13ff496d56b` | 19315 |
| 74000 | 74000000010 | 5598127379 | `c68e7dd30b24c51ab594cdf3f746614e` | `9241d9bddf6553cedb6241d70b816c60` | 22598 |
| 100000 | 100000000003 | 9431448963 | `90152a083102ba6e1b503fd67600d33c` | `017c1cccb793caac78e2b5068e982af3` | 22193 |
| 140000 | 140000000003 | 14453800953 | `beb4119b12114ed43ff8711eed0f33ba` | `928b1f0366e2d5322f028c038254b1a8` | 16480 |
| 150000 | 150000000003 | 15845885209 | `a46daf839c82ccf7b1611abe5d4e38d9` | `6e36eea2b487a3c3ef7c4c21aafc75d7` | 16480 |
| 160000 | 160000000010 | 17218374611 | `e49f7265982b8de101fc857f94294ef1` | `cbeee29c2dc230986c50cc9b50bfc703` | 16479 |
| 170000 | 170000000010 | 18535423808 | `b3f0c0bfd2d5675118a216328c94d1a9` | `68d7117641fa1500c1378f65b3435a0c` | 15965 |
| 180000 | 180000000003 | 19900372645 | `900a77b42e5acb3fa9322e3550bb18f5` | `0212cb3fe69ab95137516a74dd7d78d8` | 25701 |
| 190000 | 190000000003 | 21372358457 | `265f0ea0374b4e6e01436c35abcf7ab6` | `85048a5afa06b5269b4b03f0eeac0289` | 29495 |
| 200000 | 200000000003 | 22791554274 | `26e2c0d2f48e76319664a3f88cf9b565` | `c74f464b59d31fb23e4487b366254388` | 29955 |
| 220000 | 220000000003 | 25756139516 | `52acded7254d2aca4bcf27b6867f5d71` | `2395794dbc25be54c1e77d327c536176` | 22058 |
| 240000 | 240000000003 | 28716310212 | `d81834f1a89f7e43dd4a7c9deb44445b` | `b71f1b9d2a7220ef8797f2a8d1520b68` | 26599 |
| 260000 | 260000000003 | 31684822366 | `44bc776c4ab17f301fd693b4503e744a` | `841689ac223464690e238cddd430f516` | 25890 |
| 262000 | 262000000003 | 31981510247 | `7a6368d77537f9dbeaef3d377a0b24f9` | `b43a12c02b210be828a44f23bf4e7e40` | 17639 |
| 270000 | 270000000003 | 33167323480 | `015dbbeb81d347235cdb1582906f620e` | `8f446a3e8cc74eed089f799f6583c8f2` | 17024 |
| 290000 | 290000000003 | 36130437271 | `87df466abf304fbe827684eaa2d4f8aa` | `6da266bfa734bd51cb5d58cbd9a547b6` | 25522 |

`toadforce`:

| Stop (ms) | Emulated time (ns) | Instructions | Picture | Named answers | Audio peak |
|---|---|---|---|---|---|
| 10000 | 10000000003 | 1399071688 | `eca6d76b126ce77876541501f911cf09` | `9bbec138b443da57773883e593f99eb8` | 6387 |
| 16000 | 16000000003 | 2262849728 | `a067aba429079ddb5126b355d18f1005` | `06b5dbae3ad69bc838f1db62e74fb424` | 16480 |
| 30000 | 30000000003 | 2896831455 | `12a66b46dc439774f48bf1c34a538668` | `47e4905b188a5e067b5d912df6bde650` | 12503 |
| 38000 | 38000000010 | 3222102878 | `479f3ca9f14862a66cff8c84aa7babe8` | `1be8219559214f4805e576e73e709f7f` | 12527 |
| 44000 | 44000000003 | 3485790025 | `18fbbcd03a6427181fcb2c7c181ac777` | `999cb5734277f12fa238a23bafe8c602` | 18043 |
| 58000 | 58000000010 | 4500806653 | `455e3a9202bd51a1c0415385c10d5f85` | `6bb554bfd9a2d8de12788eeb4b89ace3` | 31776 |
| 66000 | 66000000003 | 5022871483 | `5cda5f89e88be5967ee4f56b91b7c3c9` | `e1b7f2dc52690a3a55b572c69cbbac44` | 19315 |
| 74000 | 74000000010 | 5598127379 | `87abbcd2e1f2b4c6940d4076b9237322` | `f4ddafe3cc3e98386aff65525cb294e6` | 22598 |
| 100000 | 100000000003 | 9431448963 | `8186e56728fc868b55dba81c317037ca` | `5c6b2b74cc32c1db99ef35e8a42ee4d3` | 22193 |
| 140000 | 140000000003 | 14453800953 | `beb4119b12114ed43ff8711eed0f33ba` | `06a85cb503c26f52038b47decb31d01e` | 16480 |
| 150000 | 150000000003 | 15845885209 | `a46daf839c82ccf7b1611abe5d4e38d9` | `57ad04dafb2df9c4ba433044b121c295` | 16480 |
| 160000 | 160000000010 | 17218374611 | `72e1a7b339c47550d1eef8b65af32dce` | `e847a4ba25ed6c55ab16597ef216d587` | 16479 |
| 170000 | 170000000010 | 18535423808 | `dcf045490c5b084ac9b5e6a901705949` | `a9e3fef607ed891da44c178a2f5b839e` | 15965 |
| 180000 | 180000000003 | 19900372645 | `267bbd0e87b79d22d0a8f7663e0e4c16` | `37cee39a7d50a93d1f95ca62e34c01c0` | 25701 |
| 190000 | 190000000003 | 21372358457 | `6961a2f5279276288cc62b91ea12ecc1` | `c42d0585fee300f218c1d4e77607e27d` | 29495 |
| 200000 | 200000000003 | 22791554274 | `7f905554d2d866b66cd8a4205c2b27f2` | `1da970d20c944d4b30107bf0c4c0fbe8` | 29955 |
| 220000 | 220000000003 | 25756139516 | `74edffa37ab40b03a92db3b3fb5deb62` | `46a98896ae452db82ea93811a65c7d82` | 22058 |
| 240000 | 240000000003 | 28716310212 | `e6b9ff55c9a38d4558e5f20939125a43` | `55dbbd3dc8b2538621b760cf394d0945` | 26599 |
| 260000 | 260000000003 | 31684822366 | `4768b7e87f5b6de5b197170c6e3e8b9a` | `b99581c965ffe1b6628dabf56ea5dec0` | 25890 |
| 262000 | 262000000003 | 31981510247 | `8519d0042f18bcf98d47ea152876846d` | `ea88af6b6c20100aea03f289938940d6` | 17639 |
| 270000 | 270000000003 | 33167323480 | `f99122782469767ab75e6c9b599b2e3c` | `7e9ed9ab79d34783b6824a832ec02ac4` | 17024 |
| 290000 | 290000000003 | 36130437271 | `c78fa8861ad1e13d2ea29773f821ea78` | `07ad9577edf2046e76a6d369123d2013` | 25522 |
