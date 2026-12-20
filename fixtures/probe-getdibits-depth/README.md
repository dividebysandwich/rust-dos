# GetDIBits of a 16-bit display's bitmap at 8, 4 and 1 bits

Probes of what GetDIBits gives on Windows 98 SE when it reads a bitmap
of a 16-bit (5:6:5) display back at 8, 4 or 1 bits a pixel: the colour
table it writes, the index of each pixel and the header's
`biSizeImage`. The built-in GDI's `high_color_table` and
`high_color_index` (`src/win32/gdi32/bitmap.rs`) follow them, and
`src/win32/gdi32/get_bits_tests.rs` checks them (#4726). The probes
make their bitmaps from numbers. No game's data is in them.

## The probes

- `gdb.c` (`GDB16.EXE`, `GDB32.EXE`, log `GDB.LOG`) makes a 16x1
  CreateCompatibleBitmap of the screen, sets it with SetDIBits from an
  8-bit DIB of 16 test colours, and reads it back at 8, 4 and 1 bits,
  with the screen DC's default palette and again with a logical
  palette of 256 colours selected (RealizePalette realizes nothing at
  16 bits: it returned 0). It logs the bits GetBitmapBits gives, each
  table and each pixel's index. Each call presets `biSizeImage`,
  `biClrUsed`, `biClrImportant` and both resolutions to markers, and
  the log gives what they hold after it. The Win32 build then makes
  the M lines: a monochrome CreateBitmap, a bitmap compatible with the
  screen, CreateBitmaps of 4, 8, 24 and 32 bits, an 8-bit DIB section
  and a 32-bit BI_BITFIELDS section with Wine's masks (0000FF, 00FF00,
  FF0000), each 16x2 and read at every depth with both usages, top
  down and bottom up, without and with the bits, `biClrUsed` 1, 5555
  or 0 (a zeroed header). The Z lines read each one as Wine's
  bitmap.c:1999 does: a call with `biBitCount` 0, then one with the
  bits and that header. The Y lines repeat the first call with
  `biClrUsed` 5555, and the V4 lines read each bitmap at 8, 24 and 32
  bits with a 108-byte BITMAPV4HEADER whose later fields hold CD
  bytes. The Win16 build starts the Win32 one, which
  adds its part and the line `done`.
- `full.c` (`FULL.EXE`, log `FULL.LOG`) makes a 256x256 compatible
  bitmap, sets pixel (x, y) to the value y * 256 + x with
  SetBitmapBits, so that it holds every value a pixel can have, and
  reads it back at 8, 4 and 1 bits, top down (`F8.BIN`, `F4.BIN`,
  `F1.BIN`), each depth once without the bits too. `biSizeImage` is
  set to AAAA before each call and logged after it. It then reads the
  bitmap with DIB_PAL_COLORS at 8, 4 and 1 bits (`P8.BIN`, `P4.BIN`,
  `P1.BIN`), logging every word of each table: with the memory DC's
  default palette (P lines), through the screen's DC (D), and with a
  logical palette of 256 colours selected in the memory DC (Q), then
  realized (R). Entries 200 to 215 of that palette repeat 40 to 55. The
  G lines read it with DIB_RGB_COLORS with that palette realized. The U
  lines read it at each depth with both usages, without and with the
  bits, with `biClrUsed` preset to 1 and to 5555 and the header's other
  fields that GetDIBits could write preset to markers; the V lines do
  the same for 64x64 bitmaps of other kinds (a monochrome bitmap, DIB
  sections of 1, 4, 8, 16, 24 and 32 bits with BI_RGB and of 16 and 32
  bits with BI_BITFIELDS, and one compatible with the screen) at 8, 4,
  1, 16, 24 and 32 bits, and at 16 and 32 bits with BI_BITFIELDS (16f,
  32f). These calls fill the table with CD bytes first and log how
  many entries were written. It reads the bitmap with a
  BITMAPCOREHEADER (`K8.BIN`) and for scan lines 10 to 29, bottom up
  (`S8.BIN`). A 512x256 bitmap holds each value in an even and an odd
  column (`C8.BIN`, `C4.BIN`, `C1.BIN`), and a CreateBitmap of 16 bits
  a pixel holds what the first one does (`B8.BIN`). At a depth other
  than 16 bits it makes only the V lines.
