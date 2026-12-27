# Iron Helix (1993)

## Release and setup

The CD, version 1.01 (its About box), a Windows 3.1 program, installed
with the CD's own `INSTALL.EXE` on the built-in Windows 98 SE: the game
in `C:\HELIX`, its settings in `WINDOWS\HELIX.CFG` and its player in
`WINDOWS\SYSTEM\PACOPLAY.DLL`. No later patch of the game is known.

- `--arg game=DIR` is that install: the folder that was C: in the
  machine, with `HELIX` and `WINDOWS`. It is C: with an overlay.
- `--arg disc=FILE` is the CD's CUE sheet, one Mode 1 data track. It is
  D:, a CD drive, which the game reads its films and pictures from. The
  runner refuses a sheet with a `.sub` file beside it, so use a folder
  with only the sheet and the `.bin`.

`files.json` gives the XXH3-128 of every file of the install and of the
disc. `win98se.conf`: the built-in Windows 98 SE in 256 colours
(`windows_color_depth=8`, as the game asks), `svga_voodoo3`, `pentium_ii`,
no sound output.

## Scene: load-and-pause

    python fixtures/run.py fixtures/iron-helix/load-and-pause.plan.json \
        --setup win98se --exe RUST-DOS --work WORK --name NAME \
        --arg game=DIR --arg disc=FILE

- **What it runs:** `HELIX.EXE` from power-on, 30000 cycles, from
  1993-11-01 12:00:00, with this input at fixed times:

  | Time (s) | Shot | Input after it |
  |---|---|---|
  | 40 | intro | a click, which skips the intro |
  | 46 | menu | LOAD SAVED GAME |
  | 50 | load-dialog | a double click on `helix` in the folder list |
  | 54 | load-helix-folder | Cancel |
  | 56 | menu-again | BEGIN NEW GAME |
  | 60 | briefing | PAUSE, which does nothing during the briefing |
  | 63 | briefing-2 | a double click at the bottom left, on nothing |
  | 90 | deck4 | none |
  | 150 | deck4-later | PAUSE: the game minimizes its window |
  | 153 | paused | a double click on the minimized window |
  | 156 | restored | |

- **What it reaches:** at 50 and 54 s the old-style COMMDLG Load dialog,
  which the game gives only a custom filter (`*.hlx`) and nFilterIndex
  0 (#3790). At 150 to 156 s ShowWindow minimizing the game's maximized
  popup and restoring it through a double click on its caption, which
  maximizes it again (#3789).
- **Limits:** the input is at fixed times, with no waits. No game is
  saved or loaded.

### Results

Main at 6b5e1d704: at 50 s the dialog's type box is empty, and at 54 s
it lists every file in `c:\helix`; at 156 s the screen is the empty
desktop, the game's window back at 0 by 0. With #3789's and #3790's
fixes: the type box shows "Helix Files" and lists no file there, and
at 156 s the game is back, maximized, on deck 4.

The dialog is wider since its font is the one Windows gives a program made
for Windows 3.x, so the click on Cancel is at 478, 112.
