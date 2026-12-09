# Direct3D 8 ProcessVertices clipping

The probe transforms XYZ vertices into an XYZRHW vertex buffer.
It reads the buffer, then draws the triangle that crosses the eye
from both the source and the destination. It samples five pixels
from its own render target. It runs each draw with clipping off
and on, for each setting of clipping during ProcessVertices.

The probe repeats the cases with an offset 48x48 viewport whose
depth range is 0.25 to 0.75, and with a `D3DUSAGE_DONOTCLIP` buffer.
Neither setting changes the homogeneous encoding. The offset
viewport changes the projected positions and can move a vertex
across the reported guard band.
The last two samples (y=54 and y=62) are outside that viewport.
An earlier draw can leave pixels there because clearing the offset
viewport does not clear the full back buffer.

`windows11.txt` is from native 32-bit Direct3D 8 on Windows 11.
Its clip-enabled ProcessVertices writes homogeneous positions for
the vertices behind the eye, past the near plane and past the far
plane. It writes screen coordinates for the side vertex inside
its guard band. With clipping enabled on both calls, both draws
light the same two bottom samples.

The probe reads the adapter and device guard-band caps. Vertex 6
lands beyond the right edge of every reported band in the default
viewport. The table gives the clip-enabled results.

| Runtime and device | Device guard band (left, top, right, bottom) | Vertex 3, default viewport | Vertex 6, default viewport | Vertex 6, offset viewport |
|---|---|---|---|---|
| Win98 SE DX9.0c, reference | `-32768, -32768, 32767, 32767` | `(96, 16, 0.8, 1)` | `(2000000.5, 0.5, 0.8, 1)` | `(2000000.5, 0.5, 0.8, 1)` |
| Windows 11, HAL | `-100000000, -100000000, 100000000, 100000000` | `(96, 16, 0.8, 1)` | `(2000000.5, 0.5, 0.8, 1)` | `(96000032, 28, 0.65, 1)` |

`win98se-dx9c-ref.txt` is from D3D8.DLL 4.9.0.904 in an 86Box guest
with an S3 ViRGE configured. The HAL caps query returned `0x8876086a`
and HAL creation returned `0x8876086c`. The reference device creation
succeeded after setting a 16-bit desktop. Its vertices behind the
eye, past the near plane and past the far plane matched Windows 11.
All its draw samples were black, so this run supplies buffer results
only.

The clipping rule uses the band the device reports. The Voodoo3's
3dfx driver 4.12.01.0666 reports none through DirectX 8.0a, as
measured in 86Box (`../voodoo3-guard-band`, #3582), so the viewport
is the limit there, and the side vertex 3 takes the homogeneous
encoding too. `win95-dx8a.txt` records an observation of that driver
and runtime on rust-dos's own emulated Voodoo3, with the same zero
band. That observation does not establish independent rendering
behavior.

Build `clip8.c` as a 32-bit Windows GUI program with `start` as
the entry point, linking KERNEL32, USER32 and MSVCRT. The probe
loads D3D8.DLL itself. It writes `C:\CLIP8.TXT` on Windows 95
and `CLIP8.TXT` in the working directory on Windows NT. Define
`TRY_REFERENCE_DEVICE` to request a 640x480 16-bit desktop and
try the reference device if HAL creation fails.
