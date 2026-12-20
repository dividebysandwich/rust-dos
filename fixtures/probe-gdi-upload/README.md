# SetDIBits and CreateDIBitmap(CBM_INIT) on Windows 95 and 98

Probes of what SetDIBits and CreateDIBitmap(CBM_INIT) do on Windows
98 SE, and how long they take, on each CPU family rust-dos has. The
built-in GDI's cost table, `src/win32/gdi32/upload_costs.rs`, is made
from the timing logs here by `costs.py`, and its behaviour follows the
other probes' logs (#4236, #4248). Every probe builds its bitmaps from
numbers. No game's data is in them.

## The probes

- `cal.c` times calls in a loop, each case for 500 ms twice, and logs
  the least time a call took. It begins and ends with the same case, as
  a check that the machine's state didn't drift, and times a game-like
  loop (`bench`), whose passes a ms give the CPU's speed. The base build
  (`CAL16.EXE`, `CAL32.EXE`) times RLE8 codes of every kind, sizes,
  color tables, DC kinds, scan ranges, bitmap sizes, the other calls
  and every uncompressed depth into a compatible bitmap. `CALX32.EXE`
  adds RLE4, every source's sizes, new color tables, CBM_INIT and every
  target: monochrome bitmaps, CreateBitmap of each depth and DIB
  sections. `CALY32.EXE` times the DIB sections alone with a DC of
  their own each (see "The DC" below), `CALT32.EXE` DIB sections and
  DIBs of smaller color tables, of the same one, of one entry changed
  and of the same colors in reverse, `CALF32.EXE` failing calls, and
  `CALD32.EXE` and `CALS32.EXE` the base cases with checkpoints and the
  screen DC's state between them. `CALF16.EXE` times Win16's failing
  calls, and `CALM16.EXE` and `CALM32.EXE` CBM_INIT of a monochrome
  bitmap.
- `cal.c`'s `CALP16.EXE` and `CALP32.EXE` time calls of fewer lines than
  the DIB has, color tables that change between targets, and CBM_INIT
  on a DC marked by the 1-bit quirk; `CALPM32.EXE` fewer RLE lines into
  a monochrome bitmap, which can crash, and `CALY16.EXE` Win16's DIB
  sections. `CALW16.EXE`, `CALS16.EXE`, `CALV16.EXE` and `CALU16.EXE`
  are for Windows for Workgroups 3.11 (below).
- `gaps.c` (`GAPS16.EXE`, `GAPS32.EXE`, log `GAPS.LOG`) logs the last
  error, RLE codes into 1-bit sections, blits of deep colors into
  sections, what marks a DC, the largest bitmaps and top-down line counts
  from 0x8000; `ONE_BIT` (`ONEBIT32.EXE`) RLE pictures of 14 sizes into a
  monochrome bitmap, `ONE_MORE` (`ONEM32.EXE`) the line counts of 7 more
  sizes into monochrome bitmaps and 1-bit sections, as tall as the DIB and
  80 rows tall, and `ONE_TALL` (`ONEMT32.EXE`) the taller ones alone,
  sections first. `MORE_TABLES` (`GAPST32.EXE`) has the colors and blits
  alone, into 1-bit sections of white and black, the random pair the other
  way round, ffffff and 000080, and c0c0c0 and 404040, 003c00 and 0000c8,
  ff0000 and 006600, and c80000 and 006400, each either way round, and
  `SPLIT_TABLES` (`GAPSW32.EXE`) the same of ff0000 and 787878, 0000ff and
  00fa00, and ff0000 and 0000ff, each either way round. `MORE_ERRORS`
  (`GAPSE32.EXE`) logs the last error, and whether the DC was marked, for
  RLE codes of no size, 1-bit sections wider, shorter and taller than the
  DIB, no BITMAPINFO, and CreateDIBitmap's other failures. Its Win16 build
  has no blits or errors, and lists SetDIBits of deeper bits into 1-bit
  sections read back by GetPixel instead; with `MORE_TABLES`
  (`GAPST16.EXE`) it stops after those. Its full run stops in `few`
  (below).
- `depth.c` (`DEPTH8.EXE` to `DEPTH32.EXE`) sets the desktop's depth,
  then starts `C:\CAL.EXE`, the probe.
- `ret.c` logs SetDIBits' return values and the bitmap's first and
  last rows for scan ranges, line counts and bitmap sizes.
- `rows.c` gives each of a DIB's 40 rows colors of its own and logs
  the bitmap's rows after SetDIBits, so each can be traced to the DIB
  row it came from (`decode_rows.py` prints them as ranges). `MORE`
  (`ROWSM32.EXE`) adds line counts past 16 bits and RLE rows that leave
  pixels out.
- `mono.c` puts 256 colors into a monochrome bitmap from each source
  format and logs which came out white. `MORE` (`MONOM16.EXE`,
  `MONOM32.EXE`) adds RLE4, 5:6:5 masks and 1-bit tables.
- `load.c` times LoadBitmap against the calls it might make: loading
  the resource, CreateDIBitmap(CBM_INIT) and CreateCompatibleBitmap with
  SetDIBits. Its pictures, and `edge.c`'s, are `genbmp.py`'s, which
  `load.rc` builds in.
- `first.c` (`FIRST32.EXE`) times SetDIBits of all and of fewer lines,
  and PatBlt before it, into new bitmaps and used ones.
- `huge.c` (`HUGE32.EXE`) gives SetDIBits line counts from 0x8000 with
  known memory after the bits, and checks that SetDIBits still works
  after each on the same DC, a new DC and a new process.
- `inv.c` (`INV32.EXE`) puts every color of 5 bits a channel into 8-,
  4- and 1-bit DIB sections of eight color tables and logs the entries
  they get, from 16- (5:5:5 and 5:6:5), 24- and 32-bit bits, by
  SetDIBits, BitBlt and StretchDIBits. `MORE` (`INVM32.EXE`) does so
  for 1-bit sections of `GAPST32.EXE`'s eleven tables.
- `edge.c` (`EDGE16.EXE`, `EDGE32.EXE`) logs what the others leave
  open: line counts from 0x8000 into 1-bit bitmaps, bitmaps of another
  size than the DIB, starts past scan 0, CreateDIBitmap without a DC,
  and LoadBitmap and CreateDIBitmap on a DC that the 1-bit quirk (below)
  marked. `CLEAR` (`CLEAR32.EXE`) logs what clears that mark, RLE
  codes from scans past 0 through a marked DC and a clean one, and the
  colours 24-bit bits get in an 8-bit section.
