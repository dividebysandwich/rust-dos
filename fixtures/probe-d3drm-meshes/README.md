# Retained Mode meshes and textures

`mesh.c` makes Direct3D Retained Mode meshes and textures from an image
in memory, as a game does, and logs what Windows 98 SE answers, with
DirectX 6.1 and the Voodoo3 3000 PCI driver 4.11.01.1151 in 86Box. It
draws nothing. The log is `mesh-win98se.txt`.

The interfaces and constants come from the d3drm.h, d3drmobj.h and
d3drmdef.h of MinGW-w64. `guard.h` of `fixtures/probe-d3drm-scene` writes
each line to the disk at once.

## Build and run

In this folder, with MinGW-w64:

```sh
i686-w64-mingw32-gcc-win32 -O1 -ffloat-store -mwindows -o "$build/mesh.exe" mesh.c -luuid
rust-dos-lock shared --name mesh-probe -- python "$root/tools/guest_probe.py" --kind windows --image $image --86box $box --set Video.gfxcard=voodoo3_3k_pci --put "$build/mesh.exe=C:\MESH.EXE" --run 'C:\MESH.EXE' --log 'C:\MESH.TXT' --done done --work $work --out "$build/mesh.txt"
```

The program sets a 640 by 480 mode with 16 bits and makes an
immediate-mode device before it makes a texture. Without them
CreateTexture didn't return, in a run whose log isn't kept. Its
CreateDeviceFromD3D fails with 0x80004002.

## What the log shows

Each part runs from the first, second and third root interface.

Both classes:

- A texture made by the second and third root is its second and third
  interface. The object, the visual and the first interface share one
  pointer. Object2 and IUnknown have their own. An interface of another
  class gives 0x80040111 and leaves the output alone.
- An object holds one reference to the root.
- AddDestroyCallback's functions run at the last Release, the last added
  first. The object's application value can still be read then.
  DeleteDestroyCallback succeeds for a function that isn't there. A null
  function gives 0x88760316.
- GetClassName counts the terminating zero in the size.

Meshes:

- AddGroup numbers the groups from 0 and doesn't check the indexes. No
  vertices or null data give 0x88760316 and the id 0. A null id is fine.
- New vertices are zeros, the color 0xffffffff, the mapping 0 and the
  quality 0x89. Setters take any mapping and quality, and all groups with
  the id 0xffffffff. Getters don't.
- GetGroup's outputs can be null. With a buffer that is too small it
  gives 0x80070057, sets the size to 0 and writes no data. For a group
  that isn't there it gives 0x88760316 and sets each output to 0.
- SetVertices and GetVertices refuse a range past the end. GetBox covers
  all groups, unset vertices too.
- Scale and Translate change the positions and leave the normals.
- A group holds one reference to its texture. GetGroupTexture gives the
  first interface.
- A clone has its own groups and vertices, one more reference to each
  texture, and neither the callbacks nor the application value.

Textures:

- The image, its buffer, its palette and a palette size are needed. Its
  width and height can be anything tried, 0 and 6 included.
- Colors and shades take any value. SetDecalTransparency turns 5 into 1.
- GetImage gives the program's structure back.
- A frame holds one reference to its texture and one to the scene's
  background image.

Without a name, GetName gives a size of 0. `shade.c` of
`fixtures/probe-d3drm-render` asks more of it.

Not in the log: images with `rgb` set and no palette, a name's text,
GetClassName without a buffer or with a short one, Clone with an outer
object or for another interface, and counts too large for AddGroup.
