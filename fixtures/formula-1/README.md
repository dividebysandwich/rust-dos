# Formula 1 (1997)

## Release and setup

Formula 1 (Psygnosis, developed by Bizarre Creations), the USA CD with
the Windows 95 version (Glide and software rendering). Installed on the
built-in Windows 98 SE with the disc's SETUP (defaults, English) to
`C:\Program Files\Formula1`. SETUP offered ActiveMovie, whose own setup
said the system's was newer. No later official patch is known for this
release.

- `--arg installed=DIR` is the folder the game is installed in: C: in
  the machine, with `Program Files\Formula1` in it. The run writes to an
  overlay, so the folder doesn't change.
- `--arg disc=FILE` is the disc image's CUE sheet, with its 13 tracks
  beside it, which is D:.

`files.json` has the XXH3-128 of `f1win.exe`, the CUE sheet and the
disc's tracks.

## Scene: title-menu

    python fixtures/run.py fixtures/formula-1/title-menu.plan.json \
        --setup voodoo3 --exe RUST-DOS --work WORK --name NAME \
        --arg installed=DIR --arg disc=FILE

- **What it runs:** `f1win.exe` from `[autoexec]`. The intro film plays
  through DirectShow in the game's maximized window (stops at 30 and
  40 s). Esc at 40 s ends it, and the title screen shows (46 and 50 s).
  Enter at 50 s goes on to the game select menu (60 and 75 s). By 85 s
  the menu's idle timer has started the demo, which is loading.
- **Setup:** `voodoo3.conf`, the `svga_voodoo3` machine with a Pentium
  II, 64 MB and the built-in Windows 98 SE, the installed folder as C:
  with an overlay and the disc as a CD-ROM on D:. 150000 cycles, from
  1997-12-01 12:00:00. The plan checks at each stop that the Voodoo3
  draws, and saves the loudest sample since the stop before.
- **What it reaches:** DirectShow's filter graph (RenderFile, the video
  window given to the game's window and back with put_Owner, the
  graph's last Release), ShowWindow(SW_SHOWMAXIMIZED) of the game's
  window after the film, and DirectInput's keyboard after the film
  (#3813). Before #3814 the screen was black from 60 s on.
- **Limits:** it doesn't start a race.

## Results

RESULTS
