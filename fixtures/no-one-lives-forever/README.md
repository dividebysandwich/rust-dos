# The Operative: No One Lives Forever, Game of the Year Edition (2001)

## Release and setup

The two GOTY discs, as BIN/CUE images, with version 1.004, the last
patch, which the GOTY discs ship. The game is installed from disc 1 with
its own setup (Normal install, no DirectX) in the built-in Windows 98
SE. `NOLF.EXE` is the SafeDisc launcher. `files.json` has the XXH3-128
of `NOLF.exe` and `Lithtech.exe`, and of each disc's cue sheet and BIN
file.

- `--arg game=DIR` is the C: drive of the built-in Windows 98 SE, under
  an overlay: Windows' files and the game installed in
  `C:\Program Files\Fox\No One Lives Forever`.
- `--arg disc1=CUE` and `--arg disc2=CUE` are the cue sheets of the two
  discs, both given to the read-only CD-ROM drive D:, with disc 1 in it
  at the start.

## Scene: launcher-dialogs

    python fixtures/run.py fixtures/no-one-lives-forever/launcher-dialogs.plan.json \
        --setup toadforce --exe RUST-DOS --work WORK --name NAME \
        --arg game=DIR --arg disc1=CUE --arg disc2=CUE

- **What it runs:** `NOLF.EXE` from `[autoexec]`. The launcher is up
  at 20 s, where the plan clicks Advanced, which opens the launcher's
  one-time warning box. OK at 23 s opens the Advanced dialog, and Cancel
  at 26 s closes it. Advanced again at 29 s opens the dialog with no
  box, and Cancel at 35 s closes it. Stops every 3 s from 20 s to 38 s.
- **Setup:** `toadforce.conf`, the `svga_toadforce` machine with 128 MB
  and the built-in Windows 98 SE at a 640x480 desktop
  (`windows_resolution`), which the plans' launcher clicks were recorded at:
  since #4081, 98 SE starts at 800x600, where they miss and the game
  quits. 200000 cycles, from 2001-11-01 12:00:00.
- **What it reaches:** MessageBox over a dialog whose procedure draws
  over its picture control through GetDC on WM_PAINT, and the focus the
  dialog saves and gets back as the box closes (#3715).
- **What it shows:** #3715, where the shots `advanced`,
  `after-advanced` and their second round have the title art in false
  colours once the box has closed, and the focus on Launch where Windows
  98 SE leaves it on Advanced. `launcher` and `warning` have the art in
  its right colours.
- **Limits:** the stops are at fixed emulated times, with no waits for
  the launcher's windows.

## Scene: game-start

    python fixtures/run.py fixtures/no-one-lives-forever/game-start.plan.json \
        --setup toadforce --exe RUST-DOS --work WORK --name NAME \
        --arg game=DIR --arg disc1=CUE --arg disc2=CUE

- **What it runs:** `NOLF.EXE` from `[autoexec]`. The plan clicks
  Launch at 20 s; the launcher asks for disc 2 by 24 s, and at 32 s the
  plan puts disc 2 in and presses Enter. The Performance Settings dialog
  is up at 40 s, where Enter picks Average Performance, and the game's
  main menu is up by 120 s. Stops at 20, 24, 28, 32, 40, 55, 70, 85,
  100 and 120 s.
- **Setup:** as in launcher-dialogs.
- **What it reaches:** the game's DirectMusic port: CreatePort,
  Activate, and IKsControl from QueryInterface, with KsProperty of the
  synthesizer's Waves reverb and effects (#3716). The `[W32]` lines of
  `DMUSIC.QueryInterface` and `DMUSIC.Ks_Property` in the log show them.
- **Limits:** the stops are at fixed emulated times, with no waits; the
  intro films aren't shown, and nothing is played past the menu.

## Scene: first-scene

    python fixtures/run.py fixtures/no-one-lives-forever/first-scene.plan.json \
        --setup toadforce --exe RUST-DOS --work WORK --name NAME \
        --arg game=DIR --arg disc1=CUE --arg disc2=CUE

- **What it runs:** `NOLF.EXE` from `[autoexec]`. In the launcher the
  plan picks 1024x768x32 under Display (20 to 29 s) and clicks Launch
  at 31 s. Disc 2 goes in at 40 s, and High Detail in the Performance
  Settings dialog at 60 s. Escape skips the three intro films (80 to
  86 s), and Enter goes through the menus: Single Player, Normal, the
  first mission, its briefing and objectives (92 to 135 s). The
  opening cut scenes play from 170 s, Space skips their last parts
  (240 and 290 to 296 s), and the first level is up at 299 s, with the
  player standing in the lobby at 305 s. 27 stops.
- **Setup:** as in launcher-dialogs, with `click_settle_ms` 50.
- **What it reaches:** the game's x87 code at 24-bit precision, which
  Direct3D sets for the game: the recompiler's sums of the FPU stack at
  that precision, from the menus to the lobby. It is the scene of the
  recompiler's x87 timings.
- **Limits:** the stops are at fixed emulated times, with no waits.
