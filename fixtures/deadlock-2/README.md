# Deadlock II: Shrine Wars (CD)

## Release and setup

Version 1.0 of February 1998, as its README gives it, on one CD. The
disc's volume name is `DEADLOCK_2`. No patch was installed.

- `--arg installed=DIR` is the game as its setup, `D:\SETUP\SETUP.EXE`
  on the CD (InstallShield 5), left it: `Program Files`, `WINDOWS` and
  `REGISTRY.REG`. The setup ran under the built-in Windows 98 SE, with
  the Maximum setup type, the default folder
  `C:\Program Files\Accolade\Deadlock II`, DirectX 5 not installed and
  NetAccolade not installed. A run works on this folder through an
  overlay, so the folder doesn't change.
- `--arg disc=FILE` is the disc's CUE sheet, which names
  `Deadlock II - Shrine Wars.bin`. It is D:, read-only, as a CD-ROM.
  The game looks for its disc at the start, and the Maximum install
  leaves some of its files there, `LEVELS.HDD`, `DEADCINE.CAM`,
  `DL2MUSIC.CAM` and `TUTORIAL.SAV` among them.

`files.json` gives the game's program, its five DLLs, the CUE sheet and
the `.bin`. `REGISTRY.REG` isn't in it. Another install's registry can
differ, and that can change the results.

## Scene: tutorial-chat

    python fixtures/run.py fixtures/deadlock-2/tutorial-chat.plan.json \
        --setup voodoo3 --exe RUST-DOS --work WORK --name NAME \
        --arg installed=DIR --arg disc=FILE

- **What it runs:** `DEADLOCK.EXE` from `[autoexec]`. The intro's
  Smacker films play from power-on with no input, and the title gives
  way to the main menu by 140 s. A click on Tutorial at 141 s starts the
  tutorial, which opens with an advisor's film. A click on the chat
  button at 161 s opens the chat window, a click at 170 s picks the
  fourth insult, and one at 173 s sends it. A click on Done at 181 s
  closes the window, and the reply's film plays over the map.
- **Setup:** `voodoo3.conf`: the built-in Windows 98 SE, a Voodoo3 drawn
  in software (checked at every stop) and `pentium_ii`. 100000 cycles,
  from 1999-06-01 12:00:00. Each click comes 1 s after the pointer
  moves to its place, except the one at 170 s.
- **What it reaches:** the game sets DirectDraw's 640x480x16 mode and
  draws everything, the films included, with GDI: SMACKW32 decodes each
  film frame into a DIB section with `SmackToBuffer`, and the game
  copies it to its window with `BitBlt` (SRCCOPY), as whole 640x344
  frames and as small strips. DirectDraw makes one surface, and the
  game never locks, blits or flips it. The films' sound and the game's
  sounds go through DirectSound, and some through `waveOut`. In 200 s:
  36,622 `GDI32.BitBlt`, 199 `CreateDIBSection`, 25 `SetDIBColorTable`,
  19 `IDirectSound_CreateSoundBuffer`, 1,799 sound buffer locks and 256
  `waveOutWrite`, counted from the `[W32]` lines of the emulator's log
  and their "more" lines. `compare.py` doesn't compare logs, so count
  them in both runs.
- **Named answers:** `video.name`, `activity.flips` and
  `activity.presents`. The picture on the monitor is `Banshee
  640x480x16`, the Voodoo3's own scanout, at every stop, as it is for
  the Windows desktop too. `activity.flips` stays 0, since the game
  never flips, and `activity.presents` counts the bursts of GDI drawing
  that reached the screen, 55 at 10 s and 1575 at 200 s.
- **Audio peaks:** each covers the time since the stop before, and the
  first one since the startup pause. There is sound in every stretch.
  Equal peaks don't show that the sound is the same.
- **Limits:** the clicks come at fixed places and emulated times, so
  look at the pictures. The scene doesn't reach a game of the campaign,
  a battle, or the game's save and load. A run writes about 7 MB in
  its output folder.

### Results

Build: main at f4c8e5f1, going by the commit that is built into the
program. The log saved with the build shows all 22 of the workspace's
packages compiled from one checkout, and none reused. Two runs gave the
same results, with the runner at f4c8e5f1, and the same counts.

