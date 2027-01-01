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
  normal, in 5-6-5. The quads' corners are off the axis. The RGB device's
  pixels agree with its lit vertices. Most of the HAL's still have the
  background's 001F, and a few others are darker, so they show nothing;
- "D3DLIGHT type 1, attenuation ..." have a light of each type
  (`D3DLIGHTTYPE`), attenuation and range, and vertices at five places,
  each with two normals;
- "way ..." have lights at several places, pointing several ways, and an
  object that the world matrix leaves, moves, turns, or moves and scales
  by 2 (world 0 to 3), with vertices at three places, each with four
  normals;
- "scaled ..." have attenuations and ranges on the object scaled by 2.

The RGB device has a second round:

- "view ..." have cameras that turn and move (view 1) or scale by 2 (view
  2), with objects that the world matrix leaves, turns, scales by 2,
  stretches along y or flattens (world 0 to 4);
- "tilted ..." have a directional light that shines along y too, on those
  objects;
- "facing ..." have a light from the side and normals that turn away from
  it, with cosines of .2, .05, 0, -.05, -.1, -.3 and -.6, and still face the
  half-way vector;
- "lights ..." have one to three lights in the viewport, 1 for a `D3DLIGHT`
  and 2 for a `D3DLIGHT2`, with materials of two strengths, with and without
  an ambient light and a material that glows;
- "cone ..." have spots with angles of .5 and 1 and falloffs of 0, 1 and 3,
  on objects that the world matrix leaves, turns, scales or stretches
  (world 0 to 3), and `D3DLIGHT`s of the types 0, 5 and 6 with the same
  angles;
- "under ..." have attenuations that give less than 1, 0 and below 0, over
  an ambient light;
- "set ..." have what `SetLight` takes, what `GetLight` gives back into 76
  and 80 bytes filled with EE, and how the light then lights;
- "version 2 ..." and "version 1 ..." have the pixel of a quad drawn by a
  device made through `IDirect3D2` (`DrawIndexedPrimitive`) and by one got
  from the surface (an execute buffer), as `IDirect3D` has it. "version 3
  ..." have it of `IDirect3D2`'s Ramp device.

Each pair is the diffuse and the specular colour's blue: `CF/29`. In the
second round they are whole colours. A 010101 there stands for none.

Build it with `build.sh`. `results-voodoo3-win98se-86box.txt` is from
Windows 98 SE (English) with DirectX 7 on 86Box 6.0, a Voodoo 3 3000 PCI
and 3dfx's driver 4.12.01.0666, run with `tools/guest_probe.py`. The two
devices light the same.

## What it shows

For both structures:

- A world matrix that scales by 2 leaves the diffuse colour as it was.
- A normal longer than 1 lights by as much more, and a cosine of the
  highlight above 1 counts as 1.
- A surface turned away from the light gets no highlight, though it faces
  the half-way vector.
- Several lights add up, and the sum is cut at 1 with the ambient light and
  the material's glow in it.
- The devices of `IDirect3D` and `IDirect3D2` light as `IDirect3DDevice3`
  does: the pixels have the same fades, ranges and highlights.
- The eye's place comes from the transpose of the matrix to camera space.
  This is its inverse where the matrix only turns and moves.

`D3DLIGHT`:

- Its place is taken into the object's space with the world matrix's
  inverse, and its direction with the transpose: a stretched object's
  directional light comes from another side than the inverse would give. An
  object that the world matrix flattens gets light from a directional one
  only.
- The range counts for nothing.
- A point or spot light is multiplied by 1 / (a0 + a1 * d + a2 * d * d), d
  being the distance in the object's space, or by 1 where the sum is 1 or
  less, 0 and negative ones included.
- A spot fades evenly between its two angles, whatever its falloff. Its axis
  goes the way of a direction, by the transpose.
- The highlight is (N . H)^power with one H for the whole object: the way
  from the object's origin to the light plus the way from the origin to the
  eye, brought to a length of 1. With the origin at the eye it is the way to
  the light. For a point or spot light it is then divided by d, so at 10
  from the light it has a tenth of what `D3DLIGHT2` gives.
- `SetLight` takes every type. One of `D3DLIGHT_GLSPOT`, 0 or 6 lights as a
  point light.

`D3DLIGHT2`:

- It shines on the vertex in the world. The ways to the light and the eye
  are then turned back by the world matrix's rows, brought to a length of 1,
  so a stretched object is lit by the normals as they are.
- A point or spot light is multiplied by a0 + a1 * n + a2 * n * n, with n =
  (range - d) / range and d the length of that way to the light. A result
  below 0 takes light from the ambient light. It lights nothing at the range
  and past it, nor with a range of 0.
- A spot's fade between its two angles goes to the power of its falloff.
- H is made for each vertex, from the ways to the light and to the eye.
- `SetLight` refuses `D3DLIGHT_GLSPOT`, types that there aren't, and any
  type with a range of -1, 1.9e19 or 1e30, with 80070057
  (`DDERR_INVALIDPARAMS`). The light stays as it was. It takes a range of
  1.8e19. The square root of the largest number is 1.8447e19.

`GetLight` gives back the structure that the light was set with, its size
included, whichever size the program asks for. For a `D3DLIGHT2` that is 80
bytes into a buffer of 76.

`src/toadforce/raster/light.rs` does this (`Old`): they are a ToadForce's
light models 1 and 2, and Direct3D's pipeline lights with the same code
for the cards that don't light. The tests in
`src/win32/ddraw/d3d/old_light.rs`, and one in `light.rs`, compare every
line with the results but the pixels ("drawn", "version") and the colours
in the "set" lines, through the pipeline and through the card's commands.
`the_host_lights_with_the_old_lights_as_windows_98_does` in
`src/toadforce/gl/tests.rs` does so for the OpenGL renderer's shader.

## What the emulator leaves out

A vertex at the eye gets no highlight from a point or spot light of
`D3DLIGHT2` ("way ... world 0", the first four pairs), and has one from a
directional or parallel point light. The emulator gives it one from all
four. Nothing at the eye is drawn.

The Ramp device has rules of its own ("version 3"). It shades by the steps
of a material's ramp, and a `D3DLIGHT2` lights past its range there: at 10
from the light, one with a range of 8 and an attenuation of 1 0 0 gives its
full light. The emulator lights as the RGB device does.

Not shown: which way a spot of `D3DLIGHT2` points on an object whose world
matrix has rows that aren't at right angles, whether light below 0 takes from
the lights before it in the viewport, light colours below 0, and lights drawn
with `D3DRENDERSTATE_SPECULARENABLE` off.
