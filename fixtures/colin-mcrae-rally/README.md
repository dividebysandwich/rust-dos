# Colin McRae Rally (1998)

## Release and setup

The scene starts `GAME.EXE` from an installed copy of the European
rerelease in English, French, German and Spanish, as its own setup
installed it on the built-in Windows 98 SE. Its `Rally.exe` is version
1.4, the last patched one. The scene takes two arguments:

- `--arg game=DIR` is the installed system's folder: `Codemasters` with
  the game under `CMRally`, `WINDOWS`, and the `REGISTRY.REG` that the
  install wrote. It is C: in the machine, with an overlay, so a run
  changes nothing in it.
- `--arg disc=CUE` is a CUE sheet of the game's disc, with its BIN
  beside it.

`files.json` has the XXH3-128 of the two programs, the registry file,
the sheet and the BIN.

## Scene: film

    python fixtures/run.py fixtures/colin-mcrae-rally/film.plan.json \
        --setup voodoo3 --exe RUST-DOS --work WORK --name NAME \
        --arg game=DIR --arg disc=CUE

- **What it runs:** from power-on, `GAME.EXE` plays `intro.avi` and
  `fmv.avi` through DirectShow, each in full-screen mode with AutoShow
  off (#4938). A key ends the films. Then it starts `Rally.exe`, which
  shows the publisher's notice and its menu.
- **Setup:** `voodoo3`: `voodoo3.conf`, the built-in Windows 98 SE on
  `svga_voodoo3` (checked at every stop), a Pentium II and 128 MB,
  200000 cycles, from 1999-06-01 12:00:00.
- **What it reaches:** IVideoWindow's `put_AutoShow(OAFALSE)`,
  `put_MessageDrain` and `put_FullScreenMode(OATRUE)`. The film covers
  the screen at 2, 6 and 10 s, with no title bar and no mouse pointer.
  The key at 10 s goes to the film's window, which posts it to the
  program's. The stops after it wait for the publisher's notice, so the
  run ends as incomplete if the key doesn't get there.
- **Limits:** the menu's globe turns, so its picture depends on the time
  since the notice.

### Results

Checked on 2026-12-22. Builds: main at 9ffda7a30 (`--release`) and the
fix of #4938 (`--profile quick`). Both reach the notice at 12.21 s and
the same menu. Main's shots at 2, 6 and 10 s are black under a title bar
reading "Colin McRae Rally"; the fix's show the films.
