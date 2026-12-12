# What Indeo 5 writes into an 8-bit output

Civilization II: Test of Time plays its Indeo 5 films into an 8-bit
DIB. Before it decodes, it asks the codec for its palette with
ICM_DECOMPRESS_GET_PALETTE and gives it back with
ICM_DECOMPRESS_SET_PALETTE (#3942). The questions were what palette
Windows 98 SE's Indeo 5 codec, `ir50_32.dll`, gives, and which indexes it
writes to an 8-bit output. The DLL in the probe's Windows 98 SE image,
`C:\WINDOWS\SYSTEM\IR50_32.DLL`, has the file version R.5.04.15.2.41 in
its version resource, as the copy Test of Time installs has; the probe
doesn't log it.

`ir50pal.c` loads the DLL and calls its DriverProc, as
`fixtures/probe-indeo3-8-bit`'s `ir32pal.c` does for Indeo 3. It makes eight
pictures of 64 by 64 whose 4 by 4 cells each have one colour, 256 colours in
each, spread over the RGB cube, and compresses each with the DLL as a key
frame. It logs GET_PALETTE's answer for an 8-bit and a 24-bit output, and
the header fields and 256 colours it writes for the 8-bit one. It asks again
for outputs of 8, 16, 24 and 32 bits whose biClrImportant is 77 and whose
colour table is all CCh bytes, and logs which of them it writes and the
header after the call; for an 8-bit output with a 108-byte header, and
where the colours go there; and with an uncompressed 24-bit input, which
isn't Indeo 5. Then it decodes each frame with a decompressor opened for
the case:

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
10. the same as case 8 in a top-down DIB;
11. to 8 bits, with GET_PALETTE's colours in the table, after SET_PALETTE
    of GET_PALETTE's colours with 234 to 245 set to black;
12. the same with only entry 100 set to black;
13. to 8 bits, with the cube in the table, after SET_PALETTE of the cube
    and then SET_PALETTE of NULL;
14. the same as case 9 in a top-down DIB;
15. ICM_DECOMPRESS to 16 bits;
16. the same as case 9 in 16 bits;
17. ICM_DECOMPRESS to 32 bits;
18. the same as case 9 in 32 bits;
19. ICM_DECOMPRESSEX at twice the picture's size, at (1, 1) of a DIB 4
    pixels larger each way than that, with the cube in the table.

It logs each call's answer and, for cases 1 to 6 and 11 to 13, how many
pixels differ from those of case 1 (each of case 1's standing for four of
case 5's), how many are outside indexes 10 to 245, and how many are in 234
to 245. For case 7 it logs how many differ
from case 1's, row for row of the frame. For cases 8 to 10 it compares the
frame's place with case 1's picture twice (case 0's for cases 9 and 14,
case 15's for 16, case 17's for 18 and case 5's for 19), with the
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
  bits included, but those for 32 bits: ICM_DECOMPRESSEX_BEGIN answers
  ICERR_BADFORMAT (-2), and ICM_DECOMPRESS and ICM_DECOMPRESSEX -100.
- GET_PALETTE writes biClrUsed 256 and biClrImportant 0, the default static
  colours at 0 to 9 and 246 to 255, 224 colours of its own at 10 to 233
  with PC_NOCOLLAPSE (4), and 12 more at 234 to 245 without it. It writes
  all of these for an output of 8, 16, 24 or 32 bits, over a biClrImportant
  of 77 and a table of CCh bytes, and leaves the header's other fields as
  they were. With a 108-byte header the colours go after it, at 108.
- GET_PALETTE with an input that isn't Indeo 5 answers ICERR_OK and leaves
  biClrImportant at 77.
- Without SET_PALETTE, every 8-bit pixel is one of indexes 10 to 233,
  whatever the output's colour table holds: cases 1, 2 and 4 are the
  same pixel for pixel, with none outside 10 to 245 or in 234 to 245.
- SET_PALETTE of its own colours changes nothing (case 6 is case 1), nor
  does one that differs from them only at 234 to 245 (case 11). One that
  differs at entry 100 (case 12) gives other pixels, some outside 10 to 245
  and some in 234 to 245, which the DLL's own palette never gives: it
  writes indexes of the palette it was given, as after SET_PALETTE of the
  cube (case 3). SET_PALETTE of NULL takes it back to its own (case 13 is
  case 1).
- Twice the size (case 5), the pixels are its own colours, but not
  case 1's doubled: 9552 to 10324 of each picture's 16384 differ.
- A top-down 8-bit output (case 7) gets case 1's indexes, row for row of the
  frame.
- ICM_DECOMPRESSEX counts the destination rectangle's top from the DIB's
  bottom: the frame at (1, 1) has one row of the DIB below it, in bottom-up
  and top-down DIBs of 8 and 24 bits, in a bottom-up one of 16, and at
  twice the frame's size (cases 8 to 10, 14, 16 and 19). Its pixels are
  those of the frame on its own, so the dither goes by the frame's pixels
  wherever the frame goes.

`check_model.py` reads the dump back. It puts the compressed frames in
an AVI, has FFmpeg decode them to their YVU9 planes, and counts the
pixels of cases 1 and 5 whose index differs from rust-dos's model of
the DLL's dither (`src/win32/vfw/indeo5.rs`), with the rows they are in.
Then it gives each threshold of the model's matrices the range of values
that miss no pixel at the frame's size, with the others held, and counts
the misses of the chroma averages rounded up, and averaged with the block
below before the block to the right. Run on this probe's dump
(`python check_model.py IR50PAL.BIN WORKDIR`), it gives:

```
case 1 (zoom 1): 0 of 32768 pixels differ from the model
case 5 (zoom 2): 891 of 131072 pixels differ from the model (row 127: 891)
luma thresholds that miss nothing, by row:
   22..22  10..10  18..18  14..14
   18..18  14..14  22..22  10..10
   10..10  22..22  14..14  18..18
   14..14  18..18  10..10  22..22
U thresholds that miss nothing, by row:
   94..94  82..82  90..90  74..74
   78..78  86..86  66..66  70..70
   90..90  74..74  94..94  82..82
   66..66  70..70  78..78  86..86
V thresholds that miss nothing, by row:
   66..66  74..74  70..70  82..82
   86..86  78..78  94..94  70..70
   70..70  82..82  66..66  74..74
   94..94  70..70  86..86  78..78
chroma averages rounded up: 756 of 32768 pixels differ
chroma averaged down the block first: 40 of 32768 pixels differ
```

Each threshold is the only value that fits. The unit test
`the_model_matches_the_probe_dump` in `indeo5.rs` decodes the same frames
with the decoder rust-dos uses and gives the same counts: 0 at the
frame's size, and 891 at twice it, all in the last row. That row fits
neither the last source row averaged with itself, as rust-dos has it, nor
rows of zeros or the first row; what the DLL averages it with is open.

Open, in #3960: the rule by which the DLL writes indexes of a palette
given with SET_PALETTE (rust-dos writes the nearest of its colours, which
gives the DLL's index for about 16% of case 3's pixels), its refusal of 32
bits, where the dither starts in a frame whose size isn't a multiple of 4
(these frames are 64 by 64), and the last row at twice the size.
