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

`states.c`, `changes.c`, `ticks.c`, `upright.c`, `rest.c`, `lit.c` and
`after.c` are built and run in the same way, with the logs `C:\STATES.TXT`,
`C:\CHANGES.TXT`, `C:\TICKS.TXT`, `C:\UPRIGHT.TXT`, `C:\REST.TXT`,
`C:\LIT.TXT` and `C:\AFTER.TXT`.
`changes-win98se.txt` ends in the last case of its probe, a Render of the
scene from the function of a visual in it: Windows didn't go on after that,
in two runs. With `-DBUILTIN`, `user.c` leaves out AddUpdateCallback, which
the built-in Windows doesn't have, and `lit.c` SetEnableFrame.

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
  or drawn, and the device stays in its scene. Render gives 88760311 where
  the frame has another visual, before or after this one, and 0 where it is
  alone (`rest-win98se.txt`). In `user-win98se.txt` it gives 0 with another
  one after it, so there is more to it. A Tick gives 0, goes on with the
  next viewport and leaves the device out of its scene. A value above 0 is
  no error.
- The frames and their places are those from the start of the Render: one
  that the function moves, adds or takes away counts from the next Render
  on. The visuals of a frame are taken by their number as they are then:
  after a function that takes away its own visual or one before it, the next
  one is left out, and one that it adds is drawn. A visual that CANSEE takes
  away still gets RENDER.
- The function can Render another frame with the same viewport.
- A viewport that the function makes current stays the device's after the
  Render, and is current in the next one's function (`ticks-win98se.txt`).
  Without one the device has none in the function, and DrawPrimitive ends
  in a fault there.
- The lights count as they are when the Render starts: one that a function
  turns off still lights the mesh after it.
- After a function that gives up the program's own viewport and device, whose
  last references Render has then, Render ends in a fault.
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
  left them, for the meshes after it and in the next Render
  (`states-win98se.txt`), also with a texture (`rest-win98se.txt`). So do
  the texture's filters (17 and 18) for the meshes after it. A mesh out of
  the view sets 7, 14 and 23 too, and none of the others. Fog (28) stays to
  the end of the Render, and Clear turns it off.
- The texture (1) is that of the last mesh drawn, or none if that has none.
  It stays after the Render, and is there in the next one's functions.

The lights for what a function has Direct3D light itself (`lit-win98se.txt`,
the same on the HAL, the RGB and the ramp device, and `after-win98se.txt`,
which has what a Render leaves):

- Each Render sets the light state 2 at its start: the sum of the scene's
  ambient lights, each channel from 0 to 1 as 256 times its value without
  the fraction, 255 at most. The alpha is 0.3 of the red, 0.59 of the green
  and 0.11 of the blue sum, made a byte in the same way. Without an ambient
  light it is 0. What a function sets there stays for the ones after it in
  this Render, and not for the next. It lights the meshes after it too, and
  is there after the Render, until the next Clear or Render.
- The other lights are in GetDirect3DViewport's viewport, as D3DLIGHTs of
  the same type and color, with alpha 1. The place and direction are those
  of the light's frame in the scene, whatever the type is, and so are the
  range, the attenuation, the umbra and the penumbra. The falloff is 0. The
  direction is the frame's z axis with its scale: 2 long in a frame twice
  the size. A color of bytes has each as that many times 1/255.
- They are brought up to date when something is drawn. A Render with nothing
  in the view leaves the lights that were there, or none at first.
- A light that the program adds to that viewport stays. One that the scene
  gets later comes after it.
- A light of type 5 has type 0 there, and one of type 77 what looks like
  memory.
- With SetEnableFrame a light is in the viewport for a function in that
  frame, and not for one in a frame beside it.
- The light state 1, the material, stays what it was, and is 0 again once
  that material is given up. A mesh or a decal in the view sets it. After a
  mesh with light, triangles of the function are drawn in the mesh's color
  with that material, and after one without light black.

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
- A bitmap that ends within its lines is read. What it lacks is whatever was
  in memory. One that ends before them gives 88760314. Colors that a bitmap
  of 4 or 8 bits doesn't have are black. The highest value of a PPM file
  doesn't count: its bytes are the colors. One of 4097 pixels a line is
  read (`rest-win98se.txt`).
- An image of 4 bits is drawn with the pixel in the low half of a byte
  first, also that of a bitmap, where it is the second one.
- The texture's name is the file's as it was given. Loading it again reads
  the file again and gives another texture.

