# Magic and Mayhem (CD)

## Release and setup

The menu scene runs the menu on the game's disc, and nothing has to be
installed. The disc's release is unknown. Its data track's XXH3-128 is
in `files.json`. The battle and music-volume scenes run the installed
game, and have their own setup in `installed/` (below).

- `--arg empty=DIR` is an empty folder, which is C: in the machine.
  `files.json` only checks that it has no `WINDOWS`, so look at the
  folder before a run.
- `--arg disc=FILE` is the disc's data track (track 1) as an `.iso`,
  which is D:. `files.json` has that `.iso`'s hash, so the run refuses
  the disc's CUE sheet. The image that the `.iso` was made from is
  `MODE1/2352`: each 2352-byte sector of the track has its 2048 bytes of
  data from byte 16 on, and the `.iso` is those bytes, one sector after
  the other. The disc's audio tracks aren't in it.

## Scene: menu

    python fixtures/run.py fixtures/magic-and-mayhem/menu.plan.json \
        --setup voodoo3 --exe RUST-DOS --work WORK --name NAME \
        --arg empty=DIR --arg disc=FILE

- **What it runs:** `BROWSER2.EXE` in the disc's root folder, with no
  input. The stops are at 8, 14 and 20 s.
- **Setup:** `voodoo3.conf`, the built-in Windows 98 SE, a Voodoo3
  drawn in software (checked at every stop), `pentium_ii`, and the
  empty folder as C: with an overlay. 100000 cycles, from 1999-06-01
  12:00:00.
- **What it reaches:** `FreeLibrary`, for built-in DLLs and DLL files.
  The emulator's log has six calls. Three are for the built-in COMCTL32
  (`BFC40000`), and three are for DLL files (`01FE0000`, `10000000` and
  `01FB0000`). InstallShield's engine, which the emulator starts in
  place of `BROWSER2.EXE`, makes those last three before it ends. A line
  `FreeLibrary x2 more` stands for two more calls at the address that
  frees COMCTL32. The menu also sets two hooks on its own thread
  (`WH_MSGFILTER` and `WH_CBT`), both with module 0. The log has five
  `CallNextHookEx` calls for the `WH_CBT` hook, and a line
  `CallNextHookEx x4 more`. `compare.py` doesn't compare logs, so count
  those calls in both runs.
- **Limits:** nothing is pressed, so nothing is installed and the menu
  stays on the screen. The three pictures are the same. The named
  answers (`video.voodoo.triangles` and `activity.flips`) are 0 at
  every stop. The menu sets no hook on another process's thread, and no
  hook's DLL is freed. Nothing in the log shows the `WH_MSGFILTER`
  procedure running.

### Results

Build: main at bed989ed. The log saved with the build shows all 22 of the
workspace's packages compiled from one checkout, and none reused. Two
runs gave the same results, with the runner at 51554a18, which sets
`RUST_DOS_VOODOO_THREADS` to `0`. Both runs' logs have the same numbers
of those calls.

| Stop (ms) | Emulated time (ns) | Instructions | Picture | Named answers |
|---|---|---|---|---|
| 8000 | 8000000010 | 90835583 | `b38f7a28f07ffe441bf40629a65aab8b` | `3e3e0df62fc26b4fc8cd965b541c5469` |
| 14000 | 14000000010 | 90849436 | `b38f7a28f07ffe441bf40629a65aab8b` | `3e3e0df62fc26b4fc8cd965b541c5469` |
| 20000 | 20000000010 | 90863306 | `b38f7a28f07ffe441bf40629a65aab8b` | `3e3e0df62fc26b4fc8cd965b541c5469` |

## Scene: installed/battle

The scene is in `installed/`, which has its own `files.json` and
configuration, because it runs the installed game and the disc's CUE
sheet, and the menu scene takes the disc's `.iso` and an empty folder.

`CHAOS.EXE` is version 1.100, with the publisher's 1.1 patch: the main
menu shows "Version 1.100" in the music-volume scene's pictures. Its
XXH3-128, and those of the disc image's sheet and tracks, are in
`installed/files.json`.