- `check.py PREFIX` checks every pixel of those files against the
  rules below, prints the hashes that `get_bits_tests.rs` compares the
  built-in GDI's output with, and checks that P8, P4, P1, K8, S8 and
  B8 give F's indices. It checks each DIB_PAL_COLORS word in the log
  against the palette's nearest entry, and the header fields of the G,
  U and V lines. Without the files of indices it checks only the log.

`build.sh` builds them with Open Watcom, with probe-gdi-upload's
`depth.c` as `DEPTH8.EXE` to `DEPTH32.EXE`, which set the desktop to
that depth first. It uses the Linux binaries; on Windows, run the
same `wcl386` commands from `binnt64`, with `INCLUDE` separated by
semicolons.

## Running them

    RUST_DOS_86BOX=86Box python run_board.py NAME MACHINE BPP [full]

`run_board.py` copies an 86Box machine with Windows 98 SE installed,
puts the probe and `DEPTH<BPP>.EXE` on the copy's disk, starts it from
`WIN.INI`'s `run=`, waits for the log's `done`, and writes it to
`results/NAME.txt`. With `full` it runs `FULL.EXE` and copies its
files of indices next to the copy, as `NAME-F8.BIN` and so on. The
files in `results/` are those of the run below: indices Windows
computed from the probe's own numbers.

## Results

`results/gdb-486-trio64-16.txt` and `results/full-486-trio64-16*`:
86Box's 486DX2-66 with an S3 Trio64 and Windows' own S3 driver, at
640x480 in 16 bits (5:6:5). Both palettes, and both builds of
`gdb.c`, gave the same tables and indices. GetBitmapBits gave back all
65,536 values `full.c` set. `results/full-486-trio64-8.txt` is
`full.c` on the same machine at 640x480 in 8 bits, and
`results/full-486-trio64-32.txt` in 32 bits, which make only the V
lines; their h is a bitmap of that display. The Trio64's driver has no
24-bit mode: ChangeDisplaySettings returned -2 (DISP_CHANGE_BADMODE).

- **The header:** with the bits, `biSizeImage` came back as the
  caller set it (AAAA) at every depth. Without the bits it came back
  as the image's size. `biClrUsed`, `biClrImportant`,
  `biXPelsPerMeter` and `biYPelsPerMeter` came back as set in every
  call, with the bits and without, with either usage, `biClrUsed` at 1
  or 5555 (U lines). The V lines gave the same for every other kind of
  bitmap at every depth, with either usage, at 8, 16 and 32 bits, and
  Windows wrote the depth's whole table (256, 16 or 2 entries, none
  above 8 bits, the three masks with BI_BITFIELDS) whatever
  `biClrUsed` held. With a zeroed header (`mark=0`: `biClrUsed` and
  `biSizeImage` 0), `biSizeImage` stayed 0 in the calls with the bits.
  gdb.c's calls, Win16 and Win32, left the header's markers as set
  too. Its M lines (`results/gdb-486-trio64-16.txt` and `-32.txt`)
  gave the same for the monochrome, display and DIB section bitmaps,
  bottom up as well as top down, and with DIB_PAL_COLORS above 8 bits,
  where no table is written. A call with `biBitCount` 0 (Z lines)
  filled in the depth, BI_BITFIELDS for a 16 or 32-bit display bitmap,
  and the image's size, zeroed `biClrUsed` (5555 in the Y lines) and
  the resolutions, and left `biClrImportant` as set. With a
  BITMAPV4HEADER (V4 lines) the first 40 bytes came back as with a
  BITMAPINFOHEADER, the fields after them as set, and the table
  followed the whole header.
