# What Indeo 5 writes into an 8-bit output

Civilization II: Test of Time plays its Indeo 5 films into an 8-bit
DIB. Before it decodes, it asks the codec for its palette with
ICM_DECOMPRESS_GET_PALETTE and gives it back with
ICM_DECOMPRESS_SET_PALETTE (#3942). The questions were what palette
Windows 98 SE's Indeo 5 codec, `ir50_32.dll` (R.5.04.15.2.41), gives,
and which indexes it writes to an 8-bit output.

`ir50pal.c` loads the DLL and calls its DriverProc, as
`fixtures/probe-indeo3-8-bit`'s `ir32pal.c` does for Indeo 3. It makes
eight pictures of 64 by 64 whose 4 by 4 cells each have one colour,
256 colours in each, spread over the RGB cube, and compresses each
with the DLL as a key frame. It logs GET_PALETTE's answer for an 8-bit
and a 24-bit output, and the header fields and 256 colours it writes
for the 8-bit one. Then it decodes each frame with a decompressor
opened for the case:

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
   GET_PALETTE's colours, as Test of Time gives them back.

It logs each call's answer and, for cases 2 to 6, how many pixels
differ from those of case 1 (each of case 1's standing for four of
case 5's), and how many are outside indexes 10 to 245. It also writes
every picture and every compressed frame to `C:\IR50PAL.BIN`.

`build.sh` builds `IR50PAL.EXE` with Open Watcom (`WATCOM` set to its
folder). `tools/guest_probe.py` ran it on Windows 98 SE in 86Box as
`C:\IR50PAL.EXE`, with no arguments, so with the system's
`C:\WINDOWS\SYSTEM\IR50_32.DLL`: `results-win98se-86box.txt` is its
log, `C:\IR50PAL.TXT`.

What Windows 98 SE's `ir50_32.dll` does:

- Every call answers ICERR_OK (0), GET_PALETTE for a 24-bit output
  included.
- GET_PALETTE for an 8-bit output writes biClrUsed 256 and
  biClrImportant 0, the static colours at 0 to 9 and 246 to 255, 224
  colours of its own at 10 to 233 with PC_NOCOLLAPSE (4), and 12 more
  at 234 to 245 without it.
- Without SET_PALETTE, every 8-bit pixel is one of indexes 10 to 233,
  whatever the output's colour table holds: cases 1, 2 and 4 are the
  same pixel for pixel.
- SET_PALETTE of its own colours changes nothing (case 6 is case 1).
  After SET_PALETTE of the cube (case 3), pixels differ and some are
  outside 10 to 245: it writes indexes of the palette it was given.
- Twice the size (case 5), the pixels are its own colours, but not
  case 1's doubled: 9552 to 10324 of each picture's 16384 differ.

`check_model.py` reads the dump back. It puts the compressed frames in
an AVI, has FFmpeg decode them to their YVU9 planes, and counts the
pixels of cases 1 and 5 whose index differs from rust-dos's model of
the DLL's dither (`src/win32/vfw/indeo5.rs`). Run on this probe's dump
(`python check_model.py IR50PAL.BIN WORKDIR`), it gives:

```
case 1 (zoom 1): 0 of 32768 pixels differ from the model
case 5 (zoom 2): 891 of 131072 pixels differ from the model
```

Most of case 5's misses are in the picture's last row. The dither for
a palette given with SET_PALETTE wasn't worked out: rust-dos writes
the nearest of its colours there, as it does for Indeo 3.
