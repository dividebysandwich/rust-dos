# What a palette gets behind the window in front

`bgpal.c` asks which entries of the system palette a logical palette gets
on a desktop of 256 colours when it is realized in a window behind the one
in front, and what it has once it is in front. Deadlock: Planetary Conquest
(1996) does that each time it opens a dialog: it deletes its palette, makes
the next one, and realizes it in its main window while the dialog is in
front.

The probe has a main window and a dialog that it owns. In each case an old
palette of 236 colours, or of 100, is realized in the main window in front.
Then the dialog comes to the front, the old palette is deleted or kept, and
a new one of 236 other colours is realized in the main window behind it,
in the dialog, and in the main window again. One case realizes a third
palette behind. The palettes' entries have no flags, PC_NOCOLLAPSE (4),
PC_RESERVED (1), or both (5).

After each step the log has what RealizePalette returned; "shows", how many
of the colours the system palette has at the entries that the palette maps
to, which a DDB drawn through it tells ("map", with the first runs of
entries); "draws", how many of its colours come out right when a DIB is
drawn in the window; and "changed", how many WM_PALETTECHANGED messages the
two windows got.

Built with `build.cmd` (Visual Studio 2019 Build Tools, x86).

`results-win98se-86box.txt` is from Windows 98 SE (4.10.2222 A) in 86Box
6.0 on the standard machine of `tools/guest_probe.py`, with the driver
Windows has for the S3 ViRGE. `results-rust-dos.txt` is from the built-in
Windows with this change.

What Windows 98 SE shows:

- Once the palette in front was deleted, the next one realized takes its
  place, though its window is behind: all its colours go into entries 10 to
  245, and the windows get WM_PALETTECHANGED. A third palette realized
  behind it gets none.
- While the old palette is there, the new one behind it draws none of its
  colours, or, where the old one has 100, the 136 that fit in the free
  entries.
- Its map, as a DDB has it, is entries 10 to 245 in order in every case,
  also where the old palette has them as PC_RESERVED. Once it is in front
  all its colours are there.

What the built-in Windows does otherwise:

- RealizePalette behind another palette returns 256, where Windows 98 SE
  returns 19, 155 or 255, and in front afterwards it returns how many
  entries show another colour, where Windows 98 SE returns 213 or 235 in
  some cases.
- Behind an old palette of 100 colours without PC_RESERVED, the new one
  has its last 136 colours in the free entries. On Windows 98 SE its first
  136 are there: "map" doesn't have them at 110 to 245, so the screen goes
  by a table of its own that differs from the DDB's (#2136).
- Behind 100 PC_RESERVED ones it has its first 136 in the free entries, but
  a DDB has them there too, and still once it is in front.
