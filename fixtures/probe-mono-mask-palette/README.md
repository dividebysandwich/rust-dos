# Mask blits on a desktop of 256 colors

`monobk.c` is a Win16 program that shows which pixels of an 8-bit bitmap
become 1 in a BitBlt to a monochrome one, by the source DC's background
color and palette. Games make the masks of their transparent pictures
this way: Hell Cab sets the background to PALETTEINDEX(255), a white its
palette has at two entries.

The source bitmap has the values 0 to 255 in one row. For each background
color the program writes the values that SRCCOPY makes 1 and NOTSRCCOPY
makes 0, and the value SetPixel stores for the same color in a bitmap of
the same DC. It runs with the default palette, then with palettes of 256
entries that have the static colors at the ends and, between them, white
(20), black (30) and RGB(10, 200, 77) (40 and 41) a second time. The
entries 10 to 245 have PC_NOCOLLAPSE, no flags or PC_RESERVED. Each
palette is realized in the program's window and then selected in the
source DC, in neither DC or in the target DC only.

After "== more" the program draws with the PC_NOCOLLAPSE palette again: it
writes what WHITENESS, BLACKNESS, R2_WHITE and R2_BLACK store, takes a
window as the source (with pixels from SetPixel, a brush of the same color
and a gray one), puts another palette in front, and sets SYSPAL_NOSTATIC
with a palette that has colors of its own at the ends and magenta at 60.
Last it takes a palette of 16 entries, none of them a static color.

`build.sh` builds both programs with OpenWatcom. `monobk.exe` writes
`C:\MONOBK.TXT`, which ends with `done`:

- `results-win98se.txt`: Windows 98 SE in 86Box, the standard machine of
  `tools/guest_probe.py` at 256 colors (`docs/guest-probes.md`), run
  2026-12-23.
- `results-wfw311.txt`: Windows for Workgroups 3.11 in 86Box, on a
  486DX2-66 with an S3 Trio64 at 256 colors, run the same day.

What they show, the same on both:

- For every bitmap as the source the pixels that match have one value, the
  one SetPixel stores for the background color. Another entry of the same
  color doesn't match ("index 41": 41, "rgb white": 255 while 20 is white
  too), nor does a plain RGB match the palette's own entry of that color
  ("rgb own": 6, the nearest static color).
- The color goes through the palette of the source DC. The target DC's
  doesn't matter.
- PALETTEINDEX(n) is the system palette's entry that RealizePalette gave
  the palette's entry n, which can be another one than n (below).
- PALETTEINDEX past the palette's end is its first entry: 16, 19 and 200
  store 10 with the palette of 16 entries, as 0 does. This probe measured
  8-bit bitmaps of GDI's and a window, and probe-dib-explicit-palette DIB
  sections. The built-in Windows does the same for monochrome bitmaps and
  on deeper desktops. In DIB_PAL_COLORS tables it wraps the index around
  the palette's end.
- In a window, pens and the text color of a blit from a monochrome bitmap
  draw with the same entries, and WHITENESS and BLACKNESS store 255 and 0.
  (BLACKNESS reads 30 with the palette in the background on Windows for
  Workgroups, perhaps from the copy that reads it.)
  Only the pen of RGB(10, 200, 77) with SYSPAL_NOSTATIC draws 7 on Windows
  98 SE, where the text color, SetPixel and the built-in Windows give 6.
- GetNearestColor of a plain RGB with SYSPAL_NOSTATIC is its nearest static
  color on Windows 98 SE, though the entry it draws with has another color.
  On Windows for Workgroups it is the color of that entry. The built-in
  Windows does what Windows 98 SE does. The default palette with
  SYSPAL_NOSTATIC, and a palette in the background on Windows 98 SE, are not
  measured for GetNearestColor (#5114).
- WHITENESS and R2_WHITE store 255, BLACKNESS and R2_BLACK 0, though the
  palette has a white at 20 and a black at 30. So the mask of a picture
  cleared with WHITENESS has its background.
- With SYSPAL_NOSTATIC a plain RGB still takes the entry its nearest static
  color has with SYSPAL_STATIC, whatever color is there: magenta matches
  253, and PALETTERGB(255, 0, 255) the palette's own 60.
- From a window too, SetPixel stores the entry that the background color
  matches, with the palette in front and after another one was realized.
  Whether this holds for a palette in the background that lacks entries is
  open: on Windows 98 SE the second realization gave it all 256 again, and
  on Windows for Workgroups, where it gave 237, most pixels read 0.
- A DIBINDEX background (10FFxxxxh) is taken for an RGB, 252 on Windows 98
  SE and 0 on Windows for Workgroups, and SetPixel stores the same. The
  built-in Windows takes the background for one too, but its SetPixel
  stores the index (#5057).

`ilmask.c`, a Win32 program, adds a bitmap to an image list with
ImageList_AddMasked and the same palette, and writes what is left of the
bitmap's background (`ilmask-win98se.txt`, Windows 98 SE in 86Box; it
writes `C:\ILMASK.TXT`). Only a key whose static entry the pixels have
takes the background away. With CLR_DEFAULT, whose key is the color of the
first pixel, pixels of 40, 41, 100 and 20 stay, and 249, the static red,
goes. The built-in Windows writes the same lines. The lines' "the mask"
is 00 00 in every case, also where the background went, so it says nothing
about the mask itself.

The unit test `a_mask_blit_matches_the_entry_the_background_color_draws_with`
in `src/win32/gdi32/palette.rs` checks these values where RealizePalette
gives both the same entries. With colors that a palette has twice it
doesn't: Windows maps "index 255" of the PC_NOCOLLAPSE palette, the second
white, to 20, and the built-in Windows to 255. Without flags Windows maps
20, 40, 41 and 255 to 20, 40, 40 and 20, and the built-in Windows to 255,
38, 39 and 255 (#5057). SetPixel and the mask still agree in each.
