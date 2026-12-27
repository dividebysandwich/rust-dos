# Montezuma's Return (1997)

## Release and setup

Montezuma's Return (Utopia Technologies), the Sold Out Software CD
(game version 1.29W). It is installed on the built-in Windows 98 SE with
the disc's `SETUP.EXE` (Huge install) to the default folder,
`C:\Program Files\Utopia Technologies\Montezuma's Return`. No patch is
applied, since no later official one is known for this release.

`files.json` has the XXH3-128 of the launcher `WMENU.EXE`, the VGA and
3Dfx programs, `Monte.cfg` and the disc image.

- `--arg installed=DIR` is the installed C: drive's folder, with
  `Program Files` and `WINDOWS` in it. The run writes to an overlay, so
  the folder doesn't change.
- `--arg disc=FILE` is the CD's CUE sheet, with its BIN file beside it,
  which is D:.

## Scene: glide-menus

    python fixtures/run.py fixtures/montezumas-return/glide-menus.plan.json \
        --setup voodoo3 --exe RUST-DOS --work WORK --name NAME \
        --arg installed=DIR --arg disc=FILE

- **What it runs:** `WMENU.EXE` from power-on, on a Voodoo3 at 150000
  cycles. At 20 s a click on "Montezuma's Return! - 3Dfx" starts
  `GWMONTE.EXE`, the Glide version, at 800x600. At 56 s the plan types
  `probe` and Enter at the name entry, and at 64 s Enter picks the
  Temple on the level pyramid.
- **Shots:** the launcher, the title (42 s), the name entry (56 s), the
  pyramid (64 s) and the Temple's start page (80 and 90 s).
- **What it shows:** the game draws every 2D screen with one
  `grLfbWriteRegion` of the whole screen a frame. The answers record
  the card's `bus_writes`, `write_runs` and `run_writes`, which show how
  those frames reach the card (#3728).

## Scene: disc-menu

    python fixtures/run.py fixtures/montezumas-return/disc-menu.plan.json \
        --setup disc-menu --exe RUST-DOS --work WORK --name NAME \
        --arg installed=DIR --arg disc=FILE

- **What it runs:** `D:\SETUP98.EXE`, the Sold Out install menu (a
  Visual Basic 5 program), from power-on, at 150000 cycles. Shots at 15
  and 30 s, a click on the error box's OK at 30 s if there is one, and a
  shot at 40 s.
- **What it shows:** whether the menu's buttons load. Their pictures are
  StdPicture objects that the menu loads with `OleLoadFromStream`
  (#3722).
