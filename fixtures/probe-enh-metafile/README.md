# Enhanced metafiles on Windows 98 SE

This probe was for #4241. Skipper & Skito: 1,2,3 prints its worksheets
and its encyclopedia's pages by playing enhanced metafiles (EMF) on the
printer: `GetEnhMetaFileA` opens a page's file, `GetEnhMetaFileHeader`
gives its size, and `PlayEnhMetaFile` draws it. Its screensaver,
`MM123.SCR`, plays metafiles it has in its own data with
`SetEnhMetaFileBits`. The built-in Windows had none of these functions,
so both programs ended at the first call. The probe asks Windows what
the functions give and what a metafile draws.

`emfprb.c` makes its metafiles itself, record by record, with a frame
of 100 by 100 pixels of a 640 by 400 pixel, 320 by 200 mm reference
device. It plays each on a white 24-bit DIB section of 256 by 256
pixels and writes a line for it: what `PlayEnhMetaFile` returned, the
last error, the box of the pixels that aren't white (right and bottom
inside), their number, a hash of where they are, and the colours at
30,30 and in the middle of the box. Other lines give what the handle
functions returned. It tests:

1. `GetEnhMetaFileHeader`, `GetEnhMetaFileBits`, `GetObjectType`,
   `GetObject`, `DeleteObject`, `DeleteMetaFile` and
   `DeleteEnhMetaFile` on a metafile and on what isn't one;
2. `SetEnhMetaFileBits` with whole, short, long and damaged metafiles;
3. `GetEnhMetaFileA` with good, damaged and missing files, and what can
   be done to a file while a handle has it;
4. the frame and the target rectangle: scales, mirrors, empty ones,
   and the metafile's own mapping modes and world transforms;
5. what of the program's DC counts during playback and what comes back
   after it, clipping included;
6. paths, shapes, regions, bitmaps, brushes, text and fonts;
7. records that are odd, unknown or name objects that aren't there;
8. what Skipper & Skito's pages showed (below): `SetBkMode` with modes
   other than 1 and 2, `SETBKMODE 0` records, and the places of text
   with advances at scales that aren't whole; and, from the reviews,
   the program's path around playback, negative advances, the last
   error after a DIB on each kind of target, top-down and banded DIBs
   in records and through GDI's calls, and `IPicture::Render` of a
   metafile;
9. where `CreateEnhMetaFileA` is there, metafiles recorded by GDI
   itself, played back. rust-dos doesn't record metafiles yet (#4197),
   so it skips these.

`EMFPRB.EXE` was built with `build.sh` (MinGW-w64's i686 compiler,
10-win32 20220113, in WSL Ubuntu 22.04), without the C library. It
wrote `C:\EMFPRB\EMFPRB.TXT`.

`results-win98se-86box.txt` is what Windows 98 SE (GetVersion
C0000A04) wrote on the standard machine of
[guest-probes.md](../../docs/guest-probes.md) in 86Box 6.0, run with
`tools/guest_probe.py`. The probe writes CRLF line ends; the file is
committed with LF.

## Results

- **Handles:** `GetObjectType` gives 13 (`OBJ_ENHMETAFILE`).
  `GetObject` fails with error 87, and so does `DeleteMetaFile` of one.
  `DeleteObject` of one returns 0 without an error and leaves it.
  `DeleteEnhMetaFile` of 0, of a deleted one or of another object
  returns 0 without an error.
- **The header:** a buffer under 88 bytes gets nothing and 0; any
  larger one, from 88 bytes up, gets 88 bytes. Without a buffer the
  call gave 88 in four runs of twelve, this one among them, and 0 in
  the other eight, so a program can't count on either. The emulator gives
  88, as the SDK documents.
- **`SetEnhMetaFileBits`** takes a metafile with a wrong signature,
  type, version or record count and bytes past its end. It fails with
  error 87 for fewer bytes than `nBytes`, only the header or none.
  With 50 bytes, less than a header, it fails too, with error 87 in
  seven runs of twelve and none in the other five, this one among them;
  the emulator gives 87.
