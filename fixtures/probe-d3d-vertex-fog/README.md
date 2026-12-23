# What Direct3D's vertex fog goes by

`D3DVFOG.EXE` shows what Direct3D takes for a vertex's distance when it
fogs vertices: z after the world and view matrices, or the w that the
projection matrix gives. Issue #5040.

It draws white quads at 100, 200, 210, 230 and 300 from the camera, one at
a time, over all of a 16x16 target, and reads the colour in the middle.
The fog is black, linear from 175 to 245. The camera is in the world, the
view or the projection matrix, or split between two of them. Other
projections have a w of twice the depth, of half of it and of 1, look
backwards along z, or look along x. The quads are D3DLVERTEX, D3DVERTEX
with lighting, and D3DTLVERTEX with a fog factor of their own in the
specular alpha. With fewer cameras it also draws exponential fog, vertex
fog with table fog, table fog alone, RANGEFOGENABLE, and an end before the
start.

A second round gives each device the fog's light states as it has them
when it is new, then draws exponential and linear fog without a start or
an end, a slope that runs past the eye, and cameras that are wholly in the
projection: one that looks down and back, with a w of 0.45 for each unit
of depth, and one that looks back along z.

It draws through `IDirect3DDevice` with execute buffers, and through
`IDirect3DDevice2`, `IDirect3DDevice3` and `IDirect3DDevice7` with
DrawPrimitive, on each device Direct3D lists but the Ramp one. It also
makes a device through one interface and draws through another of the same
device. The log is `C:\PRB\D3DVFOG.TXT`.

## Running it

`build.cmd` builds it with Visual Studio 2019's compiler in an x86
developer command prompt, without the C runtime. From the repository's
root, with the images that `docs/real-behaviour.md` describes:

    python tools/guest_probe.py --kind windows --image IMAGE \
        --set Video.gfxcard=voodoo3_3k_pci \
        --put 'fixtures/probe-d3d-vertex-fog/d3dvfog.exe=C:\PRB\D3DVFOG.EXE' \
        --run 'C:\PRB\D3DVFOG.EXE' --log 'C:\PRB\D3DVFOG.TXT' \
        --done done --timeout 1500 --out OUT --work WORK

- `results-win98se-86box.txt`: Windows 98 SE with DirectX 6.1 and 3dfx's
  driver 4.11.01.1151 on a Voodoo3.
- `results-win98se-dx7-86box.txt`: the same card with DirectX 7.0 and
  3dfx's driver 4.12.01.0666.
- `results-rust-dos.txt`: rust-dos with a Voodoo3.

3dfx's driver can give a picture without the last triangles right after a
scene, so the program waits 20 ms before it reads a card's target.

## What Windows does

Both versions of DirectX do the same.

| Device made through | Drawn through | Software devices | HAL |
|---|---|---|---|
| `IDirect3D`, `IDirect3D2` | `IDirect3DDevice` | w | w |
| `IDirect3D2` | `IDirect3DDevice2` | z | w |
| `IDirect3D3` | `IDirect3DDevice2`, `IDirect3DDevice3` | z | z |
| `IDirect3D7` | `IDirect3DDevice7` | z | z |

The software devices are RGB, MMX and the reference rasterizer. That one
reports D3DPRASTERCAPS_WFOG, as the Voodoo3 does, and fogs by z where the
Voodoo3 fogs by w, so the capability doesn't decide it.

- By w, the fog follows the projection: a w of twice the depth doubles the
  distance, and a w of 1 is nearer than the start. The view and world
  matrices count only through it, and so does a camera in the projection.
  RANGEFOGENABLE changes nothing.
- By z, the projection changes nothing. The sign of z counts: a quad in
  front of the camera with a z below 0 after the view matrix has no fog.
  RANGEFOGENABLE takes the distance from the eye. On a slope past the eye,
  the end behind it counts as having no fog: the slope isn't black in the
  middle, as it is where z's size counts.
- Before `IDirect3DDevice7`, D3DFOG_EXP and D3DFOG_EXP2 fog as
  D3DFOG_LINEAR does, from the start to the end. `IDirect3DDevice7` has
  the exponential curves. The start and the end are 0 on a new device of
  the others, so an exponential fog without them is full at any distance.
- Lit vertices fog as those with their own colour.
- A D3DTLVERTEX is fogged by its own specular alpha, whatever the vertex
  fog's mode.

## Where rust-dos differs

`results-rust-dos.txt` gives the same colours, to a step of the 16-bit
target, but for these, which are the same with and without vertex fog's
rule (#5107):

- Before `IDirect3DDevice7`, Windows draws nothing (07E0) where the
  projection moves the camera by the quad's distance from it or more. With
  the camera at 100, only the quads from 200 on show. rust-dos draws them.
  That goes for a camera that looks forward along z: all the quads of the
  cameras that look back show, 2000 from the origin as well.
- A device that fogs by z fogs nothing until a program sets the world or
  the view matrix, except `IDirect3DDevice7`.
- Before `IDirect3DDevice7`, the start and end set with SetLightState
  aren't table fog's: the table fog here has the range a new device has.
  In rust-dos the two are one state, and a new device's end and density are
  1 before `IDirect3DDevice7` too, where Windows has 0.
- On the slope past the eye, the HAL's middle is lighter (39E7) than the
  software devices' (0841), and rust-dos has the software devices' on both.
  Execute buffers run with D3DEXECUTE_UNCLIPPED don't show the slope, and
  rust-dos draws it.

The ToadForce transforms and fogs vertices itself in Direct3D 7, and no
real card like it was measured. There z's size counts, not its sign, as
`docs/toadforce-spec.md` says.