- **What Windows refused:** the BI_BITFIELDS section with Wine's masks
  (`Mf none`, #4766). Every GetDIBits of a CreateBitmap whose depth is
  neither 1 nor the display's failed with the header left as set
  (#4778). In the Win16 build the M matrix stopped returning at the
  monochrome bitmap's first read at 4 bits, and within the display
  bitmap's reads in a run with that one only; in the Win32 build it
  stopped at an 8-bit desktop within the monochrome bitmap's reads
  (#4775). So the M lines are Win32's, at 16 and 32 bits.
- **The calls:** DIB_PAL_COLORS, a BITMAPCOREHEADER, a range of scan
  lines and a bitmap of CreateBitmap gave the same indices as the
  first call, and the core header got the 8-bit table as triples.
  With a logical palette realized, DIB_RGB_COLORS gave the same table
  and indices too (G lines).
- **DIB_PAL_COLORS:** at 8, 4 and 1 bits each word is the entry of
  the DC's palette nearest the table's colour, by the sum of squared
  differences of red, green and blue, the first of two as near: all
  256 + 16 + 2 words, with the default palette (where 76 of the 256
  colours have two such entries) and with the logical palette selected
  and realized, which gave the same words (20 with two, among them its
  repeated entries). Through the screen's DC the words were the memory
  DC's.
- **8 bits:** the table is a cube of 8 reds, 8 greens and 4 blues,
  index = R * 32 + G * 4 + B, with red and green at 00 20 40 60 80 A0
  C0 FF and blue at 00 40 80 FF. A pixel's index is the top 3 bits of
  its stored red and green and the top 2 of its blue, for all 65,536
  values. NFL Football's magenta FC54FC, stored as FA9F, gives 235,
  FF40FF.
- **4 bits:** the table is 000000 800000 008000 808000 000080 800080
  008080 C0C0C0 808080 FF0000 00FF00 FFFF00 0000FF FF00FF 00FFFF
  FFFFFF, with light grey at 7 and dark grey at 8. The index doesn't
  depend on green's lowest bit. It is the entry nearest the pixel by
  the sum of squared differences, each of red, green and blue taken as
  its top 5 bits times 8, with a constant added to light grey's sum,
  and the later entry where two are as near. Any constant from 834 to
  881 gives all 65,536 indices; the code uses 850.
- **1 bit:** the table is black and white. Every pixel goes white or
  black by the rule SetDIBits uses for 5:6:5 bits into a monochrome
  bitmap (`MonoRule::Masks565`, from probe-gdi-upload's mono.c and
  inv.c): 2 x red + green's top bit + 4 x green + 2 x blue from 120
  up, green with its top bit in an even column and without it in an
  odd one. So in an even column every pixel with green's top bit set
  is white. `C1.BIN`, with each value in both columns, follows it for
  every pixel, and gdb.c's 16 pixels agree with it too.

The V lines' w, the 256x256 bitmap read with a 64x64 header, failed
at every depth (0 lines, the header as set), but for 32 bits at the
8-bit desktop (#4417). On the 8-bit desktop, the monochrome bitmap
and the display's bitmap read with DIB_PAL_COLORS at 4 or 1 bits with
`biClrUsed` 5555 failed too, where `biClrUsed` 1 and 0 succeeded
(#4767).

Only the Trio64 was probed, and the tables and indices only at 16
bits. The built-in GDI makes a 16-bit desktop's bitmaps 5:6:5 on every
card, as the Trio64's driver does (`surface::ddb_masks`), so it uses
these rules on every card. The S3 ViRGE's driver keeps its bitmaps as
5:5:5 (#4610), and wasn't probed here. The built-in GDI keeps its own
tables and indices for 24 and 32 bits and for DIB sections as the
source, which weren't probed either, and so are DIB_PAL_COLORS's words
for them (#4762).
