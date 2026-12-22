# Retained Mode materials, lists and Pick

`objects.c` and `shine.c` log what Direct3D Retained Mode does with
materials, the lists of devices and viewports, a device's buffer count,
a device that is given up and made again, and a viewport's Pick. They ran
on Windows 98 SE with DirectX 6.1 and the Voodoo3 3000 PCI driver
4.11.01.1151 in 86Box. The logs are `objects-win98se.txt` and
`shine-win98se.txt`. Both include `render.c` of
`fixtures/probe-d3drm-render`, whose README says which nine points of the
back buffer a line shows. The calls are those of LEGO Island.

## Build and run

In this folder, with MinGW-w64, and the same with `shine`:

```sh
i686-w64-mingw32-gcc-win32 -O1 -ffloat-store -mwindows -o "$build/objects.exe" objects.c -luuid
rust-dos-lock shared --name objects-probe -- python "$root/tools/guest_probe.py" --kind windows --image $image --86box $box --set Video.gfxcard=voodoo3_3k_pci --put "$build/objects.exe=C:\OBJECTS.EXE" --run 'C:\OBJECTS.EXE' --log 'C:\OBJECTS.TXT' --done done --work $work --out "$build/objects.txt"
```

## What the logs show

The material object:

- A new one has the power it was made with, white as its specular color,
  and black as the emissive and the ambient one. A power below 0 gives
  0x88760316 and changes nothing. The colors take any value.
- A mesh's group holds one reference, and so does its copy after Clone.
  SetGroupMaterial and GetGroupMaterial succeed for a group without a
  material. SetGroupMaterial succeeds for a group that isn't there too,
  and changes nothing.

What it draws:

- The emissive color is added to the lit one, also without a light.
- The highlight is the light's color times the specular one times
  (N . H) to the power, for each vertex. H is halfway between the
  direction to the light and the direction to the camera, both from the
  place of the mesh's frame. When the camera is at that place, H is the
  light's direction. A power of 0 gives no highlight, and neither does an
  ambient light.
- Under a point and a spot light the highlight is also divided by the
  vertex's distance from the light and by the light's attenuation. The
  distance is in the units of the mesh's frame, before its scale. The
  frame's place alone moves the highlight: the same square with its frame
  behind the camera has none.
- That formula, and the diffuse light divided by the attenuation, give the
  first pixel of each of the 60 lines about light in `shine-win98se.txt`.
- It is added after the texture. A group that takes the frame's color has
  none.
- Attenuation divides the diffuse light as well. Ten point lights turn a
  group of a tenth of white nearly white, so only ambient light stops at
  1 (`probe-d3drm-render`, "lights over one").
- Render state 29 is 1 from the first group with a material on.

Lists, buffers and the device:

- GetDevices lists the devices of every root. GetViewports lists a
  device's viewports, the oldest first. Both arrays hold a reference of
  each. GetDevices without an output succeeds, GetViewports faults.
- The buffer count is 1 at first. SetBufferCount takes 1, 2 and 3, and
  refuses 0 with 0x88760316.
- After the viewport and the device are released, the same immediate
  device can be wrapped again.

Pick:

- The point is on the device's target, also for a viewport on a part of
  it. The scene counts as it is, before the first Render and after a
  frame moved.
- It finds the groups whose face turned to the camera is there, between
  the front and the back plane, the nearest first. Two groups of a mesh
  are two entries. Wireframe and clear groups count, a texture among the
  visuals doesn't.
- An entry has the mesh, the frames from the scene down to the mesh's,
  the face, the group, the point and the depth that the buffer has there,
  in steps of 1/65536.
- The array holds no reference of the mesh. Each output of GetPick can be
  null. Past the end it gives 0x88760316 and writes nothing.

The logs don't settle these, and rust-dos made a choice: a spot light's
highlight between its umbra and penumbra, two faces of one group behind
each other (it gives the nearest), an emissive color under a texture (it
is multiplied), ambient light beside others (each part counts on its
own), and what GetPick gives once a mesh of the array is gone.

A group without light in its quality is drawn black by rust-dos, as in
`probe-d3drm-render`. Here Windows gives it 4e79 whatever its material
is, which nothing in the scene explains.

rust-dos doesn't have the lights' attenuation setters yet.
