# How Direct3D 6 lights with D3DLIGHT and D3DLIGHT2

`IDirect3DLight::SetLight` takes Direct3D 3's `D3DLIGHT` (76 bytes) and
Direct3D 5's `D3DLIGHT2` (80 bytes, with flags). `oldlight.c`
(`OLDLIGHT.EXE`) lights vertices with both through `IDirect3DDevice3`, on
the RGB device and on the HAL, with `ProcessVertices` (`D3DVOP_LIGHT`), and
writes the diffuse and specular colour of each vertex:

- the first lines light vertices at one place whose normals are .5 to 3 long
  and turned from the light by 0 to 95 degrees, with a directional and a
  point light. Their last three numbers are the pixels in the middle of
  quads that `DrawIndexedPrimitive` drew with the first, fifth and eighth
  normal, in 5-6-5. The quads' corners are off the axis. Some of the HAL's
  pixels still have the background's 001F;
- "D3DLIGHT type 1, attenuation ..." have a light of each type
  (`D3DLIGHTTYPE`), attenuation and range, and vertices at five places,
  each with two normals;
- "way ..." have lights at several places, pointing several ways, and an
  object that the world matrix leaves, moves, turns, or moves and scales
  by 2 (world 0 to 3), with vertices at three places, each with four
  normals;
- "scaled ..." have attenuations and ranges on the object scaled by 2.

Each pair is the diffuse and the specular colour's blue: `CF/29`.

Build it with `build.sh`. `results-voodoo3-win98se-86box.txt` is from
Windows 98 SE (English) with DirectX 7 on 86Box 6.0, a Voodoo 3 3000 PCI
and 3dfx's driver 4.12.01.0666, run with `tools/guest_probe.py`. The two
devices light the same.

## What it shows

For both structures:

- The lighting is done in the object's space: a world matrix that scales by
  2 leaves the diffuse colour as it was. (Direct3D 7 without
  `NORMALIZENORMALS` lights by the normal in camera space, which it
  scales.)
- A normal longer than 1 lights by as much more, and a cosine of the
  highlight above 1 counts as 1.

`D3DLIGHT`:

- The range counts for nothing.
- A point or spot light is multiplied by 1 / (a0 + a1 * d + a2 * d * d), d
  being the distance in the object's space, or by 1 where the sum is 0.
- The highlight is (N . H)^power with one H for the whole object: the way
  from the object's origin to the light plus the way from the origin to the
  eye, brought to a length of 1. With the origin at the eye it is the way to
  the light. For a point or spot light it is then divided by d, so at 10
  from the light it has a tenth of what `D3DLIGHT2` gives.
- A `D3DLIGHT_GLSPOT` lights as a point light.

`D3DLIGHT2`:

- A point or spot light is multiplied by a0 + a1 * n + a2 * n * n, with n =
  (range - d) / range and d the distance in the world. It lights nothing at
  the range and past it, nor with a range of 0.
- H is made for each vertex, from the ways to the light and to the eye.
- `SetLight` refuses a `D3DLIGHT_GLSPOT` with 80070057
  (`DDERR_INVALIDPARAMS`). The light stays as it was: the colours of the
  lines "D3DLIGHT2 type 5" are those of the `D3DLIGHT_PARALLELPOINT` set
  before.

`src/win32/ddraw/d3d/old_light.rs` does this, and its test compares every
line of lights that names a type with the results.

## What the emulator leaves out

A vertex at the eye gets no highlight from a point or spot light of
`D3DLIGHT2` ("way ... world 0", the first four pairs), and has one from a
directional or parallel point light. The emulator gives it one from all
four. Nothing at the eye is drawn.

Not shown: a world matrix that scales the axes by different factors, more
than one light, and the devices of `IDirect3D` and `IDirect3D2`.