Tick moves each frame by its velocity and turns it by its rotation times
the number, also those of a scene that no viewport shows, then clears and
renders each viewport, in the order they were made. Without a viewport it
gives 0, and before there is a device it ends in a fault. What it clears is
in `ticks-win98se.txt`, and for other shapes in `rest-win98se.txt`:

- The whole viewport if nothing was cleared before, and again after a
  Configure, a SetBufferCount or a ForceUpdate of all of it. After Clears
  and Renders the first Tick clears only squares too (`user-win98se.txt`).
- After that, where the Tick before drew meshes, and not where this one
  will. A Render between the two counts too, and what a Clear cleared
  doesn't any more. A Clear clears the same as a Tick would.
- It goes by squares of 32 pixels, counted from the target's corner: from
  the one that has the pixel before a mesh's box on the left and at the top,
  to the one that its lower edge is in, and to the one after that of its
  right edge. The box goes around the mesh's vertices on the target, and
  around a decal's rectangle.
- The depth buffer is cleared in the same squares. What a user visual drew
  doesn't count: its depth stays there, and hides a mesh behind it.
- Each buffer has its own list, and the Ticks take them in turn. After
  SetBufferCount they start with the first one again, which is cleared
  whole. The others keep what they had, and one that wasn't used before is
  cleared whole.
- After ForceUpdate of a part, the next Tick clears that part too, also
  with 2 buffers, and the ones after it don't. It has the squares from its
  left and upper edges, without the pixel more that a mesh has, to its last
  row, and one more to the right of its last column.

## What rust-dos does

It does the same, with these differences:

- The first Tick after Clears and Renders clears the whole viewport. To know
  better, every Render would have to note where its meshes are, also in the
  programs that never call Tick.
- Tick goes by each group of a mesh. The probe's meshes have one group. For
  one with a corner behind the camera, and with more than 8 buffers, it
  clears the whole viewport. More than 64 parts count as the one around them.
- A Tick before there is a device gives 0.
- Render gives 0 after an error of the function, whatever else there is.
- After a function that gives up the viewport and the device, Render goes on
  and gives 0. DrawPrimitive without a viewport doesn't fault.
- What Direct3D lights in `lit.c` has the same pixels on the HAL. On the RGB
  device some channels are one step lower or higher, and the ramp device
  draws as the RGB one.
- A mesh doesn't set the light state 1, so a function that sets no material
  of its own draws without light. A material that is given up stays in that
  state.
- An ambient light that a function sets doesn't light the meshes after it,
  and stays over a Clear until the next Render.
- Each Render brings the lights in the viewport up to date, also with nothing
  in the view.
- A light of a type that there isn't is a point light in the viewport, as
  for a mesh.
- GetLight of a scene's light takes a D3DLIGHT2 too. Windows refuses its
  size, so the logs have `size=80 flags=1` for `size=76 flags=0`.
- Lights that the program adds to GetDirect3DViewport's viewport stay there,
  after all of the scene's.
- That each Render sets the filters is assumed. The logs only have what a
  mesh does.
- A decal out of the view isn't cleared by the next Tick, as a mesh isn't.
  The log only has one in view.
- After a Configure with several buffers, the next Tick clears the whole
  viewport and the ones after it don't, as after a ForceUpdate. The log only
  has a Configure with one buffer.
- A Tick without an error after a Render with one leaves the device in its
  scene. The log only has Ticks with an error there.
- The device holds the last texture's surface after a Render, as after
  SetTexture. The logs don't have its references.
- What a bitmap lacks at its end is 0. Images with a side over 16384 or more
  than 16 million pixels aren't read.
- After a SetViewport on GetDirect3DViewport's viewport, GetViewport gives
  back the most of x and y that the program set. Windows works them out
  from the size and the scales.
- Clear clears the whole viewport.
- GetDirect3DViewport's viewport has a reference fewer.
- Before a device draws its first mesh, state 4 is 1, 29 and 42 are 0 and
  the light state 3 is 2. On Windows they are 0, 1, ffffffff and 0. What a
  decal leaves in the states 4 and 9 differs as in
  `fixtures/probe-d3drm-builder`.
- After a function that sets state 18 to 2, Windows with the Voodoo3 smooths
  the texture of the mesh after it, as with 2 in state 17. In rust-dos only
  17 does that for a texture that is drawn larger.
- What fills up the lines of a texture of 4 bits, behind the image, are
  other bytes.
- Of two texels that meet exactly at a pixel, the other one is drawn there
  (`upright-win98se.txt`, the first, sixth and seventh point of a line).
- Windows draws the upper right quarter of the first version's 2 by 2
  picture in red, though the image it gives has green there. rust-dos draws
  what the image has. The later versions' picture and the larger ones are
  as in the image on Windows too.
