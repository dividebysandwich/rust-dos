# Actua Soccer 2 (1997)

## Release and setup

Gremlin Interactive's CD release for Windows 95, in a Packard Bell
bundle. The version is unknown: it isn't checked beyond the hashes in
`files.json`. The game is installed on the built-in Windows 98 SE and
reads its data from the disc. `--arg installed=` is the installed C:
drive's folder (with `Program Files\Gremlin Interactive\Actua Soccer 2`
and the install's `REGISTRY.REG`), used as C: with an overlay, and
`--arg disc=` is the disc's cue sheet, mounted as a read-only CD-ROM on
D:. `files.json` checks `footwin.exe`, `REGISTRY.REG` and the disc
image.

The scene uses `toadforce.conf`: the built-in Windows 98 SE, a
ToadForce, `pentium_ii`, 64 MB. The `toadforce` setup draws in
software, as a deterministic run needs, and checks that at every stop.
300000 cycles, from 1998-06-01 12:00:00.

## Scene: controllers

    python fixtures/run.py fixtures/actua-soccer-2/controllers.plan.json \
        --setup toadforce --exe RUST-DOS --work WORK --name NAME \
        --arg installed=INSTALLED --arg disc=CUE

- **What it runs:** `footwin.exe` from power-on. Escape at 20 s and
  25 s skips the films. On the main menu, the clicks pick the video
  options (40 s), "1024 x 768 D3D 1" (43 s) and the way back (46 s),
  then a friendly (49 s), Argentina (52 s) and Bulgaria (54 s), with
  Bulgaria played by the computer (56 s), then the ticks under the
  teams (58 s) and on the match screen (62 s), which leads to the
  Controllers screen. Stops until 90 s.
- **What it reaches:** the Controllers screen in Direct3D at 1024x768
  from about 65 s. Its wait between frames makes about 20 million
  Win32 calls a second of emulated time: PeekMessageA, GetMessageA,
  DispatchMessageA, SetCursorPos, GetCursorPos and DirectInput's
  GetDeviceState and GetDeviceData in each pass (#2720).
- **Limits:** no match is played.
