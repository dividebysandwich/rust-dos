# Colours at 16 bits a pixel on Windows 98 SE

Five programs log the pixels that GDI makes of colours on a 16-bit
display, and the colours it gives back for pixels. They make their
bitmaps from numbers.

- `dib16.c` (`DIB16.EXE`) sets a mode of 640x480 with DirectDraw and
  draws bits of 1, 4, 8, 16, 24 and 32 bits a pixel on DirectDraw
  surfaces, bitmaps of the display's and DIB sections, by each call that
  takes them. It also logs `SetPixel`, pens, text, `GetPixel`,
  `GetDIBits`, and `GetBitmapBits` and `SetBitmapBits` of part of a
  bitmap. A row of pixels that an earlier line had is named instead of
  repeated.
- `colour16.c` (`COLOUR16.EXE`) sets the mode with
  `ChangeDisplaySettings`. It logs the system's colours and grays by
  each call, solid brushes, pattern brushes, how pictures of each width
  and four heights are drawn, which pixels `TransparentBlt` leaves out
  for a colour, and which ones a blit to a monochrome bitmap makes 1 for
  a background colour.
- `screen16.c` (`SCREEN16.EXE`) draws 20 colours through a window's DC and
  in a compatible bitmap, by `SetPixel`, a pen, text, and pictures of 8,
  16, 24 and 32 bits. It logs the pixels, `GetPixel` and
  `GetNearestColor` of both, and what a blit from the screen to 32 bits
  and an XOR on it give. Its result is the Voodoo 3's.
- `draw16.c` (`DRAW16.EXE`) logs what the others leave out, on a window and
  in a bitmap: `GradientFill` in its three modes, `AlphaBlend`,
  `TransparentBlt` from each format, blits from the window to 1 bit, flood
  fills, raster operations, DIB sections as targets, icons, letters,
  `GetDIBits`, a GIF that `OleLoadPicture` loads, and films of 8 bits, RLE8
  and 16 bits by `DrawDibDraw`, MCI's `avivideo` and its `MPEGVideo`. At its
  end it runs `bits16.c` (`BITS16.EXE`), a Win16 program that logs
  `GetBitmapBits` and `SetBitmapBits` by count.

Build them with `build.sh`. Each result is from Windows 98 SE (English)
on 86Box 6.0, run with `tools/guest_probe.py`:

- `results-*-voodoo3.txt`: a Voodoo 3 3000 PCI (`--set
  Video.gfxcard=voodoo3_3k_pci`) with 3dfx's driver 4.12.01.0666 and
  DirectX 7, whose pixels are 5:6:5;
- `results-*-virge.txt`: the standard machine's S3 ViRGE, whose pixels
  are 5:5:5.

## What they show

The screen and a compatible bitmap get the same pixels and give the same
colours back, in every line of `results-screen16-voodoo3.txt`.

For a channel of n bits, with c the colour's 8 bits and v the pixel's:

- A colour table's colour and a COLORREF (`SetPixel`, a pen, a letter's and
  its background's, a flood fill's) become max(0, c - half a step) with its
  low bits cut off. Half a step is 4 for 5 bits and 2 for 6. So 4, 4, 4 is
  black.
- A pixel of 24 or 32 bits only has its low bits cut off. So have the
  colours of a colour table when `TransparentBlt` or `AlphaBlend` draws the
  picture. An icon, a GIF of `OleLoadPicture`'s, `DrawDibDraw` and MCI's
  films keep the first rule, also when the film is RLE8.
- A 5:5:5 pixel's green gets a 0 as its sixth bit in 5:6:5, and a 5:6:5
  one's loses it.
- `GetPixel`, `SetPixel`'s result and `GetNearestColor` give v + 1 at the
  channel's place in 8 bits, but 0 for 0 and 255 for the highest. That
  colour set with `SetPixel` makes the same pixel again.
- A blit to 32 bits and `GetDIBits` fill the new low bits with the lowest
  bit of v.
- `TransparentBlt` from 16 bits leaves out the pixel of max(0, c - 1) with
  its low bits cut off. The ViRGE's lines for a second channel are empty
  because their source has 5:6:5 pixels.
- A blit to a monochrome bitmap makes 1 of the pixel that `SetPixel` of the
  source DC's background colour would store. The white of 5:5:5 bits is
  0xFFDF in a 5:6:5 bitmap, which the background 255, 252, 255 names and
  255, 255, 255 doesn't. The ViRGE's bitmaps are 5:5:5, so bit 15 of the
  values in its lines doesn't count.
- A pattern brush's pixels follow the rule of the bits it came from.
- A solid brush is dithered over 8x8 pixels, each channel by itself, unless
  the display can show its colour. The built-in GDI doesn't do this (#5035).
- `GradientFill` dithers 16-bit pixels from the corner of the DC's window or
  bitmap in all its modes, wherever the window stands on the screen.
  `SetViewportOrgEx` doesn't move the pattern.
- A film of 5:5:5 pixels by `DrawDibDraw` or `avivideo` follows the rule for
  those.
- A blit to a 1-bit section makes 1 or 0 of some pixels by whether their
  column on the screen, or in the bitmap they come from, is even.
- `SRCINVERT`, `NOTSRCCOPY` and the other raster operations work on 5:6:5
  pixels, the source's made by the rules above first.
- `GetBitmapBits` and `SetBitmapBits` copy the number of bytes asked for,
  also within a row. A count of 0 or less gives 0 and error 87, and
  `GetBitmapBits` without a buffer gives 0. In a Win16 program a negative
  count means all the bits.

3dfx's driver cuts the low bits off 8-bit pictures of a single row too, when
they are copied at their own size on the desktop (`height 1` in
`results-colour16-voodoo3.txt`), but not in the mode that DirectDraw set.
The ViRGE's driver takes the general rule there, and so does the built-in
GDI. That is also why the 8-bit outlines of `ExtFloodFill` in
`results-draw16-voodoo3.txt` leak. On the ViRGE, 32-bit pixels can set bit
15, which 5:5:5 doesn't use, and so can `SetPixel` and a text's background
for white. `AlphaBlend` of 5:6:5 pixels rounds some channels a step higher
there than here. A blit of 24-bit pixels to 32 bits leaves bits of the next
pixel in the top byte there, and 0 here. On the Voodoo 3, a Win16
`SetBitmapBits` of exactly the bitmap's 24 bytes sets 20 of them, though it
returns 24. `TransparentBlt` from 1 bit draws nothing there and returns TRUE
(#5118). In `play a to N`, the films show frame N at the end there (#5119),
and `DrawDibDraw` draws RLE8, which the built-in Windows refuses (#5120). A
GIF and 8-bit films that `DrawDibDraw` decodes are only cut off here
(#5125). `TransparentBlt` from 4 bits leaves out 040404 for the color 010203
there, and draws it here (#5126). `MPEGVideo`'s film of 16 bits is black in
the Voodoo 3's log, and here it shows.
