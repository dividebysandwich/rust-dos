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
in the dialog, and in the main window again. In one case the new palette
has the old one's colours, in one a third palette is realized behind, and
in one the old palette is deleted only after the new one was realized
behind it. The palettes' entries have no flags, PC_NOCOLLAPSE (4),
PC_RESERVED (1), or both (5).

After each step the log has what RealizePalette returned; "shows", how many
of the colours the system palette has at the entries that the palette maps
to, which a DDB drawn through it tells ("map", with the first runs of
entries); "draws", how many of its colours come out right when a DIB is
drawn in the window; and "changed", how many WM_PALETTECHANGED messages the
two windows got.

`bgpal2.c` logs more of the same: the palettes' handles, whose colours the
system palette's entries 10 to 245 hold after each step (the set, 11, 77,
33 or 44, and the colour's number; ee is the filler before each case), and
in some steps the entries that the palette's colours draw as in the window
behind: with a DIB of DIB_PAL_COLORS ("dibpal") and of DIB_RGB_COLORS
("dibrgb"), with SetPixel and with solid brushes of PALETTEINDEX colours,
what GetNearestColor says of a PALETTEINDEX and of the same colour as RGB,
and what a DDB holds. `0-35@210` means that the entries 0 to 35 draw as 210
to 245.

Built with `build.cmd` (Visual Studio 2019 Build Tools, x86).

`results-win98se-86box.txt` and `results-bgpal2-win98se-86box.txt` are from
Windows 98 SE (4.10.2222 A) in 86Box 6.0 on the standard machine of
`tools/guest_probe.py`, with the driver Windows has for the S3 ViRGE.

What Windows 98 SE shows:

- Once the palette in front was deleted, the new one made after that is in
  front, though its window is behind: all its colours go into entries 10 to
  245, and the windows get WM_PALETTECHANGED. A third palette realized
  behind it gets none. `bgpal2.c` shows why: it has the deleted one's
  handle.
- The new palette that was made before the old one was deleted ("deleted
  after the first") stays behind.
- While the old palette is there, the new one behind it draws none of its
  colours, or, where the old one has 100, the 136 that fit in the free
  entries.
- Its map, as a DDB has it, is entries 10 to 245 in order in every case,
  also where the old palette has them as PC_RESERVED. Once it is in front
  all its colours are there.
- So the screen goes by another table than a DDB. With 100 colours in
  front, "shows" is 0 while 136 are drawn: the colours in the free entries
  110 to 245 aren't the ones that the map has there. They are the first 136
  (#2136, whose probe read which ones they are).
- What RealizePalette returns is how many entries of the palette moved in
  the screen's table, where an entry that wasn't in it yet counts as being
  at 0. A PC_RESERVED one that gets no free entry is at 0, and any other at
  the nearest colour of the static ones and of those that aren't
  PC_RESERVED. That gives the 19, 155 and 255 behind another palette, and
  the 64, 157, 213, 235 and 236 when palettes change places. The first
  realization in front returns 256, all of them.

What `bgpal2` adds:

- The palette in front is known by its handle. A new palette made before
  the old one was deleted stays behind, in the window's DC with and without
  bForceBackground, in GetDC(NULL), in a memory DC and in another window.
  The next palette made gets the old one's handle, and is in front, also
  where it isn't the next one realized. A change of the display's mode
  makes no difference to the palette made before.
- Two palettes behind each keep the free entries they got, and realizing
  them again returns 0 and changes nothing, until a palette is realized in
  front.
- After SetPaletteEntries, a palette behind takes further free entries, and
  those it had stay taken: of 50 new colours 36 fit. The count starts from
  entry 0 again, so it is 36 with PC_RESERVED, where the others are at 0,
  and 50 without, where they are at their nearest colour.
- In the window behind, DIBs of both kinds and brushes draw with the
  screen's table, also where it has entry 0. SetPixel puts the entry of the
  other table there, as a DDB has it. GetNearestColor of a PALETTEINDEX is
  the palette's own colour, though the screen doesn't show it.
- Entries of the same colour without flags share one entry in both tables,
  in front too. A colour that the palette in front has is shared on the
  screen, but not in the DDB's table.

The built-in Windows has both tables (`src/win32/gdi32/palette.rs`), and
the unit tests there have the logs' numbers.