- **`GetEnhMetaFileA`** reads a whole file and keeps it open until
  `DeleteEnhMetaFile`: until then it can't be written (error 32) or
  deleted (error 5), but it can be read. A file that isn't a metafile
  or is cut inside its 88-byte header fails without an error ("cut in
  half", 84 bytes, and "cut in the header"); one cut after its header
  opens all the same, with the size its header gives ("file cut", 8
  bytes short).
- **Playback** maps the frame onto the target, right and bottom edges
  inside, and starts from the DC's default attributes. Shapes are
  scaled as their device rectangle, one pixel larger, and brought back
  to logical units, so halves round down when shrinking. The
  metafile's clipping stays inside the program's. The DC comes back as
  it was, its path too: one the metafile leaves open is gone, and the
  metafile's path records don't change one the program has open, while
  its shapes fail in it. Its `FILLPATH` and `STROKEPATH` records use a
  closed path of the program's, which is still there after them, and
  its lines don't go into an open one. `GetPath` without a closed path,
  open or not there, fails with error 87.
- **A record that fails** makes `PlayEnhMetaFile` return 0 with error
  87, and the records after it are still played. Records with 32-bit
  points fail, and so do turning and shearing world transforms and
  MM_HIMETRIC where the extents need more than 16 bits (a reference
  device over 327 mm wide).
- **A DIB in a record** is played, and the call returns 1. Error 87 is
  left after it on the screen and on a top-down DIB section, as this
  probe draws into: after any `BITBLT` or `STRETCHBLT` with a DIB, at
  its size too, and after a `STRETCHDIBITS` or `SETDIBITSTODEVICE`
  drawn at another size, at 1.04, 1.5, twice and half the size. On a
  bottom-up section or a bitmap of GDI's none is left, whatever the
  metafile's mapping or palette. Printers weren't probed.
- **A top-down DIB in a record:** `SETDIBITSTODEVICE` plays its rows as
  a bottom-up DIB's, its first row at the bottom, banded or not, where
  the call itself turns them over. `STRETCHDIBITS` turns them as the
  call does, and counts the source rectangle from the bottom;
  `STRETCHBLT` and `BITBLT` count it from the top.
- **`IPicture::Render`** of a metafile puts the source rectangle, in
  HIMETRIC units with y up, onto the destination and plays the whole
  picture as that places it, clipped to the destination: upside down
  for a source whose y runs down, larger for part of the picture,
  smaller for a source larger than it. It returns `S_OK`.
- **`SetBkMode`** takes any mode without an error: the low word 2 is
  `OPAQUE`, and anything else, 0 included, `TRANSPARENT`. So a
  `SETBKMODE 0` record doesn't fail.
- **Text with advances** places each character at its distance from
  the start, rounded: 20 letters 7 units apart end 5 pixels further
  right at 1.04 times than rounding each advance would give, and
  9 pixels further left at 1.5 times. A negative advance doesn't take
  the next character back: mapped 1 to 1 it isn't to the left of the
  first, and on any other mapping, 1.5 times, 1.5 times on y only or
  mirrored on x, it moves right by its size.

## Skipper & Skito's own pages

`EMFPLAY.EXE`, a small program of the same kind that isn't committed,
played each of the game's 70 metafiles (`PRINT\D\*.emf`) on a white
bottom-up DIB section at 100 dots per inch of its frame, on Windows 98
SE in 86Box and on the emulator, and played them again record by record
where `EnumEnhMetaFile` is there. On Windows 98 SE all 70 returned 1
with no error, the colour pictures stretched into the section among
them, and no record failed. Before the two fixes above, two worksheets
returned 0 on the emulator (their `SETBKMODE 0` records), and the lines
of text on the encyclopedia's pages ended 1 to 12 pixels further right
than on Windows.

## The emulator against Windows 98 SE

`tools/guest_probe.py --rust-dos` runs the same probe on the built-in
Windows 98 SE. Its log matches this one except where the emulator's GDI
already drew differently before #4241:

- a pixel more or less at the edges of a star, ellipse, rounded
  rectangle, arc, pie, chord, Bézier curve and wide-pen line;
- turned text (escapement), which the emulator draws level, and text
  stretched unevenly, about a pixel off;
- the colours of `SetDIBitsToDevice` in `BLACKONWHITE` stretching;
- which source pixel a DIB stretched by 1.5, 5/4 or a half shows in
  some places, where `StretchDIBits` picks the neighbouring one;
- `SetDIBitsToDevice` and `StretchDIBits` of a top-down DIB with a
  source rectangle shorter than it: Windows 98 SE counts the rectangle
  from the DIB's bottom and returns the rows drawn, the emulator's
  `SetDIBitsToDevice` counts it from the top, and both return all of
  the DIB's rows;
- `GetObjectType` of an `ExtCreatePen` pen (1 on Windows, 11 here).

None of the game's metafiles has turned text.
