# Direct3D 8 ProcessVertices clipping

The probe transforms XYZ vertices into an XYZRHW vertex buffer.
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

The text logs above are from the six-vertex version of the probe.
The current source also reads the adapter and device guard-band caps
and adds vertex 6 beyond the right edge of every reported band in
the default viewport. The table gives the clip-enabled results.

| Runtime and device | Device guard band (left, top, right, bottom) | Vertex 3, default viewport | Vertex 6, default viewport | Vertex 6, offset viewport |
|---|---|---|---|---|
| Win95 DX8.0a, Voodoo3 HAL | `0, 0, 0, 0` | `(1.5, 0.75, 0.8, 1)` | `(2000000.5, 0.5, 0.8, 1)` | `(2000000.5, 0.5, 0.8, 1)` |
| Win98 SE DX9.0c, reference | `-32768, -32768, 32767, 32767` | `(96, 16, 0.8, 1)` | `(2000000.5, 0.5, 0.8, 1)` | `(2000000.5, 0.5, 0.8, 1)` |
| Windows 11, HAL | `-100000000, -100000000, 100000000, 100000000` | `(96, 16, 0.8, 1)` | `(2000000.5, 0.5, 0.8, 1)` | `(96000032, 28, 0.65, 1)` |

Both HAL adapters reported the same guard band as their devices.
The Win98 SE run used D3D8.DLL 4.9.0.904 in an 86Box guest with
an S3 ViRGE configured. The HAL caps query returned `0x8876086a`
and HAL creation returned `0x8876086c`. The reference device
creation succeeded after setting a 16-bit desktop. Its vertices
behind the eye, past the near plane and past the far plane matched
the other runtimes. All its draw samples were black, so this run
supplies buffer results only.

The LEGO Racers 2 disc ships DirectX 8. Its redistributable's
DXSETUP.EXE reports file version 4.8.0.400. The clipping rule follows
the reported guard band, which is empty on the period Voodoo3.

Build `clip8.c` as a 32-bit Windows GUI program with `start` as
the entry point, linking KERNEL32, USER32 and MSVCRT. The probe
loads D3D8.DLL itself. It writes `C:\CLIP8.TXT` on Windows 95
and `CLIP8.TXT` in the working directory on Windows NT. Define
`TRY_REFERENCE_DEVICE` to request a 640x480 16-bit desktop and
try the reference device if HAL creation fails.
