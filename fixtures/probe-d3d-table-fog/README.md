# What Direct3D's table fog goes by

`D3DFOG.EXE` shows whether the table fog of a Direct3D device goes by a
vertex's z or by its w, for transformed vertices (D3DTLVERTEX) and
programs that set no projection matrix, an affine one or a perspective
one, and for untransformed ones. Issue #4403.

It draws four white quads, whose z and w are 0.5 and 1, 0.5 and 1000,
0.25 and 1000, and 0.25 and 1, with black fog: linear from 0 to 1 and
from 0 to 2000, and exponential with a density of 1 and of 0.001. By z,
quads 1 and 2 are equal, and 3 and 4. By w, 1 and 4 are, and 2 and 3. It
draws them through `IDirect3DDevice` with execute buffers, and through
`IDirect3DDevice2`, `IDirect3DDevice3` and `IDirect3DDevice7` with
DrawPrimitive, on each device with table fog that Direct3D lists.

On a device that can fog by w it also turns TEXTUREPERSPECTIVE off, sets
the viewport again, sets world and view matrices, goes back from a
perspective matrix to an identity, and sets a matrix on an
`IDirect3DDevice2` through an execute buffer of its `IDirect3DDevice`,
on a new device and after a matrix set through SetTransform. It draws
the quads as untransformed vertices (D3DLVERTEX) too, with no projection
and with the identity, whose w is then 1 and z as above: by
DrawPrimitive, by an execute buffer's PROCESSVERTICES with
D3DPROCESSVERTICES_TRANSFORM, and through ProcessVertices and
DrawPrimitiveVB on `IDirect3DDevice3`. On `IDirect3DDevice2` and
`IDirect3DDevice3` it multiplies the projection with MultiplyTransform:
by the identity on a new device, and by a perspective matrix after an
identity. The log is `C:\PRB\D3DFOG.TXT`.

## Running it

`build.cmd` builds it with Visual Studio 2019's compiler in an x86
developer command prompt, without the C runtime. From the repository's
root, with the images that `docs/real-behaviour.md` describes:

    python tools/guest_probe.py --kind windows --image IMAGE \
        --put 'fixtures/probe-d3d-table-fog/d3dfog.exe=C:\PRB\D3DFOG.EXE' \
        --run 'C:\PRB\D3DFOG.EXE' --log 'C:\PRB\D3DFOG.TXT' \
        --done done --settle 40 --out OUT --work WORK

- `results-win98se-86box.txt`: Windows 98 SE with its own DirectX 6.1.
- `results-win98se-dx8a-86box.txt`: the same with DirectX 8.0a.
- `results-rust-dos.txt`: rust-dos with a ToadForce.

The program sets the registry value that makes Direct3D list the
reference rasterizer. The machine's own card, an S3 ViRGE, has no table
fog. The reference rasterizer reports D3DPRASTERCAPS_WFOG on both, and
D3DPRASTERCAPS_ZFOG too with DirectX 8.0a. No period card's driver was
measured.

## What Windows does

On the reference rasterizer:

| Projection matrix | Device | Device2, Device3 | Device7 |
|---|---|---|---|
| none set | by w | by w | by z |
| identity | by w | by z | by z |
| perspective | by w | by w | by w |
| identity after a perspective one | by w | by z | by z |
| one that halves x and y | by w | by z | by z |

- `IDirect3DDevice` has its matrices from execute buffers
  (D3DOP_STATETRANSFORM), which change nothing here. A matrix that one
  sets on an `IDirect3DDevice2` changes nothing either: on a new device it
  stays by w, after a perspective matrix set through SetTransform an
  identity from an execute buffer leaves it by w, and after an identity
  a perspective matrix from an execute buffer leaves it by z.
- Untransformed vertices go by the same rule, drawn in any of the three
  ways: by w before a projection is set, where w is 1 for all of them,
  and by z after an identity.
- MultiplyTransform changes nothing either: by the identity on a new
  `IDirect3DDevice2` or `IDirect3DDevice3` it leaves the fog by w, and
  by a perspective matrix after an identity by z. Only the matrix that
  SetTransform set last counts.
- GetTransform gives the identity before any SetTransform, on every
  version that has it (`IDirect3DDevice` has none).
- World and view matrices, EndScene and the viewport change nothing.
- With TEXTUREPERSPECTIVE off, each vertex fogs as one with w = 1 where
  the fog goes by w, before `IDirect3DDevice7`. `IDirect3DDevice2` starts
  with it off.
- The RGB and MMX devices always fog by z.

## Where rust-dos differs

`results-rust-dos.txt` has the ToadForce's HAL (`machine=svga_toadforce`)
where Windows has the reference rasterizer, an RGB device and no MMX
device. The RGB device fogs by z, as Windows' does; where its quads at z
0.5 are half fogged, it gives 8410 for Windows' 7BEF, one step of
rounding apart. The HAL's table fog goes by w and by z where the
reference rasterizer's does, with these differences:

- With TEXTUREPERSPECTIVE off, the ToadForce still fogs by the vertices'
  w. A device also starts with it on before version 3.
- In this recording an `IDirect3DDevice` gave its `IDirect3DDevice2`,
  where the reference rasterizer failed with E_INVALIDARG (80070057).
  This predates the Surface1 device change. See
  [the interface probe](../probe-d3d-surface-device/README.md).
