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

`corners.c` has references that are turned, stretched, flat or the frame
itself, frames that lost their parent, moving references, null pointers,
the older interfaces, the calls that bring a camera's place up to date,
and fog of every mode and method with other cameras, visuals and parts of
a scene. `rest.c` has the motion of frames without a parent, what the sort
modes go by, decals of their own size in the fog, and a fog table that the
program chose. `moving.c` has references and parents that move themselves,
the frame's own space, what the sort mode measures, frames among visuals,
decals of several sizes and blended groups in the fog. Their logs are
`corners-win98se.txt`, `rest-win98se.txt` and `moving-win98se.txt`, from
`C:\CORNERS.TXT`, `C:\REST.TXT` and `C:\MOVING.TXT`.

`through.c` draws groups with an alpha of less than 1 in front of others,
in each render mode of the device and in both orders. It builds and runs
the same way, to `C:\THROUGH.TXT`, and its log is `through-win98se.txt`.

`nodepth.c` draws groups with the light off in each order and sort mode on
devices whose target has no depth buffer, the software and the card's. Its
log is `nodepth-win98se.txt`, from `C:\NODEPTH.TXT`.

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
- A reference that is neither the scene nor the parent has its matrix
  applied before the axes, and not after them: the frame's matrix in the
  scene is the reference's x the axes. So with a turned one the axes
  aren't those the program asked for, and a reference that is the frame
  itself follows the same rule. SetQuaternion and LookAt share it.
- GetOrientation gives both vectors with a length of 1. It takes the way
  that TransformVectors does (below). The frame itself
  as the reference gives 0x88760316, and null outputs raise an access
  violation.
- SetQuaternion is SetOrientation with the third row of the quaternion's
  matrix as the direction and the second as the up vector. For one of
  another length than 1 the matrix has rows of other lengths, and the axes
  come from those. A quaternion of zeros turns nothing.
- SetQuaternion turns the other way than AddRotation does by the same axis
  and angle.
- LookAt turns the frame to the other one, with an up vector by the
  constraint: 0 the reference's y axis, 1 its z axis turned round, and 2
  the z axis x the direction. Others give 0x88760316, as does a reference
  that is the frame itself or the other one. A frame that looks at itself
  looks along the x axis.
- Its axes aren't worked out as SetOrientation's are: the right one is up
  x direction with the length 1, and the up one direction x right, with
  nothing rounded before the end. That gives all 1008 matrices of
  `slants-win98se.txt` to 1.2e-7, where the other way is up to 2.0e-4 off.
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
- A frame that lost its parent stays where it was in the scene, but keeps
  the matrix it had under the parent. The next change starts from that
  one, so SetOrientation puts it at its old place under the parent.
- SetQuaternion without a quaternion, and TransformVectors without points
  to read, report success. What they read isn't in the log. The other null
  pointers raise an access violation, but for GetSceneFogMethod's
  (0x88760316) and LookAt's target (0x8876030d).
- Frame and Frame2 do the same as Frame3 with the calls they share.
- GetVelocity, and Move of a frame without motion, don't bring a camera's
  place up to date, nor do the sort and depth modes. All other calls of
  this folder do, for the reference and LookAt's target too. GetVelocity
  does it for a reference other than the parent.

Motion:

- The velocity and the rotation axis are kept in the parent's space. A new
  frame's axis is (0, 1, 0) and its angle 0.
- The axis comes back with the length it had, until the frame's place is
  worked out again after a change. From then on its length is 1.
  GetRotation reads it before it brings the place up to date.
- A velocity is relative to the reference's own: SetVelocity adds that of
  the reference in the scene and takes off the parent's, each with those
  of the frames above it, and GetVelocity gives the difference between the
  frame's and the reference's. A rotation has no such part.
- With rotation, each frame's velocity also has the turn of the frame
  above x its own place under that. The turn is the axis as it is kept, in
  the space of the frame above the parent, though the place is in the
  parent's. This gives all cases of `corners-win98se.txt` and
  `moving-win98se.txt`.
- SetVelocity with the frame itself as the reference adds to the velocity
  that it had.
- AddChild, DeleteChild and the release of the parent keep the velocity in
  the scene, also where the old or the new parent moves, but without what
  their turns add. AddChild keeps
  the axis there too, and DeleteChild leaves it as it was kept under the
  parent.
- A velocity that is set on a frame without a parent comes back, and counts
  for the frames under it, but Move doesn't go by it until the frame gets a
  parent. One from before it lost its parent still moves it. A rotation
  turns such a frame.
- Move moves a frame and all under it. The turn comes after the frame's
  own, in the parent's space, and doesn't move its origin.
