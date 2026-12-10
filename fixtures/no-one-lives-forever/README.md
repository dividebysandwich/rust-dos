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
  and the built-in Windows 98 SE. 200000 cycles, from 2001-11-01
  12:00:00.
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
