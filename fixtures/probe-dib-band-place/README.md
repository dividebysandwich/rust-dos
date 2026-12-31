# Where `SetDIBitsToDevice` puts a band of scan lines

`dibband.c` (`DIBBAND.EXE`) draws an 8 by 8 DIB with `SetDIBitsToDevice`
for 55 choices of the first source row (`ys`), the number of rows (`cy`),
the band's first scan line (`start`) and its scan lines (`lines`), most of
them past the DIB's height. It does so for DIBs of 16, 24, 8, 4 and 32
bits, each bottom-up and top-down, and for a bottom-up RLE8 one, into a DIB
section of 24 bits, a bitmap of the 16-bit display, a window on it, and the
DC of a DirectDraw back buffer. Each scan line has a colour of its own, and
so have the 24 lines in memory before the pointer the call gets and the 32
after the DIB's 8. (At 4 bits every 16th line has the same one, so the log
names a line 16 or 32 too low.) The log names, for each run of rows drawn,
the first row counted from the call's destination, how many rows there are,
and the lines they show, counted from the pointer:

    section, 16 bits bottom-up, ys 8 cy 8 start 8 lines 8: 8 err 0, row 0 x8 line 7 to 0

The "16 by 6" lines are the results for a DIB of 16 by 6 into the window.
The "desktop of" lines have more of them, of DIBs of 8, 16 and 24 bits on
desktops of each depth that the card has: ys, cy, start and lines, then the
result and the error.
The last line is the call of Tarmanian Tactics' film player: a film of
640 by 480 with `ys`, `start` and `lines` all 480, into the back buffer.

Build it with `build.sh`. The results are from Windows 98 SE (English) on
86Box 6.0, run with `tools/guest_probe.py`:

- `results-virge-win98se-86box.txt`: the standard machine, with an S3
  ViRGE and DirectX 7;
- `results-voodoo3-differs-win98se-86box.txt`: the lines that differ from
  it on a Voodoo 3 3000 PCI with 3dfx's driver 4.12.01.0666.

## What they show

With H the DIB's height, for the section, the bitmap and the back buffer:

- The rows asked for are cut to the band: `ys` below `start` becomes
  `start`, with `cy` kept, and rows that end past the band's top end there
  instead. The DIB's height cuts nothing. A band that starts at H or past
  it is drawn as one at the bottom is ("ys 8 cy 8 start 8 lines 8", "ys 16
  cy 8 start 16 lines 8"), and so is one that crosses H ("ys 6 cy 8 start
  6 lines 8").
- The bits at the pointer are the band's, wherever it starts. An RLE
  DIB's codes are too: they start with the band's first scan line ("8 bits
  RLE bottom-up, ys 2 cy 2 start 2 lines 2" shows lines 0 and 1).
- Of more than H scan lines only the first H are there. The rows of the
  others count in the result, and nothing is drawn in them ("ys 0 cy 16
  start 0 lines 16": 16, with 8 rows drawn from row 8 on, and "ys 8 cy 8
  start 0 lines 16": 8, with none).
- Rows below the band land at H - (`start` + `cy`) from the destination,
  which is above it here ("ys 0 cy 8 start 8 lines 8": row -8).
- The result is the number of the band's rows asked for. Rows that all lie
  above the band give 0 or less and error 87, but for the first into a
  memory DC, as `probe-enh-metafile` has it. "ys 20 cy 4 start 8 lines 8"
  is such a call: its row 0 shows the band's last line, and what the 3 rows
  above it get varies.
- 65535 scan lines (16 bits' -1) draw nothing and give -1.
- An RLE DIB into any of these three leaves error 87, though it is drawn.

A window's result is the display driver's. On the ViRGE a bottom-up DIB
gives the DIB's height, whatever rows of the band were drawn, and 0 with
error 87 where all the rows are of lines that aren't there ("ys 8 cy 8
start 0 lines 16"). A top-down one gives the rows, as elsewhere. An RLE DIB
leaves no error there. Desktops of 8, 16 and 24 bits give the same. The
emulator follows this on every card and desktop.

## What the emulator leaves out

- The Voodoo 3's driver gives 1 for a top-down DIB of 16 bits on a desktop
  of 16, and on desktops of 16 and 32 bits the DIB's height for a bottom-up
  one of 4 or 8 bits whose rows aren't there. Its other results are the
  ViRGE's.
- For a band of more than H scan lines the Voodoo 3's driver draws other
  rows in a window than the section's. Of a top-down DIB of 4, 8 or 16 bits
  it draws the rows that aren't there too, from the memory before the
  pointer ("ys 0 cy 16 start 0 lines 16": row 0 x16 line -8 to 7). Of a
  bottom-up one of 4 or 8 bits it shows other lines in the rows drawn, past
  the DIB's too (in the same call, row 8 x8 line 15 to 8). It also shows
  line 0 for line 7 of a top-down DIB of 8 bits in "ys 8 cy 1 start 8 lines
  1", and gives 0 and error 87.
- The rows above the band's last line in "ys 20 cy 4 start 8 lines 8" and
  "ys 20 cy 4 start 0 lines 16" keep their pixels, as in a section and the
  back buffer. In a bitmap and a window Windows draws in some of them,
  except of an RLE DIB.

## What the probe doesn't show

- Whether Windows reads the scan lines of a band that it doesn't draw. The
  emulator doesn't, so a band whose memory ends early gives no fault.
- RLE4 codes, and codes that skip pixels. The emulator takes them as it
  does the probe's: the band's own, from its first scan line on.
- Which rows a window shows on a desktop that isn't of 16 bits, and Windows
  for Workgroups.
