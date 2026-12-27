# Apache Longbow (1996)

## Release and setup

Apache Longbow by Digital Integration, the 1998 Sold Out CD, the newest
release: `APACHE95.EXE`, its 3dfx version. It is installed on the
built-in Windows 98 SE with the disc's `Setup95`: full install, the
3dfx version, `C:\DI\APACHE`, declining Acrobat and DirectX. No later
official patch for this release is known.

`files.json` has the XXH3-128 of `APACHE95.EXE`, `WINSTR.DLL`,
`WINPLAY.DLL`, the disc image, and the emulator's `GLIDE2X.OVL`, which
the `s3-voodoo1` setup's Voodoo Graphics uses.

- `--arg installed=DIR` is the installed C: drive's folder, with `DI`
  and `WINDOWS` in it. The run writes to an overlay, so the folder
  doesn't change. A fresh install has no `prefs.cfg`, so the game opens
  on its Preferences, with sound effects off.
- `--arg disc=FILE` is the CD's ISO image, which is D:.

## Scene: mission-end

    python fixtures/run.py fixtures/apache-longbow/mission-end.plan.json \
        --setup voodoo3 --exe RUST-DOS --work WORK --name NAME \
        --arg installed=DIR --arg disc=FILE

- **What it runs:** `APACHE95.EXE` from power-on at 150000 cycles,
  on a Voodoo3 (`voodoo3`) or on an S3 Trio64 with a Voodoo Graphics
  (`s3-voodoo1`). At 30 s the plan clicks Exit on the first-run
  Preferences, which starts a Quickstart flight. At 45 s, in the
  cockpit, Alt+X asks to end the mission, and at 48 s Y ends it.
- **Shots:** the Preferences (30 s), the cockpit (45 s), the question
  (48 s), and after the mission's end (70 and 80 s).
- **What it shows:** after the mission's end the game deactivates
  Glide and restores its 8-bit menus' DirectDraw primary. On the
  Voodoo3, where `grSstControl` gives the display back, the main menu
  comes back only if the display has the menus' mode again; otherwise
  the screen stays black and the game retries `Restore` once a second
  (#3765). On the S3 with the Voodoo Graphics, the menus are on the S3
  and come back either way.
