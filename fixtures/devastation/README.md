# Devastation

## Release and setup

The scene starts `Devastation.exe` from an installed copy of the game,
version 1.0.367 as its own setup installed it on the built-in Windows
98 SE, with no patch. It takes two arguments:

- `--arg game=DIR` is the installed system's folder: `Program Files`
  with the game under `Digitalo Studios\Devastation`, `WINDOWS`, and the
  `REGISTRY.REG` that the install wrote. It is C: in the machine, with an
  overlay, so a run changes nothing in it.
- `--arg disc=CUE` is a CUE sheet of the game's disc, with its BIN and
  the `Devastation (Track 0).bin` pregap file beside it. redumper's
  `split --force-split` writes all three from the archival rip. The disc
  is protected with SafeDisc, which reads the first track's pregap: with
  the sheet and its BIN alone, `Devastation.exe` ends with a page fault
  at 0137:018948ED before its window opens.

`files.json` has the XXH3-128 of the executable, the registry file, the
sheet, the BIN and the pregap file.

## Scene: title

    python fixtures/run.py fixtures/devastation/title.plan.json \
        --setup toadforce --exe RUST-DOS --work WORK --name NAME \
        --arg game=DIR --arg disc=CUE

- **What it runs:** from power-on, the built-in Windows 98 SE runs the
  RunOnce entries that DirectX 8.1's setup left, six of which have
  STREAMCI.DLL register DirectX's broadcast codecs. Then
  `Devastation.exe` starts. Before STREAMCI.DLL was built in (#4151),
  each of the six showed a RUNDLL box that it was missing, and the
  game didn't start until each was closed.
- **Setup:** `toadforce`: `toadforce.conf`, the built-in Windows 98 SE
  on `svga_toadforce` (checked at every stop), a Pentium II and 128 MB.
  200000 cycles, from 2003-06-01 12:00:00. `voodoo3` (`voodoo3.conf`,
  `svga_voodoo3`) is below the game's minimum: the game reaches its
  menu there and, since #4844, stops while loading the first level
  with a general protection fault, as on a real Voodoo 3 (#4837).
- **What it reaches:** AVIFIL32's AVIFileOpenW, which the program looks
  up with GetProcAddress as it starts. Without that export it ends with
  exit code 1 and the screen at 30 s shows the command prompt. With it,
  the game's CD key dialog is there at 20 and 30 s. Before it, the
  RunOnce entries that register DirectX 9's DLLs log their results
  (`ADVPACK: the install is done` or `failed`).
- **Limits:** the plan types no CD key, so it stops at the dialog.

### Results

Checked on 2026-12-21. Builds: main at a3f8147d7 and the fix of #2696
at 49aa84fc1 (pull request #4806), `--profile quick`. Main's log has `GetProcAddress: AVIFIL32.DLL has no AVIFileOpenW` and
`DEVASTATION.EXE ended with exit code 1`, and its shot at 30 s is the
command prompt. The pull request's build shows the CD key dialog at 20
and 30 s. A local plan that types a key at 30 s reaches the menu where
the player picks the difficulty by 120 s.

On the ToadForce, checked on 2026-12-21 with main at 45563112b and
pull request #4851 at 78bba021c (with #4845 merged), `--profile quick`:
both show the CD key dialog at 20 and 30 s, the same picture. Main
logs `PSISDECD.DLL needs MSVCIRT.dll` and three RunOnce sections that
fail (`DirectPlay`, `DirectInput` and `BDADllRegister`); the pull
request's build logs all seven as done.

Without the six Enters, checked on 2026-12-21 with main at 913559b93
and pull request #4894 at e1db8975c, `--profile quick`: main's shots
from 5 s on show RUNDLL's "Error loading streamci" box and the game
doesn't start; the pull request's build shows the desktop with no box
at 5 s and the CD key dialog at 20 and 30 s.

## Scene: mission

    python fixtures/run.py fixtures/devastation/mission.plan.json \
        --setup toadforce --exe RUST-DOS --work WORK --name NAME \
        --arg game=DIR --arg disc=CUE

- **The copy:** the game installed as for the title, and then DirectX
  9.0c (the October 2006 redistributable), whose `DXSETUP.exe` runs on
  the built-in Windows. Close the emulator at the restart that DirectX
  asks for, before its RunOnce commands run, so that `REGISTRY.REG`
  keeps all six (five for STREAMCI, one for DXDLLREG). This scene's
  own list, `mission.files.json`, has the hash of that registry, which
  differs from the title scene's copy.
- **Setup step, once:** the plan types no CD key, so `--arg game` is a
  copy in which the key was entered before. Start the game on the copy
  with an overlay, type the key in the game's dialog, quit from its
  menu, and copy `My Documents\Devastation\cd.key`, where the game
  keeps the key, from the overlay into the copy. Don't start it on the
  copy's folder itself: the built-in Windows runs the six RunOnce
  commands, deletes their values and writes `REGISTRY.REG` back, and
  the run then refuses the copy. The key file isn't listed, as no hash
  of a key is committed. Without it, the shots show the key dialog.
- **Setup:** `toadforce`, as for the title. There is no `voodoo3`
  setup, since on the Voodoo3 the game stops while loading the first
  level (above).
- **What it does:** as in the title, the RunOnce entries need no
  input. The game's title, "Press any key", is up by 40 s: Enter there
  gives the menu, where Start Game is clicked with the mouse at 61 s.
  The first mission's intro plays from about 100 s to 350 s and the
  level loads. At 560 s a click answers "Press fire to start". Then W
  is held for 2 s and the mouse turns the view right.
- **The mouse:** the game hides Windows' cursor and draws its own
  pointer, which it moves by the motion that DirectInput's mouse
  reports, 1.2 of its pixels for each unit of motion, and keeps on the
  screen. Where Windows' cursor is doesn't move it, so an absolute move
  or click from the debug server can't aim it. The plan pins the
  pointer in the top left corner with a large move left and up, and
  then moves it to Start Game by that button's place divided by 1.2.
  The two moves are in separate stops, 3 s apart. The game reads all
  of DirectInput's buffered data once a frame and adds it up before it
  keeps the pointer on the screen, so two moves that came in one frame
  would leave it in the corner.

### Results

Checked on 2026-12-22 with main at 3b9efa735, `--release`, on a copy
installed from the retail disc with DirectX 9.0c (October 2006) after
it: Start Game is lit under the pointer at 61 s, "Press fire to start"
is up by 540 s, and after the click at 560 s the level is on the
screen at 570 s. At 580 s the player has walked forward, and the
objective has gone from "Press (W) to move forward" to "Follow Eve into
the labs"; at 585 s the view has turned right. The ToadForce has drawn
2154681 primitives in software by then. A second run of the same build
gives the same results at every stop.
