# Retained Mode user visuals, LoadTexture and Tick

`user.c` logs what Direct3D Retained Mode does with the program's own
visuals, with the pictures it reads from files and in a Tick, on Windows
98 SE with DirectX 6.1 and the Voodoo3 3000 PCI driver 4.11.01.1151 in
86Box. The log is `user-win98se.txt`. The screen, the scene and the samples
of the back buffer are those of `render.c` in
`fixtures/probe-d3drm-render`.

## Build and run

In this folder, with MinGW-w64:

```sh
i686-w64-mingw32-gcc-win32 -O1 -ffloat-store -mwindows -o "$build/user.exe" user.c -luuid
rust-dos-lock shared --name user-probe -- python "$root/tools/guest_probe.py" --kind windows --image $image --86box $box --set Video.gfxcard=voodoo3_3k_pci --put "$build/user.exe=C:\USERV.EXE" --run 'C:\USERV.EXE' --log 'C:\USER.TXT' --done done --work $work --out "$build/user.txt"
```

`states.c` is built and run in the same way, with the log
`C:\STATES.TXT`. With `-DBUILTIN`, `user.c` leaves out AddUpdateCallback,
which the built-in Windows doesn't have.

## What the log shows

User visuals:

- CreateUserVisual without a function or a place for the visual gives
  88760316. The class is "UserVisual", and Init gives 8876030D.
- Render calls the function with the visual, its argument, a reason, the
  IDirect3DRMDevice and the viewport. The reason is
  D3DRMUSERVISUAL_CANSEE (0), and if that doesn't give 0,
  D3DRMUSERVISUAL_RENDER (1) at once.
- The visuals of a frame come in the order that it has them, meshes
  included, and then those of the frames under it. One that is in a frame
  twice is called twice. It is called behind the camera and beside the view
  too.
- An error that RENDER gives ends the calls of this Render, which succeeds
  all the same.
- In the function the device is in a scene (BeginScene gives 887602F8) and
  has no current viewport. The world transform is the frame's place in the
  scene, and the view and projection are the viewport's. The projection
  has the same scale for x and y: the most of y in GetDirect3DViewport's
  viewport is what makes up for the target's shape.
- What the function draws counts for the depth test: a near quad covers a
  mesh that comes after it, and a far one doesn't cover one before it.
- Each mesh sets the states of depth (7, 14 and 23), perspective (4), fill
  (8), shading (9), blending (27), specular (29) and the color key (41).
  What a function leaves of them counts for nothing after it. The cull mode
  (22), the texture's blend (21) and the factors (19 and 20) stay as it
  left them, for the meshes after it and in the next Render. Fog (28) stays
  to the end of the Render, and the next one turns it off
  (`states-win98se.txt`).

GetDirect3DViewport gives a viewport with the same part of the target, the
scales half its width, and 1 and its height over its width as the most of
x and y.

LoadTexture:

- 88760313 for a file that isn't there or an empty name, 88760316 without a
  name or a place, 8876030F for a bitmap that starts at the top, and
  88760314 for bitmaps of 1 and 16 bits and for files of another kind.
- Bitmaps of 4 and 8 bits keep their lines' order, the lowest first, and
  their bytes with the padding, though the image says that a line has none.
  Those of 24 and 32 bits get a palette, in the order the colors come. The
  compression in the header doesn't count.
- A PPM file with 8 colors gets 4 bits a pixel, the first in the low half.
- The texture's name is the file's as it was given. Loading it again reads
  the file again and gives another texture.

Tick moves each frame by its velocity and turns it by its rotation times
the number, then clears and renders. It doesn't clear the whole viewport:
points away from the mesh keep what was painted there.

## What rust-dos does

It does the same, with these differences:

- Tick clears where the meshes are and were in the Tick before, a pixel
  more on each side. How much Windows clears around them isn't in the log.
- A picture of 24 or 32 bits with more than 256 colors gets the nearest of
  the first 256 for the others. What Windows does wasn't measured.
- An image of 4 bits isn't drawn.
- Clear clears the whole viewport. On Windows it clears around the meshes
  that the last Render drew, and the whole one the first time and after
  ForceUpdate. It leaves what a user visual drew (`states-win98se.txt`).
- The user visual, the device and the viewport have one reference fewer in
  the function, and GetDirect3DViewport's viewport two.
