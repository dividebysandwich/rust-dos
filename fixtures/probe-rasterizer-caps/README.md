# GetRasterizerCaps, GetFontData, GetOutlineTextMetrics and font lists

The Tower 1.2J (1994), the Japanese SimTower, is a Windows 3.1 program
that calls `GetRasterizerCaps` as it starts and ends with a message if it
says that Windows has no TrueType. This probe shows what the function
answers on Windows 98 SE, and what a program gets that goes on to use
TrueType: the fonts' files, their outline metrics, and the lists of fonts.

`ras.c` builds as a Win32 program and as a Windows 3.x one. The first
writes `C:\PRB\RAS.TXT` and starts the second, which adds its half and
ends with `done`. Build them with MinGW-w64 and OpenWatcom:

```
i686-w64-mingw32-gcc -O1 -mwindows -o ras32.exe ras.c -lgdi32
wcl -zq -bt=windows -l=windows -ml -zu -fe=ras16.exe ras.c
```

Run `C:\PRB\RAS32.EXE` with `tools/guest_probe.py` (`docs/guest-probes.md`),
with both programs in `C:\PRB`.

`results-win98se-86box.txt` is the log of an English Windows 98 SE in
86Box 6.0, `results-win98se-jp-86box.txt` that of a Japanese one:

- `GetRasterizerCaps` gives size 6, `TT_AVAILABLE | TT_ENABLED` and the
  system's language, 0409h or 0411h. It writes at most the size asked for,
  and 0 gives FALSE. Asked for more than 6 bytes, it also copies what
  follows in memory, which rust-dos leaves out. A null pointer ended an
  earlier version of the program with Windows' "illegal operation" box.
- `GetFontData` gives the bytes of the font's file, or of a table, from an
  offset on, and with a null buffer how many there are. An offset at the
  end, a table that isn't there and a raster font give -1, and 87 as the
  last error in Win32. A size of 0 with a buffer gives the number of bytes
  in Win32 and 0 in 16-bit code.
- Of a font in a collection (MSGOTHIC.TTC), `GetFontData` with table 0
  starts at the font's table directory and counts the length of the whole
  file, so its last bytes lie past the file's end and read as 0. `ttcf`
  starts at the file's first byte.
- `GetOutlineTextMetrics` gives the size without a buffer and 1 with one,
  whatever its size. The 16-bit structure has 16-bit fields, packed, and
  the underscore's position before its size. The cap and x heights are
  the half and the quarter of the em, whatever the font. An italic angle
  of -16.33 degrees is -164 tenths.
- `GetGlyphOutline` gives the size of the bitmap, for a buffer that is too
  small as well, which it leaves alone; 0 for `GGO_METRICS` and for a
  space, whose black box is empty. `GetCharABCWidths` and
  `GetKerningPairs` give 16-bit programs what they give Win32 ones.
- `EnumFonts` and `EnumFontFamilies` give a TrueType font as type 4, 32
  pixels to the em. A face that is asked for by name comes in its regular,
  bold, bold italic and italic fonts, in this order. Its first character
  is 1Eh there and 1Fh in `GetTextMetrics`.
- The Japanese Windows gives Arial, Times New Roman and Courier New in
  `ANSI_CHARSET` first, and never in `SHIFTJIS_CHARSET`.

What rust-dos does differently:

- It has Arial, Times New Roman and Courier New of Windows' TrueType
  fonts, and none of the others.
- A Japanese system whose host has no Japanese TrueType font draws MS
  Gothic from a font of fixed sizes: `GetFontData` and
  `GetOutlineTextMetrics` fail for it, as for any raster font, while
  `GetRasterizerCaps` still says that TrueType is there, for Arial and the
  others.
- `GetGlyphOutline` gives bitmaps and metrics of the glyph upright and at
  its size, and fails for the outlines themselves (`GGO_NATIVE`) and for
  a matrix that turns or scales them.
- With the Liberation fonts, `GetFontData` gives the file that
  `C:\WINDOWS\FONTS` shows, whose tables and names are Liberation's.
- The last name of `GetOutlineTextMetrics` is the font's full name, where
  Windows gives the font file's unique one ("Monotype:Arial Regular:...").
- With them it also gives Liberation's own font box, smallest size to use
  (8 pixels to the em, Arial's 9), slope of the caret in the bold italic
  Arial and in Times New Roman Italic, strike-out position of Times New
  Roman (a pixel lower at 24), and licence bits and one PANOSE digit of
  Courier New.
- The three faces have no Hebrew and Arabic character sets (B1h and B2h
  in the lists).
- The English Windows' 32-bit lists give a tmMaxCharWidth 12 larger than
  its 16-bit ones and than the Japanese Windows' (98 and 86 for Arial).
  rust-dos gives the smaller one in all of them.
- The character sets of a font that a program adds come in another order.
  Windows lists Tahoma, which is installed there, with 00h, B1h, B2h,
  A1h, A2h, BAh, EEh, CCh and DEh.
- A symbol font that a program adds has 1Fh and 20h as its default and
  break characters in the lists. Windows' own TrueType Symbol has 20h and
  21h.
