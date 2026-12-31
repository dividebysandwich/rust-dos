# Where `SetDIBitsToDevice` puts a band of scan lines

`dibband.c` (`DIBBAND.EXE`) draws an 8 by 8 DIB with `SetDIBitsToDevice`
for 50 choices of the first source row (`ys`), the number of rows (`cy`),
the band's first scan line (`start`) and its scan lines (`lines`), most of
them past the DIB's height. It does so for DIBs of 16, 24 and 8 bits, each
bottom-up and top-down, and for a bottom-up RLE8 one, into a DIB section of
24 bits, a bitmap of the 16-bit display, a window on it, and the DC of a
DirectDraw back buffer. Each scan line has a colour of its own, and so
have the 24 lines in memory before the pointer the call gets and the 32
after the DIB's 8. The log names, for each run of rows drawn, the first
row counted from the call's destination, how many rows there are, and the
lines they show, counted from the pointer:

    section, 16 bits bottom-up, ys 8 cy 8 start 8 lines 8: 8 err 0, row 0 x8 line 7 to 0

Its last line is the call of Tarmanian Tactics' film player: a film of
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
  above the band give 0 or less and error 87, as `probe-enh-metafile` has
  it. "ys 20 cy 4 start 8 lines 8" is such a call: its row 0 shows the
  band's last line, and what the 3 rows above it get varies.

## What the emulator leaves out

- A window's result is the display driver's. The ViRGE's gives 8 for a
  bottom-up DIB, whatever rows were drawn, and the rows for a top-down one;
  the Voodoo 3's gives 1 for a top-down one. The rows drawn are the same as
  in a section. The emulator gives the number of rows for a window too.
- After an RLE DIB into anything but a window, Windows leaves error 87,
  though it draws the DIB and returns the rows. The emulator leaves none.
