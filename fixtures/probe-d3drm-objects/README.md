# Retained Mode materials, lists and Pick

`objects.c`, `shine.c`, `cases.c` and `fades.c` log what Direct3D Retained
Mode does with materials, the lists of devices and viewports, a device's
buffer count, a device that is given up and made again, a viewport's Pick,
and lights with attenuation. They ran on Windows 98 SE with DirectX 6.1 and
the Voodoo3 3000 PCI driver 4.11.01.1151 in 86Box. The logs are
`objects-win98se.txt`, `shine-win98se.txt`, `cases-win98se.txt` and
`fades-win98se.txt`. All include `render.c` of
`fixtures/probe-d3drm-render`, whose README says which nine points of the
back buffer a line shows. The calls are those of LEGO Island.

`names.c` gives each kind of object a name, on the same machine, with the
screen of `fixtures/probe-d3drm-builder`. Its log is `names-win98se.txt`.
Agile Warrior F-111X names its frames, meshes, faces, lights and textures.

## Build and run

In this folder, with MinGW-w64, and the same with the other four:

```sh
i686-w64-mingw32-gcc-win32 -O1 -ffloat-store -mwindows -o "$build/objects.exe" objects.c -luuid
rust-dos-lock shared --name objects-probe -- python "$root/tools/guest_probe.py" --kind windows --image $image --86box $box --set Video.gfxcard=voodoo3_3k_pci --put "$build/objects.exe=C:\OBJECTS.EXE" --run 'C:\OBJECTS.EXE' --log 'C:\OBJECTS.TXT' --done done --work $work --out "$build/objects.txt"
```

## What the logs show

Names (`names.c`), the same for a frame, a light, a device, a viewport, a
mesh, a texture, a material, a mesh builder, a user visual and a face:

- SetName copies the text. A null pointer takes the name away. An empty
  text is a name.
- GetName gives the text and its size with the 0, and only the size
  without a buffer. A size that is too small gives 0x80070057 and changes
  nothing, and so does a null size. Without a name it gives the size 0 and
  an empty text. GetClassName does the same with its text.
- All interfaces of an object share the name, Object2 included. A mesh's
  copy and a mesh from a builder have none.
- A file that a builder loads gives it the name of its mesh, over the
  program's, and SetName replaces that one again. Empty leaves it
  (`faults.c` in `fixtures/probe-d3drm-builder`).
- GetNamedObject of the roots isn't in the logs, and rust-dos doesn't have
  it.

The material object:

- A new one has the power it was made with, white as its specular color,
  and black as the emissive and the ambient one. A power below 0 gives
  0x88760316, makes no material and changes none. The colors take any
  value.
- IDirect3DRM3's CreateMaterial gives the second interface.
- A mesh's group holds one reference, and so does its copy after Clone.
  SetGroupMaterial and GetGroupMaterial succeed for a group without a
  material. SetGroupMaterial succeeds for a group that isn't there too,
  and changes nothing.

What it draws:

- The emissive color is added to the lit one, also without a light.
- Once SetAmbient was called, ambient light shines on that color in place
  of the group's.
- The highlight is the light's color times the specular one times
  (N . H) to the power, for each vertex. H is halfway between the
  direction to the light and the direction to the camera, both from the
  place of the mesh's frame. When the camera is at that place, H is the
  light's direction. A power of 0 gives no highlight, and neither does an
  ambient light or one that is behind the vertex or level with it.
- Under a point and a spot light the highlight is also divided by the
  vertex's distance from the light and by the light's attenuation. The
  distance is in the units of the mesh's frame, before its scale. The
  frame's place alone moves the highlight: the same square with its frame
  behind the camera has none.
- That formula, and the diffuse light divided by the attenuation, give the
  first pixel of each of the 60 lines about light in `shine-win98se.txt`.
- It is added after the texture. A group that takes the frame's color has
  none.
- A parallel point light of a half gives 127 of 255, where the other types
  that the logs have give 128 ("light 3 before" in `objects-win98se.txt`).
- A texture with 8 bits a pixel keeps the colors of its palette: 128 under
  a light of 0.8 gives 102. In 16 bits it would be 132 and give 106.
- Attenuation divides the diffuse light as well. Ten point lights turn a
  group of a tenth of white nearly white, so only ambient light stops at
  1 (`probe-d3drm-render`, "lights over one").
- What it divides by is constant + linear x distance + quadratic x
  distance x distance. Less than 1 counts as 1, also below 0
  (`fades-win98se.txt`).
- SetType takes any value. A type that doesn't exist (5, 6, 100 and
  ffffffff in the log) gives the diffuse light and the highlight of a
  point light.
- Render state 29 is 1 after a Render with a material, also of a group with
  the light off. When it goes back to 0 is in `fixtures/probe-d3drm-builder`
  ("Light off"). After "no material left" it is 0, since the mesh got two
  groups before that never had a material.

Lists, buffers and the device:

- GetDevices lists the devices of every root. GetViewports lists a
  device's viewports, the oldest first. Both arrays hold a reference of
  each. GetDevices without an output succeeds, GetViewports faults. The
  devices come in the order they were made. A list with the last reference
  of two viewports calls the older one's destroy callback first, and its
  Release gives 0.
- The buffer count of a new device is 1. SetBufferCount takes any other
  number tried, up to 100, and refuses 0 with 0x88760316.
- After the viewport and the device are released, the same immediate
  device can be wrapped again.

Pick:

- The point is on the device's target, also for a viewport on a part of
  it. Outside the viewport, and in its first row and column, there is
  nothing.
- The scene counts as it is, before the first Render and after a frame
  moved. A camera that moved doesn't: Pick sees from where the viewport
  last saw it, and brings it up to date for the next call.
- It finds the faces turned to the camera that are there, between the
  front and the back plane, the nearest first. Two faces of one group are
  two entries. A point on the side that two faces share finds one of them.
  Quality, alpha and render mode don't matter, and a texture among the
  visuals isn't found.
- Entries of one depth have an order that a selection sort leaves: the
  first of the farthest changes places with the last, again and again.
  That gives each list in the logs.
- An entry has the mesh, the frames from the scene down to the mesh's,
  the face, the group, the point and the depth that the buffer has there,
  in steps of 1/65536. On two points of a tilted face it is 2 steps less
  than the exact depth, which rust-dos gives.
- The array holds no reference of the mesh. Each output of GetPick can be
  null. Past the end it gives 0x88760316 and writes nothing.

The logs don't settle these, and rust-dos made a choice: a spot light's
highlight between its umbra and penumbra, whether a light is behind a vertex
as seen from there or from the frame's place (rust-dos takes the frame's
place), an emissive color under a texture (it is multiplied), ambient light
beside others (each part counts on its own), SetAmbient with black (it
counts), which of two faces has the side they share (the one to the right or
below), the order of more than eight entries of one depth, what GetPick
gives once a mesh of the array is gone, and what the Release of an array
gives when a destroy callback kept one of its viewports (0).

A group with the light off has its vertices' own colors in
`cases-win98se.txt` (001f). There it had the light off when it was first
drawn, so the same mesh stays black afterwards under every light but an
ambient one, and the lines "type 1" to "type 4" with quarters say nothing
about those lights. In `objects-win98se.txt` it was lit first, and 4e79 is
the bits of its normals ("Light off" in `fixtures/probe-d3drm-builder`).
