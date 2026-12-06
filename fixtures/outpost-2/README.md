# Outpost 2: Divided Destiny (1997)

## Release and setup

Sierra's CD release for Windows 95, installed from the CD's own setup on
the built-in Windows 98 SE. The version is unknown: it isn't checked
beyond the hashes in `files.json`. `--arg game=` is the installed C:
drive's folder (with `SIERRA\OUTPOST2` and the install's
`REGISTRY.REG`), used as C: with an overlay, and `--arg disc=` is the
disc's cue sheet, mounted as a read-only CD-ROM on D:. `files.json`
checks `Outpost2.exe`, `OP2Shell.dll`, `helphook.dll`, `Outpost2.hlp`,
`REGISTRY.REG` and the disc image.

`toadforce.conf`: the built-in Windows 98 SE, a ToadForce,
`pentium_ii`, 64 MB. The `toadforce` setup draws in software, as a
deterministic run needs, and checks that at every stop. 150000 cycles,
from 1999-01-01 12:00:00.

The game runs in DirectDraw's exclusive full-screen mode
(`DDSCL_EXCLUSIVE | DDSCL_FULLSCREEN`, 640x480 at 16 bits) on its window
0404h. Its picture is in a full-screen popup that 0404h owns, and its
main menu is a dialog that the popup owns.

## Scene: help

    python fixtures/run.py fixtures/outpost-2/help.plan.json \
        --setup toadforce --exe RUST-DOS --work WORK --name NAME \
        --arg game=INSTALLED --arg disc=CUE

- **What it runs:** `OUTPOST2.EXE` from power-on. Esc at 30 s skips
  the intro; at 40 s a click on the main menu's Help calls
  `WinHelpA(..., HELP_FINDER)` (#3220). At 45 s Alt+F4 closes the help
  viewer, and at 48 s a double click on the minimized game window's
  caption, at the bottom left, restores it, and at 58 s a click on
  About Outpost 2 opens that dialog. Stops at 45, 48, 53, 58 and 62 s.
- **What it reaches:** DirectDraw's exclusive window losing the
  activation to the help viewer and getting it back: the `[DDRAW]`
  lines `... lost the activation ...` and `... is active again`, and
  `USER32.ShowOwnedPopups` as the window is minimized and restored.
- **Limits:** the help is opened from the main menu only, not from a
  mission's Game Options or a tutorial's F1.
