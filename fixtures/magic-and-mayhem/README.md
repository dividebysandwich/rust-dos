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

Build: a kept release build of main at ffd34001 (XXH3-128 of the
program `8fcfd29542c4ac419b7cad6cafb20697`), with the runner of the pull
request that added the counters' answer. Two runs from power-on gave
the same results (`compare.py --repeat`). The game ran to the end: the
crash while scrolling (#2425) is gone since #2486.

| Stop (ms) | Emulated time (ns) | Instructions | Picture | Named answers |
|---|---|---|---|---|
| 6000 | 6000000010 | 30727972 | `ff4fa33e0e78a6091d82ef4023dc8036` | `8eaf50fc475ce40e7702c788308ee44f` |
| 10000 | 10000000003 | 478221218 | `02a4045e06de8553f2b5a9e8ab9af2af` | `b5b64a02e7060be05e04abd577ac3cbb` |
| 13000 | 13000000003 | 834868476 | none | `1138bb2c20d957fe53e65164d3640863` |
| 17000 | 17000265590 | 1296358943 | none | `7b8ef39c7009dd96191599dee1ff77a2` |
| 31800 | 31800000003 | 2958560722 | none | `24417aad5b1e409d3899c0602a0baf12` |
| 44000 | 44000472930 | 4517440708 | none | `8ff4b2fb1140240e7919783fff95fd63` |
| 47700 | 47709591870 | 4842259181 | `633422b3b8ca195e1badfd1fcb806cf3` | `7164f5b67e40e778001b5452d2c95490` |
| 50200 | 50200211716 | 5057993122 | `ee5241983bdb1bbce49cba59d870c3d2` | `4e66d6a132ed18479653b319bca66b49` |
| 52700 | 52700000003 | 5260813102 | `40000320fad821d03763e93b704b474b` | `571a1f7c3b1e3fcf6e9b1b6717a08c89` |
| 55200 | 55200000003 | 5466347188 | `293ba4f89313dea3ba4e6df7e93cb197` | `bfa63bd688183483b73961084be5ce30` |
| 57700 | 57709463423 | 5690702858 | `8f60f4417f47bde6e8bbbca2c64bc098` | `b6f26c94a30d3c3d4b68b7150f177345` |
| 60200 | 60200000003 | 5899471633 | `3861dbd0cf6bc17c595e79af6e03e8d9` | `5af178018f453f98aeb9fea0d0c96a8b` |
| 62700 | 62700035090 | 6125548362 | `13929592d7350e07a3f65dd915100403` | `5e08488a4e89b151dbb31accfdd48813` |
| 65200 | 65200000003 | 6332242558 | `4227a0be31281c76d6d0df33e88395c7` | `65498b24629d58bde66664e9be89b964` |
| 67700 | 67719631443 | 6550734805 | `e611606ebb3467141bb3f69438e6d737` | `9369522127be8ba963cbfdd36cb13933` |
| 70200 | 70200000003 | 6743300120 | `b7d057905bfcc64c1d1e16d1745f1b00` | `7bc1c1bb8f5289f88ce9a3cf910e7180` |
| 72700 | 72700000003 | 6943219477 | `467e77bdb8c22f6a20bdef8417baf3fd` | `1e8f276e81a9050dbb37e48ff80cde52` |
| 75200 | 75200000003 | 7139476370 | `a1ddf719817315439337b530742eb4c2` | `e8ede70dbd4e534a6a4beb4ad3aee46b` |
| 77700 | 77705815516 | 7333596928 | `9c9766c752d2308f10d1bf0e7eceec6a` | `d42926ce7a2585ef9be308e723bd2657` |
| 80200 | 80204762970 | 7528921207 | `0befe63af340e00f55cd0651c968de23` | `b1744af45ac6d101b9eaab4ed19f4a6a` |
| 82700 | 82706014203 | 7732980480 | `ff80d8eab440a325952fbfca8317abbf` | `d0edb76fba01408b7588fa988d6fbe2c` |
| 85200 | 85200000003 | 7931618330 | `2e888f85ec4fa442458a248be4eac671` | `080c367cbe9c3e33922b23fc4f032977` |
| 87700 | 87710959716 | 8133997242 | `6b49400fb32a0161c3b67a99be8d1b28` | `d3925d0d88d9d902f6b7b60b4edb4b16` |
| 90200 | 90200000003 | 8357352653 | `617ac14011fd06fe68238ac5b82e9fc4` | `2bd9255b982ba7f0dc25b6e7c504fb65` |
| 92700 | 92700000003 | 8562813714 | `a329e98617d6fa14e36d61805edb4469` | `aad2ab307f365d5a2339a1fe99cab333` |
| 95200 | 95200000003 | 8784849827 | `029e47c7b5db2791e0fa39996ba10744` | `7b4a8a1dfc3bc0f0a60b4139e6d1ba51` |
| 97700 | 97708158076 | 8992408199 | `d2ef1bc33dd4f404ef5a66a9529c8055` | `2ef282e88859ad737329d5a7d9525f58` |
| 100200 | 100200000003 | 9194067895 | `10036c8e2bec9e5eadfcb2722faa8c65` | `3edfd0242609802ee0d7a43534edbe9a` |
| 102700 | 102702220776 | 9398306704 | `78390f13b9ad4158b3e683daeb153302` | `228d716a1e52b743e83b94a283ec15de` |
| 105200 | 105211635316 | 9594612194 | `6fe6d42359ead4b5d85997df6b31b008` | `52a39ce8c9506b7092c2ea0151f0e59a` |
| 107700 | 107700000003 | 9797481197 | `6aa943c4163a5bf4f44a0c7819d16729` | `38df1d87835fca21b02b74e3c524f5e9` |

### The game's own counters

The named answers include 12 bytes at 006E80F0h in `CHAOS.EXE` 1.100:
three counters the game's frame limiter keeps (#2462). In order, they
are the game's ticks, the frames it drew and the milliseconds it waited
for the next tick, each a 32-bit number in little-endian order. The game
aims at 20 ticks a second (`MaxFramesPerSec` in its configuration) and
draws every other tick (`SkipXFrames` 1), so 10 frames a second is the
most it draws: real Windows 98 SE on a Pentium II 350 draws 10 a second
in this battle and waits for about half of each second. The release
reads its settings from `CFG\ENCRYPTED`; changing the plain `CFG`
folder's `CHAOS.CFG` changes nothing.

At this plan's 150000 cycles the counters give 16 to 20 ticks and 8 to
10 frames a second in the battle (47700 to 107700 ms), with almost no
time waited: the emulated processor is too slow for the game's 20 ticks.
With `cycles=auto` on a 16-thread desktop, the same battle ran at about
250000 cycles with 20 ticks and 10 frames a second, as on the real PC.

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
