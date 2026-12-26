# Timon & Pumbaa's Jungle Games

## Release and setup

The CD release for Windows 95 and Windows 3.1 (Disney Interactive and
7th Level, 1995), with the volume label `JUNGLE_ADVENTURE`
(`JUNGLE_ADVE` in DOS, which keeps 11 characters) and its files dated
1995-11-06; its version is unknown. `JUNGLE.EXE` is a 16-bit Windows
program. `files.json` has the XXH3-128 of the CUE sheet, of the one
file it names, of the game's program, its four DLLs and the data files
the scene reads, and of what the setup puts in `WINDOWS`:
`7THLEVEL.INI`, `WIN.INI` and the font in `SYSTEM`.

- `--arg game=DIR` is C:, with `DISNEY\JUNGLE` and `WINDOWS` in it: a
  new install by the CD's own `SETUP.EXE` on the built-in Windows
  (98 SE), with a build of main at 77c2c456. The setup's choices were
  Full, then Quick (`C:\DISNEY\JUNGLE`), and Test, Yes, Yes and OK in
  its MIDI test. Besides the game's folder and `7THLEVEL.INI`, the
  setup copies the Hyena TrueType font (`HYENA.TTF` and `HYENA.FOT`) to
  `WINDOWS\SYSTEM` and names it in the `[fonts]` of `WINDOWS\WIN.INI`.
  The game's data files ask for that font by name. The game hasn't been
  run in that copy before.
- `--arg disc=FILE` is the CD's CUE sheet, which is D:.

## Scene: pinball

    python fixtures/run.py \
        fixtures/timon-and-pumbaas-jungle-games/pinball.plan.json \
        --setup win98se --exe RUST-DOS --work WORK --name NAME \
        --arg game=DIR --arg disc=FILE

- **What it runs:** `[autoexec]` starts `JUNGLE.EXE`. The plan waits
  for a picture of the title's animation, which first shows at 15.5 s
  and then once a loop (`title`). 1 s later it skips the rest of the
  opening with Escape and waits for the black picture the game shows
  before it draws the jungle map (`hub`). 44 s after that, once
  Pumbaa's greeting is over, it clicks the Jungle Pinball sign and
  waits for the black picture before the table (`pinball`). 25 s later,
  after the table's own introduction, it opens the rules with Space and
  closes them with OK, puts a ball on the plunger with Enter, launches
  it by holding Enter for 1.5 s, and holds Up (both flippers) three
  times while the ball is on the table.
- **Setup:** `win98se` is the built-in Windows 98 SE on the default
  card, `svga` (checked at every stop), with 8 bits a pixel, a Pentium
  II and its default memory (64 MB), without a window. C: has an
  overlay. 60000 cycles, from 1995-11-06 12:00:00.
- **What it reaches:** the game draws each moving sprite with
  `SetDIBitsToDevice` (`DIB_PAL_COLORS`) on its window's DC, whose
  viewport origin it sets to the middle of the screen (320, 240), and
  erases a sprite's old place with `SaveDC`, `ExcludeClipRect`,
  `SetDIBitsToDevice` and `RestoreDC(hdc, 1)`. Its music is General
  MIDI through `midiOutShortMsg`, its effects go through `waveOutWrite`,
  and it times itself with one-shot `timeSetEvent` timers and
  `timeGetTime` in a loop. From power-on to the last stop (107.65 s),
  the `[W16]` lines and their "more" counts of a run on main at
  77c2c456 give 6,593 calls of `GDI.SetDIBitsToDevice`, 850 each of
  `GDI.SaveDC`, `GDI.ExcludeClipRect` and `GDI.RestoreDC`, 505 of
  `GDI.AnimatePalette`, 903 of `MMSYSTEM.midiOutShortMsg`, 675 of
  `MMSYSTEM.waveOutWrite`, 238 of `MMSYSTEM.timeSetEvent` and
  5,706,362 of `MMSYSTEM.timeGetTime`.
- **Limits:** the `hub` and `pinball` waits are for a black picture,
  which the game shows for about 0.2 s before each place it loads. The
  title is on the screen when the `hub` wait starts, and the map when
  the `pinball` wait starts, so neither can end on an earlier black
  picture. The `hub` wait is met at its first check, 80 ms after the
  Escape, which the table shows as 0 ms waited. The input after each
  wait comes at fixed times after it, with a few seconds to spare in
  the run it was recorded from: clicks on the map are taken only after
  Pumbaa's greeting, and keys on the table only after its
  introduction. The scene's audio peaks show only that there was
  sound.

