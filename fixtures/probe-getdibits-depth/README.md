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
  table and each pixel's index. The Win16 build starts the Win32 one,
  which adds its part and the line `done`.
- `full.c` (`FULL.EXE`, log `FULL.LOG`) makes a 256x256 compatible
  bitmap, sets pixel (x, y) to the value y * 256 + x with
  SetBitmapBits, so that it holds every value a pixel can have, and
  reads it back at 8, 4 and 1 bits, top down (`F8.BIN`, `F4.BIN`,
  `F1.BIN`), each depth once without the bits too. `biSizeImage` is
  set to AAAA before each call and logged after it. It then reads the
  bitmap at 8 bits with DIB_PAL_COLORS (`P8.BIN`, logging the table's
  first 16 words), with a BITMAPCOREHEADER (`K8.BIN`) and for scan
  lines 10 to 29, bottom up (`S8.BIN`). A 512x256 bitmap holds each
  value in an even and an odd column (`C8.BIN`, `C4.BIN`, `C1.BIN`),
  and a CreateBitmap of 16 bits a pixel holds what the first one does
  (`B8.BIN`).
- `check.py PREFIX` checks every pixel of those files against the
  rules below, prints the hashes that `get_bits_tests.rs` compares the
  built-in GDI's output with, and checks that P8, K8, S8 and B8 give
  F8's indices.

`build.sh` builds them with Open Watcom, with probe-gdi-upload's
`depth.c` as `DEPTH16.EXE`, which sets the desktop to 16 bits first.

## Running them

    RUST_DOS_86BOX=86Box python run_board.py NAME MACHINE 16 [full]

`run_board.py` copies an 86Box machine with Windows 98 SE installed,
puts the probe and `DEPTH16.EXE` on the copy's disk, starts it from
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
65,536 values `full.c` set.

- **The header:** with the bits, `biSizeImage` came back as the
  caller set it (AAAA) at every depth, and `biClrUsed` 0. Without the
  bits it came back as the image's size.
- **The calls:** DIB_PAL_COLORS, a BITMAPCOREHEADER, a range of scan
  lines and a bitmap of CreateBitmap gave the same indices as the
  first call. With DIB_PAL_COLORS the table's words were the default
  palette's entries nearest the 8-bit table's colours (0 0 4 16 0 0 4
  16 ...), and the core header got the 8-bit table as triples.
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

Only the Trio64 at 16 bits was probed. The built-in GDI makes a 16-bit
desktop's bitmaps 5:6:5 on every card, as the Trio64's driver does
(`surface::ddb_masks`), so it uses these rules on every card. The
S3 ViRGE's driver keeps its bitmaps as 5:5:5 (#4610), and wasn't
probed here. The built-in GDI keeps its own conversion for 24 and 32
bits and for DIB sections as the source, which weren't probed either.
