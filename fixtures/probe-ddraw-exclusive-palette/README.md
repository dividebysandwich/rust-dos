# Whose colours the DAC has in DirectDraw's exclusive mode

`palprb.c` asks what a GDI palette realization does to the hardware
palette while a program holds DirectDraw's exclusive mode in 320x200 with
8 bits a pixel (#2120). It starts as a launcher with a window and a green
logical palette, and starts itself again as the game, which sets the mode
and a red DirectDraw palette. Then the launcher realizes its green palette,
paints, and realizes a yellow one that the system palette doesn't have; and
the game realizes a blue GDI palette in its window, the same one again, and
once more on the primary surface's DC. It also realizes and animates a
palette of one entry, and is minimized and comes back. A second game
("h") does the last part with GDI palettes alone. After each step the log
has the call's result, entries 5, 100 and 200 of the DAC, read through
ports 3C7h and 3C9h, and the same entries of the system palette. It does
all of it on the desktop as it is, on one with 256 colours and on one with
16 bits a pixel, each of 640x480.

Built with `build.cmd` (Visual Studio 2019 Build Tools, x86).

`results-win98se-86box.txt` is from Windows 98 SE (4.10.2222 A, DirectX
6.1a) in 86Box 6.0 on the standard machine of `tools/guest_probe.py`, whose
desktop has 256 colours already. `results-rust-dos.txt` is from the
built-in Windows with this change.

What Windows 98 SE shows:

- The launcher's realizations in the background never change the DAC or
  the entries of the system palette that the log has, though they return
  1, 41h, EBh or ECh.
- The game's own realization puts the whole system palette in the DAC,
  exclusive mode or not, when it changes a colour of it. A palette of one
  entry does it for all 256.
- The same realization again, or on the primary's DC, changes no colour of
  the system palette and writes nothing: DirectDraw's colours stay.
- AnimatePalette writes the entries it changes and no others.
- Setting an 8-bit mode puts the system palette's colours in the DAC, from
  a high-colour desktop too, and so do minimizing the game on a desktop of
  256 colours and leaving exclusive mode. A high-colour desktop has colours
  of its own there.
- When the game comes back from being minimized, the DAC has its DirectDraw
  palette, before it restores the primary surface. A game without one finds
  the system palette there.

The counts in "after 1.5 s" and "0.5 s on" (paints, WM_PALETTECHANGED and
WM_QUERYNEWPALETTE, a byte each) can change from run to run.

The built-in Windows has the same colours in the DAC at every step in an
8-bit mode, up to the minimizing on a high-colour desktop. What differs:

- The display is the desktop's mode when the game comes back, and Restore
  fails with DDERR_WRONGMODE (#4204).
- GetSystemPaletteEntries on a high-colour desktop gives other colours,
  and a realization in the background returns 0 (#5303).
- In `results-rust-dos.txt` the first part's desktop has 32 bits a pixel,
  the built-in Windows' own.
