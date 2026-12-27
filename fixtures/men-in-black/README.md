# Men in Black: The Game

## Release and setup

The English CD of 1997, for Windows only, as a bin and cue image.
`MIB.exe` has file version 1.00, and no patch was installed. The game
was installed with the disc's InstallShield `SETUP.EXE` on the
built-in Windows 98 SE: the Maximum install, to the default folder
`C:\Program Files\Men In Black`. The setup asks for no key and shows no
licence. It copies the RenderWare DLLs to `WINDOWS\SYSTEM` and writes
the game's registry keys, which the built-in Windows keeps in
`REGISTRY.REG` at the root of C:.

- `--arg game=DIR` is that install: the folder that was C: in the
  machine, with `Program Files`, `WINDOWS\SYSTEM` and `REGISTRY.REG`.
  It is C: with an overlay, so a run changes nothing in it. A run writes
  no file to the overlay.
- `--arg disc=FILE` is the disc's cue sheet, with its bin file next to
  it. It is D:, a CD drive. The films are on the disc, not in the install.

`files.json` gives the XXH3-128 of `MIB.exe`, `MIB.ini`,
`REGISTRY.REG`, `RWL21.DLL` and the seven `RWDL*.DLL` drivers in
`WINDOWS\SYSTEM`, and the disc's cue and bin. The scene loads
`RWL21.DLL` and four of the drivers.

## Scene: hallway

    python fixtures/run.py fixtures/men-in-black/hallway.plan.json --setup voodoo3 --exe RUST-DOS --work WORK --name NAME --arg game=DIR --arg disc=FILE

- **What it runs:** `MIB.EXE` from power-on. Space at 20, 23, 26 and
  38 s skips the logos and films, and a click on New Game at 34 s starts
  the first mission. At 85 s Agent J stands in the hallway of the New
  York building. Caps Lock opens the inventory, a click selects the
  pistol, and Caps Lock closes it again at 89.5 s. Alt and Up at 91 s
  fire one shot, and Up held for 2.4 s from 93 s walks him down the
  hallway. The pistol's ammunition goes from 20 to 19.
- **Setup:** `voodoo3.conf`: the built-in Windows 98 SE, `pentium_ii`,
  64 MB, a Voodoo3 drawn in software (checked at every stop). 30000
  cycles, from 1999-06-01 12:00:00. The named answers are
  `activity.flips` and `activity.presents`; each stop also saves the
  sound's peak.
- **What it reaches:**
  - `LoadImageA` with `LR_LOADFROMFILE` and `LR_CREATEDIBSECTION`
    (2010h) and a width and height, which the built-in USER32 stretches
    the bitmap to: the menu's and the inventory's 640 by 480 pictures,
    and the inventory's smaller ones (100h by 30h, C9h by F7h and
    others). With the default `windows_call_log=collapsed`, the log has 28
    `USER32.LoadImageA` calls, all with a width and height, and 8
    lines that count the rest.
  - `MCIWndCreateA` for the films (16 `MSVFW32.MCIWndCreateA` lines).
  - DirectDraw: the game draws with `BltFast` and `Flip` on a 640 by
    480 flip chain, and locks surfaces. DirectSound plays its sounds.
- **Limits:** the hallway has no enemies, so the scene has no fight. The
  shot hits nothing. The game's doors in the hallway are locked in this
  part of the mission.

Results with main at f4c8e5f1:

| Stop (ms) | Instructions | Picture | Audio peak |
|---|---|---|---|
| 20000 | 559954847 | `ce00b4d486deaac01658bcd5cf6052ce` | 32767 |
| 23000 | 642498918 | `7dd46644c58aee6654deb6e4c13e3d6d` | 6073 |
| 26000 | 725042962 | `71e7e6d7ec6687d7cb517b8af8709bdc` | 31488 |
| 30000 | 844920712 | `b51a10493295171c22c46cedc2200d9a` | 4608 |
| 34000 | 964814359 | `6777afa45e7118b5471617e7f7d31f6b` | 0 |
| 38000 | 1076294032 | `705941f8f0225ebd9d5faf22f1862d1a` | 8960 |
| 40000 | 1136291249 | `b51a10493295171c22c46cedc2200d9a` | 6912 |
| 50000 | 1435790877 | `9d6b5367eb6561c93b6eac076717191d` | 0 |
| 60000 | 1735510478 | `31e32e05fda926c38782cbe2ecdbb68e` | 0 |
| 64000 | 1855467477 | `ce2c51a4a3cd5e5490e959e58f6920c6` | 0 |
| 75000 | 2184610044 | `1332f419370c2507c80094c2623e91d3` | 10354 |
| 85000 | 2483735994 | `88353d37111062f5699f69a7c127c24c` | 10350 |
| 88000 | 2573551672 | `a9fc5f99e71dd5c54423f5ca670d4135` | 2508 |
| 89500 | 2618550813 | `01cb77b5c0b37ca83fa8f76f60d1eada` | 0 |
| 91000 | 2663390169 | `7cdfdf481b6dd42dc318632edb7e069b` | 2455 |
| 91300 | 2672315916 | `9509b2014963e116f383304c54831ac0` | 1137 |
| 93000 | 2723010287 | `7d1cdcddb5c51e6ef5de7f257cda0d32` | 32768 |
| 96000 | 2812741631 | `945b53714dbf7ebb0648bb59ccd546a6` | 9263 |
