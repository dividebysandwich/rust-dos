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

`bgpal3.c`, which includes `bgpal2.c`, logs what those two leave open: what
gets the deleted palette's handle, a palette deleted while a DC has it, a
program that ends with its palette in front, UnrealizeObject,
SetPaletteEntries and ResizePalette behind free entries, repeated colours
with every flag, and more ways to draw: PALETTERGB brushes ("palrgb"), pens,
text and its background, a 24-bit DIB, an 8-bit DIB whose colours are one
off the palette's ("diboff"), and a DDB copied to the window ("blt").
`bgpal4.c` has a few more cases of deleting a palette that a DC has, and of
realizing the one in front again.

`bgpal5.c` asks what Hell Cab (1993) needs (#5583). It always selects its
palette of 256 entries, 254 of them PC_RESERVED, with bForceBackground, and
calls SetSystemPaletteUse with SYSPAL_NOSTATIC and UnrealizeObject between
two realizations. The cases leave out one of these calls, change the
flags, put another palette in front, select the palette in front, or
realize a third one in between. Each case runs in a process of its own,
after a mode of 16 bits a pixel and back. "whole" gives the entries of the
system palette that have the probe's colours, how many have others, and how
many of the 20 static ones are there. "dac" reads the same from the DAC.
`bgpal6.c`, which includes it, has what those cases leave out: SYSPAL_NOSTATIC
set twice, back to SYSPAL_STATIC before any palette took an entry,
a third palette behind without SetSystemPaletteUse or not deleted, the whole
rows of what the last colours without flags draw as, AnimatePalette right
after SetSystemPaletteUse, another palette selected in front and not
realized, and DirectDraw's palettes below exclusive mode.

Built with `build.cmd` (Visual Studio 2019 Build Tools, x86).

The logs, `results-win98se-86box.txt` for `bgpal` and
`results-bgpal2-win98se-86box.txt` to `results-bgpal6-win98se-86box.txt`,
are from Windows 98 SE (4.10.2222 A) in 86Box 6.0 on the standard machine
of `tools/guest_probe.py`, with the driver Windows has for the S3 ViRGE.
"NOT IN FRONT" in one case of `bgpal6` says that its first window didn't
come to the front, so the old palette's colours aren't there.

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
  those it had stay taken: of 50 new colours 36 fit.
- In the window behind, DIBs of both kinds and brushes draw with the
  screen's table, also where it has entry 0. SetPixel puts the entry of the
  other table there, as a DDB has it. GetNearestColor of a PALETTEINDEX is
  the palette's own colour, though the screen doesn't show it.
- Entries of the same colour without flags share one entry in both tables,
  in front too. A colour that the palette in front has is shared on the
  screen, but not in the DDB's table.

What `bgpal3` and `bgpal4` add:

- The next object made gets the deleted palette's handle, whatever it is. A
  brush takes it, and the palette made after it is behind; once the brush
  is gone, the next palette is in front. The one with the handle is in front
  in each of the DCs above. Realized in a memory DC it sends no
  WM_PALETTECHANGED.
- After a mode of 16 bits and back neither of the next two palettes made is
  in front. After another 8-bit mode the second one is, which has the
  handle.
- DeleteObject of a palette that a DC has returns TRUE and does nothing,
  also once the DC is released. Another DeleteObject then deletes it.
  `bgpal4` shows the same for a memory DC, one with the palette in a saved
  state, and in a mode of 16 bits, whether the DC goes or gets another
  palette.
- After a program with its palette in front ended, deleted or not, the next
  palette has its handle. Without flags it is in front, and the windows get
  WM_PALETTECHANGED. With flags 5, where the window that came to the front
  had had no palette yet, it takes the free entries behind the default
  palette: USER realizes that one when a window with a palette goes and the
  next has none.
- RealizePalette counts an entry that lost its place too: UnrealizeObject
  with PC_RESERVED entries gives 50, 50, 36 and 0, as each time the palette
  takes further free entries until there are none. Without flags it finds
  its own colours and counts 0. SetPaletteEntries sets the entries it
  changes to 0 in the screen's table, which the count starts from.
- ResizePalette to fewer entries leaves both tables as they are.
- Realizing the palette in front again without a change leaves the entries
  of those behind, also of deleted ones: a third one gets other entries. But
  if the last palette realized was deleted or got new colours from
  SetPaletteEntries, all entries behind are free then, so any number of them
  can follow each other there. If the next one is realized behind first,
  nothing is freed, and the entries run out ("deleted, the next behind, then
  front"). Another palette behind that is still alive loses its entries too,
  and gets new ones when it is realized again. The windows get
  WM_PALETTECHANGED then if any entry in front is PC_RESERVED, whatever
  flags the deleted one had, though RealizePalette returns 0 (`bgpal4`).
- A PC_EXPLICIT entry n behind counts as RGB(n, 0, 0) for a DIB's colours,
  as in front (`bgpal4`).
- After a mode of 16 bits and back, none of 64 palettes got the old handle
  (`bgpal4`).
- AnimatePalette of a palette behind that no DC has selected shows in the
  system palette only once it is realized again after a change in front
  (`bgpal4`, #2137).
- Pens, text, its background, PALETTERGB brushes and copies of a DDB go by
  the screen's table like the brushes do. After another palette was realized
  in front, all of these go by the DDB's table, and DIBs still by the
  screen's old one.
- A DIB's colour that the palette doesn't have draws as the nearest one it
  has, and a static colour does too (`bgpal4`). A pixel of a 24-bit DIB goes
  by the nearest colour to the middle of its cell of 8 by 8 by 8.
- GetNearestColor of PALETTEINDEX and PALETTERGB is always the palette's own
  colour, and of an index past its end the first one. A PC_EXPLICIT entry
  gives the colour the system palette has there.
- An entry without flags shares the entry of an earlier one of its colour
  that isn't PC_RESERVED. An entry with a flag shares none.
- Drawn with a palette that was never realized, everything is entry 0.

What `bgpal5` adds:

- SetSystemPaletteUse with SYSPAL_NOSTATIC frees every entry but 0 and 255,
  also those of the palette in front. The colours stay until a palette
  takes the entries. After UnrealizeObject, all 254 colours of a palette
  behind get an entry, at 1 to 254, where another palette had the entries
  before. That is in the cases where the shell doesn't paint in between.
  After SetSysColors, which Hell Cab calls too, 249 entries have colours
  that aren't the probe's, and its palette gets 2 ("as Hell Cab"). They are
  presumably the shell's, whose desktop repaints then.
- UnrealizeObject alone frees nothing, with either use: realized once more,
  the PC_RESERVED palette finds none free, and has entry 0 for all.
- Going back to SYSPAL_STATIC frees nothing. The entries 10 to 245 keep
  their colours, and the static ones come back.
- Neither changes a palette's map, whichever use it was made with. Without
  UnrealizeObject, realizing the palette that was realized last returns 0
  and does nothing. Once a third one of 10 colours was realized, which
  takes the entries 1 to 10, it gets the 244 left on the screen, while a
  DDB still has 10 to 245. In front it goes back to 10 to 245.
- A PC_RESERVED entry that has none left in the map has entry 0 there too,
  behind and in front, and any other the nearest colour's. With flags on all
  256 colours, as Iron Helix (1993) has them, the first 254 get the entries
  1 to 254 and the last two entry 0.
- Behind, brushes, pens, text and copies of a DDB go through the map. A
  colour whose entry there is 0 or a static one draws as that, though it
  got another entry on the screen, which DIBs draw with.
- AnimatePalette changes the system palette and the DAC only while a DC has
  the palette selected, behind as well. After SYSPAL_NOSTATIC it changes
  neither, in front too, until the palette has entries again. The one
  realized last needs UnrealizeObject for that.
- After the front palette is realized with entries free, entries can go to
  "others" too, presumably the shell's palette.

What `bgpal6` adds:

- SYSPAL_NOSTATIC frees the entries at each call, also when it is set
  already. With UnrealizeObject after or before the second call, all 254
  colours have their entries again, and RealizePalette returns 0. Without
  it, once a third palette took 10 of them, a palette behind moves to the
  244 left.
- A palette in front keeps its place where the use is the one it was
  realized with: after a second SYSPAL_NOSTATIC, and after SYSPAL_NOSTATIC
  and SYSPAL_STATIC with nothing realized in between. The entries are free
  then, and a third palette behind takes 10, but realizing the one in front
  again returns 0 and doesn't put its colours back. A palette behind looks
  for entries again then too.
- A third palette behind that is deleted doesn't make the first look for
  entries again without SetSystemPaletteUse. With it the first does so also
  when the third stays.
- Where several colours have one entry in the map, a brush or pen of any of
  them behind draws the entry that the last of them has on the screen,
  leaving out those that have the map's own there: 236 to 254 have 245 in
  the map and draw as 244.
- AnimatePalette right after SetSystemPaletteUse, before any realization,
  changes nothing.
- A palette behind draws as before while another one is selected in front
  and not realized.
- A DirectDraw palette on the primary surface below exclusive mode, without
  flags, with PC_RESERVED and with PC_NOCOLLAPSE: SetSystemPaletteUse leaves
  its colours, and SetPalette of the same one changes nothing. SetEntries
  after SYSPAL_NOSTATIC puts the colours at 1 to 254, and after
  SYSPAL_STATIC at 10 to 245 again.

The built-in Windows has both tables (`src/win32/gdi32/palette.rs`), and the
unit tests there have the logs' numbers. It differs in this:

- Only the next palette gets a deleted palette's handle, not another object,
  also after another 8-bit mode.
- A palette that was never realized draws with the nearest colours.
- AnimatePalette of a palette that no DC has selected shows at once (#5461).
- A palette in front looks for its entries again after SYSPAL_NOSTATIC and
  SYSPAL_STATIC with nothing realized between (`bgpal6`).
- A DirectDraw palette maps again at SetPalette after SetSystemPaletteUse,
  before any SetEntries (`bgpal6`).
- With a palette in front, a DIB's colour can take a static colour too.
- Windows draws the first DIB after a new map by the old one (`bgpal5`,
  "without bForceBackground"), and a 24-bit one also later ("in front,
  UnrealizeObject once").
- Brushes, pens, text and copies of a DDB drawn with a palette behind go by
  its own entries while these hold, and by the DDB's table after, also when
  a third one was realized behind since. On Windows 98 SE they go by the
  last realized one's entries then ("two behind with the same colours",
  "second").
