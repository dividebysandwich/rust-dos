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
  normal, in 5-6-5. The quads' corners are off the axis. The pixels of
  both devices agree with the lit vertices. The probe waits 20 ms before
  it reads a target, since a card draws after the call has come back;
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
  ..." have it of `IDirect3D2`'s Ramp device. Each has a point light with
  three attenuations and ranges, and a spot and a directional light.
  "version 2 hal ..." and "version 1 hal ..." are the same on the card's
  HAL device, with the target in video memory.

And a third:

- "near ..." have a point and a spot light half a unit, a tenth, 2 and 5
  away from the vertices, on an object that is moved (world 0) and on one
  that is also scaled by 100 (world 1), with a light and a material of .05;
- "turned ..." have objects that are stretched along y and then turned
  about x (world 0), whose world matrix has rows at right angles, and turned
  and then stretched (world 1), whose rows aren't at right angles;
- "dull ..." have lights with `D3DRENDERSTATE_SPECULARENABLE` off, and with
  it on and a material whose specular colour is black;
- "dark ..." have a light whose colour is below 0, over an ambient light;
- "minus ..." have a bright light and a `D3DLIGHT2` whose fade is -2, in
  both orders in the viewport, and the second alone;
- "bad ..." have what `SetLight` makes of a spot and a directional light
  whose direction has no length, whose angles are out of order (theta 2, phi
  1) or out of range (theta -1, phi 3.5, phi 7), whose falloff is -1, or
  whose range is no number, each after a dim point light that was taken.

And a fourth:

- "squashed ..." have an object whose world matrix has no inverse though
  each of its rows has a length: the second row lies in the plane of the
  other two;
- "fading ..." have a `D3DLIGHT2` on the object whose rows aren't at right
  angles, with attenuations that go by the share of the range left, and
  with a range of 7, which is past the first vertices after the turn back
  and short of them in the world;
- "over ..." have two bright lights that pass 1 together and a `D3DLIGHT2`
  whose fade is -.5, which is the first, the second or the last in the
  viewport;
- "edge ..." have what `SetLight` makes of a cone's angles at their ends
  (theta 0, theta and phi 0, theta equal to phi, phi of pi), of an angle
  that is no number, and of a direction of 0 0 1e-25, for all four types,
  and of angles out of order and a direction of no length for a point and a
  parallel point light.

Each pair is the diffuse and the specular colour's blue: `CF/29`. From the
second round on they are whole colours. A 010101 there stands for none.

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
  does: the pixels have the same fades, ranges and highlights, on the RGB
  device and on the card's HAL device.
- With `D3DRENDERSTATE_SPECULARENABLE` off there is no highlight, and the
  diffuse colour is the same.
- A colour below 0 takes light away, and the lights' sum is cut at 0 and 1
  once, after all of them: a fade below 0 takes from a bright light
  whichever comes first in the viewport ("minus"), and from two that pass 1
  together it takes the same wherever it is among them ("over").
- The eye's place comes from the transpose of the matrix to camera space.
  This is its inverse where the matrix only turns and moves.

`D3DLIGHT`:

- Its place is taken into the object's space by the world matrix's rows,
  each divided by the square of its length, and its direction by the rows
  as they are (the transpose): a stretched object's directional light comes
  from another side than the inverse would give. For rows at right angles
  the place is the inverse's. For rows that aren't ("turned, world 1") it
  is neither the inverse's nor the world's. An object whose world matrix
  has a row of no length, which flattens it, gets light from a directional
  one only. One whose matrix has no inverse though its rows have lengths is
  lit by the same rule as any other ("squashed").
- The range counts for nothing.
- A point or spot light is multiplied by 1 / (a0 + a1 * d + a2 * d * d), d
  being the distance in the object's space, or by 1 where the sum is 1 or
  less, 0 and negative ones included.
- A spot fades evenly between its two angles, whatever its falloff. Its axis
  goes the way of a direction, by the transpose. One with a theta and a phi
  of 0 lights nothing, and one whose theta or phi is no number gives black
  ("edge": each alone, with the axis along z).