- `--arg game=DIR` is the folder that the install is in: C: in the
  machine, with `PROGRAM FILES\MAGIC & MAYHEM` in it.
- `--arg disc=FILE` is the game's disc image, a CUE sheet with its
  tracks beside it, which is D:.

```
python fixtures/run.py fixtures/magic-and-mayhem/installed/battle.plan.json \
    --setup s3 --exe RUST-DOS --work WORK --name NAME \
    --arg game=DIR --arg disc=FILE
```

- **What it runs:** `CHAOS.EXE` from power-on. Escape at 6 s, clicks at
  10, 13, 17 and 31.8 s through the menus into a battle, and a mouse
  move at 44 s. From 47.7 s the pointer stays 10 s at each of the
  screen's right edge, bottom right corner, bottom left corner, top
  left corner, top right corner and bottom right corner again, which
  scrolls the map that way. The stops with pictures are every 2.5 s
  from 47.7 to 107.7 s.
- **Setup:** `s3.conf`, the built-in Windows 98 SE, `svga_s3` (checked
  at every stop by `video.adapter`), `pentium_ii`, 64 MB, and the
  install as C: with an overlay. 150000 cycles, from 1998-11-01
  12:00:00.
- **What it reaches:** the game's 640x480 16-bit plain system-memory
  surface, which it reads 4 bytes at a time up to the last pixel
  (#2425). While the pointer is at the top left corner, the map has
  scrolled past its edge.

### Results

Build: #2486 at 025b48ae (XXH3-128 of the program
`485bec3a86df7cc5db61286cc377d456`), with the runner at 96d2f7d3. The
log saved with the build shows rust-dos compiled from one checkout.
One run from power-on.

