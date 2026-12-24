# Retained Mode frames: place, motion, fog and depth

`places.c` sets the place, the turn and the motion of Direct3D Retained
Mode frames, and draws with the scene's fog, the frames' sort and depth
modes and a light's attenuation, on Windows 98 SE with DirectX 6.1 and the
Voodoo3 3000 PCI driver 4.11.01.1151 in 86Box. The log is
`places-win98se.txt`. The screen, the scene and the nine samples of the
back buffer that follow each drawn line are those of `render.c` in
`fixtures/probe-d3drm-render`. Matrices and vectors are logged as the
words of their floats.

`slants.c` gives SetOrientation vectors that are in line, or nearly, and
has a frame look along another's axes, or beside them. Its log is
`slants-win98se.txt`, from `C:\SLANTS.TXT`.

`through.c` draws groups with an alpha of less than 1 in front of others,
in each render mode of the device and in both orders. It builds and runs
the same way, to `C:\THROUGH.TXT`, and its log is `through-win98se.txt`.

## Build and run

In this folder, with MinGW-w64:

```sh
i686-w64-mingw32-gcc-win32 -O1 -ffloat-store -mwindows -o "$build/places.exe" places.c -luuid
rust-dos-lock shared --name places-probe -- python "$root/tools/guest_probe.py" --kind windows --image $image --86box $box --set Video.gfxcard=voodoo3_3k_pci --put "$build/places.exe=C:\PLACES.EXE" --run 'C:\PLACES.EXE' --log 'C:\PLACES.TXT' --done done --work $work --out "$build/places.txt"
```

## What the log shows

Places and turns. A null reference stands for the scene, wherever the top
frame is.

- SetPosition takes a point of the reference's space, the frame's own
  included. The frame keeps its turn and size.
- SetOrientation gives the frame the axes up x direction, up and direction
  in the reference's space, and the reference's size. The frame keeps its
  place. The up vector is made square to the direction. A direction of
  length 0 counts as (1, 0, 0). Two equal vectors give 0x88760316, and two
  others in line don't: what is left of the up vector after rounding
  becomes the axis, or (1, 0, 0) if nothing is. The axes then needn't be
  square to each other.
- The steps are: the direction by its length, both rounded to floats, the
  up vector less its part along that without rounding, and the rest by
  its length, again as floats. That gives all 94 orientations of the log.
- GetOrientation gives both vectors with a length of 1. The frame itself
  as the reference gives 0x88760316, and null outputs raise an access
  violation.
- SetQuaternion turns the other way than AddRotation does by the same axis
  and angle.
- LookAt is SetOrientation toward the other frame, with an up vector by
  the constraint: 0 the reference's y axis, 1 its z axis turned round, and
  2 the z axis x the direction. Others give 0x88760316. A frame that looks
  at itself looks along the x axis.
- Where that axis is in line with the direction, another is up: for 0 the
  z axis x the direction, for 1 the direction x the x axis, and for 2 the
  y axis. It changes where the direction's part along the axis is 1 as a
  float, at 0.0003 beside it or a little less. The turn that the frame had
  before doesn't matter.
- AddTranslation, AddScale and AddRotation combine as AddTransform does.
  An axis of length 0 is the x axis.
- TransformVectors goes from the frame's space to the reference's, and
  InverseTransformVectors back. The frame itself as the reference gives
  0x88760316. For a reference other than the parent, Windows applies the
  reference's inverse before the frame's place, so the points are right
  only with a reference that is neither turned nor stretched.
- SetOrientation with the frame itself as the reference turns the axes by
  the parent's place, the frame's own and the parent's inverse, in that
  order. For a turned frame under a turned one that isn't its own space.

Motion:

- The velocity and the rotation axis are kept in the parent's space. The
  axis comes back with the length it had. A new frame's axis is (0, 1, 0)
  and its angle 0.
- Move moves a frame and all under it. The turn comes after the frame's
  own, in the parent's space, and doesn't move its origin. The value for a
  velocity with rotation changed nothing.
- GetVelocity goes through the parent's place as it was before the
  parent's last AddTransform.
- Tick moved the frame too. What else it does isn't in the log.

Fog:

- A new frame has it off, white, mode 0, from 1 to 100 with a density of
  0. The setters take any value and the getters return it. The method is 1
  for a frame made by the second interface and 4 for one made by the
  third. Only 1, 2 and 4 can be set.
- The scene's own values count, and those of a frame under it don't.
- The fog is linear between the start and the end along the camera's axis
  with each of the modes 0 to 3, whatever the density. The background has
  none. A start past the end, or at it, has no fog before the start and
  is all fog from there on.
- Render leaves D3DRENDERSTATE_FOGENABLE on.

Sort and depth modes take any value. Mode 2 of the depth modes neither
tests nor writes the depth, 0 takes the parent's, and the scene's 0 tests.
No sort mode changes the order, neither of a frame's meshes nor of the
frames under it.

No render mode does either, also not for groups that show what is behind
them. Each is drawn in its turn and writes its depth, so it hides what
comes after it and lies behind it. That holds for the groups of a mesh,
the meshes of a frame and the frames under one. After mode 2 of the depth
modes the device is left with its depth test on.

A light's setters take any value. A point light's brightness is divided by
constant + linear x distance + quadratic x distance x distance, at each
vertex, if that is more than 1 (`fades.c` in `fixtures/probe-d3drm-objects`).
The range changes nothing. Types past 4 light as a point does.

## What rust-dos does differently

With `-DBUILTIN`, which leaves out Tick, `places.exe` gives the same log
on the built-in Windows but for these:

- LookAt's matrices, and those of a camera that follows one, differ in
  the last bits of numbers next to 0: Windows has 7.6e-10 where rust-dos
  has 0.
- Fog of a quarter and of three quarters is one step of green off (b9e0
  for ba00, 3e00 for 3de0).
- After a Render, the render states 27 and 41 are 1 and 42 is 0. Windows
  has 0, 0 and ffffffff here, and 1 for the first two in
  `fixtures/probe-d3drm-render`. They don't change the picture.

`through.exe` draws the same in all its cases. The states 27 and 41 are
always 1 here, and 0 in Windows when a solid group was drawn last after
others. Windows then leaves 19 and 20 as the last blended group had them,
which doesn't count while 27 is 0.