- `modes.c` (`MODES32.EXE`) logs which bitmaps SetDIBits and memory DCs
  take as the desktop goes from 16 bits to 8 and back, and what
  CreateBitmap, CreateCompatibleBitmap, CreateDIBitmap and
  CreateDIBSection make of sizes from 0x7FFF to 0x10028.

`build.sh` builds them all with Open Watcom (`WATCOM` set to it).
`build-mingw.sh` builds `GAPST32.EXE`, `GAPSW32.EXE`, `INVM32.EXE`,
`GAPSE32.EXE`, `ONEM32.EXE`, `ONEMT32.EXE` and the depth changers with
MinGW-w64's i686 compiler instead, with `start.c` for their entry
point.

## Running them

`run98.sh NAME EXE BITS` runs `EXE.EXE` at a desktop of `BITS` bits on
`tools/guest_probe.py`'s standard machine, a Pentium II 350 (AOpen
AX6BC) with an S3 ViRGE, from the Windows 98 SE image `IMAGE`.
`run_board.py NAME FOLDER EXE BITS` runs it on another board: `FOLDER`
holds an 86Box machine with Windows 98 SE installed (`86box.cfg`, `nvr`
and the image). `PROBE_LOG` names the probe's log, `CAL.LOG` unless
set (`RET.LOG`, `ROWS.LOG`, `MONO.LOG`, `LOAD.LOG`, `HUGE.LOG`,
`EDGE.LOG`, the last also for `CLEAR32.EXE`, `INV.LOG`, `MODES.LOG`).
Both write `results/NAME.txt`. A probe needs the machine to itself (run
lock, docs/run-lock.md). For example:

```sh
IMAGE=w98se.img ./run98.sh pii350-virge-w32 CAL32 8
./run_board.py 486-trio64-w32 machines/w98-486 CAL32 8
PROBE_LOG=MONO.LOG ./run98.sh mono3-pii350-virge-w32-24 MONO32 24
```

The machines, all in 86Box 6.0 with Windows 98 SE at 640x480:

| Family | Board | CPU | Memory | Cards |
|---|---|---|---|---|
| 486 | ls486e | 486DX2-66 | 32 MB | Trio64, ViRGE |
| Pentium | p55t2p4 | Pentium 133 | 32 MB | ViRGE, Trio64 |
| Pentium MMX | p55t2p4 | Pentium MMX 233 | 32 MB | ViRGE, Trio64 |
| K6-2 | ficva503a | K6-2 300 | 64 MB | ViRGE, Trio64 |
| Pentium Pro | vs440fx | Pentium Pro 200 | 64 MB | ViRGE, Trio64 |
| Pentium II | ax6bc | Pentium II 266, 350, 450 | 128 MB | ViRGE, Trio64 |

