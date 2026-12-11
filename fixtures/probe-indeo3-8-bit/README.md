# What Indeo 3 writes into an 8-bit output

A Fork in the Tale, with its video mode set to DirectX, decodes its
films with ICM_DECOMPRESSEX straight into an 8-bit DirectDraw surface,
whose palette it built from the colours ICM_DECOMPRESS_GET_PALETTE
gave (#1153). The question was which indexes Windows 98 SE's Indeo 3
codec, `ir32_32.dll`, writes there: those of the output's colour table,
or those of its own palette.

`ir32pal.c` loads the DLL given as its first argument and calls its
DriverProc. It makes two pictures of 64 by 64 whose 4 by 4 cells each
have one colour, 256 colours in each and 512 in all, spread over the
RGB cube, and compresses each with the DLL as a key frame. It decodes
each with a decompressor opened for the case:

1. ICM_DECOMPRESS to 24 bits;
2. to 8 bits, with the 256 colours GET_PALETTE gave in the output's
   colour table;
3. to 8 bits, with a 6x6x6 cube and greys in the table instead;
4. to 8 bits, with GET_PALETTE's colours in the table, after
   ICM_DECOMPRESS_SET_PALETTE of the cube;
5. ICM_DECOMPRESSEX to 8 bits, with the cube in the table;
6. ICM_DECOMPRESSEX to 8 bits twice the picture's size, with the cube
   in the table, as A Fork in the Tale has its films doubled.

It logs each call's answer and, for cases 3 to 6, how many pixels
differ from those of case 2 (each of case 2's standing for four of
case 6's), and how many are outside indexes 10 to 245.

`build.sh` builds `IR32PAL.EXE` with Open Watcom (`WATCOM` set to its
folder). `tools/guest_probe.py` ran it on Windows 98 SE in 86Box as
`C:\IR32PAL.EXE`, with no arguments, so with the system's
`C:\WINDOWS\SYSTEM\IR32_32.DLL` and the log `C:\IR32PAL.TXT`:
`results-win98se-86box.txt` is that log.

What Windows 98 SE's `ir32_32.dll` does:

- Every call answers ICERR_OK (0).
- Without SET_PALETTE, every 8-bit pixel is an index from 10 to 245,
  the codec's own colours, whatever the output's colour table holds:
  cases 2, 3 and 5 are the same pixel for pixel, never a static colour.
- Twice the size (case 6), the pixels are its own colours too, but not
  case 2's pixels doubled: 8297 and 9303 of the 16384 differ.
- After SET_PALETTE of the cube (case 4), almost all pixels differ
  from case 2's and some are outside 10 to 245: the DLL writes indexes
  of the palette it was given, no longer only its own colours.
