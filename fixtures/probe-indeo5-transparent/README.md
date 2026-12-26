# What Indeo 5 writes for transparent pixels

An Indeo 5 stream can say which pixels of a frame are transparent, and
name a colour for them. Rent-A-Hero (1998) lays such films over its intro
and keys the colour out (#1151). The question was what Windows 98 SE's
codec writes for those pixels to outputs of 8, 16 and 24 bits (#1161).

`ir50tr.c` opens the codec with ICOpen and calls it with ICSendMessage.
Windows 98 SE's SYSTEM.INI names `ir50_32.dll` for IV50, whose version in
this image is R.5.04.15.2.41 (`fixtures/probe-indeo5-8-bit`); the probe
doesn't log either. Its frames of 64 by 64 were written for it bit by
bit:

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
ICM_DECOMPRESS_SET_PALETTE of a 6x6x6 cube with 40 greys after it, and logs
each colour (red, green, blue) with the index its pixels got.

`build.sh` builds `IR50TR.EXE` with MinGW-w64. `tools/guest_probe.py` ran
it on Windows 98 SE in 86Box as `C:\IR50TR.EXE`:
`results-win98se-86box.txt` is its log, `C:\IR50TR.TXT`.

What Windows 98 SE's codec does:

- Transparent pixels get the stream's transparency colour in every
  output it takes: the colour itself in 24 bits, its channels' top 5 bits
  in 16 bits (64ABh), and in 8 bits one index for all of them. The output
  doesn't keep what it had there.
- Without a transparency colour they get black: 0 in 16 and 24 bits, and
  index 0 in 8 bits, in its own palette and in the cube, where 0 is black.
- The other pixels are the picture's. `inter` shows the picture where the
  key frame was transparent, and the colour at its own mask.
- ICM_DECOMPRESSEX at (1, 1) and at twice the size does the same.
- In 8 bits after SET_PALETTE the index is the nearest colour of the given
  palette, by the sum of the squared differences of red, green and blue: all
  128 colours.
- In 8 bits with its own palette the index is the nearest one in the same
  way, the static colours included, if the 12 colours at 234 to 245 are left
  out: 126 of the 128 colours. The other two got indexes 241 (for 6F6F93h)
  and 245 (for DBB7DBh), whose colours in the palette that GET_PALETTE gives
  aren't near. The DLL compares with other colours at 234 to 245 than the
  ones it gives.
- It refuses 32 bits: BEGIN answers -2 and DECOMPRESS -100, as in
  `fixtures/probe-indeo5-8-bit`.

The unit tests `transparent_indeo_5_pixels_are_windows` and
`transparent_colours_take_the_indexes_of_windows` read the frames and the
log from here. What the DLL writes for transparent pixels to a YUV output
wasn't probed (#1161); rust-dos gives Indeo 5 no YUV output.
