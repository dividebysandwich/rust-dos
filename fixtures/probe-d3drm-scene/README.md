# Retained Mode scenes and cameras

Four programs that use Direct3D Retained Mode as a game's scene code
does, and log what Windows answers. They run on Windows 98 SE with
DirectX 6.1 and the Voodoo3 3000 PCI driver 4.11.01.1151 in 86Box.

- `scene.c`, log `scene-win98se.txt`: a frame's children and lights, its
  colors, background, material mode and application value, Transform and
  InverseTransform, and a viewport's projections, camera and geometry.
  It draws nothing.
- `camera.c`, log `camera-win98se.txt`: which calls bring a camera's
  place up to date for a viewport, and the lists of children, visuals
  and lights. It renders empty scenes only.
- `edges.c`, log `edges-win98se.txt`: other objects in place of frames,
  pointers that a program can't read or write, null outputs, and
  children that outlive their parent.
- `more.c`, log `more-win98se.txt`: cameras under frames that move, what
  happens around a camera with a change pending, turned cameras, which
  interfaces the lists give, and visuals that are there twice. Its later
  parts draw meshes and textures, and read the back buffer.

The interfaces and constants come from the d3drm.h, d3drmobj.h and
d3drmdef.h of MinGW-w64. `guard.h` writes each line to the disk at once
and goes on after a call that faults, which the log then says.

## Build and run

In this folder, with MinGW-w64:

```sh
i686-w64-mingw32-gcc-win32 -O1 -ffloat-store -mwindows -o "$build/scene.exe" scene.c -luuid
i686-w64-mingw32-gcc-win32 -O1 -ffloat-store -mwindows -o "$build/camera.exe" camera.c -luuid
i686-w64-mingw32-gcc-win32 -O1 -ffloat-store -mwindows -o "$build/edges.exe" edges.c -luuid
i686-w64-mingw32-gcc-win32 -O1 -ffloat-store -mwindows -o "$build/more.exe" more.c -luuid
rust-dos-lock shared --name scene-probe -- python "$root/tools/guest_probe.py" --kind windows --image $image --86box $box --set Video.gfxcard=voodoo3_3k_pci --put "$build/scene.exe=C:\SCENE.EXE" --run 'C:\SCENE.EXE' --log 'C:\SCENE.TXT' --done done --work $work --out "$build/scene.txt"
```

For the others the names are `CAMERA.EXE` and `CAMERA.TXT`, `EDGES.EXE`
and `EDGES.TXT`, and `MORE.EXE` and `MORE.TXT`.

## What the logs show

Each part runs from the first, second and third root interface, with the
same results but where Frame3 is named. The viewports take the second and
third.

Frames:

- AddChild moves a child to the end of the new parent's list, out of the
  old parent's, also when both are the same. The child stays where it is
  in the scene: its local matrix changes. The parent holds one reference.
- DeleteChild leaves the child where it is too, as the root of a scene
  of its own. A frame that isn't a child gives 0x88760311 (NOTFOUND) and
  a null one 0x8876030d (BADOBJECT).
- GetChildren, GetVisuals and GetLights give an array with a reference
  to each element, in the order they were added. AddLight with a light
  the frame has moves it to the end. GetElement past the end gives
  0x88760316 (BADVALUE) and a null output. The arrays' QueryInterface
  faults.
- GetElement gives the first interface of a frame or a light, whichever
  the program made. Frame3's GetVisuals gives IUnknown. GetParent gives
  Frame3 for a Frame3 and the first interface for the others.
- A frame can be a visual, which doesn't make it a child, and it can be
  there twice, with a reference for each. DeleteVisual takes the first
  one away. Frame3's GetVisuals without a buffer gives the count.
  With one it fails with 0x80070057 if the caller asks for more than
  there are, and otherwise gives as many as asked for.
- A new frame is white with a black background. Neither goes to its
  children, and a child's background is its own. SetColorRGB and
  SetSceneBackgroundRGB clamp to 0 to 1 and drop the fraction after
  multiplying by 255.
- SetMaterialMode takes any value and GetMaterialMode gives it back.
- InverseTransform of a frame with a collapsed axis gives the point
  back unchanged.

Viewports:

- Transform gives pixels times w, where w is the depth for a perspective
  and 1 for the orthographic projections. The depth runs from 0 at the
  front to 1 at the back, before the perspective's w. The right-handed
  projections mirror x.
- The field is half the width at the front distance for a perspective,
  and at any for the others. Uniform scaling uses the larger of the
  viewport's sides for both axes.
- SetProjection takes any value. With 4 and -1 Transform gives what
  isn't a number, or numbers without meaning, and a w of 1.
  InverseTransform divides by w and moves the point from the camera to
  the scene, without a projection.
- SetCamera takes a reference to the new camera and drops the old one's.
  A null camera gives 0x8876030d and changes nothing.
- Configure refuses an area that isn't all on the device with
  0x88760316, and takes an empty one.
- A viewport doesn't see a change of its camera at once. Until something
  brings the camera's place up to date, the viewport sees the old one, or
  the scene's origin for a new frame, also when that was made under a
  frame that had moved. These bring it up to date:
  - AddTransform of the camera, before it changes the frame, so the
    viewport is one change behind, and AddTransform of a frame under it
  - GetTransform, local or not, of the camera or a frame under it, or with
    the camera as the reference, and GetPosition
  - Transform and InverseTransform of the camera or a frame under it
  - AddChild of the camera, to the camera and to a frame under it,
    DeleteChild of the camera and of a frame under it, and the release
    of its parent
  - Tick, and Render of the camera's scene

  CreateFrame, AddVisual and AddLight on the camera don't, nor do
  SetCamera, SetFront, ForceUpdate, Render of another scene, a move of
  the parent, or a read of the parent or of a frame beside it.
- Another AddTransform of a parent that moved brings a camera right under
  it to the parent's place before that change. So a camera that didn't
  move itself sees its parent's last move but one. The logs show this for
  AddTransform only: each time they read a parent or a frame beside the
  camera, the parent had no change pending. rust-dos also moves the
  camera when a parent that moved, or a frame beside the camera, is read,
  and it moves everything under the parent along.
- Transform with a camera whose axes are collapsed sees the scene as from
  the scene's origin. InverseTransform gives the camera's place.

Arguments:

- In the calls tried here, a null pointer in place of a frame or a light
  gives 0x8876030d (BADOBJECT) and another Retained Mode object
  0x8876030e (BADTYPE). CreateFrame and CreateViewport give BADTYPE for a
  light too. The exceptions are Frame3's: AddVisual gives BADOBJECT for a
  light and faults for a null pointer. A root interface as the reference of
  GetTransform faults.
- AddTransform checks its matrix and gives 0x88760316 for one that can't
  be read. Bad pointers fault in the other calls tried. So do null ones
  in Transform and InverseTransform.
- A null output gives 0x88760316 from GetParent, GetScene, GetTexture,
  GetElement and a viewport's GetCamera and GetDevice. Frame3's
  GetTransform, whatever the reference, and GetChildren give 0x80070057.
  GetChildren, GetVisuals and GetLights of the older frames fault.
- Configure fails with 0x88760316 once the device's wrapper is gone.
- A child that DeleteChild set free moves to its local matrix when
  AddTransform gets a combine value beyond AFTER.

Not in the logs: giving a frame itself or a frame above it as a child.
rust-dos refuses it with BADOBJECT.
