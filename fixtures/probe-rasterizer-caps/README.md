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
  the half and the quarter of the em, whatever the font.
- `EnumFonts` and `EnumFontFamilies` give a TrueType font as type 4, 32
  pixels to the em. A face that is asked for by name comes in its regular,
  bold, bold italic and italic fonts, in this order. Its first character
  is 1Eh there and 1Fh in `GetTextMetrics`.

What rust-dos does differently:

- It has Arial, Times New Roman and Courier New of Windows' TrueType
  fonts, and none of the others.
- With the Liberation fonts, `GetFontData` gives the file that
  `C:\WINDOWS\FONTS` shows, whose tables and names are Liberation's.
- The last name of `GetOutlineTextMetrics` is the font's full name, where
  Windows gives the font file's unique one ("Monotype:Arial Regular:...").