| Stop (ms) | Emulated time (ns) | Instructions | Picture | Named answers | Audio peak |
|---|---|---|---|---|---|
| 10000 | 10000000000 | 953329700 | `778e5a366f8d427aa57ea1157b8da580` | `7acb85b4f80a709b8df4a6d590645033` | 19810 |
| 30000 | 30000000000 | 2738629596 | `b853d20767144167086b6c95dcfee87d` | `72b2a82b0b28a0f260742f82118b403e` | 32544 |
| 50000 | 50000000000 | 4521486918 | `4d430424e1c1e24eaf56469a796bf4f4` | `8fe066c275045174bdff2dbf2abc23f7` | 24610 |
| 70000 | 70000000000 | 6356952153 | `ea195722bfe513a887c837551f552b34` | `dcbea6e796bd1bd64a873710aa4d1c0a` | 21232 |
| 90000 | 90000000000 | 8128461169 | `95d6b93f97445ed417e27e3dbae42356` | `5a4f9d59d70c000c04e842d71ecea76d` | 29358 |
| 110000 | 110000000000 | 9958981363 | `97ae59f12ca73434161a36248f56bddd` | `e9554ead9a112c7f359e4512971afab9` | 23250 |
| 130000 | 130000000000 | 11895942612 | `8230e37cf966a5bab3aa46d47f09b694` | `622d697c9f893aca772f658dd5d4c448` | 32376 |
| 140000 | 140000000000 | 12893760895 | `b4863670969dd1e30bfaaabf3b6850c5` | `db61e705c53e3e2718601a61e838247e` | 2608 |
| 141000 | 141000000000 | 12993709976 | `fc4c659a105322f1cde8a4f1c9f1fbf2` | `db61e705c53e3e2718601a61e838247e` | 4220 |
| 160000 | 160000000000 | 14830262202 | `f8b04694cbfafd5973855eefce8bec24` | `32c34116c29d48b51d4c836e6d4ece93` | 30486 |
| 161000 | 161000000010 | 14906153073 | `a69fc1d8324edf9c3dff13b51e720a12` | `5e897e1977ee128bc6cef61fb78e1be8` | 23920 |
| 170000 | 170000000000 | 15725652212 | `9d5e624ffe0e4d6caf9f03b799863aed` | `bbc8604e61587f41613c0399742cb778` | 16345 |
| 172000 | 172000000000 | 15924220642 | `d5c029184869fd257a636e9203324981` | `0f3bc894568e1e8ff38f8465e6408fb6` | 15383 |
| 173000 | 173000000000 | 16024142360 | `0803d828446cec026caca75963d59932` | `0f3bc894568e1e8ff38f8465e6408fb6` | 3817 |
| 180000 | 180000000000 | 16716090205 | `bd781b014fbeeeeebb94e74bc88bf85b` | `66d38ff3acaee750f58ec1abd99c8cc1` | 31340 |
| 181000 | 181000000000 | 16815868838 | `a186e47f77b5414cf11c2a4a9b11f7c1` | `66d38ff3acaee750f58ec1abd99c8cc1` | 3711 |
| 185000 | 185000000000 | 17206001710 | `cb53c66d4cdca18848ff5fd5cbaee4d0` | `9bf88ef8a3a5a5a7acf86d7cb68876d2` | 30242 |
| 200000 | 200000000000 | 18589162738 | `ccd01efbba5e14cc4624f09040490df5` | `8254423b7e0576fd94d2639242921188` | 31731 |

## Scene: install-patched

    python fixtures/run.py fixtures/deadlock-2/install-patched.plan.json \
        --setup launch --exe RUST-DOS --work WORK --name NAME \
        --arg empty=DIR --arg disc=FILE --arg patches=DIR

- **Folders:** `empty` is an empty folder, the drive C: that the setup
  installs to, through an overlay. `disc` is the same CUE sheet as
  above. `patches` holds the publisher's patch to 1.20, `DL2_V120.EXE`,
  and is E:, read-only.
- **What it runs:** the `[launch]` section of `launch.conf`: the CD's
  setup (Optimum, the default folder, no DirectX 5, no registration, no
  NetAccolade, no Readme), the `patch=` line and the game, up to its
  main menu.
- **What it shows:** after the setup's last window comes the patch's,
  which says that the upgrade was successful, and then the game. A
  build that doesn't know `patch=` starts the game instead of the patch,
  and the plan stops at the wait `patch`. The game's program in the
  overlay has 1,740,800 bytes with the patch and 1,724,416 without it.
- **Waits:** each window of the setup and the patch is awaited by its
  picture (`wait_frame`), so a change to how the built-in Windows draws
  a window or a letter needs new hashes.
- **What it reaches:** `PATCHONCE` (`src/patch_once.rs`) after a Windows
  installer, with a Windows program for the patch and a game's folder
  with spaces in its name.
