# How far Direct3D 7's ZBIAS moves a triangle

`zbias7.c` is a Win32 program that measures
`D3DRENDERSTATE_ZBIAS` on a Direct3D 7 hardware device. It fills a depth
buffer with a triangle, draws a second one in a parallel plane behind it
with a bias, and finds, by halving, the farthest one whose pixel at (8, 8)
still passes `D3DCMP_LESSEQUAL`. It does so at three depths and with eleven
values of the state, in each of the device's depth formats, or with
arguments only in one of 16 bits and one of 24 bits and a stencil. Its
arguments are the slope of both triangles, across and down, in 1 / 2^24 of
the depth range a pixel, what is drawn with the bias: a triangle (0), a line
(1), a point (2), a triangle's edge (3) or its corner (4), and what is looked
at: the depth test (0), the test after writes to render states 175 and 195
(1), or the depth that is written (2). It draws to a surface off the screen,
behind a window that it never shows, and changes no display mode. Build it
with MinGW:

    i686-w64-mingw32-gcc zbias7.c -o zbias7.exe -lddraw -ldxguid -luser32

`results-geforce-rtx-4080-windows-11.txt` has its output for every case
below, each after the command line that gave it. That is a GeForce RTX 4080
with NVIDIA's driver 32.0.16.2101 on Windows 11, build 26300, which gives a
Direct3D 7 program 0.0.0.0 as the driver's version.

What that system does, in every format measured, at every depth:

- **A triangle comes nearer by one step of its depth buffer and a quarter
  of its slope for each step of the state.** The slope is the larger of
  the depth's change to the next pixel across and to the next pixel down,
  whatever their signs. So with 24 bits and a slope of 1024 steps, a
  `ZBIAS` of 1 is 257 steps, and one of 16 is 4112.
- **The bias comes off the depth before that is rounded to a step.** With 16
  bits and a slope of 64 / 2^24, a quarter of a step, a `ZBIAS` of 4 is 4.25
  steps: 1088 / 2^24 at each of the three depths.
- **Lines and points don't move**, with any value of the state.
- **The edges and the corners of a triangle** drawn with
  `D3DRENDERSTATE_FILLMODE` as lines or points move as the filled
  triangle does, by the triangle's slope: an edge along which the depth
  changes by 1024 in a triangle with a slope of 4096 goes by 4096.
- **The depth that is written** has the bias too, for a triangle, its edges
  and its corners.
- **Past 16 it counts on**, at 17 and at 32. With FFFFFFFFh the pixel fails
  the test, at every depth tried.
- **Numbers written to 175 and 195**, Direct3D 9's
  `D3DRS_SLOPESCALEDEPTHBIAS` and `D3DRS_DEPTHBIAS`, change nothing, though
  the call returns 0. The triangle behind is drawn after a slope scale of -1
  and a bias of -1/16 went to them, the one in front after zeros.

What this stands for: a GPU, a driver and a Windows of today, which run
Direct3D 7's own calls. Microsoft's page "Depth Bias (Direct3D 9)" has the
same rule for the two states that replaced `ZBIAS`: a constant and a factor
of the slope, `m = max(abs(delta z / delta x), abs(delta z / delta y))`,
which "is not applied to any line and point primitive" and "needs to be
applied to triangles drawn in wireframe mode". No documentation gives the
two numbers for `ZBIAS` itself. The DirectX 8 page "Using Z-Bias" says only
that a higher value makes a polygon more likely to be seen. Drivers chose
their own: `fixtures/probe-voodoo3-zbias` has 3dfx's, without a slope. Not
measured: other makers' GPUs, NVIDIA's drivers of the time, triangles near
either end of the depth range, and Direct3D 8 and the versions before 7,
where rust-dos takes the same rule.
