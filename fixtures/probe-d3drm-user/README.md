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

`states.c`, `changes.c`, `ticks.c` and `upright.c` are built and run in the
same way, with the logs `C:\STATES.TXT`, `C:\CHANGES.TXT`, `C:\TICKS.TXT`
and `C:\UPRIGHT.TXT`.
`changes-win98se.txt` ends in the last case of its probe, a Render of the
scene from the function of a visual in it: Windows didn't go on after that,
in two runs. With `-DBUILTIN`, `user.c` leaves out AddUpdateCallback, which
the built-in Windows doesn't have.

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
- An error that RENDER gives ends this Render: no visual after it is called
  or drawn, and the device stays in its scene. Render gives 0 in
  `user-win98se.txt` and 88760311 in `changes-win98se.txt`. The log doesn't
  say where that one comes from. A value above 0 is no error.
- The frames and their places are those from the start of the Render: one
  that the function moves, adds or takes away counts from the next Render
  on. The visuals of a frame are taken by their number as they are then:
  after a function that takes away its own visual or one before it, the next
  one is left out, and one that it adds is drawn. A visual that CANSEE takes
  away still gets RENDER.
- The function can Render another frame with the same viewport.
- A viewport that the function makes current stays the device's after the
  Render, and is current in the next one's function (`ticks-win98se.txt`).
  Without one the device has none in the function.
- In the function the device is in a scene (BeginScene gives 887602F8), and
  the device and the viewport have a reference more. The world transform is
  the frame's place in the scene, and the view and projection are the
  viewport's. The projection has the same scale for x and y: the most of y
  in GetDirect3DViewport's viewport is what makes up for the target's shape.
- What the function draws counts for the depth test: a near quad covers a
  mesh that comes after it, and a far one doesn't cover one before it.
- Each mesh sets the states of depth (7, 14 and 23), perspective (4), fill
  (8), shading (9), blending (27), specular (29) and the color key (41).
  What a function leaves of them counts for nothing after it. The cull mode
  (22), the texture's blend (21) and the factors (19 and 20) stay as it
  left them, for the meshes after it and in the next Render. Fog (28) stays
  to the end of the Render, and the next one turns it off
  (`states-win98se.txt`).

GetDirect3DViewport gives a viewport with the same part of the target. Both
scales are half its longer side. The most of x and y is 1 for the longer
side, and for the other its part of that. It is the same viewport each time.
What the program sets in it stays until the next Render, which also brings
it up to date after a Configure.

LoadTexture:

- 88760313 for a file that isn't there or an empty name, 88760316 without a
  name or a place, 8876030F for a bitmap that starts at the top, and
  88760314 for bitmaps of 1 and 16 bits and for files of another kind.
- With IDirect3DRM, bitmaps keep their lines' order, the lowest first. With
  IDirect3DRM2 and IDirect3DRM3 the image has the top one first
  (`upright-win98se.txt`). PPM files have it first with each of them. The
  first line of an image is drawn where the second texture coordinate is 0,
  so the first version draws a bitmap upside down where a program counts
  from the top. The file's name, its size field and the device's settings
  don't change that.
- What fills up a line of a bitmap to a multiple of 4 bytes counts as the
  start of the image's next line, with each number of bits. The compression
  in the header doesn't count.
- Bitmaps of 24 and 32 bits and PPM files get a palette in the order the
  colors come: with 4 bits a pixel up to 16 colors, the first one in the low
  half, and with 8 up to 256, in lines of a multiple of 4 bytes. With more
  they get 32 bits: blue, green, red and 255.
- An image of 4 bits is drawn with the pixel in the low half of a byte
  first, also that of a bitmap, where it is the second one.
- The texture's name is the file's as it was given. Loading it again reads
  the file again and gives another texture.

Tick moves each frame by its velocity and turns it by its rotation times
the number, then clears and renders. Without a viewport it gives 0, and
before there is a device it ends in a fault. What it clears is in
`ticks-win98se.txt`:

- The whole viewport the first time, and again after a Configure, a
  SetBufferCount or a ForceUpdate of all of it.
- After that, where the Tick before drew meshes, and not where this one
  will. A Render between the two counts too, and what a Clear cleared
  doesn't any more. A Clear clears the same as a Tick would.
- It goes by squares of 32 pixels, counted from the target's corner: from
  the one that has the pixel before a mesh's box on the left and at the top,
  to the one that its lower edge is in, and to the one after that of its
  right edge.
- With 2 buffers it is where the Tick before the last one drew, and the
  first two Ticks clear everything. With 3 it is the third one back. The
  second Tick after SetBufferCount(3) cleared a part that an older one had
  left.
- After ForceUpdate of a part, the next Tick clears that part too, also
  with 2 buffers, and the ones after it don't.

## What rust-dos does

It does the same, with these differences:

- The second Tick after SetBufferCount(3) clears the whole viewport.
- Tick goes by the box of each group of a mesh. The probe's meshes have one
  group.
- A Tick before there is a device gives 0.
- Render gives 0 after an error of the function, whatever came before.
- After a SetViewport on GetDirect3DViewport's viewport, GetViewport gives
  back the most of x and y that the program set. Windows works them out
  from the size and the scales.
- Clear clears the whole viewport.
- GetDirect3DViewport's viewport has a reference fewer.
- Of two texels that meet exactly at a pixel, the other one is drawn there
  (`upright-win98se.txt`, the first, sixth and seventh point of a line).
- Windows draws the upper right quarter of the first version's 2 by 2
  picture in red, though the image it gives has green there. rust-dos draws
  what the image has. The later versions' picture and the larger ones are
  as in the image on Windows too.
