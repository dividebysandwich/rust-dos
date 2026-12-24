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

- **What it runs:** `IC.exe` from `[autoexec]`. Escape skips the
  publisher's and Relic's films. The plan makes the profile "Player0"
  (the name the game offers) and has the main menu at 36 s. Campaign,
  Accept, and No to the tutorial start mission 1 at 61 s, which loads
  until 106 s. Escape at 136 s skips the story's film. The mission's
  opening, drawn by the game's engine, plays from there. Escape at 156 s
  skips its first scene, and Escape at 206 s the rest. The mission is in
  play at 209 s. The plan selects Rex at 246 s, sends him to the left at
  248 s, and he stands there at 256 s. The last stop is at 276 s.
- **What it reaches:** a heavy load of Direct3D 8 draws whose vertices
  the card transforms (the game's own setting, Hardware TnL), at 800x600
  in 32 bits: every one of the 2,154,998 draws by 276 s. The opening
  and the play after it, from 136 to 276 s, make 1,725,782 of them in
  6,040 flips. The game mixes its sound with Miles Sound System, and
  plays its films with Bink.
- **Setups:** `toadforce-gl` draws with OpenGL, `toadforce` in software.
  Both are the `svga_toadforce` machine with a Pentium III and 256 MB,
  the built-in Windows 98 SE, no sound output (`audio_output=null`) and
  no game fixes. 150000 cycles, from 2003-01-07 12:00:00.
- **Waits:** the input follows the game's screens. Each of the 11 waits
  is for `IC.exe` to run an address: where it logs a new screen
  (`00470BC5`), the profile it uses (`0040D65F`), a mission's start
  (`00448B4E`) or a change of the simulation's rate (`00452F91`).
  Another version of `IC.exe` needs other addresses.
- **Limits:** the game has slower scenes than this mission's start, such
  as battles and mission 15, but no plan reaches them.

### Results

Build: main at 05f5a97a9, from power-on. Two runs of `toadforce-gl`
were identical, and so was one on an older main, 34f92b637. `toadforce`
ran once. The two setups meet the waits at the same times, and have the
same instruction counts, sound peaks, draws and flips at every stop.

The host was Windows with a GeForce RTX 4060 Laptop GPU, driver 560.94.
The pictures of `toadforce-gl`, and so their hashes, are that GPU's and
driver's: another host gives others. Those of `toadforce` are the same
on every host.

The card's counts (`video.toadforce.commands`):

| Stop (ms) | Draws, all transformed | Flips | Primitives, `toadforce-gl` | Primitives, `toadforce` |
|---|---|---|---|---|
| main-menu+10000 | 242,263 | 1,954 | 6,187,648 | 2,125,414 |
| mission+30000 | 429,216 | 3,735 | 12,421,073 | 4,030,131 |
| opening+70000 | 1,261,048 | 7,002 | 88,162,239 | 49,022,715 |
| play+37000 | 1,691,139 | 8,480 | 112,900,473 | 62,069,605 |
| play+67000 | 2,154,998 | 9,775 | 135,494,374 | 73,651,697 |

The two renderers count primitives differently, so compare them only
within one setup.

The waits, in both setups:

| Wait | Event | Emulated time (ns) | Instructions | Waited (ms) |
|---|---|---|---|---|
| films | wait_address | 1700000003 | 214327560 | 1690 |
| setup | wait_address | 15800000003 | 2229335451 | 80 |
| profiles | wait_address | 17220000003 | 2438790813 | 1410 |
| name | wait_address | 22250000003 | 2608865565 | 10 |
| profile-made | wait_address | 27590000003 | 2849949148 | 229 |
| main-menu | wait_address | 36460000003 | 3273516075 | 3760 |
| campaigns | wait_address | 46750000003 | 4090265315 | 180 |
| tutorial-prompt | wait_address | 53890000003 | 4545790970 | 30 |
| mission | wait_address | 106300000003 | 11747210248 | 45300 |
| opening | wait_address | 136350000003 | 15251611698 | 29 |
| play | wait_address | 209330000003 | 25598535280 | 2960 |

`toadforce-gl`:

| Stop (ms) | Emulated time (ns) | Instructions | Picture | Named answers | Audio peak |
|---|---|---|---|---|---|
| 1 | 1007710 | 0 | none | `25c8a131860731e6945d3519a5b0e748` | 0 |
| films+8000 | 9700000003 | 1355517316 | `dd5bd061bcf0cf4904705c98ce886343` | `1e074db5a18d10976accd93bdeb17ad9` | 6387 |
| films+14000 | 15700000003 | 2219093086 | `398663fce4755ad02ff8a1923892898a` | `f5f53a8b93daa8488af056f2216d187e` | 16480 |
| profiles+5000 | 22220000003 | 2606547194 | `28590e13c3118fa3829b1c624973432c` | `726e780d82bf25a88c06355e14a16aa3` | 12422 |
| name+5000 | 27250000010 | 2811867773 | `f7276d2f0e87e64db3eba4bd6f74bf21` | `62df6c4e3a0d71a9734bbc014d1f0e7d` | 12387 |
| profile-made+5000 | 32590000010 | 3050455064 | `378570767c5157d44bbdcbc670664681` | `dab2ecb8ba9aef27b9846850bc8e703b` | 14862 |
| main-menu+10000 | 46460000010 | 4057174096 | `eecc8e2ffeab8a3131a2aeb172b0746d` | `13a9723c17b506225631f6c942fed95a` | 29555 |
| campaigns+7000 | 53750000003 | 4534603698 | `5c25cd38dd00460a4992a432831e7a12` | `9d6ae021c0661b1c1a1e97f111ba3a81` | 19867 |
| tutorial-prompt+7000 | 60890000003 | 5049732368 | `f8db17fc64e79ef946163212715f8074` | `a999b3c58bc751d0164d11a301d346b7` | 20442 |
| mission+20000 | 126300000003 | 13863592177 | `e7783fedcb2a79ce00cc409ea7df7940` | `c65cc8153c2a98eb1304fbf13e42217b` | 21231 |
| mission+30000 | 136300000003 | 15246533282 | `bb203988f4f6b9252154dd6e4d88c5b6` | `bd0b02301063fcb3501c0ee107ba78d8` | 16480 |
| opening+10000 | 146350000003 | 16623334420 | `2b897be3740aa52140fb31fd3063b38d` | `a55174f66a58a4c88afb23f7586f4593` | 16480 |
| opening+20000 | 156350000003 | 17940052485 | `59d9e0c742323a59f0631d838ae28943` | `a877518bde0f89dfdc6ab3e8efa929fe` | 15965 |
| opening+30000 | 166350000003 | 19306600544 | `204f697e9d428fe155ff21fec3c2c371` | `34e15ac4fb9ace6f560e6f29860a4863` | 25701 |
| opening+40000 | 176350000003 | 20781040253 | `dd5912adc2da5f1cb2f3740b80c4a771` | `92789c4708aa3a1a4eb1faa53301bc7d` | 29495 |
| opening+50000 | 186350000003 | 22196319005 | `09c96589401c0438ced7d95f2057c2fc` | `1c6bd5df3f82a7221fd68fd97153ea52` | 29472 |
| opening+70000 | 206350000003 | 25158115600 | `f3fc80f2bed951286c79954a81045c0f` | `e487b18295a29a896bba25f630740466` | 22035 |
| play+17000 | 226330000003 | 28118214615 | `0f2fe2d5e6c82b0bb788223326a8d1b6` | `9a6815589462275f213f273a8ab0b005` | 27438 |
| play+37000 | 246330000003 | 31086716983 | `032035c53b212d6a425b595be396b1d6` | `8a1c0a77825f666eb0633d21ebe62f77` | 25180 |
| play+39000 | 248330000003 | 31383455281 | `af05972a8e8b7f3a23d3da3a593ca3e4` | `53bd47ee45971d8d58d0d8d472694b0a` | 18246 |
| play+47000 | 256330000003 | 32569303242 | `ebe796396ed101f153632dfb3ecf965c` | `ad9f15bf6ae3fd4bfea6e82a3f550047` | 17310 |
| play+67000 | 276330000003 | 35532037176 | `201257e75a76f05f0b7bf337e9cc490b` | `1dd9ad5f7dbf17dcdafa53b331b05868` | 24983 |

`toadforce`:

| Stop (ms) | Emulated time (ns) | Instructions | Picture | Named answers | Audio peak |
|---|---|---|---|---|---|
| 1 | 1007710 | 0 | none | `25c8a131860731e6945d3519a5b0e748` | 0 |
| films+8000 | 9700000003 | 1355517316 | `dd5bd061bcf0cf4904705c98ce886343` | `1e074db5a18d10976accd93bdeb17ad9` | 6387 |
| films+14000 | 15700000003 | 2219093086 | `398663fce4755ad02ff8a1923892898a` | `379fde99fea3c39fd2d4732e38cc8d65` | 16480 |
| profiles+5000 | 22220000003 | 2606547194 | `12a66b46dc439774f48bf1c34a538668` | `0113fc002b83b40252f063e0a7ff440f` | 12422 |
| name+5000 | 27250000010 | 2811867773 | `e986920dc85ba7e1798fd7a6e21018ff` | `a6680f30e73f2423c73edc6901fe47a4` | 12387 |
| profile-made+5000 | 32590000010 | 3050455064 | `18fbbcd03a6427181fcb2c7c181ac777` | `a16944b667f4d5610e2e7f3ccec1fea2` | 14862 |
| main-menu+10000 | 46460000010 | 4057174096 | `d6c07bda939ecbef9df520cba908de37` | `83ef7fce2b053516415d618fc5ab8f26` | 29555 |
| campaigns+7000 | 53750000003 | 4534603698 | `43f4153852352eeb8e00e99afda382e1` | `038b67945e597f6e23be98387d29e268` | 19867 |
| tutorial-prompt+7000 | 60890000003 | 5049732368 | `fc36df021cf1fa0264329f35a28915ab` | `9d4a49e8f5b6cc22e89bd95dacddacc0` | 20442 |
| mission+20000 | 126300000003 | 13863592177 | `e7783fedcb2a79ce00cc409ea7df7940` | `9e6ac33c2c6cd4d0dbee40aec3ac6b4c` | 21231 |
| mission+30000 | 136300000003 | 15246533282 | `bb203988f4f6b9252154dd6e4d88c5b6` | `473a166d30676dce9965659ac04eb1cc` | 16480 |
| opening+10000 | 146350000003 | 16623334420 | `8f59ccad5e19b7dc94be0d275d2e7b40` | `e53a6b21779e6e0e6b311a431d4f0618` | 16480 |
| opening+20000 | 156350000003 | 17940052485 | `817256141c61e64d452b38dbd1cbba9b` | `9d88103fc6b6c9e7f0c1c206072e7b70` | 15965 |
| opening+30000 | 166350000003 | 19306600544 | `6b03a5f971e39657c10640dbc6ca282b` | `775cd320ab0b236938844e444020206e` | 25701 |
| opening+40000 | 176350000003 | 20781040253 | `be40dbbab0cde911eab3a4940601dc38` | `790d8ad9afc6e90357d52e74e18978e0` | 29495 |
| opening+50000 | 186350000003 | 22196319005 | `27275ba71d6952137a9629c4ad4dbd4e` | `fc76f568f4206a7ec1e50b807a72ecea` | 29472 |
| opening+70000 | 206350000003 | 25158115600 | `b5aee36c2edae796fd3d641d351b2260` | `b6fca7ff324cb5e3cb6aa8e8433ce942` | 22035 |
| play+17000 | 226330000003 | 28118214615 | `5159cb51defb0cb6dc2d1e3a820a5f21` | `2b6594fe21472804ad357d5c04746975` | 27438 |
| play+37000 | 246330000003 | 31086716983 | `ce3c99ac61cf6d8e672ab6ab3c27c7a7` | `26f07d41f199982a94f1a72785e243b7` | 25180 |
| play+39000 | 248330000003 | 31383455281 | `1dfe2032b49418f2088d2118f935e296` | `7b4b66e66425fa512c7b109bb69cf6fa` | 18246 |
| play+47000 | 256330000003 | 32569303242 | `64fe4dcb577cf9091686335775df36d0` | `7671f28adcb41b7c222b4ffae4e0fff2` | 17310 |
| play+67000 | 276330000003 | 35532037176 | `d4f8b9788ec165af35f2246a09952524` | `c482eddd5fbd722471c7c471609d68d5` | 24983 |
