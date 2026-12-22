# The pixels of filled polygons, regions and lines

`polyfill.c` (`POLYFILL.EXE`) draws 82 polygons of 2 to 6 points, 60 of
them at random places, and 6 PolyPolygons of two triangles, into a 32x32
monochrome bitmap: filled with NULL_PEN in both fill modes, as a region
of CreatePolygonRgn, as the outline alone, as LineTo's and LineDDA's lines
of the same edges, and with both pen and brush. It logs the bitmap's rows.

    WATCOM=/path/to/openwatcom sh build.sh

    python tools/guest_probe.py --kind windows --image w98se.img \
        --put fixtures/probe-polygon-fill/polyfill.exe='C:\POLYFILL.EXE' \
        --run 'C:\POLYFILL.EXE' --log 'C:\POLYFILL.LOG' --done done \
        --timeout 240 --out results-win98se.txt

`results-win98se.txt` is from Windows 98 SE (English) on 86Box 6.0. The
unit test `lines_and_polygons_take_windows_98s_pixels` in
`src/win32/gdi32/draw.rs` replays all of it.

## What it found

A pixel is at its whole coordinates, for fills as for lines.

- A fill has the rows from the polygon's top to the one before its bottom,
  and on each row the pixels from one edge to the one before the next.
- An edge is at its upper end on its first row. Below that, one that goes
  down at least as much as across is at the nearest pixel, and at the right
  one of two as near. A flatter one is at the last of the pixels that a
  line drawn down it has on the row.
- A region of CreatePolygonRgn has the fill's pixels.
- A line has one pixel for each step along its longer way, at the nearest
  place across, without its last point. Of two places as near, it has the
  one that a line drawn from the top down reaches first, so it covers the
  same pixels drawn either way.
- With a pen and a brush, a polygon has the fill's and the outline's pixels.
