# GDI on a DirectDraw surface's DC

This probe was for Lemmings Revolution, whose menu and results text
showed in a red so dark it could hardly be read. The game fills its
A4R4G4B4 textures, made in system memory, through
`IDirectDrawSurface::GetDC`: it draws the picture into the surface's
DC, then locks the surface and converts each pixel from X1R5G5B5 to
A4R4G4B4 itself. The built-in DirectDraw gave the DC the surface's own
4-4-4-4 masks, so the game read 4-4-4-4 pixels as 5-5-5 and its
textures lost most of their red.

`getdc16.c` logs the display's bits per pixel (`GetDeviceCaps` of
BITSPIXEL) and the DirectDraw device identifier, and GetObject of DIB
sections that CreateDIBSection makes (16 bits BI_RGB, BI_BITFIELDS
5-6-5 and 5-5-5, 24 bits, 32 bits BI_RGB and BI_BITFIELDS) and of a
CreateCompatibleBitmap of each. Then it makes 8x2 surfaces in twelve
formats: R5G6B5, X1R5G5B5, A1R5G5B5, A4R4G4B4, X4R4G4B4, B5G6R5,
A8R3G3B2, P8 of 16 bits, A8P8, R8G8B8, X8R8G8B8 and A8R8G8B8. Each is
asked for as DDSCAPS_OFFSCREENPLAIN and as DDSCAPS_TEXTURE, in system
memory and in video memory (but no 32-bit texture in video memory: the
Voodoo3's driver stopped answering at the first one). It does that
twice, once at the desktop's mode with DDSCL_NORMAL, and once in an
exclusive 640x480 mode of 16 bits, where it also takes the primary
surface's DC. For each surface it logs:

- CreateSurface's result;
- GetDC's result, the DC's object type and BITSPIXEL, and the bit
  count, compression and bit fields of the DIB section the DC has
  selected (`GetObject` of a DIBSECTION), and of a
  CreateCompatibleBitmap of the DC;
- SetPixelV and GetPixel of white, red, green, blue and RGB(128,64,32)
  at row 0;
- a BitBlt of the same five colors into row 1 from a 24-bit DIB
  section;
- both rows' pixels, read through Lock after ReleaseDC.

It writes the log to `C:\GETDC16\GETDC16.TXT` after each surface, so
that a run that stops keeps what it found, and shuts Windows down at
the end.

Build it with MinGW (WSL's `i686-w64-mingw32-gcc` was used):

```sh
i686-w64-mingw32-gcc -march=i386 -Wall -Wextra -Werror -Os -nostdlib \
    -Wl,--entry,_entry -Wl,--subsystem,windows getdc16.c -o GETDC16.EXE \
    -lddraw -lgdi32 -lkernel32 -luser32
```

## The runs

Windows 98 SE (GetVersion C0000A04), installed on a disk image and
booted inside rust-dos on a Pentium II with 128 MB, ran the probe from
the `run=` line of its WIN.INI. The desktop was 8 bits a pixel on
both:

- `results-win98se-s3.txt`: an S3 Trio64 with Windows' own driver
  (`S3.dll` 4.10.0.1686) and Windows 98 SE's DirectX 6.1 (DDRAW.DLL
  4.06.03.0518).
- `results-win98se-voodoo3.txt`: a Voodoo3 with 3dfx's driver
  (`3dfx32v3.dll` 4.11.1.1151) and DirectX 7 (DDRAW.DLL
  4.07.00.0700), the card the Lemmings Revolution scene uses.

The logs were read from the disk image after the run, with CRLF turned
into LF.

These runs count as evidence of what Windows does because Microsoft's
code gives every answer: GetDC's DIB section comes from DirectDraw,
and GDI's DIB engine draws into it in software, with the display
card's driver only making the surfaces it holds in video memory. The
card, its driver and the display's depth are in each log. The built-in
Windows rounds SetPixelV and GetPixel on 16-bit surfaces otherwise
(#4052), and the logs show Windows' own rounding, so Microsoft's code
answered and not the built-in one. No answer rests on the emulated
processor's timing. The 86Box Windows 98 SE machine was tried first,
for the earlier version of this probe, but stopped at the Add New
Hardware wizard before its `run=` line ran.

## Results

Both cards gave the same answer for every surface both of them made.

- **GDI draws 5-6-5 only on a 5-6-5 surface.** The DC of an R5G6B5
  surface, in system or video memory, as a texture or plain, and the
  16-bit primary's DC, have a BI_BITFIELDS DIB section with the 5-6-5
  masks. Every other 16-bit RGB surface that has a DC (X1R5G5B5,
  A1R5G5B5, A4R4G4B4, X4R4G4B4, B5G6R5, A8R3G3B2) has a BI_RGB section,
  and GDI writes 5-5-5 into it: white is 7FFF and red 7C00, where an
  A4R4G4B4 surface's own white would be 0FFF.
- **GetObject gives a BI_RGB section's bit fields as 0.** That holds
  for GetDC's sections of 16, 24 and 32 bits, for CreateDIBSection's
  BI_RGB sections, and for CreateCompatibleBitmap of a DC with either
  selected, which takes the section's compression and bit fields. A
  BI_BITFIELDS section's are its masks.
- **The DC is a memory DC** (`GetObjectType` 10, OBJ_MEMDC) with a DIB
  section selected, for the primary too.
- **A palette-indexed surface of 16 bits has no DC.** Neither driver
  makes a P8 or A8P8 surface of 16 bits in system memory
  (DDERR_INVALIDPIXELFORMAT, 88760091). The Voodoo3 makes both as
  textures in video memory, and GetDC fails on them with
  DDERR_CANTCREATEDC (88760249).
- **Which formats CreateSurface takes depends on the driver.** The S3
  makes no surface in video memory at the 8-bit desktop, no texture in
  video memory at all (8876014A), and in a 16-bit mode only the R5G6B5
  plain one; in system memory it refuses A4R4G4B4, B5G6R5 and A8R3G3B2
  plain surfaces and X4R4G4B4 ones. The Voodoo3 makes every RGB format
  in video memory, and of the RGB formats in system memory refuses only
  the X4R4G4B4, B5G6R5 and A8R3G3B2 plain surfaces.
- **SetPixelV and BitBlt round differently.** RGB(128,64,32) became
  3CE3 (15, 7, 3) through SetPixelV, and 4104 (16, 8, 4) through
  BitBlt from 24 bits, on every 5-5-5 surface. GetPixel gave 204080
  for it on every format.

`results-rust-dos.txt` is the same probe on the built-in Windows 98 SE
of #4056 at c77c42f47 (`svga_voodoo3`, `pentium_ii`, 128 MB, a 16-bit
desktop). For every surface that both it and Windows on the Voodoo3
make, the DIB sections, CreateCompatibleBitmap's sections and the
16-bit pixels BitBlt writes match. What still differs waits as issues:

- SetPixelV's rounding and GetPixel on 16-bit surfaces (#4052).
- Which formats CreateSurface takes (#4053): the built-in DirectDraw
  makes X4R4G4B4, B5G6R5 and A8R3G3B2 plain surfaces in system memory,
  which neither driver makes, and no 16-bit palette-indexed surface in
  video memory, which the Voodoo3 makes as a texture.
- BitBlt from 24 bits into a 32-bit surface: Windows set the top byte
  of the red pixel to FF (FFFF0000), the built-in Windows leaves it 0
  (#4065).
