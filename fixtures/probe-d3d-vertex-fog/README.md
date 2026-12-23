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

`D3DVFOG2.EXE`, from the same source, draws a third round for what could
decide between z and w, and for the calls and modes that the first two leave
out: TEXTUREPERSPECTIVE off and on, clipping the other way (execute buffers
clipped, DrawPrimitive not), execute buffers of a device made through
`IDirect3D3`, the indexed, strided, vertex buffer and Begin/End draws,
`ProcessVertices`, every mode with a z below 0, a view matrix without a
world matrix, quads nearer than 1, the render states FOGSTART and FOGEND
beside the light states, and the Ramp device. Its log is
`C:\PRB\D3DVFOG2.TXT`.

`D3DVFOG3.EXE` draws a fourth round, each part on a new device: with no
world or view matrix, with a view alone and with one from
MultiplyTransform, in three ranges of fog and with vertices whose own
specular alpha is 255 or 0; table fog without a range, with the light
states' and with its own; quads past the target's sides and past the near
plane, clipped and not; and `ProcessVertices` with D3DFOG_EXP and a density
times distance of up to 100. Its log is `C:\PRB\D3DVFOG3.TXT`.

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
- `more-win98se-86box.txt`, `more-win98se-dx7-86box.txt` and
  `more-rust-dos.txt`: the third round on the same three, run as above
  with `D3DVFOG2` for `D3DVFOG`.
- `last-win98se-86box.txt`, `last-win98se-dx7-86box.txt` and
  `last-rust-dos.txt`: the fourth, with `D3DVFOG3`.

3dfx's driver can give a picture without the last triangles right after a
scene, so the program waits 20 ms before it reads a card's target.

## What Windows does

Both versions of DirectX do the same, but for the Ramp device's colours,
table fog on the HAL from 0 to 1 and the reference rasterizer's middle of a
slope past the eye.

| Device made through | Drawn through | Software devices | HAL |
|---|---|---|---|
| `IDirect3D`, `IDirect3D2` | `IDirect3DDevice` | w | w |
| `IDirect3D2` | `IDirect3DDevice2` | z | w |
| `IDirect3D3` | `IDirect3DDevice`, `IDirect3DDevice2`, `IDirect3DDevice3` | z | z |
| `IDirect3D7` | `IDirect3DDevice7` | z | z |

The software devices are RGB, MMX and the reference rasterizer. Execute
buffers were run clipped and unclipped, and DrawPrimitive with and without
D3DDP_DONOTCLIP, with TEXTUREPERSPECTIVE off and on: none of it changes the
table. DrawIndexedPrimitive, DrawPrimitiveStrided, DrawPrimitiveVB and
Begin, Vertex and End do as DrawPrimitive does. The only HAL probed is the
Voodoo3's.

- By w, the fog follows the projection: a w of twice the depth doubles the
  distance, and a w of 1 is nearer than the start. The view and world
  matrices count only through it, and so does a camera in the projection.
  RANGEFOGENABLE changes nothing.
- By z, the projection changes nothing. The sign of z counts: a quad in
  front of the camera with a z below 0 after the view matrix has no fog.
  RANGEFOGENABLE takes the distance from the eye. On a slope past the eye,
  the end behind it counts as having no fog: the slope isn't black in the
  middle, as it is where z's size counts. RANGEFOGENABLE takes the distance
  behind the eye too. With `IDirect3DDevice7`, D3DFOG_EXP2 squares z, so it
  fogs behind the eye as in front, and D3DFOG_EXP has a factor above 1 there,
  of which the lowest byte is left, and 0 of a large one. `ProcessVertices`
  shows the large ones.
- Before `IDirect3DDevice7`, a device that fogs by z takes 0 for every
  vertex's z until a program sets the world or the view matrix, whichever
  comes first, with SetTransform or MultiplyTransform. RANGEFOGENABLE's
  distance is 0 there too. So fog from 175 to 245 shows none, and fog from
  -100 to 100 is half of it everywhere.
- Before `IDirect3DDevice7`, vertex fog has its range from SetLightState. The
  render states FOGSTART and FOGEND are table fog's, 0 and 1 on a new device,
  and neither pair changes the other. Table fog from 0 to 1 is full at every
  distance on the software devices. The HAL draws no fog with it, but for
  the fourth round with DirectX 6.1, where it is full.
- The fog takes the place of a vertex's own specular alpha.
- Before `IDirect3DDevice7`, D3DFOG_EXP and D3DFOG_EXP2 fog as
  D3DFOG_LINEAR does, from the start to the end. `IDirect3DDevice7` has
  the exponential curves. The start and the end are 0 on a new device of
  the others, so an exponential fog without them is full at any distance.
- Lit vertices fog as those with their own colour.
- A D3DTLVERTEX is fogged by its own specular alpha, whatever the vertex
  fog's mode.

## Where rust-dos differs

The logs of rust-dos give the same colours, to a step of the 16-bit target,
but for these, which are the same with and without vertex fog's rule
(#5107):

- Before `IDirect3DDevice7`, Windows draws nothing (07E0) where the
  projection moves the camera by the quad's distance from it or more. With
  the camera at 100, only the quads from 200 on show. rust-dos draws them.
  That goes for a camera that looks forward along z: all the quads of the
  cameras that look back show, 2000 from the origin as well.
- On the slope past the eye, the HAL's middle is lighter (39E7) than the RGB
  and MMX devices' (0841), and rust-dos has 0861 on both. The reference
  rasterizer has a third colour. Execute buffers run with
  D3DEXECUTE_UNCLIPPED, and DrawPrimitive with D3DDP_DONOTCLIP, don't show
  the slope, and rust-dos draws it.
- Table fog from 0 to 1, which a program has that gives the range only to
  SetLightState, is full on rust-dos's HAL. On Windows' it is none in most of
  the runs.
- A device made through `IDirect3D2` starts with TEXTUREPERSPECTIVE 0, and in
  rust-dos with 1. It has no `IDirect3DDevice3`, and rust-dos gives one.
- `ProcessVertices` writes the fog's factor as the specular alpha, by z with
  its sign, or by the distance with RANGEFOGENABLE. rust-dos leaves the alpha
  as it is (#5093).
- The Ramp device draws 00FF or 0000 in this 16-bit target, with no relation
  to the fog, so the probe doesn't show its fog. rust-dos fogs it as the RGB
  device.

The ToadForce transforms and fogs vertices itself in Direct3D 7, and no
real card like it was measured. There z's size counts, not its sign, as
`docs/toadforce-spec.md` says, and so does the size of w where a Direct3D 5
device's draws go to the card.
