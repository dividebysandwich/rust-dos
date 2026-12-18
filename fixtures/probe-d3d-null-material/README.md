# What Direct3D 3 to 6 light without a material

`D3DMAT.EXE` shows what a Direct3D device before Direct3D 7 does with a
vertex that has a normal while D3DLIGHTSTATE_MATERIAL is 0, the state of
a new device, and in a draw with D3DDP_DONOTLIGHT. Earthworm Jim 3D
draws its rooms with normals, lighting on and no material.

On a 64x16 R5G6B5 surface filled blue (001F), with identity matrices, a
white ambient light and no lights, it draws a quad that covers the
surface and logs its middle pixel. The vertices are green (07E0) where
the format has a colour. A lit vertex takes the material's ambient
colour: black with an empty material, red (F800) with the material the
program makes. It sets the material state to 0, then to a red
material's handle, then to 0 again, and draws each time:

- through `IDirect3DDevice`, D3DVERTEX in an execute buffer whose
  PROCESSVERTICES has D3DPROCESSVERTICES_TRANSFORMLIGHT;
- through `IDirect3DDevice2`, D3DVT_VERTEX and D3DVT_LVERTEX;
- through `IDirect3DDevice3`, XYZ|NORMAL|DIFFUSE with and without
  D3DDP_DONOTLIGHT, XYZ|DIFFUSE, Earthworm Jim 3D's
  XYZ|NORMAL|RESERVED1|DIFFUSE|TEX2, D3DFVF_VERTEX and D3DFVF_LVERTEX,
  and XYZ|NORMAL|DIFFUSE through ProcessVertices with D3DVOP_LIGHT into
  a vertex buffer, whose first diffuse colour it logs.

It does this on each device that Direct3D lists but the Ramp device,
which draws only to 8-bit targets: the RGB, MMX and reference
rasterizers and the card's HAL. The log is `C:\PRB\D3DMAT.TXT`.

## Running it

`build.cmd` builds it with Visual Studio 2019's compiler in an x86
developer command prompt, without the C runtime. From the repository's
root, with the images that `docs/real-behaviour.md` describes:

    python tools/guest_probe.py --kind windows --image IMAGE \
        --set Video.gfxcard=voodoo3_3k_pci \
        --put 'fixtures/probe-d3d-null-material/d3dmat.exe=C:\PRB\D3DMAT.EXE' \
        --run 'C:\PRB\D3DMAT.EXE' --log 'C:\PRB\D3DMAT.TXT' \
        --done done --out OUT --work WORK

- `results-win98se-dx61-v3-86box.txt`: Windows 98 SE with its own
  DirectX 6.1 (DirectDraw and Direct3D 4.06.03.0518), a Voodoo 3 3000
  PCI and 3dfx's driver 4.11.01.1151.
- `results-rust-dos-main.txt`: rust-dos before the change, with a
  Voodoo 3.
- `results-rust-dos.txt`: rust-dos with the change, with a Voodoo 3.

## What Windows does

On every device (RGB, MMX, the reference rasterizer and the Voodoo 3's
HAL) and through every interface before `IDirect3DDevice7`:

- With the material state 0, a vertex isn't lit: it keeps its own
  diffuse colour (07E0), and a vertex without one is white (FFFF).
  ProcessVertices with D3DVOP_LIGHT writes the vertex's own colour
  (FF00FF00).
- With a material, the vertex is lit (F800).
- `IDirect3DDevice3` lights nothing in a draw with D3DDP_DONOTLIGHT,
  with a material too.
- Setting the state back to 0 turns lighting off again.

The one exception: on the Voodoo 3's HAL, the program's first draw of
a vertex with a normal, before any material was set, left the surface
blue, with Execute returning D3D_OK. That was the draw through
`IDirect3DDevice`, the first HAL device the program makes. A run of an
earlier version of the probe, which drew through no `IDirect3DDevice`,
showed the same for its first draw, through `IDirect3DDevice2`. The
same draws later in the run, with the material state back at 0, were
white. rust-dos draws white there.

`results-rust-dos.txt` matches Windows 98 SE on every line of the
RGB and HAL devices, apart from the material handles' values and that
first HAL draw. rust-dos lists no MMX or reference device.

rust-dos before the change lit these vertices with an empty material,
which made them black (0000), and `IDirect3DDevice3` ignored
D3DDP_DONOTLIGHT. The Ramp device keeps that rule in rust-dos, since
the probe doesn't show what it does.
