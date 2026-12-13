# GetKerningPairsA on Windows 98 SE

`kern.c` is a Win32 program that calls GDI32's GetKerningPairsA and
GetFontLanguageInfo on a memory DC. Chemicus's text Xtra, the Director
Xtra that lays out its titles, asks for the pairs of Arial at 256
pixels and kerns its text with them (#4174). The program runs one of
three sets of calls, picked by a file next to it:

- With no file, for Arial at 16, 128 and 256 pixels, Arial Bold, Arial
  made narrower or wider than its own width, Times New Roman, Courier
  New and the raster font MS Sans Serif, it logs the count the call
  gives without a buffer, what a buffer of that many pairs gets,
  whether the pairs come sorted, the sum of their amounts, the first,
  second and last pair, twelve pairs by their characters, what a buffer
  of three pairs gets and what a count of 5 without a buffer gives. It
  then logs the count and "AV" for Arial at sizes from 8 to 127 pixels.
  `results-win98se-86box.txt`.
- With `C:\KERN\ORDER2`, the count, GetFontLanguageInfo and "AV" for
  Arial at 256, 20 and 16 pixels, and Times New Roman at 256, 40 and 20.
  `results-order2-win98se-86box.txt`.
- With `C:\KERN\WIDTHS`, the width GetTextExtentPoint32A gives each
  byte from 20h to FFh in Arial at 256 and at 16 pixels.
  `results-widths-win98se-86box.txt`, and rust-dos's
  `results-widths-rust-dos.txt`.

Each set ends with Arial at 64 logical units on a DC whose units are
two pixels, and whether GDI32 exports GetKerningPairsW.

`build.cmd` builds `kern.exe` with Visual Studio 2019's x86 tools.
`tools/guest_probe.py` ran it on Windows 98 SE in 86Box, with
`C:\KERN\KERN.EXE` and its log `C:\KERN\KERN.TXT` (and, for a set,
`--put` of a file `ORDER2` or `WIDTHS`). The program appends each line
and closes the log, so a call that ends it leaves the lines before it.

What Windows 98 SE does:

- Arial has 105 pairs in code page 1252 and Times New Roman 113, at
  every size (`results-order2`). The amounts are the font's, scaled to
  the size and rounded to the nearest: "AV" is -1 at 16 pixels and -19
  at 256. On a DC with units of two pixels they are in logical units.
  They come sorted by the first character, then the second.
- A buffer smaller than the pairs gets as many as it holds, and the
  call gives that number.
- Courier New and MS Sans Serif have none: the call gives 0 with
  ERROR_INVALID_PARAMETER (87). So does a count other than 0 with no
  buffer.
- GetFontLanguageInfo gives 40008h (FLI_GLYPHS and GCP_USEKERNING) for
  a TrueType font with pairs, 40000h for Courier New and 0 for the
  raster font.
- In the first set, once a face had been asked for a count with no
  buffer, or given a buffer of three, every later call for that face,
  at any size or width, gave 0 with ERROR_INVALID_PARAMETER, and
  GetFontLanguageInfo gave 0 for it (Arial after its first font, Arial
  Bold and Times New Roman were each asked once). The second set, which
  makes neither call, shows the pairs at every size. rust-dos doesn't
  copy that state.
- The widths of the third set are those rust-dos gives, byte for byte.

rust-dos takes the pairs from the `kern` table of the file it draws the
font from: Liberation Sans and Serif where the machine has no Arial or
Times New Roman of its own. Liberation Sans has 118 pairs in code page
1252 against Arial's 105. Their amounts are close but not all the same
(at 64 units, "P." is -8 against Arial's -9), and Liberation has pairs
of the space where Arial has them of the no-break space alone.
