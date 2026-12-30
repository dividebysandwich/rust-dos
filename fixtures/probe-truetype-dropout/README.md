# Which pixels Windows 98 SE lights for small TrueType text

This probe was written for #5076 (Hell Cab) and #4956 (MechWarrior 3),
whose small text lost thin slanted strokes on the built-in Windows. It
finds out what Windows 98's TrueType rasterizer does with a stroke that
passes between the centers of two pixels, what a font can ask for, and
how a font with a width of its own is hinted.

`scan.c` draws every character of a list of fonts and sizes with
`TextOutA` into a one-bit bitmap. Its log has a line for each font and
size: the metrics, how many pixels are lit and an FNV-1a hash of each
character's advance, place and pixels. Where the list has a `*`, a second
line has a 16-bit hash of the place and pixels of each character from "!"
to "~". The pixels themselves go to a file that isn't committed.

`fonts.py` makes the fonts and the list. The fonts are ours: 17 small
ones drawn for this probe, of thin lines, curves, tips and boxes at many
offsets, which differ in what their `prep` program asks of the scan
converter, and copies of the twelve Liberation fonts that rust-dos has.
The list also has Windows' own Arial, Times New Roman and Courier New,
for the log's hashes only.

## The run

```
python fonts.py REPOSITORY OUT
sh build.sh OUT/SCAN.EXE      # MinGW-w64, in OUT with scan.c
python tools/guest_probe.py --kind windows --image w98se.img \
    --put OUT/SCAN.EXE='C:\PRB\SCAN.EXE' --put OUT/LIST.TXT='C:\PRB\LIST.TXT' \
    --put OUT/T0.TTF='C:\PRB\T0.TTF' ... \
    --run 'C:\PRB\SCAN.EXE' --log 'C:\PRB\SCAN.TXT' --done done
```

- `results-win98se-86box.txt`: Windows 98 SE in 86Box 6.0, on the machine
  of `tools/guest_probe.py`.
- `results-rust-dos-main.txt` and `results-rust-dos-branch.txt`: rust-dos
  before and after the change, with `--windows` and the Liberation fonts.
  They leave out the lines of hashes for each character.

## What Windows 98 does

Filling:

- A pixel is lit if its center is inside the outline or on it, on every
  side of it.
- A curve is cut where it turns back in x or y, with the cut on a whole
  1/64 pixel. The points that a font leaves out between two control points
  are rounded up to one (skrifa rounds them towards 0). A point that the
  font has halfway between them stays where it is.

Dropout control, for a part of the outline between two centers of a row
or a column, where neither of the two pixels is lit yet:

- It is off unless the font's programs turn it on with `SCANCTRL`. A
  glyph's own program counts too, for that glyph.
- `SCANTYPE` 0, also what a font gets that doesn't use it, lights the left
  or lower pixel, 4 the one that the part's middle is in. 1 and 5 do the
  same but leave out stubs, the ends of a stroke that doesn't go on to the
  next row or column. 2, 3 and 6 light none.
- The rows are done first, then the columns.
- The pixel is always one of the glyph's bitmap, whose box counts the
  control points of curves. A glyph that passes no center one way has its
  stubs lit whatever the kind.
- `SCANCTRL`'s threshold is compared with the size upward. Its bit for
  stretched glyphs works. A condition that turns dropout control on wins
  over one that turns it off.

Hinting:

- A size for which the font's `gasp` table doesn't ask for grid fitting,
  such as up to 8 pixels for Liberation Sans and Arial, isn't hinted, by
  the size upward.
- A stretched font (`lfWidth`) is hinted at both sizes. The size across is
  the size upward times the asked width over the font's own average width,
  the factor a 16.16 fixed-point number: 6 / 5 of 10 pixels are 11. One
  that isn't hinted has its points scaled by both sizes, from font units.
- `GETINFO` gives version 35.

## What still differs

Of the 5640 characters with a hash, "!" to "~" in the twelve fonts at five
sizes, 5547 have Windows' pixels (`small_text_is_windows_98s` in
`src/win32/gdi32/ttf.rs`), and the other 93 differ by a few pixels. In most
of them dropout control of the smart kind lights the pixel next to Windows'.
Every advance is the same. Accented letters differ more: skrifa puts the
accent on whole rows but not on whole columns, so an accent can be a column
off. Windows' own fonts, which rust-dos doesn't have, can differ more when
they are stretched.

The lines of the probe's own fonts all differ, mostly for two reasons
outside the rasterizer:

- `TextOut` drops what a glyph has left of the pen or past its advance
  (#4576), which many of these shapes have. Italic letters lose the same.
- Windows draws nothing for the byte B7h, though these fonts have U+00B7.

Compared pixel by pixel with the probe's pixels (`SCAN.RAW`, not kept here),
without those two, few of their characters differ. Of 567 in each font, 2 do
without dropout control (`NONE`) and 4 in `T0` and `T1`, by one pixel nearly
always. With the smart kind, 7 do in `T4` and 9 in `T5`, by about two.
