# What a color draws in a DIB section, by its table and the palette

Brandish 4 draws each character of its text with `TextOutA` in a DIB
section of 1 bit a pixel and copies the bits from there. It makes the
section with `DIB_PAL_COLORS` and a table whose two words are 0, then
selects a palette of two `PC_EXPLICIT` entries, 0 and 1, and draws with
the text color `PALETTEINDEX(1)`. Both colors of the section are black.

`dibpal.c` makes such a section, and others of 1, 4 and 8 bits, with a
table of palette indices or of colors, and with palettes selected before
or after. For each of 11 colors it writes the value that `SetPixel`,
`TextOutA` and `FillRect` store over zeros and over ones (`EE` where no
pixel changed), what `GetPixel` reads and `GetNearestColor`. It does all of
it at the display's own depth, then at 16 and at 8 bits.

`results-win98se-86box.txt` is its output on Windows 98 SE in 86Box 6.0
(line ends changed to LF), at the display's own 8 bits. The passes at 16
and at 8 bits after it wrote the same 804 lines and are left out. It was
built with MinGW-w64:

```sh
i686-w64-mingw32-gcc-win32 -O1 -mwindows -Wall -o dibpal.exe dibpal.c
```

and run with `tools/guest_probe.py --kind windows`, with
`--put 'dibpal.exe=C:\PRB\DIBPAL.EXE'`, `--run 'C:\PRB\DIBPAL.EXE'` and
`--log 'C:\PRB\DIBPAL.TXT'`.

## Results

- `PALETTEINDEX(n)` of a `PC_EXPLICIT` entry stores the number the entry
  names, at 1, 4 and 8 bits, whatever the section's table has: with the
  entries 1 and 0, index 0 stores 1 and index 1 stores 0.
- That of an entry without flags stores the nearest color's place in the
  table, as an RGB color does.
- An index past the palette's end is the palette's first entry: 2, 3 and
  255 store what 0 does with every palette of two entries.
- `GetNearestColor` gives the nearest color of the section's table.
- The section's table gets its colors as it is made. A palette selected
  later doesn't change them. A `PC_EXPLICIT` entry in it is the system
  palette's color (`identity ... explicit 1,0 before: table 2 800000
  000000`, as RGBQUADs).

`dibblt.c`, built the same way, is about the rest that such an entry
reaches (`results-blits-win98se-86box.txt`, at 8 and at 16 bits):

- On a section of 16, 24 or 32 bits at either depth, and in a window at
  16 bits, `PALETTEINDEX` of an explicit entry that names n is the VGA
  color n mod 16. In a window at 8 bits it is the system palette's entry.
- In a section's table made at 16 bits, too, an explicit entry is that VGA
  color, and the system palette's at 8 bits. An index past the palette's
  end is black (`blit, colors table`, from 100 on).
- `StretchDIBits`, `SetDIBitsToDevice` and `SetDIBits` with
  `DIB_PAL_COLORS` take the first entry for such an index, at both depths.
  An explicit entry is the system palette's entry at 8 bits, and at 16 its
  VGA color without the blue: 40, gray in a section, gives 3DE0. Other
  entries keep their blue (`colors 50 with blue`).
- In a blit to a monochrome bitmap the background color matches the value
  that drawing it stores, `DIBINDEX` included, from sections of 4 to 32
  bits (`to mono`).
- A section's colors go to an 8-bit screen by the colors of the window's
  palette, where an explicit entry that names n counts as RGB(n, 0, 0)
  (`blit, explicit table, explicit window`: 3FFF5F becomes 3F).

## What rust-dos does differently

`results-rust-dos.txt` differs in two things.

- `GetNearestColor` of an explicit entry's `PALETTEINDEX` gives the
  table's color nearest to the entry's VGA color, and that of a `DIBINDEX`
  the one nearest to the index's bytes as a color. Windows 98 SE gives
  `694D`, which is in neither the palette nor the table.
- A solid brush of a dark color (`PALETTEINDEX(1)`, `(2)` and `(3)` of the
  default palette) stores 1 at the pixel read in the 1-bit section of black
  and white, where the pixel and the text of that color are 0. That fits a
  dithered brush. rust-dos stores 0.

`results-blits-rust-dos.txt` differs in these:

- The screen holds 5:6:5 pixels, and 86Box's card 5:5:5. The entries 10 to
  245 of rust-dos's system palette are black before a program sets them,
  and 86Box's have the colors of the desktop.
- The second palette of new colors (`colors 50 with blue`) gets the entries
  after those of the one before on Windows 98 SE, and the same ones as that
  on rust-dos.
- A blit from a 1-bit section to a monochrome bitmap: Windows 98 SE doesn't
  look at the background color and gives 0 for both of the section's two
  dark colors. rust-dos compares with the background there too.
- A `DIBINDEX` as the background of a section of 16 bits or more matches
  the pixels drawn with it on Windows 98 SE, and none on rust-dos.
- With a palette selected in an 8-bit window, Windows 98 SE looks for a
  section's color only among that palette's colors. rust-dos also takes
  the 20 static colors, but not for a palette in the background.
- A color on a monochrome bitmap: Windows 98 SE makes green white at 16
  bits, and dithers some colors at 8 bits. rust-dos goes by the sum of the
  three channels. At 8 bits an explicit entry there is the system
  palette's color (9 is white), and rust-dos takes the VGA color.
  `GetNearestColor` there gives the palette's own color, and rust-dos
  black or white.
