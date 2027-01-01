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
picks a builder. Its log is `again-win98se.txt`. `odd.c` has files with odd
lists and bent faces, settings that a builder has some of, groups without
light that are see-through or in a frame's color, and render state 29. Its
log is `odd-win98se.txt`. `modes.c` draws see-through and textured groups in
each render mode, on new devices and after another mode. Its log is
`modes-win98se.txt`. `keeps.c` has what turns render state 29 off again, and
the states of groups out of the view. Its log is `keeps-win98se.txt`.
`flags.c` asks more of the same, and which semicolons a text file can leave
out. Its log is `flags-win98se.txt`. `faces.c` makes faces by themselves and
adds them to builders. Its log is `faces-win98se.txt`. `facelist.c` has the
faces that a builder makes and hands out. Its log is
`facelist-win98se.txt`. `outside.c` gives AddFaces numbers that aren't
there. Its log is `outside-win98se.txt`, and `outside-dx3.txt` is that of the
same machine with DirectX 3's D3DRM.DLL 4.4.0.68 beside the program.
`short.c` gives GetVertices lists that are too short, and AddFaces a missing
normal after Empty. Its log is `short-win98se.txt`. `faults.c` has what can
end in a fault, each part in a start of its own: numbers of -1, the array of
a failed AddFaces, what other calls do with a missing normal, and null
counts. Its log is `faults-win98se.txt`.

## Build and run

In this folder, with MinGW-w64:

```sh
i686-w64-mingw32-gcc-win32 -O1 -ffloat-store -mwindows -o "$build/builder.exe" builder.c -luuid
rust-dos-lock shared --name builder-probe -- python "$root/tools/guest_probe.py" --kind windows --image $image --86box $box --set Video.gfxcard=voodoo3_3k_pci --put "$build/builder.exe=C:\BUILDER.EXE" --run 'C:\BUILDER.EXE' --log 'C:\BUILDER.TXT' --done done --work $work --out "$build/builder.txt"
```

`unlit.c`, `again.c`, `odd.c`, `modes.c`, `keeps.c`, `flags.c`, `faces.c`,
`facelist.c`, and `outside.c`, `short.c` and `faults.c` (these with
`-lversion`) build and run in the same way and log to `C:\UNLIT.TXT`,
`C:\AGAIN.TXT`, `C:\ODD.TXT`, `C:\MODES.TXT`, `C:\KEEPS.TXT`,
`C:\FLAGS.TXT`, `C:\FACES.TXT`, `C:\FACELIST.TXT`, `C:\OUTSIDE.TXT`,
`C:\SHORT.TXT` and `C:\FAULTS.TXT`. With `-DBUILTIN`, `builder.c` leaves out
the face array of AddFaces and `flags.c` leaves out SetName, for builds of
rust-dos from before it had them.

MinGW-w64's macros for Translate, SetColorSource and AddMeshBuilder of
the third interface don't compile, so those are called through the vtable.

## What the log shows

Objects:

- Each version of the interface has its own pointer, as do Object2 and
  IUnknown. The visual and the object are the first one's. The class name
  is "Builder". A builder holds a reference to the root.

Load:

- It takes the first Mesh object that isn't in a frame. A file without
  one gives 0x88760311, one that is cut off in it or has another version
  0x88760314, and one that isn't there 0x88760313. A null name gives that
  too. An object of a template that nothing declares before the mesh gives
  0x88760314. What is damaged behind the mesh doesn't count. After a
  failure the builder has what it had.
- The builder takes the mesh's name. A second file without one leaves it.
- What it loads goes behind what the builder has. The texture coordinates
  and the vertex colors of a second file go to the builder's first points,
  though, and those that it has none for keep theirs. With fewer coordinates
  than points Windows reads past them.
- A file's objects go by the ids of their templates, whatever these are
  called there. A material list can name materials that come later or are in
  another object. If one of them isn't in the file, the mesh has none of the
  list's materials. Of two lists of coordinates, normals, colors or materials
  the last counts, and of two objects with a name the first.
- Normals of the file are kept as they are, also with another length than
  1. Without them each point gets the mean of the normals of the faces
  around it, made 1 long. A face without an area adds nothing.
- A face's normal is that of its last three corners, also of a face that is
  bent or turns inwards there ("bent"). With those in line it has none.
- A corner whose point isn't there is left out, and in a file with normals
  also one whose normal isn't there. A face without normals in such a file
  is left without corners.
- A face whose material isn't there has none. A list with one number has the
  material of all faces. One with two or three numbers for four faces leaves
  the rest without a material.
