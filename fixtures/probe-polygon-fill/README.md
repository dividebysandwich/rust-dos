# The pixels of filled polygons, regions and lines

`polyfill.c` (`POLYFILL.EXE`) draws 82 polygons of 2 to 6 points, 60 of
them at random places, and 6 PolyPolygons of two triangles, into a 32x32
monochrome bitmap: filled with NULL_PEN in both fill modes, as a region
of CreatePolygonRgn, as the outline alone, as LineTo's and LineDDA's lines
of the same edges, and with both pen and brush. It logs the bitmap's rows.

`curves.c` (`CURVES.EXE`) does so for 180 ellipses up to 30x30, 40 rounded
rectangles, and 24 each of Pie, Chord and Arc, with the regions of
CreateEllipticRgn and CreateRoundRectRgn.

`slices.c` (`SLICES.EXE`) draws 129 thin and nearly whole pies, chords and
arcs on ellipses up to 198 pixels wide, some with an end at the center or
both at one point, and rounded rectangles with corners of 0 and sides of
1. It logs each one's number of pixels, and up to 60 of them or of those
missing from the whole shape. Then it draws 12 arcs clockwise, and
compares `Polyline`'s pixels with `LineTo`'s.

    WATCOM=/path/to/openwatcom sh build.sh

    python tools/guest_probe.py --kind windows --image w98se.img \
        --put fixtures/probe-polygon-fill/polyfill.exe='C:\POLYFILL.EXE' \
        --run 'C:\POLYFILL.EXE' --log 'C:\POLYFILL.LOG' --done done \
        --timeout 240 --out results-win98se.txt

CURVES.EXE and SLICES.EXE run in the same way, with the logs
`C:\CURVES.LOG` and `C:\SLICES.LOG`.

`results-win98se.txt`, `results-curves-win98se.txt` and
`results-slices-win98se.txt` are from Windows 98 SE (English) on 86Box
6.0. The unit tests `lines_and_polygons_take_windows_98s_pixels`,
`curves_take_windows_98s_pixels` and
`slices_and_corners_take_windows_98s_pixels` in `src/win32/gdi32/draw.rs`
replay them.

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

Curves are such chains of pixels, filled and drawn by the same rules:

- An ellipse `w` by `h` has the radii `(w - 1) / 2` and `(h - 1) / 2`,
  rounded down, and the middle column or row twice where `w` or `h` is
  even. From its top it has the nearest pixel in each column while the curve
  is flatter than a diagonal, from its side the nearest in each row, and a
  line between the two. This gives 178 of the 180. The other two, 11x16 and
  16x11, differ by one pixel a quarter.
- One a pixel wide or high draws nothing, and its region can't be made.
- A rounded rectangle's corners are those of an ellipse one wider and one
  higher than asked for, up to the rectangle's size. With a corner size of
  0 it is a rectangle, and its region has all of the rectangle's pixels.
  With any other, one a pixel wide or high draws nothing, and its region
  can't be made. The region of a negative size is a shape of its own that
  goes past the rectangle, and isn't copied.
- The region has the pixels that the shape fills without a pen, so not its
  last row, nor the last pixel of each row.
- Pies, chords and arcs have an unbroken piece of the same ellipse, seen
  from the center rounded down. Two ends in exactly the same direction give
  the whole ellipse, also at two points (`pie 26 10 8 20 6 26`), and one at
  the center draws nothing. Any thinner slice has a few pixels of the
  ellipse or none, never all of it.
- `SetArcDirection(AD_CLOCKWISE)` gives the direction before, and the arcs
  after it are the same as before it: Windows 98 SE draws them
  counterclockwise.
- `Polyline` has the pixels of `LineTo` along the same points.
- How Windows picks the pixel at an end isn't worked out: it is within two
  of the one nearest to the end's direction, before it or after it. A pie's
  straight side moves with its end, so up to 60 of its pixels can differ on
  the largest here. An ellipse 2 pixels wide or high has all its pixels in
  line with the center, and its one slice here drew nothing.