### Results

Build: main at 77c2c456, `--setup win98se`. Two runs from power-on gave
this table, and `compare.py --repeat` found them identical:

| Stop (ms) | Emulated time (ns) | Instructions | Picture | Named answers | Audio peak |
|---|---|---|---|---|---|
| 5000 | 5000000000 | 299444567 | none | `8ce4dfbdfa225ae6ded82809e50fab43` | 12450 |
| title+1000 | 16480000000 | 980384104 | `805c735d316d307008b9aa811abcece4` | `c35182de785de64d568bba276b253bb7` | 28452 |
| hub+10000 | 26560000000 | 1580254416 | `2b576e1b1d5896d41d884d99c9a4683b` | `e047d16552644f0d48779ef8f93ad515` | 12268 |
| hub+44000 | 60560000000 | 3605079225 | `beb8afc040163d943bf14f3434c7a081` | `15af702dfdc960d5cca2f41572c80ac9` | 32410 |
| pinball+5000 | 72650000000 | 4325543278 | `a268851e6dd346bdeb6f1f11d1b1ec4c` | `a96763f895fc5720cf734e0e87d275a8` | 32486 |
| pinball+25000 | 92650000000 | 5521149520 | `6dc98ab5355633486f57f852f7ab65bb` | `c07022f954ec6a2524fadb9f03ece745` | 30018 |
| pinball+28000 | 95650000000 | 5698942787 | `f8351f258d59ce1ad563cd9cb16e7bb2` | `4a2155613e47f75862874d673d8662ef` | 1467 |
| pinball+31000 | 98650000000 | 5876019292 | none | `d348ca8da8ff2bbed5f5777ab1745583` | 10584 |
| pinball+32000 | 99650000000 | 5935665382 | `c572f628c6c87011e10580a584c60c1c` | `b00ee46f5be78b1d9a7606a4bf76553f` | 11623 |
| pinball+34000 | 101650000000 | 6055206756 | `211de6875fc2a9bd70e009967803be95` | `fff377b5a9aaaffe5ee2f0ad813de55c` | 17979 |
| pinball+34250 | 101900000000 | 6069760744 | `d3abe6e7048b54d82c4620b631117312` | `70b2fd1ea998aee16e12646969b8608a` | 3929 |
| pinball+34500 | 102150000000 | 6084543261 | `a08263b402ac4994df5ffc271b7aec62` | `8565e132214d8a48b1ecb0931b5bab07` | 1020 |
| pinball+34750 | 102400000000 | 6099396816 | `ae92be10a7a232758377b2e622ae2836` | `6ce923150085f0f70c3b071c8ff57b86` | 16753 |
| pinball+35000 | 102650000000 | 6114252703 | `a87b4642fc04158413b2db9b0e4242f6` | `b9351ff4ab1912290e3747adfa437a33` | 3809 |
| pinball+35250 | 102900000000 | 6129120017 | `e9285cf91324d0689fb459a6daa4fa2d` | `dddb56968e27cd95b44dce7cbbd169e9` | 16834 |
| pinball+35500 | 103150000000 | 6144000148 | `5259494fe6dd14edb3944c85dcfcafd2` | `b11fa1a6290fd326273162343c06c1f6` | 3544 |
| pinball+35750 | 103400000000 | 6158883672 | `96ac6e7ab0ce5ff6ec96e5439ba458d0` | `3a175685e01cc0c297a8ddd175a0300f` | 16688 |
| pinball+40000 | 107650000000 | 6413236089 | `f235219704a65b9d78f936f52147de8e` | `17556f8873f8f3c863607e1666b4da61` | 27280 |

| Wait | Event | Emulated time (ns) | Instructions | Waited (ms) |
|---|---|---|---|---|
| title | wait_frame | 15480000000 | 920784486 | 10470 |
| hub | wait_frame | 16560000000 | 985147644 | 0 |
| pinball | wait_frame | 67650000000 | 4027144621 | 7030 |

In the pictures, the ball is on the table from pinball+34000 to
pinball+35750, the flippers move at the three presses of Up, and the
ball lights the B of GRUB on its way.
