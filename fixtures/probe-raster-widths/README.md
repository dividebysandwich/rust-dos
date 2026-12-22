# The sizes and widths of Windows' raster fonts

`rwidths.c` (`RWIDTHS.EXE`) asks for MS Serif, Small Fonts, Courier and
Fixedsys at each height from -50 to 50, regular and bold, in each character
set that the face has (#1336). Where the metrics or a width differ from
those of the height before, it logs the TEXTMETRIC and the widths of all
256 characters. A height without a line has the same font as the one before.

    WATCOM=/path/to/openwatcom sh build.sh

    python tools/guest_probe.py --kind windows --image w98se.img \
        --put fixtures/probe-raster-widths/rwidths.exe='C:\RWIDTHS.EXE' \
        --run 'C:\RWIDTHS.EXE' --log 'C:\RWIDTHS.LOG' --done done \
        --timeout 300 --out results-win98se.txt

`results-win98se.txt` is from Windows 98 SE (English) on 86Box 6.0 at 96
dots an inch, without the lines for bold. Bold adds 1 to each width and to
the average and the largest one.

## What it found

- MS Serif has sizes 10, 11, 13, 16, 19, 21, 27 and 35 pixels high, and
  Small Fonts 3, 5, 6, 8, 10 and 11. Both have the Western character set
  alone on an English Windows.
- Other heights are one of these drawn 2 to 5 times as high and as wide.
  Windows takes what misses the height asked for by least, and rather a
  size as it is than an enlarged one. `nearest_size` in
  `src/win32/gdi32/font.rs` has the rule fitted to the log.
- Courier has 13, 16 and 20 pixels, and Fixedsys 15. The built-in Windows
  doesn't follow these two yet.

`ms_serif_and_small_fonts_have_windows_98s_sizes` replays the log.
