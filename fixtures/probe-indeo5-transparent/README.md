# What Indeo 5 writes for transparent pixels

An Indeo 5 stream can say which pixels of a frame are transparent, and
name a colour for them. Rent-A-Hero (1998) lays such films over its intro
(#1151). The question was what Windows 98 SE's codec writes for those
pixels to its outputs (#1161).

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
  and has a mask of its own: the right 24 pixels of each row;
- `part`: a key frame with that colour that is opaque only in a rectangle
  of 32 by 40, 24 from the left and 8 from the top, which its trailer names;
  the mask has each row's difference from the row above;
- `part_type_2`: the same mask on a frame of type 2, which changes no pixel;
- `empty`: a key frame with an empty rectangle and a mask of one value,
  transparent;
- `plain`: a key frame of a stream without transparency;
- `null`: a frame of type 4, which repeats the one before.

The log has these parts. The output is filled with EEh before each frame.

- For each output and place in the probe's `cases`: `colour` and then
  `inter` from a decompressor opened for the case, and `no_colour` and then
  `inter` from another. It has each call's answer, how many of the output's
  bytes are still EEh, rows 0 and 17 of the output's memory as runs
  (`24xc8285a` is 24 pixels of C8285Ah), and how often each value stands in
  the left and the right 24 columns.
- `colour` and `no_colour` to YUY2, UYVY, YV12 and YVU9, with the answers of
  QUERY, BEGIN and DECOMPRESS and the first row of each plane.
- A film to 24 and to 8 bits: the frames above one after the other between
  one BEGIN and END, with two calls that have no data (biSizeImage 0). For
  each it has the answer, the first pixel, and groups of rows from the
  bottom, whose runs say what the pixels are: `C` what the transparent ones
  of `colour` get in that output, `0` zero, `E` still EEh, `.` another. In 8
  bits it goes on after SET_PALETTE of the cube (below), and both go on after
  END and another BEGIN.
- The 16-bit words, 5:5:5 and 5:6:5 (BI_BITFIELDS), of `colour` with each of
  128 transparency colours in place of its own.
- The indexes of those in 8 bits, without SET_PALETTE and after SET_PALETTE
  of a palette: 40 greys and then a 6x6x6 cube ("the cube"), whose black is
  the last colour, 255, with the colour 4B9393h twice, at 5 and 200; the
  codec's own from GET_PALETTE, which it logs; and that with others at the
  entries that the log names, which are among the 128.
- The indexes without SET_PALETTE of a grid of 4096 colours, whose red,
  green and blue are each a multiple of 17, blue the fastest.

`build.sh` builds `IR50TR.EXE` with MinGW-w64. `tools/guest_probe.py` ran
it on Windows 98 SE in 86Box as `C:\IR50TR.EXE`:
`results-win98se-86box.txt` is its log, `C:\IR50TR.TXT`.

What Windows 98 SE's codec does:

- In 24, 16 and 8 bits transparent pixels get the stream's transparency
  colour, and the others the picture. The output doesn't keep what it had
  there. The colour is the same in bottom-up and top-down outputs, at (1, 1)
  of a larger one, and at twice the size.
- What is transparent goes by the mask of the last frame, for each of the
  kinds of mask above. `inter` shows the picture where the key frame was
  transparent. `null` leaves the picture and the mask. After `plain` nothing
  is transparent.
- Without a transparency colour the pixels get black, in 8 bits the index of
  black: 0 in its own palette, 255 in the cube. But after a frame with a
  colour, a key frame without one leaves that colour, also after END and
  another BEGIN.
- 5:5:5 and 5:6:5 have the high bits of each channel: the rest is cut off.
- In 8 bits the index is the nearest colour of the 256 of the palette, by the
  sum of the squared differences of red, green and blue, the first of two
  that are as near. That is so for all 128 colours in the cube, and in the
  codec's own palette, as GET_PALETTE gave it in this run, for them and for
  the 4096 of the grid.
- The codec's own palette given back counts as its own, also with others at
  234 to 245 or at the static entries, 0 to 9 and 246 to 255: the 128 indexes
  are the same, though those others are among the 128 colours. With another
  at 100 that one counts.
- The opaque pixels of these streams in 8 bits aren't those of the dither
  that `fixtures/probe-indeo5-8-bit` found for streams without transparency:
  at rows 0 and 17 of `colour`, bottom-up and top-down, `indeo5.rs`'s model
  of that gives another index for a large part of them (#3960).
- SET_PALETTE in the middle of a film counts from the next frame on, without
  another BEGIN.
- GET_PALETTE's colours at 234 to 245 weren't those of
  `fixtures/probe-indeo5-8-bit` in this run. The other 244 were. rust-dos
  has the other probe's, so without SET_PALETTE 9 of the 128 colours and 389
  of the grid's get another index in it than here (#3960).
- In YUY2, UYVY and YV12 transparent pixels keep the picture's own values,
  the same with and without a transparency colour. It refuses YVU9.
- ICM_DECOMPRESS with biSizeImage 0 and a buffer of zeros answers -100 and
  writes nothing, with ICDECOMPRESS_NULLFRAME and without. With that flag and
  a frame's data it decodes the frame. rust-dos repeats the picture for
  these calls (#3960).
- It refuses 32 bits: BEGIN answers -2 and DECOMPRESS -100, as in
  `fixtures/probe-indeo5-8-bit` (#3960).

The unit tests `transparent_indeo_5_pixels_are_windows`,
`an_indeo_5_film_with_transparency_goes_on_like_windows` and
`transparent_colours_take_the_indexes_of_windows` read the frames and the
log from here.
