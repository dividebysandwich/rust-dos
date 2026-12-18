# 3D Ultra Pinball: Thrillride

## Release and setup

The 2000 release for Windows, on one CD, installed with its setup on the
built-in Windows 98 SE to the default folder `C:\Sierra\Thrillride`,
which writes the game's registry keys to `REGISTRY.REG` at the root of
C:. The game checks for its CD (GetDriveTypeA, GetVolumeInformationA).

- `--arg game=DIR` is that install: the folder that was C: in the
  machine, with `Sierra`, `Program Files`, `WINDOWS` and `REGISTRY.REG`.
  It is C: with an overlay, so a run changes nothing in it.
- `--arg disc=FILE` is the CD as an .iso of its 2048-byte sectors. It
  is D:, a CD drive. The disc has one data track.

`files.json` gives the XXH3-128 of `Pinball.exe` and `REGISTRY.REG`, and
of the .iso. `toadforce.conf` starts the game by its 8.3 folder name.

## Scene: readme

    python fixtures/run.py fixtures/thrillride/readme.plan.json --setup toadforce --exe RUST-DOS --work WORK --name NAME --arg game=DIR --arg disc=FILE

- **What it runs:** the game from power-on to its welcome screen, in
  its 800x600 DirectDraw mode. At 45 s a click on Pinball Vault, at
  51 s on View ReadMe file: the game minimizes its window, which gives
  the activation away, the desktop's 640x480 comes back, and Notepad
  shows the readme at its size for 640x480. After a click on its close
  button at (509, 57) at 61 s, Notepad is gone by 67 s, where a second
  click lands on the empty desktop. At 77 s a click on the restore
  button of the game's minimized caption, at the bottom left, brings
  the game back to the Vault in 800x600 by 90 s.
- **What it reaches:** ShowWindow minimizing the game's top-level
  window while its 800x600 mode is set, the game's MoveWindow of the
  minimized window 38 pixels down (`MoveWindow(00000404, 00000000,
  00000266, 000000A0, 00000018, 00000000)`), the display change back to
  640x480, and the restore through WM_SYSCOMMAND SC_RESTORE (#3248).
- **Setup:** `toadforce.conf`: the built-in Windows 98 SE, a ToadForce,
  `pentium_ii`, 64 MB. The `toadforce` setup draws in software, as a
  deterministic run needs, and checks that at every stop. 60000 cycles,
  from 2001-03-01 10:00:00.
- **Limits:** the game's own drawing isn't checked beyond the shots,
  and no table is played.