- MeshFaceWraps says for each face how the texture wraps. MaterialWrap
  changes nothing.
- In a text file a value of another template can end without the semicolon
  of its field: MeshFaceWraps takes "1; 1;0;", "1; 1;0;;" and "1; 1;0;;;"
  ("semicolons" in `flags.c`). Files with such objects of the program's own
  templates load too, and how Windows reads their values isn't in the log.
- A material's color is cut off to steps of 255.
- With vertex colors the color source becomes 1. Points without one are
  white.
- The program's function is called for each texture of each material, also
  for one with the same name as another. The builder takes over the
  reference that the function gives. When the function fails, the
  material has no texture and the load succeeds. The output holds
  something else than 0 at the call, and a function that succeeds without
  setting it ends in an access violation, which `builder.c` avoids.
- Without a function Windows reads the texture's file itself. One that isn't
  there is left out.
- BYNAME and BYPOSITION with a null name give 0x88760316. FIRST and
  ASYNCHRONOUS are taken.

CreateMesh:

- It makes a group for each color, texture, material and way to wrap that
  faces have, the one that was met last first. Two materials with equal
  values are two. Without materials, faces whose color SetColor made the same
  are in one group.
- Corners with the same place, normal, texture coordinates and color
  share a vertex.
- A group whose faces have as many corners each has that number and no
  counts in its data, unless one with four corners or more is bent, turns
  inwards or has three corners in line. A thousandth is not bent. Faces with
  fewer than three corners are left out.
- The mapping has 4 with perspective correction, which a new builder has,
  and the wraps of SetTextureTopology. The quality is the builder's.
- With flat shading the normals are zeros, but for the first vertex of each
  face if there is light, which has the face's own. A face whose first vertex
  is taken begins with another corner. Other shading has the builder's
  normals, with or without light.

Light off (`unlit.c`):

- A group whose quality has the light off shows its vertices' own colors,
  whatever the group's color is, with any lights in the scene or none. A
  texture multiplies them. With flat shading a triangle has its first
  vertex's color. Fog covers them as it covers lit ones.
- The group's alpha decides whether it is blended, and the vertices' alpha
  how much ("alphas").
- The first drawing decides what the vertices are made ready for, until
  the next SetVertices, also of one vertex, Translate or Scale ("lit again",
  "ready"). A mesh out of the view isn't drawn, and that decides nothing. A
  group that was lit first and then has the light off is black here. Its
  color is the bits of its normals' y, and the bits of their z are added while
  render state 29 is on: that is the 4e79 in
  `../probe-d3drm-objects/objects-win98se.txt`, from a z of -0.8. A group
  that had the light off first and is then lit has only the ambient light, as
  without normals.
- Each group that is drawn sets render state 29, whatever the program set. It
  is 1 for one that has a material, with light or without. It stays 1 for the
  group when SetGroupMaterial takes the material away, until the group gets
  another color, quality, mapping or texture, also when it gets the old one
  back, or until SetVertices, Translate or Scale is called. For any other
  group it is 0, also for a clone and for the groups of a builder in the
  scene (`keeps.c`, "calls", `flags.c`, "groups", "builder"). A square from
  "others" stays in the scene of the later sections, so "empty" and "nothing
  shown" still draw that one.
