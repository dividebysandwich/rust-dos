# Timon & Pumbaa's Jungle Games

## Release and setup

The CD release for Windows 95 and Windows 3.1 (Disney Interactive and
7th Level, 1995), with the volume label `JUNGLE_ADVE` and its files
dated 1995-11-06; its version is unknown. `JUNGLE.EXE` is a 16-bit
Windows program. `files.json` has the XXH3-128 of the CUE sheet, of
the one file it names, of the game's program, its four DLLs and the
data files the scene reads, and of the `WINDOWS\7THLEVEL.INI` the
setup writes.

- `--arg game=DIR` is C:, with `DISNEY\JUNGLE` and `WINDOWS` in it: a
  new install by the CD's own `SETUP.EXE` on the built-in Windows
  (98 SE), with a build of main at 77c2c456. The setup's choices were
  Full, then Quick (`C:\DISNEY\JUNGLE`), and Test, Yes, Yes and OK in
  its MIDI test. The game hasn't been run in that copy before.
- `--arg disc=FILE` is the CD's CUE sheet, which is D:.

## Scene: pinball

    python fixtures/run.py \
        fixtures/timon-and-pumbaas-jungle-games/pinball.plan.json \
        --setup win98se --exe RUST-DOS --work WORK --name NAME \
        --arg game=DIR --arg disc=FILE

- **What it runs:** `[autoexec]` starts `JUNGLE.EXE`. At 17 s the plan
  skips the opening with Escape, while the title shows, and waits for
  the black picture the game shows before it draws the jungle map
  (`hub`). 44 s after that, once Pumbaa's greeting is over, it clicks
  the Jungle Pinball sign and waits for the black picture before the
  table (`pinball`). 25 s later, after the table's own introduction, it
  opens the rules with Space and closes them with OK, puts a ball on the
  plunger with Enter, launches it by holding Enter for 1.5 s, and holds
  Up (both flippers) three times while the ball is on the table.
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
  `timeGetTime` in a loop. From power-on to the last stop (108.17 s),
  the `[W16]` lines and their "more" counts of a run on main at
  77c2c456 give 6,601 calls of `GDI.SetDIBitsToDevice`, 850 each of
  `GDI.SaveDC`, `GDI.ExcludeClipRect` and `GDI.RestoreDC`, 505 of
  `GDI.AnimatePalette`, 904 of `MMSYSTEM.midiOutShortMsg`, 678 of
  `MMSYSTEM.waveOutWrite`, 239 of `MMSYSTEM.timeSetEvent` and
  6,281,418 of `MMSYSTEM.timeGetTime`.
- **Limits:** the two waits are for a black picture, which the game
  shows for about 0.2 s before each place it loads. The input after
  each wait comes at fixed times after it, with a few seconds to spare
  in the run it was recorded from: clicks on the map are taken only
  after Pumbaa's greeting, and keys on the table only after its
  introduction. The scene's audio peaks show only that there was
  sound.

### Results

Build: main at 77c2c456, `--setup win98se`. Two runs from power-on gave
this table, and `compare.py --repeat` found them identical:

| Stop (ms) | Emulated time (ns) | Instructions | Picture | Named answers | Audio peak |
|---|---|---|---|---|---|
| 17000 | 17000000000 | 1011382822 | `b74debab50452c49d763f45d3cefb814` | `0073caa224ad245b935959bf85ec0028` | 28452 |
| hub+10000 | 27080000000 | 1611219945 | `2b576e1b1d5896d41d884d99c9a4683b` | `cf8b0b08527a25482855b7cc9bca3eb4` | 12370 |
| hub+44000 | 61080000000 | 3636044754 | `beb8afc040163d943bf14f3434c7a081` | `1324e99204b266ccce9e266f9061c5c8` | 32504 |
| pinball+5000 | 73170000000 | 4356508567 | `a268851e6dd346bdeb6f1f11d1b1ec4c` | `2793b912093350c40c4abbfa702d1855` | 32406 |
| pinball+25000 | 93170000000 | 5552114809 | `6dc98ab5355633486f57f852f7ab65bb` | `93a459e675d1d8e08fe6c677e29c31be` | 30129 |
| pinball+28000 | 96170000000 | 5729908121 | `f8351f258d59ce1ad563cd9cb16e7bb2` | `b9f5e5b7c4a2c9294cc9a54a26a0632a` | 1443 |
| pinball+31000 | 99170000000 | 5906984626 | none | `183502d97e210a023a7584fca33b5078` | 10443 |
| pinball+32000 | 100170000000 | 5966630716 | `c572f628c6c87011e10580a584c60c1c` | `00630b9904f2dc27cd02cd0ebfe231b5` | 11524 |
| pinball+34000 | 102170000000 | 6086172045 | `211de6875fc2a9bd70e009967803be95` | `53d04fa093324e5cca48c990ddcf97a4` | 17814 |
| pinball+34250 | 102420000000 | 6100729035 | `d3abe6e7048b54d82c4620b631117312` | `2db0080196dffea914c9ed4b5fb18651` | 3757 |
| pinball+34500 | 102670000000 | 6115508550 | `a08263b402ac4994df5ffc271b7aec62` | `d478958ea1187ebbc4eef074138c4c92` | 1135 |
| pinball+34750 | 102920000000 | 6130364420 | `ae92be10a7a232758377b2e622ae2836` | `67f786cdbe4c17ffd3d590614db3c1ce` | 17011 |
| pinball+35000 | 103170000000 | 6145215384 | `a87b4642fc04158413b2db9b0e4242f6` | `b944e4e717732818430b2d9a67a4b3d0` | 3785 |
| pinball+35250 | 103420000000 | 6160085013 | `e9285cf91324d0689fb459a6daa4fa2d` | `b86b457004c49c979a7ad550c8bb8def` | 16715 |
| pinball+35500 | 103670000000 | 6174962556 | `5259494fe6dd14edb3944c85dcfcafd2` | `4f74235eb34f7a8e83ed0ec5fcbde9a7` | 3680 |
| pinball+35750 | 103920000000 | 6189846035 | `96ac6e7ab0ce5ff6ec96e5439ba458d0` | `78d6a622dc603c731baf6728798cb431` | 16768 |
| pinball+40000 | 108170000000 | 6444198452 | `f235219704a65b9d78f936f52147de8e` | `3b81540a4d8f6898e1a84e658664dddc` | 27322 |

| Wait | Event | Emulated time (ns) | Instructions | Waited (ms) |
|---|---|---|---|---|
| hub | wait_frame | 17080000000 | 1016113218 | 0 |
| pinball | wait_frame | 68170000000 | 4058110495 | 7030 |

In the pictures, the ball is on the table from pinball+34000 to
pinball+35750, the flippers move at the three presses of Up, and the
ball lights the B of GRUB on its way.
