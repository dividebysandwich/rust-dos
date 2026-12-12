# What Indeo 5 writes into an 8-bit output

Civilization II: Test of Time plays its Indeo 5 films into an 8-bit
DIB. Before it decodes, it asks the codec for its palette with
ICM_DECOMPRESS_GET_PALETTE and gives it back with
ICM_DECOMPRESS_SET_PALETTE (#3942). The questions were what palette
Windows 98 SE's Indeo 5 codec, `ir50_32.dll` (R.5.04.15.2.41), gives,
and which indexes it writes to an 8-bit output.

`ir50pal.c` loads the DLL and calls its DriverProc, as
`fixtures/probe-indeo3-8-bit`'s `ir32pal.c` does for Indeo 3. It makes eight
pictures of 64 by 64 whose 4 by 4 cells each have one colour, 256 colours in
each, spread over the RGB cube, and compresses each with the DLL as a key
frame. It logs GET_PALETTE's answer for an 8-bit and a 24-bit output, and
the header fields and 256 colours it writes for the 8-bit one. It asks again
for outputs of 8, 16, 24 and 32 bits whose biClrImportant is 77 and whose
colour table is all CCh bytes, and logs which of them it writes. Then it
decodes each frame with a decompressor opened for the case:

0. ICM_DECOMPRESS to 24 bits;
1. to 8 bits, with the colours GET_PALETTE gave in the output's
   colour table, as Test of Time has them;
2. to 8 bits, with a 6x6x6 cube and greys in the table instead;
3. to 8 bits, with GET_PALETTE's colours in the table, after
   SET_PALETTE of the cube;
4. ICM_DECOMPRESSEX to 8 bits, with the cube in the table;
5. ICM_DECOMPRESSEX to 8 bits at twice the picture's size, with the
   cube in the table;
6. to 8 bits, with the cube in the table, after SET_PALETTE of
   GET_PALETTE's colours, as Test of Time gives them back;
7. to 8 bits in a top-down DIB, with GET_PALETTE's colours in the table;
8. ICM_DECOMPRESSEX to 8 bits at (1, 1) of a bottom-up DIB 4 pixels larger
   each way, with GET_PALETTE's colours in the table;
9. the same in 24 bits;
10. the same as case 8 in a top-down DIB.

It logs each call's answer and, for cases 2 to 6, how many pixels differ
from those of case 1 (each of case 1's standing for four of case 5's), and
how many are outside indexes 10 to 245. For case 7 it logs how many differ
from case 1's, row for row of the frame. For cases 8 to 10 it compares the
frame's place with case 1's picture (case 0's for case 9) twice, with the
frame's top row at the DIB's row 1 counted from its top, and with the
frame's bottom row at the row 1 counted from the DIB's bottom, and logs how
many of the frame's pixels differ and how many pixels outside its place
changed. It also writes every picture and every compressed frame to
`C:\IR50PAL.BIN`.

`build.sh` builds `IR50PAL.EXE` with Open Watcom (`WATCOM` set to its
folder). `tools/guest_probe.py` ran it on Windows 98 SE in 86Box as
`C:\IR50PAL.EXE`, with no arguments, so with the system's
`C:\WINDOWS\SYSTEM\IR50_32.DLL`: `results-win98se-86box.txt` is its
log, `C:\IR50PAL.TXT`.

What Windows 98 SE's `ir50_32.dll` does:

- Every call answers ICERR_OK (0), GET_PALETTE for outputs of 16, 24 and 32
  bits included.
- GET_PALETTE writes biClrUsed 256 and biClrImportant 0, the static colours
  at 0 to 9 and 246 to 255, 224 colours of its own at 10 to 233 with
  PC_NOCOLLAPSE (4), and 12 more at 234 to 245 without it. It writes all of
  these for an output of 8, 16, 24 or 32 bits, over a biClrImportant of 77
  and a table of CCh bytes.
- Without SET_PALETTE, every 8-bit pixel is one of indexes 10 to 233,
  whatever the output's colour table holds: cases 1, 2 and 4 are the
  same pixel for pixel.
- SET_PALETTE of its own colours changes nothing (case 6 is case 1).
  After SET_PALETTE of the cube (case 3), pixels differ and some are
  outside 10 to 245: it writes indexes of the palette it was given.
- Twice the size (case 5), the pixels are its own colours, but not
  case 1's doubled: 9552 to 10324 of each picture's 16384 differ.
- A top-down 8-bit output (case 7) gets case 1's indexes, row for row of the
  frame.
- ICM_DECOMPRESSEX counts the destination rectangle's top from the DIB's
  bottom: the frame at (1, 1) has one row of the DIB below it, in a
  bottom-up DIB in 8 bits and 24 and in a top-down one (cases 8 to 10). Its
  pixels are those of the frame at its own size, so the dither goes by the
  frame's pixels wherever the frame goes.

`check_model.py` reads the dump back. It puts the compressed frames in
an AVI, has FFmpeg decode them to their YVU9 planes, and counts the
pixels of cases 1 and 5 whose index differs from rust-dos's model of
the DLL's dither (`src/win32/vfw/indeo5.rs`). Run on this probe's dump
(`python check_model.py IR50PAL.BIN WORKDIR`), it gives:

```
case 1 (zoom 1): 0 of 32768 pixels differ from the model
case 5 (zoom 2): 891 of 131072 pixels differ from the model
```

All of case 5's misses are in the picture's last row. The dither for a
palette given with SET_PALETTE wasn't worked out: rust-dos writes the
nearest of its colours there, as it does for Indeo 3.
