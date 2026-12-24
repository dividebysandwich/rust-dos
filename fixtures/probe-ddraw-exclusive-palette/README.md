# Whose colours the DAC has in DirectDraw's exclusive mode

`palprb.c` asks what a GDI palette realization does to the hardware
palette while a program holds DirectDraw's exclusive mode in 320x200 with
8 bits a pixel (#2120). It starts as a launcher with a window, and starts
itself again as the game, which sets the mode and a red DirectDraw palette.

The first game ("f") runs before the launcher has realized a palette. The
launcher realizes its green palette behind it. The game realizes a blue
one, another handle of the same colours, and the first again; takes its
palette off the primary surface, and releases the surface; sets the mode it
has again, and another 8-bit mode; and realizes and animates a palette of
three entries, whose second can't be animated, after which the launcher
realizes a yellow palette with most of the system palette's entries free.

The second game ("g") runs on the desktop as it is, on one with 256 colours
and on one with 16 bits a pixel, each of 640x480, and the third ("h") does
its last part with GDI palettes alone. The launcher realizes its green
palette, paints, and realizes the yellow one, and the game realizes the
blue one in its window, the same one again, and once more on the primary
surface's DC. It also realizes and animates a palette of one entry, and is
minimized and comes back.

After each step the log has the call's result, entries 5, 100 and 200 of
the DAC, read through ports 3C7h and 3C9h, the same entries of the system
palette, and how many of the system palette's 256 entries changed since the
process's last line. "N of DirectDraw's entries" counts the entries of the
DAC that are the red palette's.

Built with `build.cmd` (Visual Studio 2019 Build Tools, x86).

`results-win98se-86box.txt` is from Windows 98 SE (4.10.2222 A, DirectX
6.1a) in 86Box 6.0 on the standard machine of `tools/guest_probe.py`, whose
desktop has 256 colours already. `results-rust-dos.txt` is from the
built-in Windows with this change.

What Windows 98 SE shows:

- A realization that changes a colour of the system palette puts the whole
  system palette in the DAC, exclusive mode or not, also for a palette of
  one entry. The game's own does so, and so does the launcher's in the
  background when it takes free entries ("launcher realizes yellow, most
  entries free").
- A palette the game realizes in the foreground for the first time puts
  the system palette in the DAC even if no colour changes ("a new palette
  of the same colours").
- Any other realization writes nothing, and DirectDraw's colours stay: the
  launcher's in the background when it changes no colour, whatever it
  returns, the game's same palette again, and an earlier one that has its
  entries already.
- AnimatePalette writes the entries from the lowest it changes to the
  highest, the one between them that it doesn't change too, and no others.
- SetPalette(NULL) on the primary surface, and releasing the surface, put
  the system palette in the DAC at once.
- Setting the mode again, or another 8-bit mode, leaves the palette of the
  primary surface in the DAC, though the surface is lost in the other mode.
- Setting an 8-bit mode without a primary surface that has a palette puts
  the system palette's colours in the DAC, from a high-colour desktop too,
  and so do minimizing the game on a desktop of 256 colours and leaving
  exclusive mode. A high-colour desktop has colours of its own there.
- When the game comes back from being minimized, the DAC has its DirectDraw
  palette, before it restores the primary surface. A game without one finds
  the system palette there.

The counts in "after 1.5 s" and "0.5 s on" (paints, WM_PALETTECHANGED and
WM_QUERYNEWPALETTE, a byte each) can change from run to run.

In an 8-bit mode the built-in Windows writes the DAC, and leaves it alone,
at the same steps up to where a game comes back from being minimized. What
differs:

- The display is the desktop's mode when the game comes back, and Restore
  fails with DDERR_WRONGMODE (#4204). So does the SetPalette after it, with
  DDERR_SURFACELOST, and the DAC keeps the system palette's colours.
- GetSystemPaletteEntries on a high-colour desktop gives other colours,
  and a realization in the background returns 0 (#5303).
- Setting the mode the display has loses the primary surface (#5306).
- The first game's mode has the static colours and black in the system
  palette, with the rest of it free: the built-in Windows' desktop has 32
  bits a pixel, and no program has realized a palette. In 86Box the
  desktop of 256 colours has the colours of another palette there, and no
  entry is free. So "launcher realizes with entries free" puts the
  launcher's colours in the DAC here, by the rule that "launcher realizes
  yellow, most entries free" shows on Windows 98 SE.
- At "three entries realized" the launcher's green palette takes the
  entries that came free. It has them when the yellow one is realized,
  which then finds none.