- A mesh out of the view changes no render state, with any fill mode. If the
  box around all its groups is in the view, all of them set their states and
  are made ready, and those of the last one stay ("outside", "readied" in
  `keeps.c`). Two groups on both sides of the view do so too, and vertices
  that are all past one side of it with a corner of the box inside ("both
  sides", "leaning" in `flags.c`).
- Under a frame with D3DRMMATERIAL_FROMFRAME a group without light has the
  frame's color and alpha. Nothing of an earlier drawing counts, and the next
  one with the mesh's own colors starts anew ("alike"), also when the group
  had light under the frame ("frame's look" in `flags.c`). Its state 29 ends
  with that too, but a group with light keeps it ("groups" there).
- A copy that Clone makes starts anew: its own first drawing decides.
- CreateMesh gives the vertices the faces' color, so such a mesh from a
  file shows its texture as it is. A builder in the scene does too, and
  SetColorRGB changes what it shows.

Render modes (`modes.c`):

- A group with a texture or an alpha of less than 1 turns on the render
  states 27, blending, and 41, color keys. Any other group turns them off,
  and so does a decal without a color key.
- With render mode 1, alone or with others, Render sets the states 19 and 20
  to 5 and 6, the factors that blend by the alpha. In no other mode are they
  set: a group is drawn with those that the device has. A new device's draw
  it solid. Those of an earlier mode 1 or of the program stay, also for the
  next device of Retained Mode on this one of Direct3D.
- With mode 2 and 1 together, see-through groups wait for the device's
  Update, which draws them ("sorted").

The rest:

- SetQuality refuses a fill mode past solid with 0x88760316.
  SetPerspective keeps any value. SetColorSource takes 2 and 3 as 1.
- SetMaterial, SetColor and SetTextureTopology count for the faces there
  are, and not for later ones.
- Scale leaves the normals, but for the sign of an axis that it turns.
- AddFaces without normals gives each point the mean of the faces'
  normals, which can be shorter than 1. A point past the end gives
  0x88760316 and adds nothing.
- AddMesh adds a point and a normal for each vertex. AddMeshBuilder adds
  what the other has, with normals 1 long.
- GenerateNormals works out the normals that the corners have, and
  without a crease angle doesn't change which corners share one. With a
  crease angle, faces that turn away from each other by more get normals
  of their own. GenerateNormals2 of the second interface does the same.
- Empty gives the builder the settings of a new one, but for the perspective
  correction, which it turns off.
- Texture3's Changed takes 0x40, 0x80, both and 0, and refuses 0x100 with
  0x88760316. A null rectangle with a count gives 0x80070057.
- A builder among a frame's visuals is drawn as its mesh is. Pick finds it,
  and GetPick gives its first interface, the number of the builder's own
  face, and group 0.

Faces (`faces.c`):

- A new face has no corners, the color ffffffff, no texture and no material.
  Its class name is "Face". It has IDirect3DRMFace2, but it is no visual.
- AddVertex gives a corner with a point of its own. With the third one, all
  get the normal of the face. In a face that is in no builder it stays that
  of the first three, also for corners that bend it.
- AddFace puts the points and normals behind the builder's, each corner with
  its own, though another face has a point there. The points have the color
  0. A face without corners, or with two, counts as a face and isn't in the
  mesh. A null face gives 8876030D, another object 8876030E, and a face that
  is in a builder already 88760310, for the same builder too.
- The face stays the builder's: a corner, a color or coordinates that it gets
  then are in the builder, and what SetColor, Translate or GenerateNormals
  of the builder changes is in the face. A corner that comes then has the
  normal that the face had. The builder doesn't count as a reference.
- When the builder goes or is emptied, the face keeps what it had there.
  After Empty, AddFace takes it again.
- AddVertexAndNormalIndexed takes a point and a normal of the builder. It
  gives 88760311 without a builder and 88760316 past their ends.
- GetVertexIndex and GetTextureCoordinateIndex give the numbers in the
  builder, and -1 past the last corner. Without a builder they fault.
- A builder that the first or the second version of IDirect3DRM made has no
  perspective correction. One of the third version's has.
- CreateFace of the third version gives IDirect3DRMFace2, and that of the
  other two IDirect3DRMFace.

Faces that a builder makes and lists (`facelist.c`):

- CreateFace gives a face without corners that is in the builder already, as
  the version of the face that the builder's own version has. AddFace of it
  gives 0x88760310, also in another builder.
- The builder holds no reference of a face, and neither does the face of the
  builder. When the program gives its last one up, the face's object goes
  with its app data, and its destroy callback is called, while the face
  stays in the builder.
- GetFaces lists all faces, with a reference of each. A face that has an
  object is that one, and the others get a new one. The list gives first
  versions. A face added later isn't in it, and it keeps its faces when the
  builder is emptied or goes.
- GetFace of the third version gives 0x88760316 and null past the last face.
  The second version gives 0 and a pointer to something else.
- GetFaces without an output gives 0. GetElement past the end, and one
  without an output, give 0x88760316.
- AddFaces gives an array of the new faces alone, also when there are none,
  and a null when it fails. Without face data it fails with 0x88760316
  (`faults.c`).

Numbers that aren't there in AddFaces' data (`outside.c`):

- The root that made the builder decides, not the interface that is called.
  A builder of the third root refuses a point or a normal past the end with
  0x88760316 and has nothing new after that. It takes the normal -1.
- One of the first two roots takes any normal, in DirectX 3 too. The mesh
  and the face then have what is in the memory behind the list: 0, floats
  next to 0, and 8.01e37 once. A normal that is added later and gets that
  number is the one they use from then on. The number counts from the first
  of the new normals, so -1 is the last one that was there before.
- They take a point past the end too, and spoil the heap: later calls can
  fault. A builder of the third root takes the point -1 (`faults.c`).
- AddVertexAndNormalIndexed refuses both with 0x88760316 in every version,
  and -1 for each too.
- AddMeshBuilder of a builder whose one face has a normal past the end gives
  0x88760316. Its points and normals are there then, and its face isn't.
  AddMeshBuilder to one works, and its missing normal is then the first of
  the other's (`faults.c`).
- GenerateNormals takes a builder with a missing normal. A later call faulted
  (`faults.c`, "others").
- GetVertices and GetGeometry leave out what has a null count (`faults.c`).

Lists that are too short, and a missing normal after Empty (`short.c`):

- GetVertices and GetGeometry take the points, the normals and the face data
  in this order. At one whose count is below what there is they give
  0x88760316, with that count as it was, and the lists before it are
  written. Without a list the count alone is written, whatever it was.
- After Empty the root that made the builder still decides about a normal
  that isn't there.

## What rust-dos does differently

On the built-in Windows `builder.exe`, `unlit.exe`, `again.exe`, `odd.exe`,
`modes.exe`, `keeps.exe`, `flags.exe` and `faces.exe` give the same logs but
for these:

- The texture function finds 0 in its output, where Windows leaves what
  was on its stack, 1 here. Both ignore it when the function fails.
- The root has 10 references after a mesh builder is made where Windows
  has 12. One more adds one in both.
- A normal worked out from a face can differ in its last bits (bf800000 for
  bf7fffff, bf3504f3 for bf3504f4), and is -0 where Windows has 0.
- A text file's object with fewer values than its template has doesn't load.
  Windows took one that no mesh uses ("only one of two" in `flags.c`).
- After two loads of one file into a builder, CreateMesh gives two groups
  where Windows gives one, whose vertices the faces share ("two loads").
  Both draw the same.
- Load by a name or a position ends the program with the message for
  functions that aren't written yet.
- GetFace of the second version fails past the last face as that of the
  third one does.
- AddFaces refuses a point past the end for builders of every root, and a
  normal past the end that a builder takes is 0. It refuses the point -1
  too. SetNormal of that number gives 0x88760316, where Windows gives 0.
- AddMeshBuilder adds none of the other builder's faces if one has a normal
  that isn't there, -1 included. The log has a builder with one face, so it
  doesn't show whether Windows adds the good ones before it.
- Points without coordinates in a list that ends early keep theirs, where
  Windows reads what is behind the list. The faces behind the end of
  MeshFaceWraps, and all faces with a material list without numbers, are the
  same.
- A texture is only loaded through the program's function. Without one,
  Windows reads `one.bmp`, and rust-dos logs that it doesn't.
- GetBox of a builder that has faces but no points gives zeros. On Windows
  its lower corner is 1e30 and its upper one -1e30.
- GetVertexIndex and GetTextureCoordinateIndex give the number of the corner
  in a face without a builder.
- A third corner gives its normal to those of the face that have none. The
  log has faces that got all three with AddVertex, and none with corners in
  line.
- A face whose builder is gone gives the direction of its first three
  corners. On Windows it keeps the one it had in the builder ("after the
  builder" in `faces.c`'s log).
- Windows holds a reference of a texture or a material for each face, and
  rust-dos one for all faces that look alike.
- With the render modes 2 and 1 together, see-through groups are drawn at
  once and in their turn, where Windows draws them at Update (#5350).
- SetDecalTransparency on a texture that was drawn already shows after
  Changed. On Windows a decal shows it at once, and a group does in some of
  the drawings of "keyed" in `modes.c`'s log.
- A decal sets the render states 4 and 9 to 1 and 2. On Windows they are 0
  and 1 after one ("others" in `keeps.c`'s log). It faces the camera, so this
  changes no picture.
- A Pick after AddGroup turns render state 29 off on Windows ("steps"), and
  only the next Render does in rust-dos.
- A Render on another device of Retained Mode ends the state 29 that a group
  keeps without its material on Windows ("steps"), and not in rust-dos. The
  square of "others" is drawn in that step, so the lines "nothing shown"
  after it have a 1 for Windows' 0.
- A new device has render state 29 set on Windows, and not in rust-dos
  ("first" in `odd.c`'s log, "states before" in those of `nodepth.c`).
- A mesh whose materials name more than 4096 textures together doesn't load,
  so that a small file can't take gigabytes.
- Three of the nine points of a textured square lie on the border of two
  texels, where the rounding of the coordinates decides, and show the
  other one ("textured" in the logs of `unlit.c` and `modes.c`).
