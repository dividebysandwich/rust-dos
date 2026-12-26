# What Indeo 5 writes for transparent pixels

An Indeo 5 stream can say which pixels of a frame are transparent, and
name a colour for them. Rent-A-Hero (1998) lays such films over its intro
and keys the colour out (#1151). The question was what Windows 98 SE's
codec writes for those pixels to outputs of 8, 16 and 24 bits (#1161).

`ir50tr.c` opens the codec with ICOpen and calls it with ICSendMessage. The
log's first line has the DLL that IV50 opens, Windows 98 SE's own
`C:\WINDOWS\SYSTEM\IR50_32.DLL`, and its file version in hex,
5.0402.000F.0029, whose text is R.5.04.15.2.41
(`fixtures/probe-indeo5-8-bit`). The probe's frames of 64 by 64 were written
for it bit by bit:

- `colour`: a key frame whose left 24 pixels of each row are transparent,
  with the transparency colour red 200, green 40 and blue 90 (C8h, 28h,
  5Ah);
- `no_colour`: the same without a transparency colour;
- `inter`: a frame that depends on the one before it, changes no pixel,
  and has a mask of its own: the right 24 pixels of each row.

For each output and place in the probe's `cases`, it decodes `colour` and
then `inter` with a decompressor opened for the case, and `no_colour` and
then `inter` with another. The output is filled with EEh before each
frame. The log has each call's answer, how many of the output's bytes are
still EEh, rows 0 and 17 of the output's memory as runs (`24xc8285a` is 24
pixels of C8285Ah), and how often each value stands in the left and the
right 24 columns. Then it decodes `colour` to 8 bits with 128 other
transparency colours, first with the codec's own palette and then after
ICM_DECOMPRESS_SET_PALETTE of a palette with 40 greys and then a 6x6x6 cube,
whose black is the last colour, 255, and which has the colour 4B9393h
twice, at 5 and 200. It logs each colour (red, green, blue) with the index
its pixels got.

`build.sh` builds `IR50TR.EXE` with MinGW-w64. `tools/guest_probe.py` ran
it on Windows 98 SE in 86Box as `C:\IR50TR.EXE`:
`results-win98se-86box.txt` is its log, `C:\IR50TR.TXT`.

What Windows 98 SE's codec does:

- Transparent pixels get the stream's transparency colour in every
  output it takes: the colour itself in 24 bits, its channels' top 5 bits
  in 16 bits (64ABh), and in 8 bits one index for all of them. The output
  doesn't keep what it had there.
- Without a transparency colour they get black: 0 in 16 and 24 bits, and in
  8 bits the index of black, 0 in its own palette and 255 in the given one.
- The other pixels are the picture's. `inter` shows the picture where the
  key frame was transparent, and the colour at its own mask.
- ICM_DECOMPRESSEX at (1, 1) and at twice the size does the same, and so do
  top-down outputs.
- In 8 bits after SET_PALETTE the index is the nearest colour of the given
  palette, by the sum of the squared differences of red, green and blue, and
  the first of two that are as near: all 128 colours.
- In 8 bits with its own palette the index is the nearest one in the same
  way, the static colours included, if the 12 colours at 234 to 245 are left
  out: 126 of the 128 colours. The other two got indexes 241 (for 6F6F93h)
  and 245 (for DBB7DBh), whose colours in the palette that GET_PALETTE gives
  aren't near. So it doesn't go by the colours it gives for 234 to 245.
- It refuses 32 bits: BEGIN answers -2 and DECOMPRESS -100, as in
  `fixtures/probe-indeo5-8-bit`.

The unit tests `transparent_indeo_5_pixels_are_windows` and
`transparent_colours_take_the_indexes_of_windows` read the frames and the
log from here. What the DLL writes for transparent pixels to a YUV output
wasn't probed (#1161); rust-dos gives Indeo 5 no YUV output.
