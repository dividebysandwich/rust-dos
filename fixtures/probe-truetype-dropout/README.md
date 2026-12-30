# Which pixels Windows 98 SE lights for small TrueType text

This probe was written for #5076 (Hell Cab) and #4956 (MechWarrior 3),
whose small text lost thin slanted strokes on the built-in Windows. It
finds out what Windows 98's TrueType rasterizer does with a stroke that
passes between the centers of two pixels, what a font can ask for, and
how a font with a width of its own is hinted.

`scan.c` draws every character of a list of fonts and sizes with
`TextOutA` into a one-bit bitmap. Its log has a line for each font and
size: the metrics, how many pixels are lit, an FNV-1a hash of each
character's advance, place and pixels, and one of the advances alone.
Where the list has a `*`, a second line has a 16-bit hash of the place and
pixels of each character from "!" to "~". The pixels themselves go to a file
that isn't committed.

`fonts.py` makes the fonts and the list. The fonts are ours: 24 small
ones drawn for this probe, of thin lines, curves, tips and boxes at many
offsets, which differ in what their programs ask of the scan converter, in
their `gasp` table and in whether glyphs have parts, and copies of the
twelve Liberation fonts that rust-dos has. The upright Liberation files are
listed once more as bold and as italic, which GDI then makes itself. The
list also has Windows' own Arial, Times New Roman and Courier New, for the
log's hashes only.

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
  before and after the change, with `--windows` and
  `windows_fonts=liberation`, so Arial and the like are the Liberation
  fonts there. They leave out the lines of hashes for each character.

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

- It is off unless the font's programs turn it on with `SCANCTRL`. The
  last `SCANCTRL` decides alone. A glyph's own program counts too, for that
  glyph, and so do those of a composite glyph's parts, which run before its
  own. At a size that isn't hinted no glyph's program runs.
- `SCANTYPE` 0, also what a font gets that doesn't use it, lights the left
  or lower pixel, 4 the one that the part's middle is in. 1 and 5 do the
  same but leave out stubs, the ends of a stroke that doesn't go on to the
  next row or column. 2, 3 and 6 light none.
- The rows are done first, then the columns.
- The pixel is always one of the glyph's bitmap, whose box counts the
  control points of curves. A glyph that passes no center one way has its
  stubs lit whatever the kind.
- `SCANCTRL`'s threshold is compared with the size upward. Its bit for
  stretched glyphs works. The bits that should turn dropout control off, by
  the size (0800h) and unless rotated or stretched (1000h, 2000h), do
  nothing.

Hinting:

- A size for which the font's `gasp` table doesn't ask for grid fitting,
  such as up to 8 pixels for Liberation Sans and Arial, isn't hinted, by
  the size upward. A font without the table isn't hinted up to 8 pixels.
- A stretched font (`lfWidth`) is hinted at both sizes. The size across is
  the size upward times the asked width over the font's own average width,
  the factor a 16.16 fixed-point number: 6 / 5 of 10 pixels are 11. One
  that isn't hinted has its points scaled by both sizes, from font units.
- `GETINFO` gives version 35.

## What still differs

The log has hashes of 9024 characters of the twelve Liberation fonts, "!" to
"~" at 8, 11, 13 and 16 pixels and at four stretched sizes. Drawn from the
same files outside `TextOut`, 8900 have Windows' pixels and place
(`small_text_is_windows_98s` in `src/win32/gdi32/ttf.rs`), and the other 124
differ by a few pixels. In most of them dropout control of the smart kind
lights the pixel next to Windows'. Drawn with `TextOut` in rust-dos, 8303
are Windows', and 2076 were before the change. The rest:

- Accented letters differ more: skrifa puts the accent on whole rows but
  not on whole columns, so an accent can be a column off. Composite glyphs
  with parts at offsets that aren't whole pixels do too, 205 of 756 in
  `PARTS` (#5718).
- Windows' own fonts, which rust-dos doesn't have, differ more when they
  are stretched: Arial in 6886 of 50397 pixels (#5718).
- Windows draws nothing for the byte B7h, though these fonts have U+00B7
  (#5719). No other advance differs in the Liberation fonts.
- Italic letters that GDI slants itself have other slants than rust-dos's
  (#5720). The bold ones it makes itself are like Windows'.
- `TextOut` drops what a glyph has left of the pen or past its advance
  (#4576), which many of the probe's own shapes have, so whole lines of
  those fonts differ. Italic letters lose the same.

Compared pixel by pixel with the probe's pixels (`SCAN.RAW`, not kept here),
without `TextOut`, few characters of the probe's own fonts differ. Of 567 at
the sizes that aren't stretched, 2 do without dropout control (`NONE`) and
4 in `T0` and `T1`, by one pixel nearly always. With the smart kind, 7 do in
`T4` and 9 in `T5`, by about two.
