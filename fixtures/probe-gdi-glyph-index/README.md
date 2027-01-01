# Glyph indices in GDI32

GetCharacterPlacementA gives the glyph index of each character of a
text. GetGlyphOutlineA takes such an index with GGO_GLYPH_INDEX, and
ExtTextOut a text of them with ETO_GLYPH_INDEX. Soldiers of Anarchy
builds the letters of its own fonts this way. `glyphs.c` makes these
calls for TrueType and raster fonts, and hashes the pixels they give.

| File | System |
|---|---|
| `results-win98se-86box.txt` | Windows 98 SE (4.10.2222A, US) in 86Box 6.0, 2027-01-01 |

## Running it

    i686-w64-mingw32-gcc -O1 -mwindows -march=i486 -o glyphs.exe glyphs.c

`guest_probe.py` runs it with `--kind windows`. Its log is
`C:\PRB\GLYPHS.TXT`.

## What Windows 98 SE does

- A TrueType font's glyph indices are the glyph numbers of its file: in
  Arial, Times New Roman and Courier New the space is 3, `A` 24h and e
  with acute 70h, and a byte that the code page doesn't have is 0. A
  raster font's are the characters themselves.
- GetCharacterPlacementA puts every character into class 1
  (GCPCLASS_LATIN), for raster fonts too. With GCP_USEKERNING the widths
  have the font's kerning pairs, each in its left character's. The pairs
  go by character: Arial's space is not kerned, since GetKerningPairsA
  has no pairs for it.
- The results get no more characters than `nGlyphs` says, and with
  GCP_MAXEXTENT no more than fit into the extent, one that fits exactly
  included. The call returns the extent of those. With `nGlyphs` 0 it
  returns 0 and sets both counts to the whole text, and without
  characters it returns 0.
- A call without results returns 0. A second one in the same program
  ended in Windows' error message. Calls that leave out some of the
  results' arrays can end there too, so the log has them for one font
  only.
- When no character fits into the extent, the call returns 0 and 0 that
  fit, but the number of glyphs stays. Arrays are written only for the
  characters placed, the classes also with GCP_CLASSIN.
- GetGlyphOutlineA gives the same metrics and bits for a character and
  for its index, in every format. It takes the index from the low word,
  and fails with error 87 past the font's last glyph and for a raster
  font.
- ExtTextOutA and ExtTextOutW draw the indices as the text they came
  from. With an index past the last glyph either returns FALSE and
  draws nothing, an opaque rectangle included, even if the others are
  good.
- GetGlyphOutlineA refuses a matrix in read-only memory (error 87).

## What rust-dos does differently

- A font of a double-byte code page has the bytes as its indices, as a
  raster font has.
- Kerned widths can differ by a pixel: the third character of `AVAVAVAV`
  is 9 wide on Windows, and 8 here as the others.
- The grey outlines have other shades in some pixels, and a few glyphs
  other pixels. Without a Symbol font, text in it is drawn in another.
- Win16's GetGlyphOutline takes GGO_GLYPH_INDEX as GDI32's does. No probe
  has run that.
- GetGlyphOutlineA gives no outlines (GGO_NATIVE), and takes a matrix in
  read-only memory.
- Entries of the order and caret arrays past the characters that fit stay
  as they were. Windows clears their high words.
- Arial, Times New Roman and Courier New are drawn from the Liberation
  fonts where the machine has none of its own, whose glyphs past the code
  pages' characters have numbers of their own.