- A directional light with the direction 0 0 1e-25, which is too short for
  a float to measure, lights nothing, as one with no direction.
- The highlight is (N . H)^power with one H for the whole object: the way
  from the object's origin to the light plus the way from the origin to the
  eye, brought to a length of 1. With the origin at the eye it is the way to
  the light. For a point or spot light it is then divided by d, so at 10
  from the light it has a tenth of what `D3DLIGHT2` gives, and nearer than
  1 it has more: twice at half a unit and ten times at a tenth ("near"). On
  an object scaled by 100 a light 5 away is .05 away there, and a highlight
  of .05 comes out white.
- `SetLight` takes every type, and every number of "bad". One of
  `D3DLIGHT_GLSPOT`, 0 or 6 lights as a point light.

`D3DLIGHT2`:

- The light's and the eye's places, from the object's origin, are turned
  back by the world matrix's rows, brought to a length of 1, and the vertex
  is there with each number of its place times the length of its row, so a
  stretched object is lit by the normals as they are. For rows at right
  angles that is the vertex in the world, turned back. For rows that aren't
  ("turned, world 1") it isn't.
- A point or spot light is multiplied by a0 + a1 * n + a2 * n * n, with n =
  (range - d) / range and d the length of that way to the light, after the
  turn back ("fading" tells it from the distance in the world). A result
  below 0 takes light from the ambient light. It lights nothing at the range
  and past it, nor with a range of 0.
- A spot's fade between its two angles goes to the power of its falloff. One
  with a theta and a phi of 0 lights the vertices exactly on its axis
  ("edge", with the axis along z), where a `D3DLIGHT` lights none.
- H is made for each vertex, from the ways to the light and to the eye. A
  vertex where the eye is gets no highlight from a point or spot light
  ("way ... world 0", the first four pairs), and has one from a directional
  or parallel point light.
- `SetLight` refuses `D3DLIGHT_GLSPOT`, types that there aren't, and any
  type with a range of -1, 1.9e19 or 1e30, with 80070057
  (`DDERR_INVALIDPARAMS`). The light stays as it was. It takes a range of
  1.8e19. The square root of the largest number is 1.8447e19. It also
  refuses a range that is no number, a spot or a directional light whose
  direction has no length, and a spot with theta above phi, theta below 0
  or phi above pi. It takes a falloff of -1, and a directional light with
  any angles. At the ends it takes a spot with a theta of 0, also with a
  phi of 0, with theta equal to phi, and with a phi of pi. It refuses a
  spot's angle that is no number, and a direction of 0 0 1e-25, whose
  square a float takes for 0. A point and a parallel point light are taken
  with any angles and any direction ("edge").

`GetLight` gives back the structure that the light was set with, its size
included, whichever size the program asks for. For a `D3DLIGHT2` that is 80
bytes into a buffer of 76.

`src/toadforce/raster/light.rs` does this (`Old`): they are a ToadForce's
light models 1 and 2, and Direct3D's pipeline lights with the same code
for the cards that don't light. The tests in
`src/win32/ddraw/d3d/old_light.rs`, and one in `light.rs`, compare every
line with the results but the pixels ("drawn", "version") and the colours
in the "set" and "bad" lines, through the pipeline and through the card's
commands.
`the_host_lights_with_the_old_lights_as_windows_98_does` in
`src/toadforce/gl/tests.rs` does so for the OpenGL renderer's shader.

## What the emulator leaves out

The Ramp device has rules of its own ("version 3"). It shades by the steps
of a material's ramp, and a `D3DLIGHT2` lights past its range there: at 10
from the light, one with a range of 8 and an attenuation of 1 0 0 gives its
full light. The emulator lights as the RGB device does.

Not shown (#5818): a spot with a narrow cone on an object whose world matrix
has rows that aren't at right angles; a spot `D3DLIGHT` whose theta is no
number beside another light or under an ambient light, where its black may
be a number that is none in the sums; a cone of no width on a slanted axis,
where the cosine to the axis rounds to just above or below 1; a `D3DLIGHT2`
spot with theta equal to phi above 0 and a vertex at its edge; and a
direction too long for a float, or one between 0 and 1e-25 in length.
