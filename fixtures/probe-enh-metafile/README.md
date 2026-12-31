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
   in records and through GDI's calls, `IPicture::Render` of a
   metafile, which pixels a stretch shows, and records and calls the
   review's evidence pass asked about;
9. with `/recorded` on its command line, metafiles recorded by GDI
   itself, played back. rust-dos doesn't record metafiles yet (#4197),
   and run after the other cases Windows 98 SE's guest hung in them,
   after "recorded geometric pen" whatever case came next, so the run
   in the results file leaves them out.

`EMFPRB.EXE` was built with `build.sh` (MinGW-w64's i686 compiler,
10-win32 20220113, in WSL Ubuntu 22.04), without the C library. It
wrote `C:\EMFPRB\EMFPRB.TXT`.

`results-win98se-86box.txt` is what Windows 98 SE (GetVersion
C0000A04) wrote on the standard machine of
[guest-probes.md](../../docs/guest-probes.md) in 86Box 6.0, run with
`tools/guest_probe.py`. The probe writes CRLF line ends; the file is
committed with LF.

## Results

- **Handles:** `GetObjectType` gives 13 (`OBJ_ENHMETAFILE`), and 1
  (`OBJ_PEN`) for a pen of `ExtCreatePen`: every pen that Wine's
  `pen.c` makes, cosmetic 1 wide and geometric 3 wide, of each style
  it takes, gives 1 (`EXTPEN.EXE`, `extpen.c`,
  `results-extpen-win98se-86box.txt`). Wine's test expects Windows
  NT's `OBJ_EXTPEN`, so its checks of the type fail on the emulator,
  as they would on Windows 98 SE (`tests/conformance/expected.txt`).
  Every pen is a `LOGPEN` of 16 bytes to `GetObjectA`: without a
  buffer it gives 16, and into a buffer it writes as much of the
  `LOGPEN` as fits and gives back that many bytes, 4 for 4 and 16 for
  17, 24 and an `EXTLOGPEN`'s 28 ("GetObjectA 12: 12 err 0 wrote 12",
  "GetObjectA 28: 16 err 0 wrote 16"); `GetObjectW` of a pen fails with
  error 120, with a buffer or without. `CreatePen` keeps the style's low
  16 bits, the width and the color as passed, with a `lopnWidth.y` of 0
  ("CreatePen geometric flat dash: ... LOGPEN style 00000201 width
  3,0", "CreatePen width -3 solid: ... width -3,0", "CreatePen style 9:
  ... style 00000009"); `CreatePenIndirect` keeps the `y` it is given
  ("width 2,7"). An `ExtCreatePen` pen has the line style alone, without
  its type, end cap or join, as wide as asked both ways when geometric
  and 0 wide when cosmetic, which any type but `PS_GEOMETRIC` makes
  ("ExtCreatePen geometric square miter dash: ... style 00000001 width
  4,4", "cosmetic width 2: ... width 0,0", "type 2: ... width 0,0").
  `ExtCreatePen` fails without an error for `PS_USERSTYLE`,
  `PS_ALTERNATE` and the styles past them, for a brush that isn't
  `BS_SOLID` (hatched or hollow, a `PS_NULL` pen's too) and for a
  geometric width below 0 ("ExtCreatePen cosmetic userstyle: no pen, err
  0", "geometric width -3: no pen, err 0"), and ignores dashes given
  for another style. `CreatePen`, `CreatePenIndirect` and `ExtCreatePen`
  of `PS_NULL` make a new pen, not the stock `NULL_PEN` ("stock-null 0"),
  which `GetObject` gives as 0 wide and white ("stock NULL_PEN"). The
  emulator does the same (`gdi32::ext_create_pen`); a `CreatePen` pen
  of `PS_USERSTYLE` or a later style draws nothing 3 wide ("PASS.EXE",
  below).
  Win16's `CreatePen` and `CreatePenIndirect` give the same pens
  (`PEN16.EXE`, `pen16.c`, Open Watcom's `wcl`;
  `results-pen16-win98se-86box.txt`): a negative width stays negative,
  a `PS_NULL` pen is a new one with the width and color it was given,
  and `GetObject` writes as much of the 10-byte `LOGPEN` as the buffer
  takes ("CreatePen style 5 width -123: pen stock-null 0; 2: 2 05 00
  ...; 10: 10 05 00 85 FF 00 00 12 34 56 00"), which
  `tests/conformance16/wine/gdi/pen.c` now expects.
  `GetObject` fails with error 87, and so does `DeleteMetaFile` of one,
  of 0, of a brush and of a deleted brush; `DeleteMetaFile` of a stock
  brush fails without an error.
  `DeleteObject` of one returns 0 without an error and leaves it.
  `DeleteEnhMetaFile` of 0, of a deleted one or of another object
  returns 0 without an error.
- **The header:** a buffer under 88 bytes gets nothing and 0; any
  larger one, from 88 bytes up, gets 88 bytes. Without a buffer, with
  no error, it gives 88 when the size passed is 0, and 0 when it is 100
  (five times each, `repeats`), but 88 for 100 in the first case ("header
  no buffer"), whose header is 100 bytes long; the same probe gave 0
  there in another boot (this log as commit 17eaf1c95 has it). The emulator gives 88 for a size of 0 and 0 else.
- **`SetEnhMetaFileBits`** takes a metafile with a wrong signature,
  type, version or record count and bytes past its end. It fails with
  error 87 for fewer bytes than `nBytes`, only the header or none.
  With 1, 8, 50 or 87 bytes, less than a header, it fails too: with
  error 87 for 87 bytes, and for 1, 8 and 50 with 87 in this log's
  `repeats`, but in 175 of the 315 such calls of `EMFPRBD.EXE`'s twenty-one
  runs on the S3 ViRGE and 145 of the 300 of its twenty on the S3 Trio64,
  with none in the others (the `results-depth` logs below, "set run").
  The emulator leaves 87.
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
  left after it on the screen and on the top-down DIB section this
  probe draws into: after any `BITBLT` or `STRETCHBLT` with a DIB, at
  its size too, and after a `STRETCHDIBITS` or `SETDIBITSTODEVICE`
  drawn at another size, at 1.04, 1.5, twice and half the size. On a
  bottom-up section or a bitmap of GDI's, each made for its case, none
  is left, whatever the metafile's mapping or palette: such a record is
  the first into its DC, which leaves none, as `EMFPRBD.EXE` found
  later ("The first `StretchDIBits` into a memory DC", below). Printers
  are in `EMFPRBP.EXE`.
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
  9 pixels further left at 1.5 times. That distance is the total of
  the advances before it, negative ones too. Mapped 1 to 1, a
  character is never left of the first ("III" with -40, 10: all three
  in one place; "IIII" with 10, -40, 10: at 0, 10, 0 and 0). On any
  other mapping, 1.5 times, 1.5 times on y only or mirrored on x, a
  total below 0 lies as far to the right.
- **Stretching** (`sweep_tests` and `sweep_targets`: every size from 1
  to 60 of sources 2 to 24 pixels long, across and down, with
  `StretchDIBits` and `StretchBlt`, into DIB sections and into bitmaps
  of the screen's 16-bit format). Pixel i of d shows source pixel
  min((i * s + a) div d, s - 1) of s, where a is 0 at the same size;
  s - 1 for one pixel more and 0 for one less, when the source and the
  target are both DIBs or both bitmaps and the stretch is within one
  pixel of the source's size the other way too (but not with
  `StretchDIBits` between some DIBs of 8, 16 and 32 bits, and with RLE8
  pixels into any target, `fixtures/probe-stretch-sections`); s / 2,
  less 1 across, when stretching; and s - d / 2, less 1 down the page,
  when shrinking. In `BLACKONWHITE` a shrink ANDs the source pixels each
  target pixel leaves out with the one it shows, but for some from DIBs
  and DIB sections of 8, 16 and 32 bits
  (`fixtures/probe-stretch-sections`), and unless both are bitmaps of
  the screen's format on the 8- and
  16-bit desktops or the S3 Trio64's 32-bit one; on the S3 ViRGE's
  24-bit desktop those merge too ("pick more bitmap to bitmap
  BLACKONWHITE 4x2 to 2x1: 0145 2367" in
  `results-depth-win98se-86box.txt`, ": 5 7" in
  `results-depth-trio64-win98se-86box.txt`). `merge_more` (in the
  same logs) adds `WHITEONBLACK`, which merges by OR where
  `BLACKONWHITE` ANDs, and the screen (`GetDC(0)`, on the 640 by 480
  desktop "merge more 24 bits: screen 640 by 480"), a display DC
  (`CreateDCA("DISPLAY")`) and a window (the probe's own, topmost) as
  sources and targets. Between any two of these a shrink merges on
  every desktop, 8, 16, 24 and 32 bits ("merge more 32 bits window to
  window BLACKONWHITE 4x2 to 2x1: 0145 2367", "screen to screen",
  "window to screen", "display to display"; on 8 bits, where the
  palette hides the codes, sources of black pixels and one white show
  black when merged, "merge more 8 bits screen to screen BLACKONWHITE
  4x1 to 1x1: 000000" against "COLORONCOLOR 4x1 to 1x1: FFFFFF"; on 16
  bits a window's and a bitmap's pixels read back as the level plus
  one, so those lines are the merge read back that way, where the
  emulator reads both the usual way (#4615), and the
  screen's and a display DC's, read through a copy into a section,
  are the merge itself). Between one of them and a bitmap of the
  screen's format, or two such bitmaps, a plain `SRCCOPY` merges on
  the ViRGE's 24-bit desktop ("merge more 24 bits screen to bitmap
  WHITEONBLACK 4x2 to 2x1: 0145 2367") and not on the others ("merge
  more 32 bits bitmap to window BLACKONWHITE 4x2 to 2x1: 5 7"), but
  through another ROP but on the 8-bit desktop, or mirrored one way,
  it merges there too ("merge more 32 bits bitmap to bitmap
  BLACKONWHITE 4x2 to 2x1 NOTSRCCOPY: 2367 0145", "SRCINVERT: 2367
  0145", "4x1 to 2x1 mirrored: - 23 01", "1x4 to 1x2 mirrored down: -
  23 01", "4x1 to 2x1 source mirrored: 23 01", against "both
  mirrored: - 1 3"; "mirror sweep 8 bits bitmap BLACKONWHITE SRCAND
  4x2 to 2x1 target +x+y source +x+y: 808000 808080", not merged).
  `mirror_sweep` (in the same logs) stretches eight VGA colours, read
  back raw, between sections, bitmaps and within a window at twelve
  sizes across and down, with the target, the source or both running
  back, mixed ways, and six more ROPs; `rop_more` adds four ROPs
  between bitmaps and within a window, mirrored and not, and one axis
  mirrored one way beside a size within one pixel on the other;
  `cross_more`, between a bitmap and a window both ways, plain,
  mirrored one way and both ways, 5 to 4 mirrored, and four ROPs.
  `mono_mirror_sweep` stretches between monochrome bitmaps across, one
  white pixel at a time, at seven sizes in COLORONCOLOR and
  BLACKONWHITE, plainly and the target running back; `mono_more` at
  seventeen sizes from 33 to 1 pixels and growing to 21, across and
  down, in the three modes (in WHITEONBLACK one black pixel on white),
  the target, the source or both running back, and through NOTSRCCOPY
  and SRCINVERT, in HALFTONE, with two pixels set at once ("pair"),
  both axes at once ("mono two") and between 1-bit DIB sections ("mono
  dib"); `kept_more` ("mono gen") copies at the same size mirrored
  both ways, by `StretchBlt` and `BitBlt`, with negative sizes and with
  both DCs mirrored by their mapping, then between every pair of a
  monochrome bitmap, one of the screen's format and DIB sections, and
  from a 24-bit section to a 1-bit one; `kept_wide` ("wide", "kept
  within") the same between kinds of bitmap across and down, through
  ROPs and modes, through the mapping at twice the size and within one
  bitmap, on every desktop; `kept_gaps` ("gaps") the kinds it left out,
  `CreateBitmap` bitmaps of 8 and 32 bits among them; `kept_rules` to
  `kept_rules4` ("rule" to "rule4") the 24-bit shift into 1 bit at
  every width, place, size, mode and ROP, copies within one bitmap
  (`within_rule`, `within_rows`) and the 1 by 1 bitmap a memory DC
  holds of its own (`stock_rule` to `stock_rule4`); `past_rule`,
  `pad_rule`, `edge_rule`, `edge_rule_down`, `same_edge` and
  `down_edge` ("rule5" to "rule8") copies whose source reaches past
  its bitmap's edges; the "rule9" lines a 5 to 4 shrink from a
  monochrome bitmap, one of the screen's format and DIB sections of 1,
  8, 24 and 32 bits into a monochrome bitmap, one of the screen's
  format and DIB sections of 1 and 24 bits; and `kept_printer` between bitmaps and sections in
  memory DCs compatible with the probe's printer, the LaserJet (all of
  it in `results-kept-win98se-86box.txt` and
  `results-kept-trio64-win98se-86box.txt`, from `EMFPRBK.EXE`, which
  records its desktop's depth; the depth logs have its first lines,
  with the mapping cases in an earlier form, "flipped").
  Mirrored one way, the target or the source running back (from x,
  covering x down to x - size + 1), a stretch picks without the
  exception for sizes within one pixel: across from the source
  turned round, and down as not mirrored, the target turned round
  after ("mirror sweep 24 bits section COLORONCOLOR SRCCOPY 5x1 to 4x1
  target -x+y source +x+y: FFFFFF 800080 008080 008000 000080",
  source pixels 4 2 1 0; "1x5 to 1x4 target +x-y source +x+y: FFFFFF
  800080 800000 008000 000080", 4 3 1 0; not mirrored 0 1 2 3).
  Mirrored both ways on an axis it picks as not mirrored. Between
  monochrome bitmaps, not mirrored one way, a shrink puts source pixel
  k in target pixel (k * d + e) / s, e the source's size modulo the
  target's across and (d - 1) / 2 down, shows the first of them and in
  BLACKONWHITE and WHITEONBLACK merges them all; by one pixel it shows
  pixel i and leaves the last out. Growing it shows source pixel
  (i * s + e) / d, e the target's size modulo the source's across and
  (s - 1) / 2 down ("mono more COLORONCOLOR 9 to 7: 1000000 0100000
  0000000 0010000 0001000 0000100 0000000 0000010 0000001", "9 to 7
  down: 1000000 0100000 0000000 0010000 0001000 0000100 0000010
  0000000 0000001", "2 to 5: 11000 00111", "2 to 5 down: 11100
  00011", "5 to 21"). Mirrored one way on either axis it picks on both
  as other bitmaps do ("mono two COLORONCOLOR 9x5 to 7x3 target back
  across" shows rows 1, 2 and 4, "9x5 to 7x3" rows 0, 2 and 3). A copy
  by `StretchBlt` or `BitBlt` at its size both ways, mirrored both
  ways on an axis, turns round there into a plain copy of the pixels at
  the rectangles' other ends, from the target's x1 and the source's
  sx1 up to x0 and sx0, on both cards at every depth, between two
  bitmaps of GDI's (monochrome, of the screen's format or of the
  printer's) and between two DIB sections of any depths ("mono gen
  rule22 16 bits sections 1 to 24 bits 5 to 5 both back: 10 20 30 40
  -", sections of 1, 4, 8, 16, 24 and 32 bits into each other on the
  8-, 16-, 24- and 32-bit desktops, in `results-new-win98se-86box.txt`
  and `results-new-trio64-win98se-86box.txt`, but for 24 bits into 1,
  which shifts as below), in memory DCs
  compatible with the screen or with the LaserJet alike, but not from
  one kind to the other. Where the pixel
  past the source's other end is outside it, that reads as leaving the
  pixel the copy starts from as it was ("mono more COLORONCOLOR 5 to 5
  target back source back: 010000 001000 000100 000010 000000", "mono
  gen 5x3 to 5x3 both back both ways", "BitBlt 5 back: 10 20 30 40 -",
  "pair mono to screen-format 5 to 5 both back: 10 20 30 40 -",
  "sections 4 to 32 bits 5 to 5 both back: 10 20 30 40 -", against
  "pair mono to 24-bit section 5 to 5 both back: 10 20 30 40 50");
  where a source pixel is there it shows ("BitBlt 3 mirrored by the
  mapping at twice the size: - 90 A0 B0 C0 D0 E0 -", device pixels 15
  to 10 of the target and 7 to 2 of the source of 8; "kept within wide
  16 mono 5 both back: 06 17 28 39 4", within one bitmap). Stretched
  or mirrored one way on the other axis, it doesn't turn round ("5x3
  to 5x5 both back across", "5x3 to 5x3 both back across, target back
  down"). From 24-bit pixels into a 1-bit target, a copy whose sizes
  are within one pixel of each other both ways and whose target pixels
  all lie in one byte of a row, past its first bit, shifts: target
  pixel i shows source pixel p(i) + o, p(i) the one the rule picks and
  o the first target pixel's bit in its byte, and black where that
  reaches the smaller width; a copy at its size is cut to the source's
  pixels first ("rule2 24 to 1 width 5 at 3: - - - 30 40", "width 3
  at 9: - 90 A0", against "width 8 at 1: 10 20 30 40 50 60 70 80" and
  "width 4 at 5: 50 60 70 80"; "rule3 24 to 1 5 to 4 at 2: - - 20 30
  -", "rule2 24 to 1 5 to 6 at 1: - 10 20 30 40"). Into a 1-bit DIB
  section it shifts so not mirrored and mirrored both ways ("rule4 24
  to 1 5 to 4 both back at 5: - - 20 30 -", and at its size after it
  turns round, "sections 24 to 1 bits 5 to 5 both back: - 10 20 30
  -"); into a monochrome bitmap of GDI's only not mirrored, at its size
  ("gaps 24-bit section to mono 5 to 5 at 1", against "rule9 24-bit
  section to mono 5 to 4 at 1: 10 - 20 30 40"). Mirrored one way it
  doesn't ("sections 24 to 1 bits 5 to 5 target back: 50 40 30 20
  10"), nor from other depths ("rule 32-bit to 1-bit section source 5
  copy 5 at 1"). A 5 to 4 shrink leaves out the last pixel between two
  bitmaps of GDI's, monochrome ones included, or two DIB sections, and
  the second from one kind to the other ("rule9 mono to screen-format
  5 to 4 at 1: 10 20 30 40 -", "rule9 mono to 24-bit section 5 to 4 at
  1: 10 - 20 30 40", "rule9 1-bit section to mono 5 to 4 at 1: 10 - 20
  30 40", "rule9 1-bit section to 1-bit section 5 to 4 at 1: 10 20 30
  40 -"); from an 8-bit section into a bitmap of the screen's format it
  shows source pixels 0 0 2 3 ("rule9 8-bit section to screen-format 5
  to 4 at 1: 1020 - 30 40 -"), the display driver's own pick (#4681).
  Within one 1-bit bitmap, monochrome or a DIB section, a copy at its
  size onto pixels of its own after it, lower or to the right, does
  nothing and succeeds ("rule within mono StretchBlt 2,5 from 0,5:
  1,1011000000000000", "rule within 1-bit section BitBlt 2,5 from 0,5:
  1,1011000000000000"); up or left, stretched, or within a bitmap of
  more bits it copies ("rule within 1-bit section StretchBlt 0,5 from
  2,5: 1,1100000000000000", "rule within screen-format StretchBlt 2,5
  from 0,5: 1,1010110000000000"). From a bitmap of GDI's a stretch, or
  a copy mirrored one way, whose source runs forward past the bitmap
  fails and draws nothing ("rule5 past mono 0,0,16,1 from 0,0,8,1: 0
  0000000000000000", from a memory DC's own 1 by 1 bitmap "rule4 stock
  from it 0,0,8,1 from 0,0,4,1: 0 00000000"); one whose source runs
  back succeeds and draws its whole target, black past the bitmap
  across a row ("rule13 mono to mono SRCCOPY across 0,8 from 7,-8: 1
  00000101111111111111111111111111", "across 0,16 from 7,-8", in
  `results-new-win98se-86box.txt`), and down a column what earlier
  calls left there (#4748); a copy at its size, mirrored both ways or
  not, is cut to the bitmap's pixels ("rule8 mono StretchBlt 7,-8 from
  5,-8: 1 11101011111111111111111111111111"). From a DIB section a stretch, and
  a copy at its size mirrored both ways, draws its whole target ("rule8
  8-bit section StretchBlt 7,-8 from 7,-8: 1
  10100000111111111111111111111111", against "rule8 8-bit section
  BitBlt 0,8 from 0,8: 1 10101111111111111111111111111111"). Past
  the section's edges it shows what earlier calls left there, which
  changes with the calls just before, the depth and the card (#4748):
  black at 8 bits in the middle of a run ("rule7 8-bit width 4 pattern
  5 on white 0,16 from 0,8: 1 11001100000000001111111111111111"), as
  the emulator draws it at every depth, and lit pixels from the same
  call right after a copy down a column ("rule10 first in the process"
  in `results-kept-win98se-86box.txt`). At 1, 4, 24 and 32 bits
  Windows shows some pixels there that aren't the section's: at 24 and
  32 bits and down a column they differ between the cards and between
  runs
  ("rule7 down 1-bit height 4 pattern 5 0,16 from 0,8" on the two
  cards in results-kept-run1-win98se-86box.txt and
  results-kept-trio64-run1-win98se-86box.txt, the same on both in the
  later run), and across a 1-bit row they don't follow what the row's
  padding holds ("rule6 past 1-bit section filled 00" and "filled FF"
  alike). 1-bit DIB sections
  stretch as other DIBs, not as monochrome bitmaps ("mono dib"). This fits every line
  but a few on every desktop but the ViRGE's 24-bit one: `StretchBlt`
  shrinks across from one bitmap of the screen's format to another,
  or between such a bitmap and the screen, a display DC or a window,
  5 to 2 and in the sweeps 13 to 2, 3 and 9, whose first pixel is the
  source pixel before the one this rule picks, 7 to 3 between such
  bitmaps on the 8- and 16-bit desktops and the Trio64's 32-bit one
  ("mirror sweep 8 bits bitmap COLORONCOLOR SRCCOPY 7x1 to 3x1 target
  +x+y source +x+y: 008000 800080 C0C0C0", source pixels 1 4 6), and
  on the 16-bit desktop a stretch across between such a bitmap and
  another, the screen, a display DC or a window, mirrored on both
  sides, off by one at most sizes, growing too ("merge more 16 bits
  bitmap to screen COLORONCOLOR 4x1 to 2x1 both mirrored: - 1 1",
  "mirror sweep 16 bits bitmap COLORONCOLOR SRCCOPY 3x1 to 5x1 target
  -x+y source -x+y: FFFFFF 000088 000088 000088 008800 008800"); no one offset fits every shrink there, so the display drivers
  pick those their own way (#4681). On the 16-bit desktop the S3
  Trio64 is 5-6-5 and reads green back as (level + 1) * 4 ("mirror
  sweep 16 bits bitmap COLORONCOLOR SRCCOPY 3x1 to 5x1 target +x+y
  source +x+y: 000088 000088 008400 008400 008488"; #4615). On the
  8-bit desktop, black stretched from the screen, a display DC or a
  window into a bitmap read back as 080808 in a few lines ("merge more
  8 bits screen to bitmap WHITEONBLACK 4x1 to 1x1: 080808"), and
  silver stretched within a window as 000000 ("mirror sweep 8 bits
  window COLORONCOLOR SRCCOPY 7x1 to 3x1 target +x+y source +x+y:
  008080 800080 000000"), where the emulator gives 000000 and C0C0C0
  (#4682). The probe reads a 16-bit bitmap's source
  pixel k as k + 1 (k > 0), so those lines are 1 higher: the S3
  ViRGE's 16-bit bitmaps give `GetPixel` the level of each 5-bit
  channel plus one, times 8 ("bitmap values" in
  `results-depth-win98se-86box.txt`, below). A merging
  shrink merges the source's values: an 8-bit DIB's indices 1 (red)
  and 2 (green) give index 0 in `BLACKONWHITE` and 3 in `WHITEONBLACK`,
  not black and yellow ("8-bit 1 2 1 2 to 1"), and a monochrome
  bitmap's bits are merged before they become colors. Between two
  monochrome bitmaps a shrink shows source pixel i * s / d and merges
  those up to the next one's ("mono ... 1011 to 2 down"). A monochrome
  bitmap stretched into a DIB section, larger or smaller, is black and
  white whatever the DC's text and background colors; `BitBlt` at its
  size takes those colors ("mono 1001").
  Stretched both ways at once (`pick_matrix` and `pick_more` in
  `results-printer-win98se-86box.txt`, sources of up to 8 pixels, on
  the 16-, 8- and 24-bit desktops, and `pick_more` in the
  `results-depth` logs of both cards), a stretch by one pixel picks as
  any other where the other way stretches by more: 4 by 2 to 2 by 1
  shows the second row ("COLORONCOLOR 4x2 to 2x1: 5 7") and in
  `BLACKONWHITE` merges both, 2 by 2 to 4 by 1 the second row too,
  and 2 by 4 to 3 by 2 picks across as growing does ("2 2 3 6 6 7"),
  where 4 by 2 to 4 by 1 shows the first row ("0 1 2 3"); between
  bitmaps of the ViRGE's 24-bit desktop every `BLACKONWHITE` line is
  the one between DIB sections (above). It is the
  same with `StretchBlt` and `StretchDIBits`, from a bottom-up or a
  top-down DIB, into a DIB section of 24 or 8 bits and between bitmaps
  of the 24-bit desktop's format; from a DIB to such a bitmap or back
  no stretch takes the one-pixel rule ("pick more section to
  bitmap"), but one of RLE8 pixels does
  (`fixtures/probe-stretch-sections`).
- **`DrawDibDraw`** (`draw_dib_tests`, sources of 4, 5, 8 and 13
  pixels into the DIB section, sizes up to twice theirs) stretches with
  code of its own, in either stretch mode: pixel i from the near end
  shows source pixel i * s / d rounded up when shrinking and rounded
  down else, counted from the left across and from the bottom down.
- **`SetDIBitsToDevice`** counts a top-down DIB's source rectangle
  from the bottom, and cuts the rows asked for to the band it is given
  (`band_tests`, a DIB of 8 rows): rows asked for below the band start
  at it with the height kept, so the band is drawn lower than the
  rows' places ("ys 0 cy 4 start 4 lines 3" draws 3 rows); else rows
  past its top end there. The DIB's height doesn't cut them
  (`fixtures/probe-dib-band-place`, whose bands and rows go past it). It
  returns the rows of the band it draws. A top-down DIB takes scan lines
  from height - (ys + cy) + start on, past the band too: Windows draws
  what follows the bits in memory ("top-down, ys 1 cy 6 start 2 lines
  3"). `StretchDIBits` returns the source height.
- **More records** (`evidence_tests`). A `STRETCHDIBITS` record of an
  RLE8 DIB without a size, which `StretchDIBits` refuses, is drawn,
  with error 87 left after it. A `SETDIBITSTODEVICE` record with a
  `BITMAPCOREHEADER` draws nothing and plays on; one of 600 by 32000
  pixels didn't come back. Under a mapping upside down,
  `SETDIBITSTODEVICE` draws from its point down the device, not
  turned; `STRETCHDIBITS` and `STRETCHBLT` turn the DIB and leave
  error 87, as for a stretch. A `STRETCHDIBITS` record without a DIB
  draws nothing, its pattern either. `WIDENPATH` makes a line's path
  its pen's outline, which `FILLPATH` fills. With a `CreatePen` pen 1
  wide and a geometric `ExtCreatePen` pen 1 wide `WidenPath` succeeds
  (8 points for a line); with a pen 0 wide or a cosmetic `ExtCreatePen`
  pen it fails without an error ("WidenPath, ..."). A
  `SETDIBITSTODEVICE` record of an RLE8 DIB without a size is drawn and
  leaves no error; a `BITBLT` record of one leaves 87, as every
  `BITBLT` record on this target does.
- **`StretchDIBits` called by a program** keeps 16 bits of its
  destination: at x 0x7FFFFFF0, 32 wide, it draws the 16 columns from
  -16 to 16 that are on the surface. Drawn at another size it leaves
  error 87 here, as its record does; on other targets it leaves it
  where its record doesn't ("API StretchDIBits", below). Its far edge
  is in 16 bits too: at y 32767, 4 high, it ends past -32768, over the
  surface, and leaves error 87 though it draws nothing.
- **Icons at another size:** `DrawIconEx` of a 32 by 32 icon at 16 by
  16 drops columns, in the DC's `BLACKONWHITE` too; a copy `CopyImage`
  makes at 16 by 16 averages them (black and white columns give
  7F7F7F).
- **Records whose values don't fit in 16 bits:** `SETVIEWPORTEXTEX`
  and `SETWINDOWEXTEX` 1000000, `SETVIEWPORTORGEX` and
  `SETWINDOWORGEX` -2000000000 and `OFFSETCLIPRGN` 40000 fail and
  change nothing; 30000 works. Called by a program, the four mapping
  calls keep the low 16 bits of each value and succeed: 1000000 is
  16960 and -2000000000 is 27648. `CreateRectRgn` with a corner at
  40000 or -40000 makes an empty region. `EMF16.EXE` (below) has more.
- **A record's size:** 0 ends playback with error 87, the record not
  drawn. A size of 4 or 10 (under 8, or not a multiple of 4) or past the
  end of the metafile ends it with error 1064, and the records after it
  aren't drawn. Whether the record itself is drawn varies, within a run
  too: in this log sizes 4 and 10 are drawn in the first case and not in
  the five `repeats`, and past the end in all six (once with error 87).
  `EMFPRBD.EXE` ran the `repeats` again, 105 times on the ViRGE (the
  twenty full `results-depth` logs of the ViRGE and the boot2 one):
  sizes 4 and 10 were drawn in 5, all in `-run9`, 13 of these 210
  records with error 87 and the rest with 1064, and past the end in 97,
  37 times with error 87. On the S3 Trio64 (its twenty
  `results-depth-trio64` logs), sizes 4 and 10 were drawn in none of
  100 runs, 5 of the 200 records with error 87, and past the end in 86,
  35 times with error 87. The emulator draws the record past the end,
  with error 1064, and not the others, as most runs did.
- **The header's device:** a width or height of 0 fails with error 13;
  a negative one draws nothing and returns 1.
- **`GetEnhMetaFileA`** gives `GetEnhMetaFileBits` its header's
  `nBytes`, fewer than the file's (80) or more (5,000 past its end,
  with zeros after the file's bytes). A file longer than its `nBytes`
  plays all its records, and its header is 88 bytes.
- **Regions have 16-bit coordinates:** `OffsetRgn` cuts the offset to
  16 bits and wraps each coordinate: by 40000 a region at 0 goes to
  -25536, by 0x7FFF0000 nowhere, by 0x7FFFFFF0 to -16. A rectangle
  that wraps inside out stays, a simple region whose box runs from
  32757 to -32759 ("OffsetRgn of -10,0-10,10 by 32767"). `OffsetClipRgn`
  leaves a clip of 0,0-10,10 where it was by 0x7FFF0000, and empty by
  30000, 40000 and 0x7FFFFFF0. `CreatePolygonRgn` cuts its points to 16
  bits: a square to x 40000 runs from -25536 to 0, one to 65546 from 0
  to 10. `CreatePolyPolygonRgn` does the same, of one polygon or two, on
  Windows 98 SE and 95 (EMF16.EXE, "CreatePolyPolygonRgn of").
- **The clipboard:** setting `CF_ENHMETAFILE` again deletes the
  metafile it had, even where `CF_DSPENHMETAFILE` has it too, and
  `EmptyClipboard` deletes all of them. `CF_DSPENHMETAFILE` still gives
  the deleted handle then, and a metafile made after it didn't get the
  same handle, so `EmptyClipboard` left it alone. A file whose metafile is on the
  clipboard can't be deleted until then (error 5).
- **`OpenFile` with `OF_DELETE`** of a file `GetEnhMetaFileA` has open
  returns 16, with error 5, and the file stays (52 in `PASS.EXE`'s
  run, below).

## 16 bits and palettes: EMF16.EXE

`emf16.c`, built by `build.sh` the same way, looks at the limits of
Windows 9x's 16-bit GDI and at a palette in the background, which the
first probe's answers raised. It writes `C:\EMFPRB\EMF16.TXT`.
`results-emf16-win98se-86box.txt` is from Windows 98 SE and
`results-emf16-win95osr25-86box.txt` from Windows 95 OSR2.5 (GetVersion
C0000004) on the same machine; both say the same apart from error 87,
which Windows 95 doesn't leave after a stretch, and
`ChangeDisplaySettings` back to 16 bits at the end, which returns 1
(`DISP_CHANGE_RESTART`) on Windows 95 and 0 on 98 SE.

- **Rectangle regions:** `CreateRectRgn` and `SetRectRgn` put the
  corners in order in 32 bits and then keep the low 16 bits of each, so
  0 to 131082 is 0 to 10. A rectangle the cut turns inside out is
  empty: 20 to 131082, 0 to -65526. `SetRectRgn` returns values such as
  1676 and 3468 that aren't 0 (`results-win98se-86box.txt`).
- **Elliptic and round-rectangle regions** leave out their right and
  bottom edges, cut their coordinates to 16 bits and fail past limits
  that depend on their size, which the probe found by halving (the
  "last ..., first failing" lines). The emulator's differ (#4616).
- **Offsets and scales:** `OffsetWindowOrgEx` and the viewport's wrap
  the origin to 16 bits. `ScaleWindowExtEx` and the viewport's keep 16
  bits of each factor (3 by 65540/2 is 6) and saturate as 16-bit
  `MulDiv` does: 3 by 20000 is 32767, -3 by 20000 is -32768, and a
  denominator of 0 gives the end of the range on the product's side,
  with the call succeeding. Their records fail with error 87 for a
  factor past 16 bits and otherwise play the same way.
- **A window extent of -32768:** `SetWindowExtEx` takes it, but a
  `SETWINDOWEXTEX` record of it fails with error 87 and still sets it:
  the square after it isn't drawn. The other three mapping records take
  -32768.
- **`StretchDIBits` error 87:** drawn at another size off the surface
  or outside the clip region, it leaves none, and so does a
  `STRETCHDIBITS` record; but a call whose far edge passes 32767 and
  wraps over the surface leaves 87 though it draws nothing ("at
  32767,10, 1 by 4"). A record's far edge doesn't wrap: at x 32760 to
  32767, 8 wide, it leaves none ("STRETCHDIBITS record at 32764,10").
  Destinations stretched too far (over 16382 wide from a source 1 wide
  and 16381 from wider ones, over 8191 high from one 1 high and 8190
  from one 2 high) and some whose far edge passes 16 bits fail instead
  (#4617).
- **A palette in the background:** with a window's foreground palette
  holding every free entry of the 256-colour system palette, a palette
  of 8 colours realized in the background maps PALETTEINDEX and
  PALETTERGB brushes and pens to the nearest colour the screen shows;
  `SetPixel` puts the entry its colour mapped to, which shows the other
  palette's colour. `RealizePalette` returned 6, and 0 after
  `UnrealizeObject` (#4619). In a memory DC with a bitmap of the
  screen's format and a palette of its own, `GetPixel` gives back that
  palette's colours, where the emulator gives the colours the screen
  shows for the entries it drew (#4621).
- **A shape past 16 bits:** under a window origin of -32767 or a
  viewport origin of 32767 a square at 10,10 fills the whole surface
  (#4618).

## Other desktops and the printer: EMFPRBD.EXE, EMFPRBP.EXE and EMFPRBK.EXE

`build.sh` builds three more probes from `emfprb.c`, which write
`C:\EMFPRB\EMFPRB.TXT` too. The cases of the first two ran last in
the first probe and stopped Windows 98 SE's guest there, so they run on
their own.

`EMFPRBK.EXE` (`-DKEPT_ONLY`, `results-kept-win98se-86box.txt` on the
S3 ViRGE, `results-kept-trio64-win98se-86box.txt` on the S3 Trio64)
records its desktop's depth and runs `kept_rules4` (the "rule5" to
"rule9" cases at its end), `kept_rules3`,
`kept_rules2`, `kept_more`,
`kept_rules` and `kept_gaps`, then `kept_wide` on the 16-bit desktop
and again on 8, 24 and 32 bits where the card has them, then installs
the probe's printer as `EMFPRBP.EXE` does (its lines are those of
`printer_tests`) and runs `kept_printer`. A stretch from 4 to 8
pixels of a source starting 2 pixels before its bitmap stopped Windows
98 SE's guest, so `past_rule` leaves it out.

`EMFPRBD.EXE` (`-DDEPTH_ONLY`, `results-depth-win98se-86box.txt`) starts
on the 16-bit desktop, reads back 64 greys set in a bitmap of the
screen's format, and draws `DrawDibDraw`'s sweeps into such a bitmap and
into a bottom-up DIB section. Then it switches the desktop to 8, 24 and
32 bits with `ChangeDisplaySettings` and on each reads the greys back
again, draws icons (not at 8), `StretchDIBits`' calls on every target
and the sweeps. The S3 ViRGE has no 32-bit mode (`DISP_CHANGE_BADMODE`),
so that pass is skipped there; `results-depth-trio64-win98se-86box.txt`
is the same probe on the same Windows with the S3 Trio64, which has a
32-bit mode and no 24-bit one. Before them, and again at 8 and 24 bits
(32 on the Trio64), it runs cases the evidence pass of #4509 asked for:
the first probe's `repeats`, `SetDIBitsToDevice` of rows the band
doesn't have, `DeleteMetaFile` of every stock object, `StretchDIBits`
into a monochrome bitmap, DIBs of every depth at more sizes, the first
calls into new DCs after each kind of drawing, `DrawDibDraw` of a
top-down DIB, and at 8 bits what `DrawDibDraw` does to the palettes.
`results-depth-boot2-win98se-86box.txt` is the start of an earlier
version's log on another boot, up to the end of the `repeats`. The
`-run2` to `-run20` logs of each card are those of nineteen earlier
versions of the probe, newest first (`-run20` with only an earlier form
of one of `first_more`'s cases, the others without its last ones), kept
for the answers that vary from run to run, counted where they come up.
These 39 logs are sections of `results-depth-runs-win98se-86box.txt`,
each headed by its file's name, which `runs.py` made from them: a run
keeps every line of a label family (a label's first three words, its
numbers masked) whose answer differs between any two of a card's logs or
that the newest log lacks. A family left out gives in every run the same
line as the newest log at the same place. The whole logs are in commit
2268cdafa.

- **Bitmaps of the 16-bit desktop** keep 5 bits of each channel, green
  too. `SetDIBitsToDevice` keeps a grey's top 5 bits, and `SetPixel`
  those of the grey less 4. `GetPixel` gives level L back as (L + 1) *
  8 (0 stays 0, 31 gives FF); `BitBlt` into a 24-bit DIB and
  `GetDIBits` give L * 8 with its low 3 bits all set when L is odd
  ("bitmap values"). The emulator's bitmaps keep 6 bits of green and
  give back L * 8 + L / 4 (#4615). The S3 Trio64's keep 6 bits of
  green as the emulator's do, though not its values. On its 8- and
  16-bit desktops everything else answers as on the S3 ViRGE's, but
  for the answers that vary from run to run and `StretchDIBits` of a
  DIB of 16 bits at another size into a bitmap or the screen of the
  16-bit desktop, which leaves error 87 on the Trio64 and none on the
  ViRGE ("16 bits, 4 by 2 to 12 by 6"), a `STRETCHDIBITS` record of
  one too ("STRETCHDIBITS record of 16 bits into"), and so counts as a
  memory DC's first stretch there ("first StretchDIBits into a bitmap
  of 16 bits"). The emulator follows the ViRGE.
- **`StretchDIBits` on the 32-bit desktop** leaves no error after a
  DIB of 32 bits drawn at another size, not mirrored, into a bitmap of
  the screen's format, the screen or a window, as one of 16 bits does
  on the 16-bit desktop; the other DIBs and targets answer as on the
  24-bit desktop.
- **`SetPixel` on the 8-bit desktop** puts the nearest of the 16 VGA
  colours into a bitmap, not the nearest of the 20 static ones: a grey
  of 0x94 is 808080 where A4A0A0 is nearer (#4624).
- **`DrawDibDraw`** picks as it does in the first probe, into a bitmap
  and a bottom-up section alike. On the 8-bit desktop it dithers a
  24-bit DIB to the halftone palette, picking the source pixels the
  same way, and a bitmap keeps the halftone cube's colours (#660000,
  #009900, ...), which only that palette realized in the DC gives.
- **`StretchDIBits` called at another size or mirrored** ("API
  StretchDIBits", a DIB of 4 by 2 of each depth drawn at 8 by 4, 2 by
  1, 5 by 2, 4 by -2 and -4 by 2) leaves error 87 on every target,
  except a DIB of 8 bits on the 8- and 16-bit desktops, and one of 16
  bits on the 16-bit desktop, not mirrored, into a bitmap, the screen
  or a window, and a memory DC's first such call (below). At its size
  it leaves none.
- **`StretchBlt` shrinks across between bitmaps** of the 8-bit desktop
  pick their own way in the same eight cases as on the 16-bit one.
- **The first `StretchDIBits` into a memory DC** at another size or
  mirrored leaves no error, whatever the DIB, the size and the bitmap
  or section, monochrome bitmaps included; the DC's later ones leave
  error 87 as above ("first StretchDIBits into", on both cards and
  every desktop). Now and then a first call left 87 too, in the twenty
  full runs of each card (#4669): into a new bottom-up section on the
  8-bit desktop, a DIB of 4 bits on the ViRGE twice
  (`results-depth-run10-win98se-86box.txt` and
  `results-depth-run20-win98se-86box.txt`) and one of 16 there twice
  (`results-depth-run16-win98se-86box.txt` and
  `results-depth-run18-win98se-86box.txt`) and on the Trio64 once
  (`results-depth-trio64-run20-win98se-86box.txt`); the first
  `SetDIBitsToDevice` above the band into a "DC made as the probe's"
  four times in 680 such DCs, on the 16-bit desktop, after nothing
  played in that Trio64 run, and after sizes 4, 10, 4096 and 0 played
  on the ViRGE (`results-depth-run9-win98se-86box.txt` and
  `results-depth-run12-win98se-86box.txt`) and in the Trio64's
  `-run5`; the probe's own DC always left 87 the first time (below). A
  call at the DIB's size doesn't count, nor one that leaves none for
  its DIB's depth (a DIB of 8 bits into a bitmap on the 8- and 16-bit
  desktops, of 16 bits on the ViRGE's 16-bit one, of 32 on the
  Trio64's 32-bit one): the next is still the first. Sections of 8 and
  16 bits follow the rule as those of 24 do, and a DC with only its own
  1 by 1 bitmap left no error at all, drawn at 10,10, where nothing
  shows, and at 0,0 (below). A new
  DC with the same bitmap starts again; a new bitmap in the same DC
  doesn't.
  - The records of a metafile played into the DC count as the calls
    do: a `STRETCHDIBITS` or `SETDIBITSTODEVICE` drawn at another size,
    and a `BITBLT` or `STRETCHBLT` at its size too, leaves none the
    first time and 87 after, and the calls after it leave 87 ("first
    ... record into"); a `SETDIBITSTODEVICE` at its size doesn't count.
    A `STRETCHDIBITS` record, or a `SETDIBITSTODEVICE` one played at
    another size, leaves none where the call does for its depth, but a
    `BITBLT` or `STRETCHBLT` record doesn't: of 8, 16 or 32 bits, it
    leaves 87 on the screen and in a window too ("... record of 8 bits
    into", "... record of 32 bits into", on every desktop, the Trio64's
    32-bit one included).
  - Other drawing first ("first ... into ..., then StretchDIBits 5 by
    2"), on both cards and every desktop:
    - `BitBlt` or `StretchBlt` from another memory DC, of a monochrome
      bitmap, a bitmap of the screen's format or a section, at its size
      too, counts as the first.
    - `StretchBlt` from the screen or a window at another size counts
      into a section of any depth (1, 8, 16, 24 and 32 bits), and into
      a bitmap of the screen's format only on the ViRGE's 24-bit
      desktop; into a monochrome bitmap it doesn't. (A bitmap of 24 or
      32 bits from `CreateBitmap` selects only where it is the screen's
      format, and is that bitmap.)
      Mirrored it counts into every target. At its size, as `BitBlt`
      or `StretchBlt`, it doesn't count; shrinking or stretched across
      only, it counts as growing does ("first StretchBlt from the screen
      at its size", "shrinking", "across only"). A display DC that
      `CreateDC` makes counts as the screen does ("from a display DC").
    - From a printer's DC (`EMFPRBP.EXE`, "first BitBlt from a printer"
      in `results-printer-win98se-86box.txt`, on the 16-bit desktop the
      probe starts on), of the HP LaserJet Series II (1 bit, 1 plane)
      or of the Canon Bubble-Jet BJC-4000 (1 bit, 3 planes, from the
      same cabinets), `BitBlt` and `StretchBlt` count into a section of
      any depth, at its size too, and mirrored into any target, and at
      its size not into a bitmap or a monochrome one. Stretched into a
      bitmap they differ: the LaserJet's doesn't count, the Canon's
      does; into a monochrome bitmap neither does. All of these blits
      fail (return 0, the Canon's mostly with error 2306) but the
      `StretchBlt`s that don't count, stretched into a bitmap from the
      LaserJet and into a monochrome bitmap from either. Those that
      fail leave the target as it was, and those that don't draw the
      LaserJet's pixels as 1-bit zeros (the Canon's into a monochrome
      bitmap as zeros in five runs of eight and as ones in `-run4`,
      `-run5` and `-run7`, "into a monochrome bitmap: on black 1 FFFFFF,
      on white 1 FFFFFF"), which a color bitmap takes as its
      DC's text color: black by default, white through `NOTSRCCOPY`,
      the target kept through `SRCINVERT` and `SRCPAINT`, red with a
      red text color ("pixels after", on targets made black and white
      first). On the 8-bit desktop the raster operation works on the
      palette's indices, the printer's pixels index 0 ("printer rops",
      eleven raster operations on four colors with three text and
      background colors, twice, on each desktop): `NOTSRCERASE` turns
      red into teal and grey 808080 into silver. Some of these lines
      read the LaserJet's pixels as ones, the DC's background color, and
      it goes with what the probe printed before: the three newest logs,
      whose probe prints pages from another DC of the printer onto
      blank paper first (16 or 20 pages a pass, against 13 in `-run4`),
      read ones in 48 of the 66 "printer rops" lines of the 16-bit desktop
      ("printer rops 0: 00CC0020 text 000000 bk FFFFFF: on 000000 1
      000000 000000 (000000) on FFFFFF 1 FFFFFF FFFFFF"), where `-run4`
      to `-run6` read zeros ("on FFFFFF 1 000000 000000"; `-run7` and
      `-run8` have no such lines). The "pixels after" lines read ones
      now and then too: in `results-printer-run7-win98se-86box.txt` on 8
      bits `NOTSRCCOPY` left white black, `SRCPAINT` made black white,
      and red with a red text color on white gave green; in
      `results-printer-run3-win98se-86box.txt` on 24 bits `SRCINVERT`
      and `SRCPAINT` made black white and red on black gave green. The
      other lines read zeros, and so does the emulator. A fresh DC of the
      printer may read what the driver kept of earlier pages; with only
      three logs each way, read in that order, that isn't settled. Into a
      window's or a display DC they fail too, and into a DC of the
      other printer ("BitBlt from Probe printer into Colour probe
      printer (DCs 1 1): 0 err 0"; the emulator has one printer). Into the
      printer's own DC or another DC of it they return 1. Into its own
      DC the LaserJet mostly reads as blank white paper: copied onto a
      black square it erases it, mirrored all but the column the
      mirrored rectangle leaves out, stretched from half its size too,
      `NOTSRCCOPY` and `SRCAND` leave it, and a black square copied
      elsewhere prints the same file as a page without the copy
      ("printer Probe printer page 0 with", and the pages' bytes, "page
      0.4 bytes"), in every pass of the four newest logs and in the
      one of `-run5` and `-run7`, but for one copy in the third pass of
      each of the three newest logs, which read what was drawn: a square copied
      within its own rows ("a square at 0,200 copied to 100,200 in its
      rows") in `-run2` (933 of its 1600 pixels) and `-run3` (all of
      them), and white paper copied through `NOTSRCCOPY` onto the second
      square in the newest, which erased 896 of its 1600 pixels; in
      `results-printer-run6-win98se-86box.txt` the copies from the
      square and from blank paper printed the same file, as long as a
      page with a second black square (1300 bytes) but not the same
      (that run printed no bytes), and `NOTSRCCOPY` one of 1016 bytes.
      The emulator draws white paper every time. From another DC of it
      the LaserJet reads as black but for a few stray bits, the same in
      a run's three passes and different from run to run, drawn or not,
      copied, stretched or mirrored, through `SRCCOPY`, `NOTSRCCOPY`
      (the stray bits alone print) and `SRCPAINT` (onto blank paper
      nothing prints; onto a black square the stray bits turn white):
      "a square, another DC of the printer copied onto blank paper with
      BitBlt" prints 1580 of the square's 1600 pixels in the newest log,
      1576 in `-run2` and 1579 in `-run3` ("page 0.13 bytes"). The
      emulator draws black, without the stray bits. The Canon doesn't
      follow either, as far as its files show (the probe doesn't decode
      its raster): its own DC isn't white paper (a page with a copy,
      3280 bytes in the newest log, isn't the page without it, 703),
      and a page with another DC copied onto blank paper isn't the file
      of a page with two black squares ("page C0.13 bytes", 3079 bytes
      against 1423);
      the emulator follows the LaserJet ("from
      a printer into a window", "into a display DC", "into its own DC",
      "into another DC of it"; after "into a display DC" and "into
      another DC of it" the probe prints an unused 0 after the error,
      which reads "err 00" for error 0). Into a memory DC
      made compatible with the printer
      they return 1 and don't count, at its size and mirrored too
      ("into a memory DC compatible with it"). The emulator's printer
      has 24 bits, like neither: its blits fail, draw and count as the
      LaserJet's do, but for that compatible DC (#4674).
    - A `BitBlt` or `StretchBlt` from a memory DC that was deleted
      returns 0, leaves no error and counts, into every target, at any
      size and mirrored ("first BitBlt from a deleted DC", "first blit
      from a deleted DC"). One from a deleted printer DC, a deleted
      display DC, a destroyed window's own DC, a window's handle, a
      bitmap's or a made-up value returns 0 with no error and doesn't
      count, a deleted information context of the display too, at its
      size, another and mirrored ("from a deleted printer DC", "a
      deleted display DC", "a destroyed window's own DC", "a deleted
      information context"; a printer's wasn't tried);
      one from a window
      DC that `ReleaseDC` gave back, its window destroyed, works as any
      other ("first blit from a window handle", "a bitmap handle", "the
      value 1234", "a released window DC").
    - `DrawDibDraw` of a Cinepak frame (ffmpeg's encoder's, of 32 by
      32, "first DrawDibDraw of a Cinepak frame") returned 0 with error
      6 on both cards, so whether a Cinepak picture counts wasn't seen
      (#4654).
    - `StretchBlt` from the DC itself at another size, growing,
      shrinking or across only, counts, but for into a monochrome
      bitmap, where only a mirrored one does; a section of 1 bit counts
      as the others do. `BitBlt` or `StretchBlt` from the DC itself at
      its size doesn't count.
    - `DrawDibDraw` at another size counts, and at its size a DIB of 24
      bits on the 8-bit desktop, where it dithers it, and on the 16-bit
      desktop into a bottom-up section of 24 bits. A DIB of 8, 16 or 32
      bits at its size, into a bitmap or a section, doesn't, nor one of
      24 bits into a section of 8, 16 or 32 bits on the 16-bit desktop,
      or on the 24- and 32-bit desktops.
    - `SetDIBitsToDevice` of rows all above its band (below) counts,
      and leaves no error itself the first time; of rows in its band, or
      above it to a height of 0 (which leaves error 87), it doesn't.
    - `PatBlt`, `Rectangle` and a metafile without a DIB, its bad
      record sizes included, don't count.
    - Into a DC with only its own 1 by 1 bitmap, nothing counts and
      `StretchDIBits` leaves no error: after a record, a mirrored
      `StretchDIBits` or `SetDIBitsToDevice` above its band, all drawn
      at 0,0 ("... at 0,0 into a DC of its own 1 by 1 bitmap").
  - So the probe's own DC, the top-down section, which
    `SetDIBitsToDevice` drew into above its band first, leaves 87 in the
    lines above from the first call, and the new bottom-up sections and
    bitmaps of `stretch_more` and `stretch_calls` don't on theirs. That
    DC left 87 at its very first stretch too, though: the first
    `SetDIBitsToDevice` above its band here ("API SetDIBitsToDevice
    bottom-up, ys 6 cy 2 start 0 lines 4"), and the first DIB drawn at
    another size into it in `EMFPRB.EXE` ("StretchDIBits: 1 err 87" in
    `results-win98se-86box.txt`). A DC made the same way, first in the
    process or after the same metafiles, after `GdiFlush` or with its
    bits written, usually leaves none ("first SetDIBitsToDevice ys 6 cy
    2 start 0 lines 4 into"). What decides it wasn't found; the
    emulator follows the usual answer.
  - The screen's and windows' DCs left error 87 in every call the rule
    for the DIB's depth leaves 87 in.
  - The lines' names: in `stretch_first`, "into a bottom-up section of
    8 bits" and "into a bitmap of 8 bits" name the DIB's depth; in
    `first_more`, "into a bitmap of N bits" names the DIB's depth too,
    and "into a bottom-up section of N bits" the section's.
- **`SetDIBitsToDevice` of rows the band doesn't have:** rows asked
  for below the band start at it, drawn as far down from the
  destination as they are from the DIB's top. Rows all above it cut the
  height to 0 or less: the call returns that height, and a height under
  0 draws as many rows up from the destination's row, reading the DIB
  past the band ("ys 7 cy 1 start 0 lines 2": -5, five rows). It leaves
  error 87 there as a mirrored `StretchDIBits` does, which is not the
  first time into a new memory DC ("first SetDIBitsToDevice ys 7 cy 1
  start 0 lines 2 into", above).
- **`DeleteMetaFile` of a stock object** leaves no error for the white,
  grey and black brushes, the white and null pens and the default
  palette (0, 2, 4, 6, 8 and 15), and error 87 for the others.
  `GetStockObject(9)` gives a pen.
- **`DrawDibDraw` of a top-down DIB** doesn't draw the DIB. On the
  16-bit desktop it returns 1 ("DrawDibDraw of a top-down DIB"; the
  sweeps don't log what it returns), draws nothing at the DIB's size
  and fills the destination with black at any other. On the 8- and
  24-bit ones it draws pixels that don't follow the DIB, at the DIB's
  size too on 8 bits: from a DIB 13 high, values it doesn't have (20
  to 28 for its 0 to 12 at 24 bits, pale colours such as #CCCCCC and
  #CCCC99 at 8) over most or all of the destination; from one 5 high,
  a few pixels and white below them. The emulator draws the DIB
  (#4635).
- **`DrawDibDraw` doesn't mirror:** a destination of a negative width
  or height is drawn at the source's, and a source of a negative width
  or height is the whole DIB ("DrawDibDraw of 5 by 1 at 20,40").
- **`DrawDibDraw` on the 8-bit desktop** of a 24-bit DIB into a bitmap
  changes the system palette's 236 free entries and posts no
  `WM_PALETTECHANGED`; into a window, with the palette already there, it
  changes none and the window gets one message. The DC's palette is the
  default one again after it.

`EMFPRBP.EXE` (`-DPRINTER_ONLY`, `results-printer-win98se-86box.txt`;
`-run2` to `-run8` are seven earlier versions' logs, newest first)
installs the HP LaserJet Series II driver from Windows 98 SE's own
cabinets, which aren't part of this folder (`HPPCL.DRV`, `UNIDRV.DLL`,
`UNIDRV.HLP`, `ICONLIB.DLL`, `FINSTALL.DLL`, `FINSTALL.HLP`), and later
the Canon Bubble-Jet BJC-4000's (`CANON800.DRV` and `DMCOLOR.DLL` as
well) for the blits from a colour printer, and prints to a file:
`GetPixel` on the printer gives `CLR_INVALID`, and no DIB call or record
leaves error 87 there. On the 8-bit desktop it plays a metafile that
realizes its own palette into a window, a memory DC and the printer,
and calls `RealizePalette` after `SelectPalette` in the foreground and
the background (#4619).

## More cases: EMFPRBN.EXE to EMFPRBN15.EXE, DELE16.EXE and WinG

`build.sh` builds 13 more probes from `emfprb.c`, each with one
`-DKEPT_NEW` define, which write `C:\EMFPRB\EMFPRB.TXT` and run on the
16-bit desktop, then on the others where the case names a depth.
Their logs are in `results-new-win98se-86box.txt` (S3 ViRGE) and
`results-new-trio64-win98se-86box.txt` (S3 Trio64), one after the
other, each under a line naming its EXE and define. A new `EMFPRBK.EXE`
run is `results-kept-win98se-86box.txt` and
`results-kept-trio64-win98se-86box.txt`; the earlier run, which the
lines past an edge differ from, is the `run1` pair.

- `EMFPRBN.EXE` (`-DKEPT_NEW`): `StretchDIBits` from 24 bits into a
  1-bit section mirrored ("rule17"), shrinks by one pixel between
  windows, bitmaps and the screen ("rule18"), blits from a deleted DC
  compatible with the printer ("rule19") and copies past a section's
  edges by where they start ("rule20"). The new `EMFPRBK.EXE` run adds
  the memory around a section over a file mapping ("rule10"), past-edge
  copies from sources wholly outside and into other targets ("rule11",
  "rule12"), copies from a monochrome bitmap past its edges ("rule13")
  copies within one monochrome bitmap through other ROPs ("rule14"),
  `StretchDIBits` from 24 bits into 1 ("rule15") and shrinks by one
  pixel between a monochrome bitmap and a window and by
  `StretchDIBits` from 1 bit ("rule16").
- `EMFPRBN3.EXE` (`-DKEPT_NEW3`): the first stretch by source and
  target kind ("rule21", "rule23"), the 24-bit shift into 1 bit clipped
  and at the target's edges ("mono gen rule21"), more copies from a
  monochrome bitmap past its edges ("rule13") and from sections ("rule20"),
  the turn-round between sections of any depths on every desktop
  ("rule22") and picks between kinds ("rule24").
- `EMFPRBN5.EXE` to `EMFPRBN7.EXE`: whether the first-stretch marks
  depend on what the process did before ("rule25" and "rule23" after
  the earlier probes' cases, `repeats` among them), what a blit from a
  memory DC counts as before and after its source DC is deleted
  ("rule26", "rule27"), and stretches by one pixel between kinds
  ("rule24").
- `EMFPRBN8.EXE` and `EMFPRBN9.EXE`: stretches by one pixel from a
  bitmap of the screen's format into a monochrome one at every size,
  place and depth ("rule28", "rule29"), which the display driver draws
  its own way (#4681).
- `EMFPRBN10.EXE` to `EMFPRBN15.EXE`: what `BitBlt` and `StretchBlt`
  give back ("rule30" to "rule35"). From a DIB section into a bitmap of
  the screen's format, a window or the screen they give the display
  driver's rows; between two bitmaps of GDI's or two sections a stretch
  within one pixel of its source gives its width or its rows; else 1
  (`draw::blit_answer`).

Every case gives the same on both cards but those past an edge, which
change with the calls before them (#4748), the stock bitmap's
`GetPixel` (#4749) and the runs `repeats` counts.

`DELE16.EXE` (`dele16.c`, built with Open Watcom 2.0's
`wcl -bt=windows`; `results-dele16-win98se-86box.txt`, S3 ViRGE) is a
Win16 program: its `BitBlt` and `StretchBlt` from a deleted memory DC,
display DC or information context, or from a value that never was a
DC, return 0 and draw nothing, as Win32's do.

`ROWS16.EXE` (`rows16.c`; `results-rows16-win98se-86box.txt`,
`results-rows16-trio64-win98se-86box.txt`) shows that Win16's `BitBlt`
and `StretchBlt` give back what Win32's do, rows and widths included,
not just 0 or 1: "rows16 mono to mono: 4x6 4 4x4 5 ... 5x6 1",
"rows16 8-bit section to screen-format: ...; BitBlt 4x5 5, 7x9 9" and
"rows16 8-bit section to a window: ... 4x5 12 ...; BitBlt 4x5 12, 7x9
12" are the "rule34" and "rule32" values. Its sections come from 16-bit
GDI's `CREATEDIBSECTION`, which the emulator lacks (#4750).

`WINGR16.EXE` and `WINGR32.EXE` (`wingrows.c` built for Win16 and
Win32; `results-wingrows-win98se-86box.txt`,
`results-wingrows-trio64-win98se-86box.txt`) run the same sizes through
WinG 1.0's `WinGStretchBlt` and `WinGBitBlt`, with `WING.DLL`,
`WING32.DLL` and their files put in `C:\WINDOWS\SYSTEM` for the run
(they aren't in this folder): both give back GDI's values, between two
WinG DCs as between two sections and into a window as from a section
("wing WING32.DLL to a WinG DC: 4x6 4 ...", "wing WING.DLL to a
window: ... 4x5 12").

The emulator gives the same lines for all three, but for the section
cases of `ROWS16.EXE` (#4750) and `GetVersion`'s DOS version (#3795).

`SRCROWS.EXE` (`srcrows.c`, Open Watcom's `wcl386`;
`results-srcrows-win98se-86box.txt`,
`results-srcrows-trio64-win98se-86box.txt`, the same on both cards)
blits the same sizes from a window, the screen and a display DC into a
monochrome bitmap, a bitmap of the screen's format, an 8-bit section, a
window and the screen, and from the first three into the HP LaserJet
Series II, which it installs as `emfprb.c` does ("Other desktops and
the printer"). A window, the screen and a display DC give back what a
bitmap of GDI's does: rows and widths into another such bitmap, a
window or the screen ("srcrows a window to mono: 4x6 4 4x4 5 5x5 5"),
1 into a section ("srcrows a window to 8-bit section: 4x6 1"). Into the
LaserJet, a bitmap of GDI's gives the same as between two such bitmaps
but 0 at its size, by `BitBlt` too, and one pixel larger both ways
("srcrows mono to the printer: 4x6 4 4x4 5 5x5 5 3x5 5 5x6 0 ... 4x5 0
8x9 1; mirrored 4x6 1; BitBlt 4x5 0, 7x9 0"); a section 1 outside a
print job and its rows on a page of one (`EDGE.EXE`, below, shows the
page is what counts) ("srcrows 2 to the printer in a job: 4x6
5 5x5 5 8x9 5; BitBlt 4x5 5").

`PRNROWS.EXE` (`prnrows.c`; `results-prnrows-win98se-86box.txt`,
`results-prnrows-trio64-win98se-86box.txt`, the same on both cards)
prints each of those blits alone in a job of its own to a file, from a
black source, and logs the file's size and a sum of its bytes: the
blits that give back 0 draw. Each file is the same as the section's of
the same size, which gives 5 or 9 ("prnrows mono BitBlt 4x5: 0, bytes
99 sum 5918782B", "prnrows 8-bit section BitBlt 4x5: 5, bytes 99 sum
5918782B"), and none is the blank page's ("blank page: bytes 47"). The
emulator's printer gives back these answers, which the Canon
Bubble-Jet BJC-4000 gives too (`draw::blit_answer`; "PRNCOL.EXE",
below).

`EDGE.EXE` (`edge.c`; `results-edge-win98se-86box.txt`,
`results-edge-trio64-win98se-86box.txt`; the `-run2` logs are the
version before `prn16.c` started its page, the `-run1` logs an earlier
one) checks what the evidence pass on those found unprobed:

- **Coordinates past 16 bits.** `BitBlt` and `StretchBlt` keep the low
  16 bits of a coordinate: at 65534 a copy draws at -2, at 0x80000001
  at 1, and so does a source's x ("edge wrap BitBlt at 65534: 1 err 0
  row 0011111111111111", "edge wrap BitBlt from source x at 65534: 1
  err 0 row 1111001111111111"). `WRAP2.EXE` (`wrap2.c`;
  `results-wrap2-win98se-86box.txt`,
  `results-wrap2-trio64-win98se-86box.txt`) shows the same for y, the
  sizes and the source's corner and size ("wrap2 BitBlt width 65539: 1
  err 0 row 0001111111111111", "wrap2 StretchBlt source height 65538:
  1 err 0 column 0000000011111111"). The emulator does the same
  (`draw::coord`).
- **Sources that run back past their left or top edge.** Each copy
  gives back 1, from a monochrome bitmap and one of the screen's format
  ("edge back mono from 1,0 by -4,1: 1"). The pixels read from past the
  edge differ from run to run and between the cards: "edge back mono
  from 0,2 by 1,-8: 1 err 87 column 1010110011111111" in
  `results-edge-run2-win98se-86box.txt`, "1010111011111111" in
  `results-edge-win98se-86box.txt`, in the ViRGE's first run
  (`results-edge-run1-win98se-86box.txt`, whose `PRN16.EXE` named the
  LaserJet's driver itself) and in the Trio64's `-run2`,
  "1010111111111111" in the Trio64's first
  (`results-edge-run1-trio64-win98se-86box.txt`). The emulator's are
  black (#4748).
- **The printer.** Into the LaserJet: a section before `StartPage` gives
  back 1, as outside a job ("edge printer from 8-bit section before
  StartPage rop CC0020: 4x6 1/0"), a bitmap of GDI's what it gives on a
  page; sections of 1, 24 and 32 bits give back what the 8-bit one does,
  and so do NOTSRCCOPY, SRCAND and SRCPAINT from a monochrome bitmap and
  NOTSRCCOPY from the section; a window, the screen and a display DC
  give back 0 ("edge printer from a window rop CC0020: 4x6 0/87"); blits
  into its information context give back 0 ("edge printer from mono into
  the IC rop CC0020: 4x6 0/0"). Win16's blits into it, from `PRN16.EXE`
  (`prn16.c`, Open Watcom's `wcl`), which `EDGE.EXE` runs, give back
  on a page what Win32's do, on both cards ("prn16 StartDoc 1 StartPage
  1", "prn16 mono to the printer: 4x6 4 4x4 5 5x5 5 5x6 0 4x7 1 4x5 0
  8x9 1; BitBlt 4x5 0"). In the `-run2` logs `prn16.c` called
  `StartPage` inside the `wsprintf` that also called `StartDoc`, which
  ran it first and failed ("prn16 StartDoc 1 StartPage -1"): the same
  answers in a job with no page. `WRAP2.EXE` prints a
  page with one blit from a window, the screen and a display DC: each
  gives back 0 and leaves error 87 in a new DC, and the page has the
  blit ("wrap2 page from a window: 0 err 87, file 47655 bytes" against
  "from nothing: -1 err 0, file 47 bytes"). `PRNWIN.EXE` (`prnwin.c`;
  `results-prnwin-win98se-86box.txt`,
  `results-prnwin-trio64-win98se-86box.txt`) blits once into each new
  printer DC: from a window, the screen and a display DC every blit
  gives back 0 with error 87, mirrored too, but 1 where the target has
  no size (still 87) or the source has none (no error); a section
  mirrored gives back 1 with error 87.
- **Other desktops.** On the 8-, 24- and 32-bit desktops the answers
  are the 16-bit desktop's ("edge depth 24 8-bit section to a window:
  4x6 5 4x4 5 ... 4x5 12").

`MIRR.EXE` (`mirr.c`; `results-mirr-win98se-86box.txt`,
`results-mirr-trio64-win98se-86box.txt`) blits with the target's and
the source's sizes negative the same way, which doesn't mirror: those
are taken as their sizes ("mirr mono to mono: -4x6 from -4x5 4/0"),
between bitmaps of GDI's, two sections and into the printer, but from
a section into a bitmap of GDI's, a window or the printer they give
back 1 ("mirr 8-bit section to screen-format: -4x6 from -4x5 1/0"
against "4x6 from 4x5 5/0"), into the printer with error 87.

`MORE.EXE` (`more.c`, Open Watcom's `wcl386`;
`results-more-win98se-86box.txt` on the S3 ViRGE,
`results-more-trio64-win98se-86box.txt` on the S3 Trio64
(`--set Video.gfxcard=s3_trio64_pci`), the same line for line) runs the
cases evidence pass 26 found unprobed. Each blit into the LaserJet is
made in a new printer DC:

- **Off a page.** With no document, before `StartPage`, after Windows
  3.0's `Escape(STARTDOC)`, between `EndPage` and the next `StartPage`
  and after `EndDoc`, the answers are those before `StartPage`: from a
  monochrome bitmap as on a page, from a section 1, from a window or a
  display DC 0. None leaves error 87 ("more printer before StartPage
  from a window: 4x6 from 4x5 0/0", "from 8-bit section: ... -4x6 from
  4x5 1/0"), where on a page they do ("edge printer from a window rop
  CC0020: 4x6 0/87"). The emulator leaves 87 only on a page
  (`draw::blit_answer`), and from a mirrored section the Canon's error
  2306 on a page and off one ("PRNCOL.EXE", below).
- **The driver's faults.** Between `EndPage` and the next `StartPage`,
  the LaserJet's driver faults ("This program has performed an illegal
  operation") in a stretch from a monochrome bitmap to 8x9, or mirrored
  one way, in a mirrored stretch from a section, and in `PatBlt` from
  any of them. `MORE.EXE` runs those states' cases in a copy of itself
  (`MORE.EXE c STATE SOURCE CASE`), stops a copy that hasn't ended in
  15 seconds, and logs "fault" ("more printer after EndPage from mono:
  ... 8x9 from 4x5 fault"). The first version, which ran every case in
  one process, stopped at the first fault, which is why it gave no log.
  The emulator answers those blits as it does off a page; a program
  that makes them on Windows 98 SE ends there (#4792).
- **Mappings.** The answers go by the sizes in device units: a mapping
  that flips one axis mirrors the blit, and one that scales stretches
  it, into a memory DC and the printer alike, and so does a flipping
  mapping of the source ("more mapped mono to mono target y flipped:
  4x6 from 4x5 1/0", "8-bit section to screen-format target scaled 2:
  4x6 from 4x5 5/0 ...; BitBlt 4x5 5/0", "8-bit section to the printer
  source y flipped: 4x6 from 4x5 1/87"). On the LaserJet's page in
  MM_LOENGLISH (y up, three dots a unit) every blit from a monochrome
  bitmap is a stretch other than by one pixel and gives back 1, and
  from a section a logical height of -6 is a stretch down ("more
  printer y-up page from 8-bit section: ... 4x-6 from 4x5 5/0"), which
  only a scale other than 1 gives. The emulator went by logical sizes,
  and set the printer's mapping modes for the screen's 96 dots an inch;
  it goes by device units now (`draw::device_rect`), and a printer DC's
  mapping modes take the printer's dots an inch (`dc::extents_of`).
- **The information context.** Every blit gives back 0 without an
  error, from windows and display DCs too, and `PatBlt` 1, but 0 in the
  one case made while the probe held a window's DC from `GetDC` ("more
  printer the IC from a window: ...; PatBlt 0/0"), on both cards, for
  no reason the logs settle (#4792). The emulator gives 1.
- **Negative sizes the same way.** From the screen, between 24-bit
  sections and through NOTSRCCOPY they count as their sizes, as `MIRR`
  found, but from a 24-bit section into a monochrome bitmap and back 1
  ("more negative mono to mono: 4x6 from 4x5 4 9A68069B not 4 -4x6 from
  -4x5 4 00000000 not 4", "24-bit section to mono: 4x6 from 4x5 1"; the
  hex is a sum of the target's top-left 10 by 10 pixels, after a copy
  from a source with one white pixel). The emulator gives the same
  answers and sums. With the target black and the white pixel off the
  negative cases' columns, a sum of 0 doesn't show what drew:
  `PASS.EXE`'s "negative" lines do (below).
- **`PatBlt` past 16 bits.** It keeps 16 bits of each coordinate and
  size, as `BitBlt` does ("more PatBlt at 65534: 1 row
  0011111111111111", "width 65539: 1 row 0001111111111111"). The
  emulator kept 32 (a `PatBlt` at 65534 drew nothing); it keeps 16 now
  (`draw::pat_blt_api`).

`MORE.EXE` also names each case in `C:\EMFPRB\MOREP.TXT` before it runs
it, so a run that stops shows where.

`ERRS.EXE` (`errs.c`; `results-errs-win98se-86box.txt`,
`results-errs-trio64-win98se-86box.txt`, the same on both cards) logs
the error each of a series of blits leaves on new DCs of each pair of
kinds, and on two printer pages. Windows 98 SE leaves error 87 after
many blits that succeed, depending on the kinds and on the DC's earlier
blits ("errs mono to mono first T: T1/0 G1/0 S1/0 H1/0 T1/87"); the
emulator leaves none (#4669). Their answers are the emulator's.

The emulator gives the same answers as Windows for all of these probes,
but for `MORE.EXE`'s faults and its one `PatBlt` into the information
context (#4792), and the error a mirrored section leaves in the
LaserJet, where it follows the Canon ("PRNCOL.EXE"). The errors differ
where #4669 says, the pixels read past a bitmap's edge where #4748 says,
and `WRAP2.EXE`'s page files aren't written: the emulator's printer
sends its pages to its own output (the `[printer]` settings), not to the
DOCINFO's file.

## PRNCOL.EXE: blits into a colour printer

The emulator's printer has 24 bits, and the LaserJet, whose answers the
probes above logged, 1 bit and 1 plane. `PRNCOL.EXE` (`prncol.c`,
MinGW-w64; `results-prncol-win98se-86box.txt` on the S3 ViRGE,
`results-prncol-trio64-win98se-86box.txt` on the S3 Trio64, the same
answers line for line) installs the Canon Bubble-Jet BJC-4000 as
`emfprb.c`'s `colour_printer` does ("printer "Colour probe printer" DC
1 caps: technology 2 bits 1 planes 3"), from Windows 98 SE's own
`CANON800.DRV`, `DMCOLOR.DLL`, `UNIDRV.DLL`, `UNIDRV.HLP` and
`ICONLIB.DLL`, which aren't part of this folder, and makes `MORE.EXE`'s
printer cases and `PRNROWS.EXE`'s sizes into it from a monochrome
bitmap, a bitmap of the screen's format, an 8-bit section, a window,
the screen and a display DC, each blit in a new printer DC: with no
document, before `StartPage`, on a page (each blit a job of its own,
printed to a file whose size and sum it logs against a blank page's),
between pages, after `EndDoc`, after `Escape(STARTDOC)`, on a page in
`MM_LOENGLISH` and into its information context. The states between
pages, after `EndDoc` and after `Escape(STARTDOC)` run in copies of the
probe, as in `MORE.EXE`, with `SetErrorMode(SEM_NOGPFAULTERRORBOX)`:
without it the first fault put up Windows 98's system-modal "An error
has occurred in your program" box, which stopped the run.

Every value the Canon gives back is the LaserJet's: from a monochrome
bitmap or one of the screen's format the same as between two such
bitmaps but 0 at its size and one pixel larger both ways ("prncol on a
page from mono: ... 5x6 from 4x5 0/0 184 87AA7ADC ... 4x5 from 4x5 0/0
160 D6D4CC00", against the blank page's "64 bytes sum 97413D6C": they
draw), from a section its rows on a page and 1 off one, from a window,
the screen or a display DC 0, with error 87 on a page, and into the
information context 0. The errors differ in one case: a section
mirrored, or with both sizes negative, leaves error 2306 in every state
but the information context ("prncol no document from 8-bit section:
... -4x6 from 4x5 1/2306 4x-6 from 4x5 1/2306 -4x6 from -4x5 1/2306",
"prncol on a page from 8-bit section: ... -4x6 from 4x5 1/2306 178
956E848E"), where the LaserJet leaves 87 on a page and none off one;
on the y-up page, where a positive logical height is negative in
device units, every blit of a size from a section but the one turned
back upright leaves 2306 ("prncol on a y-up page from 8-bit section:
4x6 from 4x5 1/2306 ... 4x-6 from 4x5 5/0"). The emulator follows the
Canon, a colour printer as its own is, so it leaves 2306 there
(`draw::PRINTER_DIB_ERROR`); the tests replay these logs
(`prncol_blits_give_back_what_the_canon_does`) and `MORE.EXE`'s for the
other cases, with 2306 for its sections' 87 under a mapping.

Between pages the Canon's driver faults, as the LaserJet's does, in a
stretch from a monochrome bitmap or one of the screen's format that
grows by two pixels or more one way (4x7, 6x5 and 8x9 from 4x5) or is
mirrored one way, and in a stretch from a section that is mirrored or
has both sizes negative ("prncol after EndPage from mono: ... 4x7 from
4x5 fault"). After `EndDoc` and
`Escape(STARTDOC)` it doesn't fault. The emulator answers those blits
as off a page (#4792). Run on the emulator, where it prints to the
emulator's own printer, `PRNCOL.EXE` logs the Canon's answers and
errors in every other case.

## Skipper & Skito's own pages

`EMFPLAY.EXE` (`emfplay.c`) plays each metafile in a folder on a white
24-bit DIB at 100 dots per inch of its frame, logs what
`PlayEnhMetaFile` returns, and plays it again record by record where
`EnumEnhMetaFile` is there, listing the records that fail (the
emulator has no `EnumEnhMetaFile` yet, #4620). Played on
the game's 70 metafiles (`PRINT\D\*.emf`) on Windows 98 SE in 86Box,
all 70 returned 1 with no error and no record failed
(`results-emfplay-win98se-86box.txt`, which holds the files' names and
sizes and nothing of their content).

## The emulator against Windows 98 SE

`tools/guest_probe.py --rust-dos` runs the same probe on the built-in
Windows 98 SE. Its log matches this one except where the emulator's GDI
draws differently from before #4241, or where Windows 98 SE gave no
answer to go by:

- a pixel more or less at the edges of a Bézier curve, stroked path and
  wide-pen line (#4571);
- `WidenPath`'s outline: the emulator's points are its own (200 for a
  line where Windows 98 SE has 8), and the pixels it fills are within
  2% of Windows' in half the cases, its box the same in 64 of 94, but a
  slanted line 1 wide fills 90 pixels against 60, and a 10 wide line
  from 10,10 to 60,60 823 against 764 (#4622);
- turned text (escapement), which the emulator draws level, and text
  stretched unevenly or made wider, about a pixel off (#4572);
- the right edge of a rectangle under `MM_ANISOTROPIC` without extents
  on a reference device 600 mm wide, a pixel further right (#4573);
- the eight `StretchBlt` shrinks across between bitmaps of the
  screen's format, which the S3 ViRGE's and S3 Trio64's display
  drivers pick their own way, and the values the ViRGE's 16-bit
  bitmaps give back, the "gradient icon" line's too (#4615, #4626);
- icons and bitmaps that `LoadImage`, `CopyImage` and `DrawIconEx` make
  at another size, which the emulator makes by dropping rows and
  columns where Windows 98 SE averages them, on the 24- and 32-bit
  desktops blending the neighbours (#4574);
- which sizes of elliptic and round-rectangle regions can't be made, and
  their sizes past 16 bits (#4616), and a rectangle `OffsetRgn` wraps
  inside out, which the emulator's region drops (#4623);
- `StretchDIBits` to a destination stretched too far or past 16 bits,
  which Windows 98 SE refuses and the emulator draws, and the row a
  mirrored shrink of 2 rows to 1 shows ("8 by 65535") (#4617);
- a square under a viewport origin of 32767 (#4618);
- `IsClipboardFormatAvailable`'s TRUE, 142 on Windows 98 SE, and
  `SetRectRgn`'s, such as 1740, where the emulator gives 1: the
  Platform SDK promises only a value that isn't 0;
- the records of a bad size, `SetEnhMetaFileBits` of fewer bytes than a
  header and the header without a buffer, which Windows 98 SE answers
  differently from run to run (above);
- `GetStockObject(9)`, a pen on Windows 98 SE and 0 in the emulator
  (#4636);
- the `SETDIBITSTODEVICE` record of 600 by 32000 pixels, which Windows
  98 SE didn't come back from: the emulator draws nothing and plays on,
  as for a smaller one;
- the first stretch into the probe's own DC, the first
  `SetDIBitsToDevice` of rows above its band ("API SetDIBitsToDevice
  bottom-up, ys 6 cy 2 start 0 lines 4"), and the few new DCs whose
  first stretch left error 87 on Windows 98 SE where the emulator
  leaves none ("The first `StretchDIBits` into a memory DC", above;
  #4669);
- a blit from a deleted DC whose number a live window holds, which the
  emulator takes as the window's and doesn't count; what Windows 98 SE
  does when the two share a number wasn't probed (#4673);
- a blit from a printer DC into a memory DC made compatible with the
  printer: the `BitBlt` and the mirrored `StretchBlt` return 0 in the
  emulator, and the mirrored one counts, where Windows 98 SE returns 1
  and doesn't count (#4674); and a blit from such a DC after it was
  deleted, which the emulator counts ("rule19", #4674);
- the pixels past a bitmap's edges that a stretch from a DIB section,
  or a copy from a bitmap of GDI's running back down a column, reads:
  black in the emulator, what earlier calls left there on Windows 98
  SE ("rule6", "rule7", "rule10" to "rule13", "rule20", #4748);
- `GetPixel` and `SetPixel` on a memory DC's own 1 by 1 bitmap, which
  fail on Windows 98 SE on all but the first such DC, and the copies
  read through them ("stock", "gaps ... not selected", #4749);
- stretches by one pixel from a bitmap of the screen's format into a
  monochrome one, which the display driver draws its own way ("rule24
  screen-format to mono", "rule28", "rule29", #4681).

The `EMFPRBN` probes and the new `EMFPRBK.EXE` run match on both
cards but for those last four, and the runs `repeats` counts.

`EMFPRBD.EXE` matches on the 16- and 8-bit desktops but for the 16-bit
bitmaps' values, `SetPixel`'s colours on the 8-bit desktop
(#4624), the eight `StretchBlt` shrinks, `DrawDibDraw` of a top-down
DIB (#4635), `GetStockObject(9)`, the first `SetDIBitsToDevice` above
the band into the probe's own DC, the Trio64's DIBs of 16 bits on its
16-bit desktop (above), the Cinepak frame, which the emulator draws
where Windows 98 SE's DrawDibDraw returned 0 (#4654), and the answers that vary from run to run, and on the 32-bit desktop of the S3 Trio64 but for
the icons and bitmaps `LoadImage` and `CopyImage` make at another size
(#4574), `DrawDibDraw` of a top-down DIB and the eight `StretchBlt`
shrinks. With the S3 ViRGE as its card (`machine=svga_s3virge`), the
emulator's 24-bit desktop matches but for those icons and bitmaps,
`DrawDibDraw` of a top-down DIB and the Cinepak frame (all 52 lines
between bitmaps of the screen's format there, and the Trio64's on 32
bits, are a test, `a_shrink_between_bitmaps_merges_on_the_24_bit_desktop`). `EMFPRBP.EXE` runs on the emulator's own printer, which
has no `AddPrinterDriverA` and prints in colour to a PDF rather than
to the file `StartDoc` names; on it the DIB calls and records leave
the same errors as on Windows 98 SE's LaserJet, and its blits return,
draw and count as the LaserJet's do, line for line but for the memory
DC compatible with the printer (#4674); its pages go to the PDF, so the
"printer page with" lines find no file. Without
`AddPrinterDriverA` the probe can't install the Canon there, so its
part blits from no DC: those lines read "its DC 0", or 0 with error
6, and its pixels are the targets' own. Apart
from that, the printer's caps and `EndPage`'s value (1237 there, 1
here, both success), it differs in `GetPixel` on the printer, which
gives white where Windows 98 SE gives `CLR_INVALID` (#4625), in
`RealizePalette`'s counts (#4619), and in which desktops
`ChangeDisplaySettings` gives: on its default card 32 bits, not 24;
on the S3 ViRGE 24, where the probe's 24-bit pass matches but for the
compatible DC and the run that read ones (above).

None of the game's metafiles has turned text.

## GALA.EXE: Galapagos' paused window and caption icon

`gala.c` checks two things Galapagos (`fixtures/galapagos`) draws
differently on this branch than on main, on a 16-bit desktop
(`ChangeDisplaySettings` from the image's 8 bits). Its logs,
`results-gala-win98se-86box.txt` (S3 ViRGE) and
`results-gala-trio64-win98se-86box.txt` (S3 Trio64), are the same but
for the caption's colours, which on the Trio64 are an inactive
window's.

- The paused window: `StretchBlt` of a 320 by 200 bitmap of the
  screen's format to 634 by 436 in `COLORONCOLOR`, through `SRCCOPY`
  and through `MERGECOPY` with a white brush, into a bitmap of the
  screen's format and into a window. Each source column, then each
  row, has its own colour (3 bits each of red, green and blue, in the
  middle of their steps, so that 15- and 16-bit pixels keep them), and
  the log gives the source column each target column shows ("gala
  bitmap SRCCOPY columns: 1 0 0 1 1 2 2 3 3 ...", the 1 first being
  `StretchBlt`'s answer) and the source row each target row shows.
  The emulator picks the same columns and rows in all eight lines:
  `draw::picked`'s rule holds at these sizes too, past the 1 to 60
  the sweeps fitted. `gala_stretch_picks_what_windows_98_does` replays
  the bitmap lines.
- The caption icon: a window whose class (`RegisterClassA`) has only a
  32 by 32 icon, opaque, its left half in columns black and white by
  turns, its right half in rows. Its caption's corner, read with
  `GetWindowDC` and `GetPixel`, logs each grey pixel as its level's
  top hex digit. Windows 98 SE draws the small icon averaged: the left
  half grey 8x in every row, the right half grey 8x in every row but
  the first, which is white ("gala caption row  5:
  EFCC..88888888FFFFFFFF...."). The emulator drops rows and columns
  there, so both halves come out white. `DrawIconEx` of the same icon
  at 16 by 16 into a bitmap is white everywhere on Windows and in the
  emulator: `DrawIconEx` drops rows and columns, the caption doesn't.
  This is the averaging #4574 describes for `CopyImage`.

## PASS.EXE: the cases of evidence pass 27

`pass.c` (MinGW-w64, `build.sh`; `results-pass-win98se-86box.txt` on
the S3 ViRGE at 16 bits, the second of two runs, which differed only in
the OFSTRUCT's reserved words) installs the HP LaserJet Series II and the
Canon Bubble-Jet BJC-4000 as `emfprb.c` does, and logs the cases evidence
pass 27 found unprobed. Where it calls `SetLastError(0xDEADBEEF)` first,
"DEADBEEF" in the log means the call left the error as it was.

- **Mapping modes.** On the screen and a memory DC a metric or English
  mode sets the window to the mode's units of an inch, its height
  negative, and the viewport to LOGPIXELSX by LOGPIXELSY ("map the
  screen lometric: set 1 window 254,-254 viewport 96,96"). On both
  printers the viewport's height is negative instead, and the viewport
  is the printer's LOGPIXELSX, not HORZSIZE and HORZRES ("map printer
  "Probe printer" caps: horzsize 203 vertsize 269 horzres 2400 vertres
  3175 logpixels 300,300", "lometric: set 1 window 254,254 viewport
  300,-300 1000,1000 to 1181,-1181"; the Canon's "viewport 360,-360").
  `MM_ISOTROPIC` from `MM_TEXT` takes `MM_LOMETRIC`'s extents and
  `MM_ANISOTROPIC` keeps the extents it finds, on every DC. The
  emulator's printer had the screen's signs; it has the printers' now
  (`dc::extents_of`, `a_printers_mapping_modes_have_windows_98s_extents`).
- **The first stretch after a failing call.** Into a new memory DC
  holding a 24-bit section, a StretchDIBits that fails (a header with a
  biSize of 0, an RLE8 DIB without a size, bits at NULL: each -1 with
  error 87), one off the surface, one at x 70000 and a STRETCHDIBITS
  record whose header's biSize is 0 leave the DC's first stretch for the
  next call, which leaves no error ("first after a bad header: -1 err
  00000057, then 5 by 2 2 err DEADBEEF, again 2 err 00000057"). One at
  y 32767, 4 high, which reaches over the surface past -32768, uses it
  up, as a stretch that draws and a good record do ("first after at y
  32767, 4 high: 2 err DEADBEEF, then 5 by 2 2 err 00000057"). The
  emulator did so, but faulted in the program for bits at NULL,
  returned 0 for the bad header, left no error for the RLE8 DIB, and
  failed the bad record with error 87; it does what 98 SE does now.
- **Negative sizes.** A source of distinct colours, 24-bit to 24-bit,
  shows which pixels each stretch reads: at x 5, -4 wide, columns 2 to
  5; at y 6, -5 high, rows 2 to 6, the target's from x 8, -4 wide,
  columns 5 to 8, mirrored both ways so that it reads them in order
  ("negative unique -4x6 from -4x5: 4 ..........21314151.."). A black
  source with a white column and row, onto white and onto black,
  through SRCCOPY and NOTSRCCOPY, between monochrome bitmaps and
  24-bit sections, draws the same columns and rows. The emulator's
  `draw::span` gives these pixels.
- **ExtCreatePen.** Pattern, DIB pattern, hatched and hollow brushes,
  cosmetic or geometric, give no pen and leave the error as it was, as
  do PS_USERSTYLE with or without its array, PS_ALTERNATE, style 9 and a
  width of -3 ("extpen geometric dibpatternpt: no pen, err DEADBEEF").
  A style count of 2 without an array for PS_SOLID makes a pen. The
  emulator does the same.
- **EXTCREATEPEN records.** 98 SE's recorder writes an `ExtCreatePen`
  pen, geometric or cosmetic, as a CREATEPEN ("recorded ExtCreatePen
  geometric solid 5: 180 bytes, types 1 27 38 37 54 14"). Played, after
  a red pen was selected, a geometric PS_SOLID EXTCREATEPEN 5 wide and
  blue draws a black line a pixel wide; a cosmetic solid one, dashed
  ones and PS_NULL ones, geometric or cosmetic, draw nothing on the
  white target ("EXTCREATEPEN record cosmetic solid: ... column 50 from
  y 40 ....................."). The emulator drew all of them black; it
  draws a geometric solid one black and the others as PS_NULL now
  (`emf.rs`, record 95). Every record was blue with its brush fields
  zeroed, and played 1:1, where a black pen 0 and 1 logical unit wide
  draw the same; the emulator's is 0 wide. Other colours, widths,
  styles and brushes, the black pen's width, and whether "nothing" is
  white weren't probed (#4792).
- **OpenFile(OF_DELETE) of an open metafile's file** returns 52, where
  `EMFPRB.EXE` got 16, with error 5, and fills the OFSTRUCT: cBytes 136,
  nErrCode 5 and the path ("OpenFile OF_DELETE while a handle has it:
  52 err 00000005 cBytes 136 fFixedDisk 223 nErrCode 5"). fFixedDisk
  held another value for a file it deleted ("fFixedDisk 64"), and the
  reserved words changed between runs. The emulator returns 16 and now
  puts nErrCode 5.
- **DeleteFile after EmptyClipboard** of a metafile from that file
  succeeds and leaves the error as it was ("file after EmptyClipboard,
  DeleteFile: 1 err 0"). `EMFPRB.EXE`'s "1 err 87" then comes from
  another call: its `put` also calls `GetEnhMetaFileBits` of the
  deleted metafile, which GCC's code evaluates before `GetLastError`
  (arguments right to left), and which leaves 87 in the emulator too.
  That 98 SE's `GetEnhMetaFileBits` leaves 87 there wasn't logged.
- **CreatePen's styles 7 and up.** A pen of PS_USERSTYLE, PS_ALTERNATE
  or style 9, 10 or 15, 3 wide, draws nothing ("CreatePen style 7 width
  3: pen 1 rows 3 to 5 ..."). 1 wide, on white with a white background,
  they draw nothing visible, as a pen that draws only its gaps would,
  so that settles nothing. The emulator drew them as PS_SOLID; it draws
  them as PS_NULL now, at every width (#4792).

`pass_exes_lines_replay_as_on_windows_98` replays the lines but the
printers', the recorder's and the files', and
`a_printers_mapping_modes_have_windows_98s_extents` the printers' at
the emulator's dots an inch. Run on the emulator, `PASS.EXE` logs the
same lines but for its own printer's (at its 300 dots an inch, the
LaserJet's extents), the recorder, which the emulator doesn't have yet
(#4197), `OpenFile`'s return and fFixedDisk, and a PS_DOT line 1 wide,
a control, whose dots are 4 pixels long on 98 SE and 3 in the emulator
(#4812).

## Cases no probe has run

The evidence passes on #4509 found cases its blit rules reach that no
probe here ran, such as other ROPs, other desktops, other mapping modes
and the emulator's own callers. The emulator does there what the rules
give. #4792 lists them, with the LaserJet's faults and its
information context's `PatBlt` above.

The S3 Trio64 runs of `EDGE.EXE` and `MORE.EXE` boot a copy of the
image on which Windows 98 SE had found the Trio64 and installed its
driver in one earlier boot, stopped at its "restart your computer"
question, with `AutoScan=0` in `MSDOS.SYS` so that the next boot doesn't
stop in ScanDisk.
