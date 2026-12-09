# Direct3D 8 ProcessVertices clipping

The probe transforms six XYZ vertices into an XYZRHW vertex buffer.
It reads the buffer, then draws the triangle that crosses the eye
from both the source and the destination. It samples five pixels
from its own render target. It runs each draw with clipping off
and on, for each setting of clipping during ProcessVertices.

The probe repeats the cases with an offset 48x48 viewport whose
depth range is 0.25 to 0.75, and with a `D3DUSAGE_DONOTCLIP` buffer.
Neither setting changes the homogeneous positions on either
runtime. The offset viewport changes the projected positions.

`win95-dx8a.txt` is from Windows 95 OSR2.5 running DirectX 8.0a
with the 3dfx Voodoo3 driver 4.12.01.0666, on rust-dos's Voodoo3.
With clipping enabled during ProcessVertices, the four vertices
outside the view volume retain homogeneous positions. With clipping
also enabled at draw time, both draws light the same two bottom
samples.

`windows11.txt` is from native 32-bit Direct3D 8 on Windows 11.
Its clip-enabled ProcessVertices writes the same homogeneous
positions for the vertices behind the eye, past the near plane and
past the far plane. It writes screen coordinates for the side-plane
vertex. With clipping enabled on both calls, both draws light the
same two bottom samples.

The LEGO Racers 2 disc ships DirectX 8. Its redistributable's
DXSETUP.EXE reports file version 4.8.0.400. The clipping rule follows
the period DirectX 8 runtime on the card this game uses.

Build `clip8.c` as a 32-bit Windows GUI program with `start` as
the entry point, linking KERNEL32, USER32 and MSVCRT. The probe
loads D3D8.DLL itself. It writes `C:\CLIP8.TXT` on Windows 95
and `CLIP8.TXT` in the working directory on Windows NT.
