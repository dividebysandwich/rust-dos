# Warhammer: Shadow of the Horned Rat (Windows 95 version)

## Release and setup

GOG's release, with GOG's changes to it taken out: its patched
`RL/SOFTF.DLL` replaced by GOG's backup of the original, its WINMM
wrapper removed and `MIDI.DLL`'s import of it named `WINMM.dll` again,
and its own `wing32.dll` removed, so that the game uses the built-in
WinG. The rest is GOG's Maximum install, with the disc's data in
`WARFB/REMOTE`. `files.json` gives `WHSHR.EXE`'s XXH3-128.

- `--arg game=DIR` is that folder, which is C: in the machine, with an
  overlay. It also holds `sothr.reg`, the game's registry keys (its
  install, local, remote and save folders on C:), which the setup
  imports with `REGEDIT /S` before the game starts. Without them the
  game can't find `FILE\DLL\WND.DLL` and stops with a message.

## Scene: intro

    python fixtures/run.py         fixtures/warhammer-shadow-of-the-horned-rat/intro.plan.json         --setup w95 --exe RUST-DOS --work WORK --name NAME --arg game=DIR

- **What it runs:** `WHSHR.EXE` from power-on, with nothing pressed.
  The stops are at 10 to 90 s: the game's start and its opening film.
- **Setup:** `w95.conf`, the built-in Windows, `pentium`, 32 MB, the
  default SVGA card (checked at every stop). 100000 cycles, from
  1999-06-01 12:00:00.
- **What it reaches:** the built-in `WING32.DLL`. The log has two
  `WING32.WinGRecommendDIBFormat` calls, each followed by
  `WinGCreateBitmap` and `WinGBitBlt` of 640 by 480. `compare.py`
  doesn't compare logs, so count those calls in both runs.
- **Limits:** it reaches only the start and the film, not a battle. The
  named answer, `activity.flips`, stays the same through the scene.

Results with main at 4a4629b1:

| Stop (ms) | Instructions | Picture |
|---|---|---|
| 10000 | 994783763 | `ab961c1cce4f0ba67ae4ee41e8280aae` |
| 20000 | 1582030307 | `fcb236d78ebe0f31259d91496f99b631` |
| 30000 | 1599164643 | `61dbbea7113ab7bb64fd97521a3b8323` |
| 40000 | 1614403982 | `afee3612a1acf4d3f8ce9ce7e738cc8d` |
| 50000 | 1630714655 | `6ca9dce7e1f6abfd50957daab3b2a624` |
| 60000 | 1654065864 | `b6fce80142912aeccedc6f8dfe0bc5b3` |
| 75000 | 1684458749 | `eb40a1d7c0499a89ef9f3e7baaed37bf` |
| 90000 | 1709123563 | `1ddcf9b5c1b29811784e1462a4734864` |
