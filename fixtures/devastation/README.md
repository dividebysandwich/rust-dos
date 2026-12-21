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
