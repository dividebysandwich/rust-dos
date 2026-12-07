# Windows 98 SE's Notepad on the built-in Windows

## Release and setup

`NOTEPAD.EXE` from an installed Windows 98 SE, run on the built-in
Windows 98 SE. Its version isn't checked beyond the hash in
`files.json`. `--arg game=` is a folder with `NOTEPAD.EXE` in it, used as
C: with an overlay.

`toadforce.conf`: the built-in Windows 98 SE, a ToadForce,
`pentium_ii`, 64 MB. The `toadforce` setup draws in software, as a
deterministic run needs, and checks that at every stop. 100000 cycles,
from 1999-01-01 12:00:00.

## Scene: minimize

    python fixtures/run.py fixtures/notepad-98se/minimize.plan.json \
        --setup toadforce --exe RUST-DOS --work WORK --name NAME \
        --arg game=FOLDER

- **What it runs:** `NOTEPAD.EXE` from power-on, empty and untitled. At
  6 s a click on its minimize button minimizes it; at 8 s a double
  click on its minimized caption, at the bottom left, restores it.
  Stops at 6, 8 and 10 s.
- **What it reaches:** ShowWindow minimizing a top-level window and
  restoring it, and with it `USER32.ShowOwnedPopups` (#3220), which
  finds no owned window: Notepad has none open.
- **Limits:** no file is opened, and no dialog is open as it minimizes.
