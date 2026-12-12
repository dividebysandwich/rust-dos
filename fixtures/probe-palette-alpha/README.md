# A palettized texture's alpha from a DDPCAPS_ALPHA palette

This probe was for Lemmings Revolution, which drew each lemming inside
a dark grey rectangle (#4074). The game's sprite sheets are 8-bit
palettized textures whose palettes it makes with DDPCAPS_8BIT |
DDPCAPS_ALPHA, so that each entry's `peFlags` byte is its alpha. It
draws them under the default D3DRENDERSTATE_TEXTUREMAPBLEND, MODULATE,
with an alpha test GREATER 239 that leaves out the sheet's background,
whose entry has alpha 0. The question was which alpha MODULATE takes
for such a texture: the palette's, or the vertex's, as for a texture
without alpha.

`palpha.c` logs the display driver and, for each Direct3D device that
IDirect3D3 lists, its texture caps, texture blend caps and alpha
compare caps. In an exclusive 640x480 mode of 16 bits, on the RGB
device and on the HAL, it draws an 8x8 texture of four quadrants,
palette entries 0 to 3:

| quadrant | entry | color | peFlags |
|---|---|---|---|
| top left | 0 | red | 00 |
| top right | 1 | green | FF |
| bottom left | 2 | blue | 80 |
| bottom right | 3 | white | 40 |

The other entries are black with FF. It draws the texture as one quad
of D3DTLVERTEX with diffuse 80FFFFFF over a 64x64 R5G6B5 target cleared
to gray (808080, 8410 in 5-6-5), through IDirect3DDevice3, and logs the
target's pixel at the middle of each quadrant, read through Lock. Each
texture is drawn with two palettes: one made with DDPCAPS_8BIT |
DDPCAPS_ALPHA (caps 404), and one with DDPCAPS_8BIT (caps 4) and the
same entries. Neither has DDPCAPS_ALLOW256, so a palette without
DDPCAPS_ALPHA keeps entry 0 black. The texture is in system memory, and
for the HAL also in video memory. The draws are:

- MODULATE, blended SRCALPHA / INVSRCALPHA;
- MODULATE, alpha test GREATER 239 and no blending, as the game does;
- MODULATEMASK, blended;
- MODULATEALPHA, blended;
- DECAL, blended;
- MODULATE's color with the first stage's alpha set directly to
  SELECTARG1(TEXTURE), blended.

It writes `C:\PALPHA\PALPHA.TXT` after each texture and shuts Windows
down at the end.

Build it with MinGW (WSL's `i686-w64-mingw32-gcc` was used):

```sh
i686-w64-mingw32-gcc -march=i386 -Wall -Wextra -Werror -Os -nostdlib \
    -Wl,--entry,_entry -Wl,--subsystem,windows palpha.c -o PALPHA.EXE \
    -lddraw -ldxguid -lgdi32 -lkernel32 -luser32
```

## The runs

Windows 98 SE (GetVersion C0000A04), installed on a disk image and
booted inside rust-dos on a Pentium II with 128 MB, ran the probe from
the `run=` line of its WIN.INI:

- `results-win98se-s3.txt`: an S3 Trio64 with Windows' own driver and
  Windows 98 SE's DirectX 6.1. It has no Direct3D HAL, so only
  Microsoft's RGB device draws, and every pixel comes from Microsoft's
  code.
- `results-win98se-voodoo3.txt`: a Voodoo3 with 3dfx's driver
  (`3dfx32v3.dll` 4.11.1.1151) and DirectX 7. The RGB device's pixels
  again come from Microsoft's code. The HAL's come from 3dfx's driver
  on rust-dos's emulation of the Voodoo3, so they show what the driver
  asks the card for only as far as that emulation is right.

The logs were read from the disk images after the runs, with CRLF
turned into LF.

## Results

The pixels below are 5-6-5, in quadrant order. The gray background is
8410.

- **MODULATE takes the palette's alpha.** With the DDPCAPS_ALPHA
  palette, Microsoft's RGB device, on both machines, draws 7bef 07e0
  39f7 9cf3 blended: the clear entry leaves the background, green is
  opaque, blue covers half of it and white a quarter. With the alpha
  test, only the opaque green quadrant is drawn (8410 07e0 8410 8410).
  The Voodoo3 HAL, with the texture in video memory, draws the same
  (8410 07e0 39f8 a514, and 8410 07e0 8410 8410 under the test).
- **Without DDPCAPS_ALPHA the vertex's alpha is used**, whatever the
  `peFlags` bytes hold: every quadrant is half covered (39e7 3de7 39f7
  bdf7 on the RGB device), and the alpha test passes nothing.
- **DECAL and the stage state SELECTARG1(TEXTURE)** draw the same as
  MODULATE on the RGB device, and on the HAL: both take the palette's
  alpha.
- **MODULATEALPHA multiplies the palette's alpha by the vertex's**:
  green is half covered, blue a quarter.
- **MODULATEMASK isn't the DirectX 5 formula on either device.** The
  RGB device doesn't list it in its blend caps (CF) and draws it as
  MODULATE. The Voodoo3 HAL lists it (FF) and draws 8410 4608 8410
  9492, which matches neither MODULATE nor the SDK's `cPix =
  lsb(aTex) ? cTex * cSrc : cSrc; aPix = aSrc`: that would draw the
  red quadrant, whose alpha's low bit is 0, as the vertex's white at
  half cover.
- **Caps.** Both RGB devices give texture caps DF and the Voodoo3 HAL
  8F: all have D3DPTEXTURECAPS_ALPHAPALETTE (80). Every device lists an
  8-bit palettized texture format.
- **GetCaps of a DDPCAPS_ALPHA palette gives 4**, without the
  DDPCAPS_ALPHA bit, and GetEntries gives back the `peFlags` bytes as
  they were set, with either palette.
- **The Voodoo3 HAL draws no texels from a system-memory texture**:
  every quadrant is 4208 with either palette.

`results-rust-dos.txt` is the same probe on the built-in Windows 98 SE
of this branch at f8d3d1ddc (`svga_voodoo3`, `pentium_ii`, 128 MB).
With the DDPCAPS_ALPHA palette its MODULATE, DECAL and stage-state
draws take the palette's alpha as Windows does, and the alpha test
passes only the opaque quadrant (8410 07e0 8410 8410) on both devices.
Its HAL draws the video-memory texture with the same pixels as the
Voodoo3's driver. Main e97125e01 gave the vertex's alpha there, and
its alpha test passed nothing. What still differs:

- GetCaps of a DDPCAPS_ALPHA palette gives 404, where Windows gives 4.
- The built-in RGB device rounds the blend differently (4217 and a514
  where Microsoft's gives 39f7 and 9cf3), and its HAL draws a
  system-memory texture, which the Voodoo3's driver doesn't.
- MODULATEMASK draws as MODULATE, as on Microsoft's RGB device, which
  doesn't offer it either. Neither built-in device lists it in its
  blend caps (CF).
