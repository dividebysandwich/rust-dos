# Retained Mode scenes and cameras

Three programs that use Direct3D Retained Mode as a game's scene code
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

The interfaces and constants come from the d3drm.h, d3drmobj.h and
d3drmdef.h of MinGW-w64. `guard.h` writes each line to the disk at once
and goes on after a call that faults, which the log then says.

## Build and run

In this folder, with MinGW-w64:

```sh
i686-w64-mingw32-gcc-win32 -O1 -ffloat-store -mwindows -o "$build/scene.exe" scene.c -luuid
i686-w64-mingw32-gcc-win32 -O1 -ffloat-store -mwindows -o "$build/camera.exe" camera.c -luuid
i686-w64-mingw32-gcc-win32 -O1 -ffloat-store -mwindows -o "$build/edges.exe" edges.c -luuid
rust-dos-lock shared --name scene-probe -- python "$root/tools/guest_probe.py" --kind windows --image $image --86box $box --set Video.gfxcard=voodoo3_3k_pci --put "$build/scene.exe=C:\SCENE.EXE" --run 'C:\SCENE.EXE' --log 'C:\SCENE.TXT' --done done --work $work --out "$build/scene.txt"
```

For the others the names are `CAMERA.EXE` and `CAMERA.TXT`, and
`EDGES.EXE` and `EDGES.TXT`.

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
- A frame can be a visual, which doesn't make it a child, and it can be
  there twice. Frame3's GetVisuals without a buffer gives the count.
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
  isn't a number, or numbers without meaning.
- SetCamera takes a reference to the new camera and drops the old one's.
  A null camera gives 0x8876030d and changes nothing.
- Configure refuses an area that isn't all on the device with
  0x88760316, and takes an empty one.
- A viewport doesn't see a change of its camera at once. AddTransform
  brings the frame's place up to date before it changes the frame, so
  the viewport is one change behind. GetTransform (local or not) of the
  frame, of one under it or with it as the reference, the frame's
  Transform and InverseTransform, AddChild with the camera as the child,
  Tick, and Render of its scene bring it up to date. SetCamera, SetFront,
  ForceUpdate and Render of another scene don't. AddChild with the camera
  as the parent wasn't tried, nor was DeleteChild with a change pending.
- A camera with collapsed axes shows the scene as from the scene's
  origin.

Arguments:

- Where a call takes a frame or a light, a null pointer gives 0x8876030d
  (BADOBJECT) and another Retained Mode object 0x8876030e (BADTYPE). The
  exceptions are Frame3's: AddVisual gives BADOBJECT for a light and
  faults for a null pointer. A root interface as the reference of
  GetTransform faults.
- AddTransform checks its matrix and gives 0x88760316 for one that can't
  be read. Bad pointers fault in the other calls tried. So do null ones
  in Transform and InverseTransform.
- A null output gives 0x88760316 from GetParent, GetScene, GetTexture and
  GetElement, and 0x80070057 from Frame3's GetTransform, whatever the
  reference, and GetChildren. GetChildren of the older frames faults.
- Configure fails with 0x88760316 once the device's wrapper is gone.
- A child that DeleteChild set free moves to its local matrix when
  AddTransform gets a combine value beyond AFTER.

Not in the logs: giving a frame itself or a frame above it as a child.
Windows 98 SE faults, or stops responding, so the probe doesn't do it.