The ViRGE's driver has no 32-bit mode and the Trio64's no 24-bit one,
so each family's 32-bit runs are on the Trio64 and its others on the
ViRGE (the 486's on the Trio64 but for 24 bits). The Pentium MMX is the
Pentium 133's board with the CPU set to a Pentium MMX at 3.5 × 66 MHz,
and the Pentium II 266 and 450 the standard machine at 4 × 66 and 4.5
× 100 MHz. The VS440FX stops at "NVRAM cleared, <ESC> to Boot" each
start: `BOOT_ESC=1` presses Escape for its first minute. The K6-2's
image needed its monitor installed once first, or the Add New Hardware
Wizard waits at each start.

## Results

The files in `results/` are named by probe, family, card, Windows
interface and depth: `pii350-virge-w32-16bpp.txt` is `CAL32.EXE` on the
Pentium II 350's ViRGE at 16 bits; `x-`, `y-` and `f2-` are
`CALX32.EXE`, `CALY32.EXE` and `CALF32.EXE`, at the depth at their end;
`w16` is `CAL16.EXE`; `w95-` is Windows 95 OSR2.5 on the standard
machine; `f16-` is `CALF16.EXE` and `m-` `CALM16.EXE` or `CALM32.EXE`;
`ret2-`, `rows-`, `rowsm-`, `mono-` to `mono3-`, `monom-`, `load-`,
`first-`, `huge2-`, `edge-`, `clear-`, `inv-` and `modes-` the other
probes', `gaps-` and `onebit-` `gaps.c`'s, `p-` `CALP16.EXE`'s or
`CALP32.EXE`'s and `t-` `CALT32.EXE`'s, `gapst-` `GAPST32.EXE`'s,
`gapsw-` `GAPSW32.EXE`'s, `gapse-` `GAPSE32.EXE`'s, `onem-`
`ONEM32.EXE`'s, `onemt-` `ONEMT32.EXE`'s and `invm-` `INVM32.EXE`'s, at
the depth at their end. The `-partial` logs are runs that ended in a
crash (below): Win16's `ret3-`, `rows-` and `edge-`, and Win32's
`clear-`.

### Time

`costs.py` fits each family's logs, in nanoseconds:

- Into a bitmap of the display's format, at each depth: RLE8 and RLE4
  as a fixed cost and costs per color table entry, line end, encoded
  pixel, run or delta, literal pixel and literal packet (`model.py`'s
  walk, which `rle_work` in `src/win32/gdi32/upload.rs` is); the
  uncompressed formats as a fixed cost and costs per line and pixel; a
  new color table, of a fixed cost and one per entry, which costs most
  at 8 bits (about 360 µs on the Pentium II, 8 ms on the 486) and
  almost nothing at 16 and more; and what CreateDIBitmap(CBM_INIT)
  takes over making the bitmap and a SetDIBits into one set before.
  That is the first SetDIBits into a new bitmap: CreateCompatibleBitmap
  and SetDIBits take as long as CBM_INIT (`load-`, 710 µs each for
  8-bit bits on the Pentium II), so rust-dos charges it there. `first.c`
  found the rest (`first-`): SetDIBits of half the lines takes half the
  extra and of one line none to speak of, a second SetDIBits none, also
  one into the same half again (`same_half_twice`), and
  on the 486 a PatBlt over a new bitmap takes it instead (665 µs), and
  the SetDIBits after it none. rust-dos doesn't charge PatBlt's
  (#4368). On the ViRGE that PatBlt was fast and the SetDIBits after
  it took 2.7 ms longer at 8 bits and 5.6 ms at 24, as if the driver
  had put the bitmap in the card's memory; rust-dos doesn't do that
  (#4410).
- Into a monochrome bitmap and DIB sections of each depth, from each
  source: a fixed cost, one per entry of the DIB's color table and one
  per pixel. These don't depend on the desktop's depth (within 2%).
- Into DIB sections of 8 and 4 bits, one per comparison of a color of
  the DIB's with one of the section's (`t-`): every call looks each of
  the DIB's colors up in the section's table, entry by entry, up to the
  equal one or through all of it. So 8-bit bits of 256 colors, none of
  them in the section's 256, take 4.6 ms on the Pentium II and 114 ms
  on the 486, and the same colors in reverse half of that. Two 8-bit
  tables that are the same it doesn't look up: 0.18 and 1.2 ms. The
  pixels of 1-, 4- and 8-bit bits cost less then too. With one entry
  of 256 changed it looks them all up.
- Uncompressed bits of more than 64 KB take a fixed cost and one per 64
  KB segment more, also for a call of fewer of their lines; a call of 0
  lines takes less than one's fixed cost, and RLE codes of 0xFFFF lines
  more than one line's (`p-`). RLE codes into 1 bit take the whole
  picture's time for any number of lines.
- A new color table costs after a conversion of another table into one
  of GDI's own bitmaps, monochrome ones too, not after one into a DIB
  section (`p-`'s `table_` cases).
- Into a bitmap of another depth than 1 or the display's, which fails,
  and calls that fail on their scan range, the bitmap's size, or line
  counts from 0x8000. Uncompressed bits of 0xFFFF lines were timed in
  a loop, and on the Pentium MMX, the K6-2, the Pentium Pro and the
  Pentium II the first call left the screen's DC failing every
  SetDIBits after it (`check_after_rgb8_linesffff` returned 0, below):
  their 0xFFFF times, and those of the cases after them, are of calls
  on that DC, and the Pentium Pro's 24-bit and RLE8 ones equal its
  check's. Only the 486's and the Pentium's are of a working DC. A
  timing of each such call on a fresh DC, with known memory after the
  bits, is open (#4597).
- CBM_INIT of a monochrome bitmap, from 1-bit bits of a black and
  white table (`m-`): a fixed cost and one per pixel, at each depth.
  The largest miss is 39 µs, the 486's 1x1 case. rust-dos charges it
  for CBM_INIT alone: it grows with the desktop's depth (279 µs at 8
  bits, 938 at 32 for 416x158 on the Pentium II), and without CBM_INIT
  the call took as long as for a bitmap of the display's format, so
  Windows seems to go through one. The first SetDIBits into
  CreateBitmap's monochrome bitmap takes what later ones do, within 3
  µs on the Pentium II and 0.3% on the 486 (`first-`).
- Win16 (`w16`, `f16-`): the Win32 time less a saving of a fixed part,
  one for an image up to 64 KB and one past it, and a part each RLE run,
  fitted per family on the relative error. Every case into GDI's bitmaps
  is within 5% in every family, most within 2%. Into DIB sections (`y-`,
  `w16`) the saving holds but for 8-bit bits of 416x158, 65,728 bytes,
  into 24- and 32-bit sections, which took 1.15 to 2.04 times Win32's
  time in every family, where their 1x1 cases saved as the others did.
  rust-dos charges that difference as a cost a pixel of 8-bit bits past
  64 KB into those sections (`win16_wide`). Only that size was timed, so
  a cost a pixel can't be told from one that begins past 64 KB, nor
  whether 8-bit bits of under 64 KB pay it (#4599). RLE codes of 416x158
  and 28 runs a row into those sections took longer than Win32's less
  the saving too: RLE4 into 24 bits 1.01 to 1.08 times Win32's time,
  RLE8 into 24 bits 1.00 to 1.06 and into 32 bits 1.02 to 1.04, in every
  family, while RLE4 into 32 bits took 0.88 to 0.98 times it; their 1x1
  cases saved as the others did. rust-dos charges the difference as a
  cost a pixel the codes draw, below 0 for RLE4 into 32 bits
  (`win16_rle`). One size and run count can't tell a cost a pixel from
  one a run (#4599). Its failing calls are measured on their own: 2.8
  µs on the Pentium II, where Win32's take 7.7 to 26 µs. CBM_INIT's
  extra is Win32's.

It writes the fits as instructions: the time by the family's `bench`
rate, in passes a ms, times the instructions rust-dos runs for a pass
of the same loop (2606.1, from its own run of `CAL32.EXE`). Within a
family the times went with the inverse of the clock (Pentium II 266,
350 and 450 within 2%), so instructions hold for any clock of it. The
divide-heavy loop makes a 486 7.6 times slower than a Pentium II.

```sh
python3 costs.py --check           # each case's measured and modelled time
python3 costs.py --rust ../../src/win32/gdi32/upload_costs.rs
```

Most cases are within a few percent of the model. The largest misses
over 200 µs are RLE8 with many short runs at 24 bits (up to 11.5% on
the Pentium Pro, 8.7% on the Pentium II), CBM_INIT's extra on the 486
(up to 325 µs either way of about 0.5 to 9 ms) and the Pentium's (90
µs), and color tables changed for each 1x1 call. Of the DIB sections,
the 486's 8-bit bits of 256 colors miss most: 0.76 ms of 55 for a
table in reverse, and 0.46 of 7.1 into a section of their first 16.
Windows 95 OSR2.5
took the base cases' times within 2%, 1x1 calls about 12% (2 to 3 µs)
less. The behaviour below wasn't probed there.

LoadBitmap (`load-`) took more than the CreateDIBitmap(CBM_INIT) it
makes in Win32: for the 416x158 RLE8 picture 9.65 against 8.21 ms on
the 486 and 975 against 764 µs on the Pentium II, and for the 8-bit
one 16.4 against 9.16 ms and 1867 against 710 µs. In Win16 it took
0.3 ms more than CBM_INIT on the 486, less than finding, loading and
locking the resource took the probe (1.15 and 5.28 ms). rust-dos
charges LoadBitmap the CreateDIBitmap it makes (#4367).

The 386 and the Pentium III weren't measured; rust-dos gives them the
486's and the Pentium II's costs (#4349). Making a bitmap (#4347) and
SetDIBitsToDevice and StretchDIBits (#4348) take time that rust-dos
doesn't charge yet. Calls of fewer lines into a 1-bit DIB section, RLE
codes of 0xFFFF lines into targets other than the display's format and
a 24-bit section, and new color tables of fewer than 256 entries into
a monochrome bitmap weren't timed, and the 64 KB segment's cost rests
on four cases of 2 and 4 segments (#4600).

### Behaviour

From `ret2-`, `rows-`, `rowsm-`, `mono*-`, `edge-` and `clear-`, the
same at each depth but where it says:

- The DIB's scan lines count from the bottom of its height at the top
  of the bitmap, for either row order, and the bits or RLE codes go on
  scan `start` onwards, the codes from their first row. A bitmap must
  be as wide as the DIB and at least as tall; a taller one gets the DIB
  in its top rows. A `start` past the last scan line fails.
- `lines` is 16 bits (65576 is 40). From 0x8000, uncompressed bits set
  nothing and SetDIBits returns 0, except that a top-down DIB from a
  `start` past 0 sets the scan lines below where `start + lines` comes
  to in 16 bits. RLE codes set their first row on scan `start` and
  SetDIBits returns `lines` as a negative number: 0x9000 returns
  -28672, 0xFFFE -2, and 0xFFFF 0; 0x8000 sets nothing and returns 0.
- RLE codes into a monochrome bitmap or a 1-bit DIB section set all their
  rows and return 1. From 0x8000 lines, or from a scan line past 0, they
  set nothing and return 0, but from scan 1 at an 8-bit desktop it
  returned 1, and from scan 2 it faulted (below). Of fewer lines than the
  picture has, they set those lines and return 1 where the DIB's rows left
  out take less than 24 bytes as a monochrome bitmap's rows of 16-bit
  words, so 22 at most: that fits every `lines:` listing of `onebit-`,
  `onem-` and `onemt-` where the whole picture still worked, 14 sizes from
  1x1 to 416x158, 16x16 and 40 rows of 8, 12, 16, 20, 24 and 40 pixels,
  and `few` of `gaps-` (64x40: 39 lines). Sections follow the same rows of
  words: 16x16 set from 5 lines (11 rows of 2 bytes left out), 20 and 24
  wide from 35 (5 rows of 4) and 40 wide from 37 (3 rows of 6) into each,
  as tall as the DIB. Rows of bytes, of pixels or of a section's DWORDs
  would set from other counts. Into a bitmap taller than the DIB (80 rows)
  the rows left out are the DIB's: 16x16 set from 5 lines, 24 wide from 35
  and 40 wide from 37 into each, and 12 wide from 29 (11 rows of 2) in the
  first lines into each, before Windows' memory spoilt (below). 8, 16 and
  20 wide never ran into one. Below the limit, `few` set nothing and
  returned 0 for 1, 2, 3 and 20 lines at every depth on both cards, and
  rust-dos does so, with the last error 87, which wasn't logged there. The
  listings mostly returned 1 there and set fewer rows than asked, or
  returned 0 and set one row, and `p-`'s `part_bitmap1_rle8` returned 1:
  Windows reads memory it shouldn't there (#4632). Each run of `onem-` and
  `onemt-` spoilt that memory at a 12x40 picture into a bitmap 80 rows
  tall, after which nothing was set for any count.
- A bitmap narrower, wider or shorter than the DIB gets nothing, of
  every format into every target.
- CreateDIBitmap without a DC makes nothing, in Win32 and Win16.
- A bitmap of GDI's takes bits, and memory DCs take it, at its own
  depth's desktop, and from its first use there on at any (`modes-`):
  CreateBitmap's of 8 bits did neither at a 16-bit desktop, both at 8
  bits, and both back at 16, after a SetDIBits or a SelectObject alone
  too. One made at the desktop's depth does at any depth after.
- A bitmap of GDI's is up to 0x7FFF pixels wide and high (`modes-`):
  none of 0x8000 to 0xFFFF is made. CreateBitmap and
  CreateCompatibleBitmap take larger sizes by their low 16 bits, as
  CreateDIBitmap does the height of a top-down header; it makes none of
  a larger width or of a larger bottom-up height. So CBM_INIT never has
  more lines than 16 bits hold. A DIB section may have up to 0xFFFF.
- Into a monochrome bitmap, a color is white if R+2G+B is 508 or more,
  or for 16-bit bits if that sum of the 5-bit channels is 60 or more.
  RLE codes, and bits with a color table at an 8-bit desktop, go by
  2R+5G+B from 1020 instead. The probe's colors leave the last steps
  open: 507, 1018 and 1019. Bits of 5:6:5 masks are read at 5:5:5's
  places, red with the six bits from bit 10, and go white if R+4G+2B
  is 120 or more. Green has five bits there in an odd pixel and six in
  an even one (`monom-`, all 256 colours in pixels 3 and 2).
- Colors of 16, 24 and 32 bits, and RLE codes, go into a 1-bit DIB
  section by the same rules, to its entry nearer white (by the sum of
  the channels' squared distances) where a monochrome bitmap would be
  white and to the other where it would be black (`inv-` and `invm-`,
  every 5-bit color, `gaps-`, `gapst-` and `gapsw-`). Where both
  entries are as near white, entry 0 takes white. The tables were black
  and white, white and black, ffffff and 000080, a random pair, c0c0c0
  and 404040, 003c00 and 0000c8, ff0000 and 006600, c80000 and 006400,
  ff0000 and 787878, 0000ff and 00fa00, and ff0000 and 0000ff, each
  either way round. 003c00 and 0000c8 rule out brightness by 2R+5G+B
  and by the lumas of 299:587:114 and Rec. 709, the random pair R+G+B,
  c80000 and 006400, equal by R+2G+B, R+2G+B, ff0000 and 787878 HSL
  lightness (max + min), and 0000ff and 00fa00 a squared distance
  weighted 3:4:2 or one of 5-bit channels. ff0000 and 0000ff are as
  near white. BitBlt and StretchDIBits did so too, as StretchBlt and
  SetDIBitsToDevice from 16, 24 and 32 bits (`gaps-`, `gapst-`,
  `gapsw-`); 5:6:5 goes by the pixel's column in the source. Bits with
  a color table take the nearest.
- BitBlt from a bitmap of the display's format into a 1-bit section: the
  Trio64's 16-bit bitmaps set from 5:6:5 bits went as 5:6:5 bits do, the
  ViRGE's as those bits made 5:5:5 do, in every pixel listed (`gaps-`,
  `gapst-` and `gapsw-` at 16 bits). rust-dos's bitmaps of the display's
  format are 5:6:5 at 16 bits on every card, as the Trio64's driver made
  them, so on the ViRGE its results depart from Windows' there (#4610).
  SetDIBits of 5:5:5 bits into the Trio64's bitmap, then BitBlt from it,
  gave 1150 of 4096 pixels other than SetDIBits straight into the section.
  rust-dos widens 5:5:5 green into such a bitmap as the conversions
  between other formats do, its top bit repeated as the sixth, and gives
  1119 and misses x=95's 003363 of the 48 listed. A 0 as green's sixth bit
  would give 1150 and the 48 under rust-dos's own rule from 5:6:5 into 1
  bit, but the stored values point the other way. In the timings
  (`pii350-trio64-w32-16bpp.txt`, `486-trio64-w32-16bpp.txt`,
  `x-486-trio64-16.txt`) the Trio64's GetPixel at 16 bits shifts each
  channel and leaves its low bits 0 (00985468, 00a86458, 00e82818), so
  its 008400 after 5:5:5 0x0200 is a stored green of 33: the top bit
  repeated, as rust-dos widens. That reading assumes GetPixel converts
  every stored value the same way. So the 1150 more likely comes from the
  Trio64's rule from 5:6:5 into 1 bit, which no probe has isolated
  (#4643). CreateDIBitmap's CBM_INIT goes the same way.
  At 24 bits the ViRGE's bitmap of 5:6:5 bits set by SetDIBits went into
  1 bit otherwise than rust-dos's for 3 of the 127 values listed, in
  every line. No widening of 5:6:5 to 8 bits a channel that was tried
  (repeating the top bits, as rust-dos does, zeros, rounding, half a
  step and ones, with green of 6 bits or 5, also by the pixel's column)
  fits them all with a limit on R+2G+B, nor with one on any sum of
  weights from 1 to 8 (#4610).
- Colors of 16, 24 and 32 bits go into a color table through an
  inverse table: only a color's 5-bit cell counts, and the cell takes
  the entry nearest its middle, 8 c + 4 a channel, the first of those
  equally near. Black went to entry 4 (4, 4, 4) of a grey table though
  entry 0 is black (`clear-`). `inv.c` (`INV32.EXE`, `inv-`) found it
  for every cell into 8- and 4-bit DIB sections of six tables, by
  SetDIBits, BitBlt and StretchDIBits, at 8 and 24 bits, but for 2 of
  the random table's cells, which took an entry a little farther.
- Where SetDIBits returns 0 the last error is 87, but for the top-down
  rows above, and where RLE codes return 1 too, but into a 1-bit section
  at a 16-bit desktop. It fails so without a DC or a bitmap (`gaps-`),
  without a BITMAPINFO and for RLE codes of no size (`gapse-`). Into a
  1-bit section taller than the DIB, RLE8 codes left the error alone
  and RLE4 codes set 87, at 8 and 16 bits (#4602). CreateDIBitmap
  without a header, of a width past 0x7FFF or with CBM_INIT of RLE
  codes of no size makes nothing, with 87; without CBM_INIT the last
  makes the bitmap.
- GetObject gives a DIB section's sizes as signed 16-bit numbers; one of
  more than 0xFFFF isn't made, with no error (`gaps-`).
- Win16 placed the rows as Win32 did in every case it ran (`ret3-`,
  `rows-` and `edge-` of `w16`), and made the same colors white in a
  monochrome bitmap (`mono-`, `mono3-` and `monom-` of `w16`). Its RLE
  codes and 4-, 8-, 16-, 24- and 32-bit bits went into 1-bit sections as
  Win32's did, entry for entry, in all eleven tables at 8 and 16 bits
  (`gapst-` of `w16`, whose listings equal `gapst-` of `w32`), and its
  sizes and DC marks were Win32's (`gaps-pii350-virge-w16-8-partial`).
  One difference there comes from GDI's cache of DCs: Win16's
  GetDC(NULL) gave a DC other than the one marked earlier, so it made
  8-bit bitmaps where Win32's, given the marked one back, made 1-bit
  ones. The run then stopped in `few`: Win16's RLE8 codes of one line
  into a monochrome bitmap returned 1 and set no row, where Win32's
  returned 0, and the call with two lines never came back. rust-dos
  gives Win16 programs Win32's results in both: Win16's one result came
  just before a call that never came back, and Win32's were the same at
  every depth on both cards (#4598, #4632). A Win16 program has no
  GetLastError, so the last error it is left with is Win32's alone.

### The DC

RLE codes into a 1-bit DIB section leave the DC given to SetDIBits
making 1-bit bitmaps for CreateCompatibleBitmap, for as long as the DC
lasts. GetDC(NULL) gives the same cached DC back after ReleaseDC, so
this lasts for the screen's DC: `CALX32.EXE`'s later cases on the
screen's DC were of 1-bit bitmaps, which `CALY32.EXE` avoids. RLE codes
into a monochrome bitmap and uncompressed bits into either don't do
it. CreateDIBitmap on such a DC makes 1-bit bitmaps too, but
LoadBitmap makes the display's (`edge-`). No SetDIBits through a
marked DC, into any target, cleared its mark (`clear-`). The cache
holds a few DCs that other programs use too: once, on the 8-bit
desktop, GetDC(NULL) gave an unmarked one.

### What breaks Windows

SetDIBits reads past the bits with line counts from 0x8000 and with
RLE codes into 1-bit bitmaps from a scan past 0. What it does then
depends on the memory there:

- Win16 SetDIBits of uncompressed bits with 0x9000 lines or more ends
  the probe with an invalid page fault in DIBENG.DLL (0005:2CE0). The
  `-partial` logs end at the case before.
- Win32 faulted on uncompressed bits into a 1-bit section with 0x9000
  lines or more, and on RLE8 codes into a monochrome bitmap from scan
  2; Win16 on RLE codes into a monochrome bitmap from scan 20 or the
  last. `edge.c` leaves out the cases that faulted. The `clear-` logs
  and Win16's `edge-` `-partial` one end at the one that did; the runs
  with Win32's 1-bit section and Win16's last scan weren't kept.
- After Win32 SetDIBits of 8-bit bits with 0xFFFF lines into a 416x158
  bitmap, every SetDIBits on the screen's DC failed, on every family
  but the 486 and the Pentium (`f2-*.txt`, `check_after_*`). With the
  memory after the bits known (`huge2-`), it never did: the memory
  `CALF32.EXE` left after them did that. What such calls return and
  set went with that memory, the depth and the width.

rust-dos does there what "Behaviour" above gives, and never faults
(#4365).

## Windows for Workgroups 3.11

`CAL16.EXE` and `LOAD16.EXE` also ran on the 486DX2-66 board with
English Windows for Workgroups 3.11 on MS-DOS 6.22 and S3's Windows 3.1
driver for the Trio64 (S3TRIO.DRV 1.70.04) at 640x480 and 8 bits a
pixel, installed with Setup's defaults on the 86Box machine of the
Windows 98 SE results: `486-trio64-w16-wfw311.txt` and
`load-486-trio64-w16-8-wfw311.txt`. `run_board.py` runs on Windows as
well as Linux, and with the depth 0 starts the probe itself, as Windows
3.1 has no ChangeDisplaySettings:

```sh
./run_board.py 486-trio64-w16-wfw311 MACHINE CAL16 0
PROBE_LOG=LOAD.LOG ./run_board.py load-486-trio64-w16-8-wfw311 MACHINE LOAD16 0
```

Open Watcom 2.0's beta makes a Win16 program that uses floating point
import WIN87EM, and neither system started one: WfW said "Insufficient
memory to run this application", Windows 98 SE "Access to the specified
device, path, or file is denied", for a program of a few lines that
only multiplies floats. One that only calls `sprintf`, which imports
KEYBOARD, started on both. So the Win16 builds of `cal.c` leave out the
`bench`'s float multiply, and `load.c` works out the time a call in
integers. Built that way, both ran on the Windows 98 SE 486 again
(`486-trio64-w16-98se-rerun.txt`,
`load-486-trio64-w16-8-98se-rerun.txt`): every case of `cal.c` took
within 0.8% of `486-trio64-w16.txt`'s time, but the two of 25 us
(3.5%), and its `bench`, without the float multiply now, ran 1,552 and
1,564 passes where it ran 1,508 and 1,537; `load.c`'s within 8%.

Times a call, from the Win16 program at 8 bits a pixel, into a 416x158
bitmap compatible with the screen unless the case says otherwise:

| Case | Windows 98 SE | WfW 3.11 |
|---|---|---|
| SetDIBits, RLE8, 1x1 | 0.25 ms | 7.47 ms |
| the same, 416x158 of 8 runs a line | 3.59 ms | 26.25 ms |
| the same, 416x316 | 6.92 ms | 44.83 ms |
| RLE8, 416 runs a line | 69.3 ms | 52.8 ms |
| RLE8 of 28 runs a line, a table of 2 / 16 / 256 colours | 6.74 / 6.72 / 6.86 ms | 20.11 / 20.50 / 27.50 ms |
| the same at 1x1 | 0.13 / 0.14 / 0.25 ms | 0.09 / 0.50 / 7.49 ms |
| the same, a table of 256 that changes each call | 15.1 ms | 27.6 ms |
| the same through the window's DC with a palette like the table / another | 6.84 / 6.84 ms | 63.9 / 107.4 ms |
| the same, DIB_PAL_COLORS | 6.79 ms | 20.39 ms |
| uncompressed bits of 1 / 4 / 8 bits | 8.35 / 6.66 / 7.68 ms | 23.6 / 26.3 / 33.8 ms |
| uncompressed bits of 24 / 32 bits | 37.1 / 32.8 ms | 1045 / 1045 ms |
| CreateDIBitmap with CBM_INIT / without | 8.03 / 0.49 ms | 35.06 / 7.07 ms |
| StretchDIBits to the bitmap / to the window, 1:1 | 9.57 / 6.93 ms | 43.6 / 44.8 ms |
| SetDIBitsToDevice of RLE8 to the window | 6.93 ms | 37.6 ms |
| LoadBitmap of the RLE8 / the 8-bit picture | 9.47 / 14.29 ms | 35.86 / 53.80 ms |
| of which Find-, Load- and LockResource | 1.22 / 5.12 ms | 0.81 / 12.46 ms |

On Windows for Workgroups each conversion of a DIB with 256 colours
(DIB_RGB_COLORS) costs about 7.4 ms before its first pixel: each of its
colours is matched to the palette selected in the DC on every call,
about 29 us a colour (a table of 2 took 0.09 ms at 1x1, of 16 0.50 ms,
of 256 7.49 ms), where Windows 98 SE's call took 0.25 ms. S3's driver
handles DIBs itself (RC_DI_BITMAP, RC_DIBTODEV and RC_STRETCHDIB), so
these are its costs and GDI's together. A logical palette selected in the DC makes it dearer
still: with the window's DC and a palette of the table's colours
selected in it, 63.9 ms, with another palette 107 ms, where Windows 98
SE took the same 6.84 ms. DIB_PAL_COLORS, which needs no matching, took
20.39 ms with the table's palette selected, 43.5 ms less than
DIB_RGB_COLORS with that palette and 7.1 ms less than with none. Bits of
24 and 32 bits, which GDI matches pixel by pixel, took a second a call.

RLE8 bits of 8 runs a line cost 7.5 ms, nearly all of it the colour
table's, 279 ns a pixel and 1.8 us a line (a fit that misses the eight
sizes by 1.7% or less): 26.25 ms at 416x158, against Windows 98 SE's 3.59
ms. Each run a line, 158 runs, cost 65 us against Windows 98's 160 us
(0.41 and 1.01 us a run), so at 416 runs a line WfW is the faster.
Uncompressed 8-bit bits took 4.4 times Windows 98's time.

Some calls end otherwise on WfW than on Windows 98 SE, which returned
the lines it set for these: SetDIBitsToDevice into a memory DC returned
-1 after 18 us, and SetDIBits of 16-bit bits or of a top-down DIB (a
negative height) returned 0 after 15 to 230 us. And where Windows 98 SE
returned 0, WfW returned lines: SetDIBits into a bitmap smaller or
larger than the DIB returned 158 after 27 ms where Windows 98 SE
returned 0 in 25 us, and SetDIBits of 0xFFFF lines returned 1 after 94
ms where Windows 98 SE returned 0.

### The model's gaps, other depths and the Pentium II

`CALW16.EXE` (`-dWIN31_GAPS`) times what `CAL16.EXE` left open for
`src/win32/shims/win31/dib_costs.rs`, `CALM16.EXE` conversions into
monochrome bitmaps, and `CALS16.EXE` (`-dNO_OVERRUN`) is `CAL16.EXE`
without `scan_lines_ffff`, `scan_lines_h+1` and `bitmap_smaller`, after
which WfW stopped responding at 16 and 32 bits a pixel and on the
Pentium II. They ran on the 486 at 8, 16 and 32 bits a pixel (S3's
640x480 modes of 64K and 16.7M colours, set by `color-format` in
SYSTEM.INI's `[display]`), and on a Pentium II 350 with the board,
memory and Trio64 of the Windows 98 SE results and the same WfW:
`486-trio64-w16-{16,32}-wfw311.txt`,
`pii350-trio64-w16-{8,16,32}-wfw311.txt`, `w31-*` for `CALW16.EXE` and
`m-*` for `CALM16.EXE`. `fit_wfw.py` fits each log as `dib_costs.rs`
charges it and prints the costs:

```sh
python fit_wfw.py results/486-trio64-w16-wfw311.txt \
    results/w31-486-trio64-w16-8-wfw311.txt
```

- A palette selected in the DC costs the same realized or not, in the
  window's DC and in a memory DC: 64.0 ms for the 416x158 frame through
  a palette of the table's colours, 107.1 ms through another, 27.6 ms
  through the default one (`unrealized_*`, `realized_*`).
- At 16 and 32 bits a pixel the DC's palette makes no difference: the
  frame took 23.75 ms through each palette at 16 bits. A colour of the
  table cost 1.56 and 1.09 us, an RLE8 pixel 321 and 336 ns. 16-bit bits
  converted at 16 bits a pixel (504 ns a pixel) and failed at 8 and 32,
  as top-down DIBs failed at all three; 24- and 32-bit bits took 825 and
  527 ns a pixel, against 15.9 us at 8 bits. The fits miss every RLE8
  case by 1.3% or less.
- The Pentium II took about a twelfth of the 486's time: 2.03 ms for the
  frame at 8 bits a pixel, a colour 226 ns and an entry compared 68 ns,
  an RLE8 pixel 23 ns; 24- and 32-bit bits still 1.0 us a pixel at 8
  bits. Its fits miss the RLE8 cases by 1.9% or less.
- SetDIBitsToDevice to the window took SetDIBits's time and 154 ns a
  pixel more on the 486 at 8 bits (16.53 and 37.56 ms at 192x96 and
  416x158), 122 at 16 bits, 184 at 32. StretchDIBits at 1:1 took 5.0 ms
  and 167 ns a pixel more into a bitmap at 8 bits, 7.2 ms and 42 ns at
  16, 7.2 ms and 81 ns at 32; to the window 7.4 ms and 152 ns a pixel
  more at 8 bits, and 123 and 184 ns with no fixed cost at 16 and 32.
  The Pentium II's to the window took 94 ns a pixel more at 8 bits.
  `fit_wfw.py`'s `draw` lines take off the blit rust-dos charges for
  each (`draw.rs`): 111 ns a pixel to the window at 8 bits on the 486.
  The fixed costs and the step in them are those of the next section,
  whose cases `dib_costs.rs` takes its drawing costs from.
- A monochrome CreateBitmap (`make_mono_`) took 0.10 to 0.12 ms on the 486
  at 8 and 32 bits, and at 16 bits as much up to 192x96 and 0.47 ms from
  256x255; 0.01 to 0.04 ms on the Pentium II. CreateCompatibleBitmap
  (`make_compatible_`) and CreateDIBitmap without bits (`make_dib_empty_`)
  took as long as each other: on the 486 0.11 to 0.55 ms at every size at 8
  bits (up to 65,792 bytes) and up to 192x96 at 16 (36,864 bytes), and 7.06
  to 7.29 ms at 256x255 and up at 16 bits and 192x96 and up at 32 (73,728
  bytes and more); on the Pentium II 0.01 to 0.05 ms and 0.60 to 0.62 ms in
  the same cases. The `*_create_empty` cases, of 416x158 after the other
  calls of their loop, took 7.07 ms at 8 bits in the run where
  `make_dib_empty_416x158` took 0.55 ms, CALW16's monochrome
  `mono_dc_create_empty_rle8` 0.31 ms, and CALM16's CreateDIBitmap without
  bits of a 1-bit DIB of 192x96 on the screen DC (`mono_empty_rgb1_192x96`)
  7.08 ms, where CALW16's 8-bit one of that size (`make_dib_empty_192x96`)
  took 0.50 ms, so the bitmap's size doesn't decide it alone. These are as
  large as the step of resource loads (fixtures/probe-win16-resource-time),
  and so are the fixed costs of StretchDIBits above; what they are wasn't
  shown, and `dib_costs.rs` leaves them out (#4731).
- Into a monochrome bitmap, SetDIBits of a 2-colour DIB took 0.06, 1.21
  and 3.98 ms at 1x1, 192x96 and 416x158, of 8-bit bits 0.51, 6.56 and
  21.96 ms, of RLE8 codes 1.34, 13.6 and 31.4 ms (`m-486-...`). The
  RLE8 frame took 24.5 ms in `CALW16.EXE`'s run, by about the 7 ms step
  less; the 8-bit bits took 21.96 ms in both runs. `dib_costs.rs`
  charges uncompressed bits WfW's time from CALV16's cases (below), and
  keeps Windows 98's for RLE codes.

DIB sections, which `dib_costs.rs` also leaves at Windows 98's time,
don't exist for Win16 programs on Windows 3.1: CreateDIBSection came
with Windows 95.

### Parts, bands, stretches and monochrome bitmaps

`CALV16.EXE` (`-dWIN31_MORE`) times what CALW16 left open (#4741), and
`CALU16.EXE` (`-dWIN31_MORE -dSTRETCHES`) what CALV16's results raised:
parts of RLE pictures and more scale factors. Both ran on the 486 and
the Pentium II at 8, 16 and 32 bits a pixel: `v-*-wfw311.txt` and
`u-*-wfw311.txt`. `run_board.py` sets the depth with `COLOR_FORMAT`:

```sh
COLOR_FORMAT=16 ./run_board.py v-486-trio64-w16-16-wfw311 MACHINE CALV16 0
```

The probes read the guest's clock (`timeGetTime`), so their times are
the emulated machine's, whatever the host does meanwhile: `CALV16.EXE`'s
RLE8 frame took 27.50 ms on the 486, as `CAL16.EXE`'s had. `fit_wfw.py`
with the two logs as its third and fourth arguments prints the costs
`dib_costs.rs` takes from them. On the 486 at 8 bits a pixel:

- SetDIBits of uncompressed 1-, 4- and 8-bit bits at 1x1, 16x16,
  192x96, 416x158, 16x256 and 128x128 took a fixed cost, one a line and
  one a pixel within 0.1% (`rgb*_set_*`): 0.09, 0.50 and 7.47 ms at 1x1,
  the colour table's time, and 355, 389 and 397 ns a pixel, which
  `dib_costs.rs` already charged from 416x158 alone. So did the other
  depths and the Pentium II.
- RLE codes of fewer lines took the same time from scan 0 and from past
  it: 17.5 ms for 79 lines of the RLE8 frame either way, 8.5 ms for 8
  (`rle8_set_*`), as in a band to the window, 5.0 ms more for 79 lines
  (`rle8_to_window_*`).
- SetDIBitsToDevice to the window converts only the part drawn. A 16x16
  part of a 16x256 4-bit DIB took 0.63 ms whole, in a band of its 16
  lines and from a 128x128 DIB, as the 16x16 DIB whole did, where the
  16x256 DIB took 2.70 ms (`rgb4_part_to_window_*`). Of the RLE8 frame,
  16x16 at scan 0, 64 and 142 took 9.23, 9.77 and 10.44 ms, and 416x16
  at 64 11.06 ms, against 37.5 for the whole frame
  (`rle8_part_to_window_*`): the lines of the part, at about the frame's
  cost a line, after 293 ns for each code below them.
- StretchDIBits into a bitmap converts the whole DIB whatever part it
  draws: 16x16 of the 128x128 DIB took 14.83 ms, all of it 15.08
  (`rgb4_part_stretch_*`). To the window it converts the part, as
  SetDIBitsToDevice does.
- On a desktop of 256 colours StretchDIBits matches the colour table
  to the DC's palette twice: 15.0 ms for a 16x16 DIB of 256 colours to
  the window, where SetDIBitsToDevice took 7.6, and through a palette of
  the table's colours 117.75 ms for the RLE8 frame, 204.5 through
  another, against SetDIBits's 64.0 and 107.1 (`*_pal_*`). At 16 and 32
  bits StretchDIBits to the window took SetDIBitsToDevice's time.
- Beyond the conversion and the blit rust-dos charges, a pixel drawn to
  the window took 107 ns of RLE codes and 48 ns of uncompressed bits
  (`*_to_window_*`, `*_stretch_window_*` of RLE8, RLE4, 4- and 8-bit
  bits at 192x96 and 416x158). StretchDIBits into a bitmap took 12 ns
  a pixel more, and the step (#4731), 7.1 ms, in each case of 128x128
  pixels or more, none of 16x256 or less.
- StretchDIBits that scales took, beyond the conversion of the source,
  the table's second match and the stretched blit, 0.19 ms, 159 ns for
  each source pixel of each line drawn and 302 ns a pixel drawn, and
  the step in each case of a source of 16,000 pixels or more
  (`*_scale_*`, seven sizes from 96x48 to 192x96 to 416x158 to 208x79,
  each to the window, within 1.8%). Into a bitmap the same took 2.6 to
  10% less, but 68.5 ms for 104x40 to 416x160, against 44.0 to the
  window: the only case scaled 4 times and the only one the 416x158
  bitmap clips, so which made it dear isn't known. `scale_bitmap` fits
  the others into a bitmap the same way: within 1.4% here, 9.5% or less
  at 8 and 16 bits on both machines, and up to 32% at 32 bits.
- RLE parts to the window: the model's whole lines of the part and
  `skip` give RLE8 on the 486 at 8 bits within 4% (RLE4's 16x16 parts
  took 7 to 15% less than that on the 486 and 5 to 25% more on the
  Pentium II), but a 16x16 part took up to
  21% less at 32 bits and 20% more on the Pentium II at 16 bits. The
  RLE pictures hold encoded runs alike on every line, so what a literal
  packet or a delta below the part takes wasn't timed.
- CreateDIBitmap with CBM_INIT of 1-bit black-and-white bits on the
  screen's DC took 24.06 ms more than without it at 416x158 on the 486
  at 8 bits, where SetDIBits of the same bits into a bitmap of the
  display's format took 23.58 (`mono_init_rgb1_*`, `mono_empty_rgb1_*`
  of `m-*-trio64-w16-8-wfw311.txt`; within 8% on the Pentium II).
  `dib_costs.rs` charges that conversion for it. The probe didn't read
  which bitmap CreateDIBitmap made, nor time other depths or DCs
  (#4757).
- Into a monochrome bitmap, uncompressed bits took 57 us a call, 1.76 us
  a colour of the table, 0.91 us a line and 58, 314 and 322 ns a pixel
  of 1, 4 and 8 bits, within 1.7% at six sizes (`mono_rgb*`): 3.98 ms
  for a 2-colour 416x158, where Windows 98 SE took 0.62. RLE codes took
  the uncompressed bits' time, their decoding and in most runs the step
  (`mono_rle*`: 31.4 ms for the RLE8 frame here, 24.4 at 16 bits, 24.5
  in CALW16's run), and keep Windows 98's time.
- SetDIBits into a new bitmap took 0.02 ms or less more than into a
  used one where making the bitmap didn't take the step, and 7.3 to 7.8
  ns a byte more where it did (`make_compatible_set_*`), at every size
  from 1x1 to 416x158.
