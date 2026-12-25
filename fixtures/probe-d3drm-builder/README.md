# Retained Mode mesh builders

`builder.c` loads X files into Direct3D Retained Mode mesh builders, fills
builders by hand, and logs what they hold and the meshes they make, on
Windows 98 SE with DirectX 6.1 and the Voodoo3 3000 PCI driver
4.11.01.1151 in 86Box. The log is `builder-win98se.txt`. The files are in
`xfile.h`, as text that the program also turns into the binary form. The
screen, the scene and the samples of the back buffer are those of
`render.c` in `fixtures/probe-d3drm-render`. Normals are logged as the
words of their floats. `unlit.c` draws meshes and builders whose quality
has the light off. Its log is `unlit-win98se.txt`. `again.c` loads second
files and files that name their objects, copies meshes that were drawn, and
picks a builder. Its log is `again-win98se.txt`.

## Build and run

In this folder, with MinGW-w64:

```sh
i686-w64-mingw32-gcc-win32 -O1 -ffloat-store -mwindows -o "$build/builder.exe" builder.c -luuid
rust-dos-lock shared --name builder-probe -- python "$root/tools/guest_probe.py" --kind windows --image $image --86box $box --set Video.gfxcard=voodoo3_3k_pci --put "$build/builder.exe=C:\BUILDER.EXE" --run 'C:\BUILDER.EXE' --log 'C:\BUILDER.TXT' --done done --work $work --out "$build/builder.txt"
```

`unlit.c` and `again.c` build and run in the same way and log to
`C:\UNLIT.TXT` and `C:\AGAIN.TXT`. With
`-DBUILTIN`, `builder.c` leaves out the face array of AddFaces, which the
built-in Windows doesn't have.

MinGW-w64's macros for Translate, SetColorSource and AddMeshBuilder of
the third interface don't compile, so those are called through the vtable.

## What the log shows

Objects:

- Each version of the interface has its own pointer, as do Object2 and
  IUnknown. The visual and the object are the first one's. The class name
  is "Builder". A builder holds a reference to the root.

Load:

- It takes the first Mesh object that isn't in a frame. A file without
  one gives 0x88760311, one that is cut off or has another format
  0x88760314, and one that isn't there 0x88760313. A null name gives that
  too.
- What it loads goes behind what the builder has. The texture coordinates
  and the vertex colors of a second file go to the builder's first points,
  though, and those that it has none for keep theirs. With fewer coordinates
  than points Windows reads past them.
- A file's objects go by the ids of their templates, whatever these are
  called there. A material list can name materials that come later or are in
  another object. If one of them isn't in the file, the mesh has none of the
  list's materials. Of two lists of coordinates the last counts.
- Normals of the file are kept as they are, also with another length than
  1. Without them each point gets the mean of the normals of the faces
  around it, made 1 long. A face without an area adds nothing.
- A corner whose point isn't there is left out. A face whose material
  isn't there has none. A material list with fewer faces gives the rest
  its last material.
- A material's color is cut off to steps of 255.
- With vertex colors the color source becomes 1. Points without one are
  white.
- The program's function is called for each material with a texture, also
  for one with the same name as another. The builder takes over the
  reference that the function gives. When the function fails, the
  material has no texture and the load succeeds. The output holds
  something else than 0 at the call, and a function that succeeds without
  setting it ends in an access violation, which `builder.c` avoids.
- Without a function a texture that isn't there is left out.
- BYNAME and BYPOSITION with a null name give 0x88760316. FIRST and
  ASYNCHRONOUS are taken.

CreateMesh:

- It makes a group for each color, texture and material that faces have,
  the one that was met last first. Two materials with equal values are
  two.
- Corners with the same place, normal, texture coordinates and color
  share a vertex.
- A group whose faces have as many corners each has that number and no
  counts in its data. Faces with fewer than three corners are left out.
- The mapping has 4 with perspective correction, which a new builder has,
  and the wraps of SetTextureTopology. The quality is the builder's.
- Without light the normals are zeros. With light and flat shading the
  first vertex of each face has the face's own normal, and the others
  zeros. A face whose first vertex is taken begins with another corner.

Light off (`unlit.c`):

- A group whose quality has the light off shows its vertices' own colors,
  whatever the group's color is, with any lights in the scene or none. A
  texture multiplies them. With flat shading a triangle has its first
  vertex's color. Fog covers them as it covers lit ones.
- The first drawing decides what the vertices are made ready for, until
  the next SetVertices ("lit again"). A group that was lit first and then
  has the light off is black here. Its color is the bits of its normals'
  y, and the bits of their z are added while render state 29 is on: that
  is the 4e79 in `../probe-d3drm-objects/objects-win98se.txt`, from a z of
  -0.8. A group that had the light off first and is then lit has only the
  ambient light, as without normals.
- A copy that Clone makes starts anew: its own first drawing decides.
- CreateMesh gives the vertices the faces' color, so such a mesh from a
  file shows its texture as it is. A builder in the scene does too, and
  SetColorRGB changes what it shows.

The rest:

- SetQuality refuses a fill mode past solid with 0x88760316.
  SetPerspective keeps any value. SetColorSource succeeds with 2 and 3 and
  changes nothing.
- AddFaces without normals gives each point the mean of the faces'
  normals, which can be shorter than 1. A point past the end gives
  0x88760316 and adds nothing.
- AddMesh adds a point and a normal for each vertex. AddMeshBuilder adds
  what the other has, with normals 1 long.
- GenerateNormals works out the normals that the corners have, and
  without a crease angle doesn't change which corners share one. With a
  crease angle, faces that turn away from each other by more get normals
  of their own.
- Empty also turns the perspective correction off.
- Texture3's Changed takes 0x40, 0x80, both and 0, and refuses 0x100 with
  0x88760316. A null rectangle with a count gives 0x80070057.
- A builder among a frame's visuals is drawn as its mesh is. Pick finds it,
  and GetPick gives its first interface.

## What rust-dos does differently

On the built-in Windows `builder.exe`, `unlit.exe` and `again.exe` give the
same logs but for these:

- The texture function finds 0 in its output, where Windows leaves what
  was on its stack, 1 here. Both ignore it when the function fails.
- The root has 10 references after a mesh builder is made where Windows
  has 12. One more adds one in both.
- A normal worked out from a face can be bf800000 where Windows has
  bf7fffff, and 0 where it has -0.
- After two loads into one builder and SetColor, which makes the faces'
  materials equal, CreateMesh keeps two groups where Windows makes one of
  them, whose vertices the faces share. Both draw the same.
- AddFaces with an array for the new faces, and Load by a name or a
  position, end the program with the message for functions that aren't
  written yet.
- Points without coordinates in a list that ends early keep theirs, where
  Windows reads what is behind the list.
- Render state 29 goes back to 0 at other times
  (`fixtures/probe-d3drm-objects`).
- Three of the nine points of a textured square lie on the border of two
  texels, where the rounding of the coordinates decides, and show the
  other one ("textured" in `unlit.c`'s log).