| Stop (ms) | Emulated time (ns) | Instructions | Picture | Named answers |
|---|---|---|---|---|
| 6000 | 6000000010 | 30725863 | `ff4fa33e0e78a6091d82ef4023dc8036` | `5a762b9fab5d3666d0528a6149e579ea` |
| 10000 | 10000000003 | 626313634 | `02a4045e06de8553f2b5a9e8ab9af2af` | `456caf7c50939abc565168b1636bae5e` |
| 13000 | 13000000003 | 1075821918 | none | `456caf7c50939abc565168b1636bae5e` |
| 17000 | 17000000003 | 1674965547 | none | `456caf7c50939abc565168b1636bae5e` |
| 31800 | 31800000003 | 3894624946 | none | `e69d38d2eab34164de7597926150b0eb` |
| 44000 | 44000000003 | 5721958713 | none | `2fadc8df61d40d572039f54f5e30c037` |
| 47700 | 47700000003 | 6276408316 | `7cf2400d506b6b9d2b9eee09ada99a05` | `2fadc8df61d40d572039f54f5e30c037` |
| 50200 | 50200000003 | 6650854944 | `5ce3cc9e8a90b77044019b6617c8ff0c` | `2fadc8df61d40d572039f54f5e30c037` |
| 52700 | 52700000003 | 7025313841 | `c1394b4499f911d9587487ef5d558de6` | `2fadc8df61d40d572039f54f5e30c037` |
| 55200 | 55200000003 | 7399751196 | `0cb580b0ff045b13bb77308774c8db5b` | `55e54fd743136f8c9b8888d33f65efd8` |
| 57700 | 57700000003 | 7774186962 | `144b411c0ca9df5470ab9efbedc80d66` | `2fadc8df61d40d572039f54f5e30c037` |
| 60200 | 60200000003 | 8148649382 | `325a7be17fdfbd879ea62ec27cbac4a9` | `aa4f1f2ff456573ebaf08a430ba48297` |
| 62700 | 62700000003 | 8523175292 | `f5438c228a292434dd3ddfcec083f1cc` | `2fadc8df61d40d572039f54f5e30c037` |
| 65200 | 65200000003 | 8897700618 | `9ba9123168cf7506d15098477272311c` | `2fadc8df61d40d572039f54f5e30c037` |
| 67700 | 67700000003 | 9272152481 | `4f8af5d544c7be6775ce895f0ee266db` | `2fadc8df61d40d572039f54f5e30c037` |
| 70200 | 70200000003 | 9646672691 | `1a81e26cbaaf9b008cb60c238fc42ae2` | `2fadc8df61d40d572039f54f5e30c037` |
| 72700 | 72700000003 | 10021189162 | `074a44e4cb8d07658a4fe6a938d47a00` | `aa4f1f2ff456573ebaf08a430ba48297` |
| 75200 | 75200000003 | 10395732506 | `734938624e68dced4938b0f4e5d0d586` | `2fadc8df61d40d572039f54f5e30c037` |
| 77700 | 77700000003 | 10770265877 | `7ae71cbafccf81f45c6141eeda63c5b5` | `2fadc8df61d40d572039f54f5e30c037` |
| 80200 | 80200000003 | 11144397905 | `c702cb10b463d12a564da048e25f7f24` | `55e54fd743136f8c9b8888d33f65efd8` |
| 82700 | 82700000003 | 11518392273 | `fc350959b239ea5cabfcb5b50b04d5fb` | `55e54fd743136f8c9b8888d33f65efd8` |
| 85200 | 85200000003 | 11892764751 | `3fcd9754828c7d923656cf2ac75bdd81` | `55e54fd743136f8c9b8888d33f65efd8` |
| 87700 | 87700000003 | 12267286758 | `a58547f3b58a06a997dab78eb46eae87` | `55e54fd743136f8c9b8888d33f65efd8` |
| 90200 | 90200000003 | 12641833092 | `9ebb816413dbfae10e125ccc1b537c83` | `55e54fd743136f8c9b8888d33f65efd8` |
| 92700 | 92700000003 | 13016195186 | `fe222c95bff8342da42748e7980a27b3` | `55e54fd743136f8c9b8888d33f65efd8` |
| 95200 | 95200000003 | 13390714056 | `b5c0f181ae9f00d1945bf3171e058a8f` | `55e54fd743136f8c9b8888d33f65efd8` |
| 97700 | 97700000003 | 13765170967 | `cd9c4c50569ce4cb9ec93aa3e776f561` | `55e54fd743136f8c9b8888d33f65efd8` |
| 100200 | 100200000003 | 14139688789 | `115985d8b58608e092f4fc7d8d5169f7` | `55e54fd743136f8c9b8888d33f65efd8` |
| 102700 | 102700000003 | 14514226935 | `1ce3061cb28ea2e2b36cb88cc9a42729` | `2fadc8df61d40d572039f54f5e30c037` |
| 105200 | 105200000003 | 14888729093 | `2c9bafaeee506960d0e35554e35a503d` | `2fadc8df61d40d572039f54f5e30c037` |
| 107700 | 107700000003 | 15263202583 | `2a92e2200b76f16485852b6dfbd4ebbd` | `2fadc8df61d40d572039f54f5e30c037` |

Main at 31a96938 (`b28b0d9dc4ac051cb8e0f812f40471c5`) gives the same
pictures, emulated times and instruction counts up to 77700 ms. Its
named answers differ at every stop, in the addresses of the two plain
system-memory surfaces. Between 77700 and 80200 ms, `CHAOS.EXE` reads
the surface's last pixel at 005965F7 with a 4-byte read and has a page
fault at 02136000 that it doesn't handle. From 80200 ms it isn't
running. Two runs of main gave the same results.

## Scene: installed/music-volume

It runs the same install, disc and setup as the battle scene, with the
same arguments:

```
python fixtures/run.py \
    fixtures/magic-and-mayhem/installed/music-volume.plan.json \
    --setup s3 --exe RUST-DOS --work WORK --name NAME \
    --arg game=DIR --arg disc=FILE
```

