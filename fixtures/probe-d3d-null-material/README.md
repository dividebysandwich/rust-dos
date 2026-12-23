# What Direct3D 3 to 6 light without a material

`D3DMAT.EXE` shows what a Direct3D device before Direct3D 7 does with a
vertex that has a normal while D3DLIGHTSTATE_MATERIAL is 0, the state of
a new device, and in a draw with D3DDP_DONOTLIGHT. Earthworm Jim 3D
draws its rooms with normals, lighting on and no material, through
`IDirect3DDevice3`'s DrawIndexedPrimitive.

On a 64x16 R5G6B5 surface filled blue (001F), with identity matrices, a
grey ambient light (808080) and no lights, it draws a quad that covers
the surface and logs its middle pixel. The vertices are green (07E0)
where the format has a colour. A lit vertex takes the material's
ambient colour times the grey: black with an empty material, dark red
(8000) with the red material the program makes. An unlit vertex
without a colour is white (FFFF), which no lit vertex is under the
grey light. Each device's first draw has no normal. Then it sets the
material state to 0, then to the red material's handle, then to 0
again, and draws each time:

- through `IDirect3DDevice`, D3DVERTEX in an execute buffer whose
  PROCESSVERTICES has D3DPROCESSVERTICES_TRANSFORMLIGHT;
- through `IDirect3DDevice2`, D3DVT_VERTEX with and without
  D3DDP_DONOTLIGHT through DrawPrimitive, DrawIndexedPrimitive and
  Begin and Vertex, and D3DVT_LVERTEX;
- through `IDirect3DDevice3`, XYZ|NORMAL|DIFFUSE with and without
  D3DDP_DONOTLIGHT through DrawPrimitive, DrawIndexedPrimitive, Begin
  and Vertex, and DrawPrimitiveVB; with the material, with
  D3DRENDERSTATE_LIGHTING (137) set off; with a red specular colour
  and SPECULARENABLE; XYZ|DIFFUSE, Earthworm Jim 3D's
  XYZ|NORMAL|RESERVED1|DIFFUSE|TEX2, D3DFVF_VERTEX with and without
  D3DDP_DONOTLIGHT and D3DFVF_LVERTEX; and ProcessVertices with
  D3DVOP_LIGHT into a vertex buffer whose colours were 11223344 and
  55667788, with and without D3DPV_DONOTCOPYDATA and from a source
  without a colour, logging the first vertex's colours.

It does this on each device that Direct3D lists but the Ramp device,
which would need an 8-bit palettized target that the program doesn't
make (#4559). A last pass sets a material, releases it and draws with
its handle. The log is `C:\PRB\D3DMAT.TXT`.

## Running it

`build.cmd` builds it with Visual Studio 2019's compiler in an x86
developer command prompt, without the C runtime. From the repository's
root, with the images that `docs/real-behaviour.md` describes:

    python tools/guest_probe.py --kind windows --image IMAGE \
        --set Video.gfxcard=voodoo3_3k_pci \
        --put 'fixtures/probe-d3d-null-material/d3dmat.exe=C:\PRB\D3DMAT.EXE' \
        --run 'C:\PRB\D3DMAT.EXE' --log 'C:\PRB\D3DMAT.TXT' \
        --done done --timeout 1800 --out OUT --work WORK

- `results-win98se-dx61-v3-86box.txt`: Windows 98 SE with its own
  DirectX 6.1 (DirectDraw and Direct3D 4.06.03.0518), a Voodoo 3 3000
  PCI and 3dfx's driver 4.11.01.1151. The run stopped in the HAL's
  `IDirect3DDevice3`, after LIGHTING was set off, and wrote nothing
  more in 30 minutes: the MMX and reference devices and the last pass
  aren't in it.
- `results-win98se-dx61-v3-86box-white.txt`: the same machine with
  the probe as it was at 777eb1294, with a white ambient light and
  fewer draws, on every device.
- `results-rust-dos-main.txt`: rust-dos before the change, with a
  Voodoo 3.
- `results-rust-dos.txt`: rust-dos with the change, with a Voodoo 3.

## What Windows does

On the RGB device, through every interface before `IDirect3DDevice7`,
and on every device in the earlier run with a white light:

- With the material state 0, a vertex isn't lit: it keeps its own
  diffuse colour (07E0) and its specular colour (FFE0 with the red
  specular added), and a vertex without a colour is white (FFFF). This
  holds for every draw call the program makes.
- With a material, the vertex is lit (8000).
- `IDirect3DDevice2` and `IDirect3DDevice3` light nothing in a draw
  with D3DDP_DONOTLIGHT, with a material too.
- With D3DRENDERSTATE_LIGHTING (137) set off, `IDirect3DDevice3`
  still lights (dark red), and the call returns D3D_OK. DirectX 6.1
  has no state 137, so this doesn't show what `IDirect3DDevice3` does
  with it on a later runtime; rust-dos keeps going by it (#4575).
- Setting the state back to 0 turns lighting off again.
- ProcessVertices with D3DVOP_LIGHT and the state 0 writes the vertex's
  own colour (FF00FF00), with D3DPV_DONOTCOPYDATA too, FFFFFFFE for a
  source without a colour, and 00010101 as the specular colour in
  every case, with the material too.

On the Voodoo 3's HAL, many draws of this run left the surface blue,
the draws without a normal (D3DLVERTEX) and those with
D3DDP_DONOTLIGHT among them, which no lighting rule explains; nothing
in the run says why, so the HAL's results here settle nothing. Its
other draws give the RGB device's colours. In the earlier run with a
white light, the HAL gave the RGB device's colours on every draw but
its first with a normal, through `IDirect3DDevice`, which left the
surface blue.

`results-rust-dos.txt` matches the RGB device on every line but the
LIGHTING one above and the ProcessVertices ones: when it was made,
rust-dos wrote 00000000 as the specular colour at the state 0 and
FF000000 with a material, left the destination's colours as they were
with D3DPV_DONOTCOPYDATA, and wrote FFFFFFFF for a source without a
colour. It writes Windows's colours since
(`fixtures/probe-d3d6-process-vertices`). Earthworm Jim 3D doesn't call
ProcessVertices. rust-dos lists no MMX or reference device.

rust-dos before the change lit these vertices with an empty material,
which made them black (0000), and `IDirect3DDevice3` ignored
D3DDP_DONOTLIGHT. With the change it still lights nothing with
LIGHTING off through `IDirect3DDevice3`, so that line differs from the
RGB device's. The Ramp device
keeps that rule in rust-dos, since the probe doesn't show what it
does.
