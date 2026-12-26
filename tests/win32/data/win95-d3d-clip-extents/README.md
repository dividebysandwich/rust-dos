# The 2D extents GetClipStatus reports for a triangle

`clipext.c` is for #2889. The Sims (2000) reads the clip status's 2D
extents after each draw, rounds them to whole pixels and redraws only
that rectangle under a Sim the next frame. The probe shows how the
extents that DirectX reports relate to the triangle's vertices and to
the pixels it fills. The unit test
`untransformed_vertices_extents_reach_a_pixel_further` in
`src/win32/ddraw/d3d/pipeline.rs` checks its case f=0.40.

For each case it clears a 64x64 16-bit target in system memory, resets
the extents with `SetClipStatus` (D3DCLIPSTATUS_EXTENTS2 and an empty
rectangle), draws one white triangle on IDirect3DDevice3's RGB device
with no lighting, no depth test and no culling, reads `GetClipStatus`
and scans the target for the filled pixels' first and last column and
row. The viewport is the whole target (D3DVIEWPORT2 with the clip
volume -1 to 1), the world, view and projection matrices identities.

The triangle's corners are at (10, 10), (40, 14) and (20, 41) on the
screen, moved by 0, 0.25, 0.4, 0.5, 0.6 and 0.75 pixel. Each is drawn
three ways: with `DrawPrimitive` of D3DFVF_XYZ | D3DFVF_NORMAL |
D3DFVF_TEX1 vertices, which Direct3D transforms (The Sims' vertex
format), with `DrawIndexedPrimitive` of the same, and with
`DrawPrimitive` of transformed D3DFVF_XYZRHW | D3DFVF_DIFFUSE
vertices. A thin sliver, as the edge of a limb, ends the list. The
probe writes `C:\CLIPEXT.TXT`.

## Build

```
i686-w64-mingw32-gcc -O1 -o clipext.exe clipext.c -lddraw -ldxguid -static -static-libgcc -Wall
```

MinGW-w64 GCC 10 (Ubuntu's `10-win32 20220113`). XXH3-128 of the
`clipext.exe` that ran: `939537b4d8a9fbc7e4e5a602c8c09270`.

## Results

`results-win95-dx7.txt`, from 86Box 6.0: Windows 95 OSR2.5 with
DirectX 7.0 (DDRAW.DLL and D3DIM700.DLL 4.07.00.0700), a Voodoo3 3000
with 3dfx's driver, on an ax6bc board with a Pentium II. The probe ran
from WIN.INI's `run=` line after a normal start.

What it shows:

- For the vertices Direct3D transforms, the extents reach exactly one
  pixel past the vertices on each side: x from 9.4 to 41.4 and y from
  9.4 to 42.4 for corners at 10.4 to 40.4 and 10.4 to 41.4.
  `DrawPrimitive` and `DrawIndexedPrimitive` report the same.
- For transformed vertices the extents are the vertices' own bounds.
- The filled pixels lie inside the vertices' bounds in every case, so a
  rectangle rounded from the extents of transformed-by-Direct3D
  vertices takes them all in.
- `GetClipStatus` gives back `dwFlags` 2 (the flags of the last
  `SetClipStatus`) and `dwStatus` 0x1000000.