- **What it runs:** `CHAOS.EXE` from power-on. Escape at 6 s skips the
  opening film, and the plan waits for the main menu's picture
  (`menu`). 500 ms after it, a click opens Preferences, and the plan
  waits for that page's picture (`prefs`). 500 ms after that, eight
  clicks on the Music slider's left arrow, 150 ms apart, take it to its
  lowest. At 7 s after `prefs`, sixteen clicks on its right arrow take
  it to its highest, and at 15 s a click on OK goes back to the menu.
  Pictures at 6 s, at each wait plus 500 ms, at 4 and 12 s after
  `prefs` (the slider at each end) and at 18 s (the menu again).
- **Setup:** `s3.conf`, as in the battle scene, with the audio peak
  saved at every stop. 150000 cycles, from 1998-11-01 12:00:00.
- **What it reaches:** the built-in mixer's volumes (`mixer*` in
  WINMM). The game opens the mixer twice as it starts. Each time it
  asks `mixerGetLineInfoA` for a line by its component type three
  times, and gets one: the other two queries return `MIXERR_INVALLINE`
  (400h). It takes that line's controls with `mixerGetLineControlsA`,
  and sets a volume with `mixerSetControlDetails`: 28 calls in the
  emulator's log (15 lines and four `x N more` lines for the other 13).
  Two are made as the game starts, 25 around the 24 clicks on the
  slider, and one as OK saves the settings. Its music is the disc's
  track 2, played as CD audio from the main menu to the end of the
  scene: `audio.cd` in the named answers has it playing at every stop
  from `menu`, and is absent at 6 s. The audio peak from 4 to 7 s after
  `prefs`, with the slider at its lowest, is 315. From 12 to 15 s, at
  its highest, it is 5839.
- **Limits:** the peaks show that the slider changes how loud the CD
  music is, and no more: they don't show the volume's steps or that
  the sound is otherwise the same. The peaks of the stops whose time
  had clicks in it also hold the game's click sounds. The Sound Effects
  slider isn't moved.

### Results

Build: main at 278ca8ae (XXH3-128 of the program
`6c1be50c6765f73dff2333180becb396`), with the runner at the same
commit. The log saved with the build shows rust-dos compiled from one
checkout. Two runs from power-on gave the same results
(`compare.py --repeat`).

| Stop (ms) | Emulated time (ns) | Instructions | Picture | Named answers | Audio peak |
|---|---|---|---|---|---|
| 6000 | 6000000010 | 30725863 | `ff4fa33e0e78a6091d82ef4023dc8036` | `64d10aca6aa3e88196bb7023bb7110fe` | 20819 |
| menu+500 | 7180000003 | 203357938 | `02a4045e06de8553f2b5a9e8ab9af2af` | `c0e70d5785e976f59807d43a286f5502` | 7140 |
| prefs+500 | 8810000003 | 447354378 | `4b7ad465538d7334380b9f8533cd646c` | `c045ed5b01f95ecb04b49c1422c846c4` | 16527 |
| prefs+4000 | 12310000003 | 972185794 | `da8e06bd7e84942791289d3d20b3198d` | `f9a1e27dd262e87c59fd6a370ad776bd` | 8347 |
| prefs+7000 | 15310000003 | 1422041746 | none | `44e1f39604865ef5e800af0896c1c7f2` | 315 |
| prefs+12000 | 20310000003 | 2171800722 | `01b490abc23f92c5a20a099e91be982c` | `8e1ed6db2bab4c95918f92085fd88f34` | 11423 |
| prefs+15000 | 23310000003 | 2621656562 | none | `f3164edacd9cf490a72f4771a131f032` | 5839 |
| prefs+18000 | 26310000003 | 3071152411 | `1c01e2e2a25d4f6a6390a709c62cbaf7` | `a45c5d0fb496d29b6a1b40da5702ed97` | 9209 |

| Wait | Event | Emulated time (ns) | Instructions | Waited (ms) |
|---|---|---|---|---|
| menu | wait_frame | 6680000003 | 128365812 | 450 |
| prefs | wait_frame | 8310000003 | 372378738 | 1070 |
