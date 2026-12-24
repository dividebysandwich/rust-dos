# The sizes and widths of Windows' raster fonts

`rwidths.c` (`RWIDTHS.EXE`) asks for MS Serif, Small Fonts, Courier and
Fixedsys at each height from -50 to 50 (#1336). Where the metrics or a
width differ from those of the height before, it logs the TEXTMETRIC and
the widths of all 256 characters. A height without a line has the same font
as the one before. It then logs what differs with bold, the metrics alone
for heights up to 200, and those for widths from 1 to 60 at four heights.

    WATCOM=/path/to/openwatcom sh build.sh

    python tools/guest_probe.py --kind windows --image w98se.img \
        --put fixtures/probe-raster-widths/rwidths.exe='C:\RWIDTHS.EXE' \
        --run 'C:\RWIDTHS.EXE' --log 'C:\RWIDTHS.LOG' --done done \
        --timeout 300 --out results-win98se.txt

`results-win98se.txt` is from Windows 98 SE (English) on 86Box 6.0 at 96
dots an inch, without the lines of Small Fonts at heights that give Tahoma, but
for the two next to Small Fonts.

## What it found

- MS Serif has sizes 10, 11, 13, 16, 19, 21, 27 and 35 pixels high, and
  Small Fonts 3, 5, 6, 8, 10 and 11. Both have the Western character set
  alone on an English Windows.
- Other heights are one of these drawn 2 to 8 times as high, and as many
  times as wide up to 5. Windows takes what misses the height asked for by
  least, and rather a size as it is than an enlarged one. `nearest_size` in
  `src/win32/gdi32/font.rs` has a rule fitted to the log. Up to 50 pixels
  it gives another size for 9 of the 200 heights, all of them between 14
  and 44 pixels but height 4 of Small Fonts. Beyond that it does so for a
  quarter of the heights. Small Fonts stays 55 pixels high there for
  letters of 61 to 110 pixels, where the rule goes on to 88.
- A width asked for doubles the width of a size that isn't enlarged, once
  it is near twice its average. At some widths Windows takes another size,
  which the built-in Windows doesn't: Small Fonts 10 pixels high with a
  width from 7 is the size of 5 pixels, twice as high and wide.
- Small Fonts higher than 140 pixels, or 110 in its letters, is Tahoma.
  The built-in Windows stays with Small Fonts.
- Bold is overhang 1: the average and the largest width are 1 more, a text
  is 1 longer for each letter and 1 more at its end, and `GetCharWidth`
  counts both for each character. The built-in Windows has no overhang in
  any raster font, so there a text and each `GetCharWidth` are 1 less.
- In Small Fonts 3 pixels high, `GetCharWidth` gives 1306 for the control
  characters. The built-in Windows gives 0.
- Courier has 13, 16 and 20 pixels, and Fixedsys 15. `nearest_size` gives
  them another size at 1 of the 200 heights up to 50 pixels, Courier at 31,
  and at 30 of the 548 above that are in the log. A width doubles them from one and a half times
  their average, and Courier 20 pixels high goes on to 5 times. A width of
  13 gives Courier's 16 pixels at some heights, which the built-in Windows
  doesn't.

- Of Courier's sizes, 13 goes to twice its width, and 16 and 20 to 5
  times. An enlarged one, and an enlarged Fixedsys, is once, twice or 5
  times as wide with a width asked for
  (`fixtures/probe-japanese-faces/unknown.c`).

Two tests replay the log: `raster_fonts_have_windows_98s_sizes` and, for
some of the large heights and the widths,
`raster_fonts_are_stretched_as_windows_98_does`.
