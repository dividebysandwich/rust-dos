# GDI on a 16-bit DirectDraw surface's DC

This probe was for Lemmings Revolution, whose menu and results text
showed in a red so dark it could hardly be read. The game fills its
A4R4G4B4 textures through `IDirectDrawSurface::GetDC`: it draws the
picture into the surface's DC, then locks the surface and converts each
pixel from X1R5G5B5 to A4R4G4B4 itself. The built-in DirectDraw gave
the DC the surface's own 4-4-4-4 masks, so the game read 4-4-4-4 pixels
as 5-5-5 and its textures lost most of their red.

`getdc16.c` makes 8x2 system memory surfaces of 16 bits, each as
DDSCAPS_OFFSCREENPLAIN and as DDSCAPS_TEXTURE, in five formats:
R5G6B5, X1R5G5B5, A1R5G5B5, A4R4G4B4 and X4R4G4B4. For each surface
it logs:

- CreateSurface's result;
- GetDC's result, and the bit count, compression and bit fields of the
  DIB section the DC has selected (`GetObject` of a DIBSECTION);
- SetPixelV and GetPixel of white, red, green, blue and RGB(128,64,32)
  at row 0;
- a BitBlt of the same five colors into row 1 from a 24-bit DIB
  section;
- both rows' 16-bit values, read through Lock after ReleaseDC.

It writes the log to `C:\GETDC16\GETDC16.TXT`, shows the rows in a
message box, and shuts Windows down.

Build it with MinGW (WSL's `i686-w64-mingw32-gcc` was used):

```sh
i686-w64-mingw32-gcc -march=i386 -Wall -Wextra -Werror -Os -nostdlib \
    -Wl,--entry,_entry -Wl,--subsystem,windows getdc16.c -o GETDC16.EXE \
    -lddraw -lgdi32 -lkernel32 -luser32
```

## The run

Windows 98 SE (GetVersion C0000A04) booted inside rust-dos from an
installed disk image, on an S3 Trio with Windows' own driver, a
Pentium II and 128 MB. Its own DirectDraw and GDI ran the probe, from
Start, Run. `results-win98se.txt` is the log, read from Notepad, with
CRLF turned into LF. The 86Box Windows 98 SE machine was tried first,
but stopped at the Add New Hardware wizard before its `run=` line ran.
The answers come from Microsoft's DLLs, and none of them rests on the
emulated processor's timing.

## Results

- **GDI draws 5-6-5 only on a 5-6-5 surface.** The R5G6B5 surfaces'
  DC has a BI_BITFIELDS DIB section with the 5-6-5 masks. Every other
  surface that has a DC, X1R5G5B5, A1R5G5B5 and the A4R4G4B4 texture,
  has a BI_RGB one with no bit fields, and GDI writes 5-5-5 into it:
  white is 7FFF and red 7C00 in the A4R4G4B4 texture too, where its
  own format's white would be 0FFF.
- **System memory takes no A4R4G4B4 or X4R4G4B4 plain surface.**
  CreateSurface fails with DDERR_INVALIDPIXELFORMAT (88760091) for
  both as OFFSCREENPLAIN, and for X4R4G4B4 as a texture. The
  A4R4G4B4 texture is made.
- **SetPixelV and BitBlt round differently.** RGB(128,64,32) became
  3CE3 (15, 7, 3) through SetPixelV, and 4104 (16, 8, 4) through
  BitBlt from 24 bits. GetPixel gave 204080 for it on every format.

`results-rust-dos.txt` is the same probe on the built-in Windows 98 SE
of #4056 at ef56d6a58 (`svga_voodoo3`, `pentium_ii`, 128 MB). Its DIB
sections and the pixels BitBlt writes match Windows 98 SE's for every
surface that Windows makes. It still makes the 4-4-4-4 surfaces that
Windows refuses (#4053), and its SetPixelV and GetPixel round as
#4052 says.