- GetVelocity goes through the parent's place as it was before the
  parent's last AddTransform.
- Tick moved the frame too. What else it does isn't in the log.

Fog:

- A new frame has it off, white, mode 0, from 1 to 100 with a density of
  0. The setters take any value and the getters return it. The method is 1
  for a frame made by the second interface and 4 for one made by the
  third. Only 1, 2 and 4 can be set.
- The values of the frame that Render gets count: the scene's, or for a
  part of a scene that part's own. Those of the frames under it don't.
- The fog is linear between the start and the end along the camera's axis
  with each of the modes 0 to 5 and each method, whatever the density. A
  camera that is turned or stretched measures in its own space, and a
  distance between two vertices has the fog between theirs. The background
  has
  none. A start past the end, or at it, has no fog before the start and
  is all fog from there on.
- Render leaves D3DRENDERSTATE_FOGENABLE on. It sets the fog's color, but
  neither the table mode nor its start, end and density: they are the
  program's. With a table mode the driver's table is drawn, by the
  program's own numbers.
- Textures, groups that show what is behind them, materials and decals are
  in the fog as other groups are.
- A decal whose scale is turned off, by SetDecalScale with FALSE, is all
  fog at every depth. It has the image's size in pixels, whatever
  SetDecalSize says and however far it is. Sides that aren't powers of two,
  up to 300 pixels, and the image's aspect change nothing.

Sort and depth modes take any value. Mode 2 of the depth modes neither
tests nor writes the depth, 0 takes the parent's, and past 2 they test. The
0 of the frame that Render gets tests, also when it is a part of a scene.

A frame draws its meshes first, then the frames among its visuals and then
those under it, each with all that is below that. The sort mode orders these
frames together by the depth of their origins along the camera's axis: 2,
and 4 and 5, has the near ones first, 3 the far ones, 1 keeps their order,
and 0 takes the parent's mode, which is 1 at the frame that Render gets.
What a frame has below it goes with it, however far away that is. An origin
behind the camera counts as nearer than one before it, and a frame among
the visuals is where the showing frame puts it. Meshes of one frame keep
their order, and so do frames of one depth, those among the visuals first.

Pick goes through a frame's visuals in the order they were added, frames and
meshes alike, each frame with all that is below it, and then through the
frames under it. The sort modes don't count. This shows in hits of one depth
("pick order").

No render mode changes the order, also not for groups that show what is behind
them. Each is drawn in its turn and writes its depth, so it hides what
comes after it and lies behind it. That holds for the groups of a mesh,
the meshes of a frame and the frames under one. After mode 2 of the depth
modes the device is left with its depth test on.

Without a depth buffer that is the same: the sort modes order the frames
(`nodepth.c`, "frames apart"), and a mesh's faces and groups and a frame's
meshes keep their order. What is drawn last shows.

A light's setters take any value. A point light's brightness is divided by
constant + linear x distance + quadratic x distance x distance, at each
vertex, if that is more than 1 (`fades.c` in `fixtures/probe-d3drm-objects`).
The range changes nothing. Types past 4 light as a point does.

## What rust-dos does differently

With `-DBUILTIN`, which leaves out Tick, `places.exe` gives the same log
on the built-in Windows but for these, and the other programs of this
folder but for these too:

- Matrices and vectors differ by rounding, by 2.3e-5 at most in
  `slants.exe`: Windows has 7.6e-10 where rust-dos has 0.
- Fog of a quarter and of three quarters is one step off in green (b9e0
  for ba00, 3e00 for 3de0), and in blue too where it is white (f9e7 for
  fa08).
- After a Render, the render states 27 and 41 are 1 and 42 is 0. Windows
  has 0, 0 and ffffffff here, and 1 for the first two in
  `fixtures/probe-d3drm-render`. They don't change the picture.

`through.exe` draws the same in all its cases. The states 27 and 41 are
always 1 here, and 0 in Windows when a solid group was drawn last after
others. Windows then leaves 19 and 20 as the last blended group had them,
which doesn't count while 27 is 0.

In `corners.exe`, `rest.exe` and `moving.exe`:

- Samples at the edge between two pixels of a texture show the other one,
  and a lit red is one step darker (ebfd for f3fd).
- With a fog table of the program's own the two draw the same, within one
  step, for exponential fog with a density of 0.1 and linear fog from 5 to
  15. With other numbers the driver's table does what they don't say:
  exponential fog with a density of 1 is none at all, with 3 it has holes,
  and from 30 to 60 or with 0.01 there is none. rust-dos draws the fog as
  Direct3D defines it.
