# Retained Mode rendering

`render.c` and `shade.c` draw small scenes with a Direct3D Retained Mode
viewport and log nine pixels of the back buffer after each, as 565
words, on Windows 98 SE with DirectX 6.1 and the Voodoo3 3000 PCI driver
4.11.01.1151 in 86Box. The logs are `render-win98se.txt` and
`shade-win98se.txt`. The points are the middle, four near the square's
corners, two on its edges' middles, and two outside it. `shade.c`
includes `render.c` and asks what that one leaves open. The later parts
of `more.c` in `fixtures/probe-d3drm-scene` draw more in the same way
(`more-win98se.txt` there).

The interfaces and constants come from the d3drm.h, d3drmobj.h and
d3drmdef.h of MinGW-w64. `guard.h` of `fixtures/probe-d3drm-scene` writes
each line to the disk at once.

## Build and run

In this folder, with MinGW-w64:

```sh
i686-w64-mingw32-gcc-win32 -O1 -ffloat-store -mwindows -o "$build/render.exe" render.c -luuid
i686-w64-mingw32-gcc-win32 -O1 -ffloat-store -mwindows -o "$build/shade.exe" shade.c -luuid
rust-dos-lock shared --name render-probe -- python "$root/tools/guest_probe.py" --kind windows --image $image --86box $box --set Video.gfxcard=voodoo3_3k_pci --put "$build/render.exe=C:\RENDER.EXE" --run 'C:\RENDER.EXE' --log 'C:\RENDER.TXT' --done done --work $work --out "$build/render.txt"
```

`shade.exe` runs in the same way and writes `C:\SHADE.TXT`.

Before it reads a pixel the program waits for the card and then 200 ms
more: a lock came back while the card still drew.

## What the logs show

Clear, Render and Update:

- Clear fills the viewport's part of the target with the background of
  the scene that its camera is in, also after a Render of a part of it or
  of another scene. With SetSceneBackgroundImage it stretches the image
  over the viewport. Viewport2's Clear takes the target and the depth
  buffer apart. Render clears nothing.
- Update leaves the back buffer as it is.
- ForceUpdate refuses a rectangle with both corners the wrong way round,
  and one past the target both ways, with 0x88760316.
- A Render leaves the device's render states changed: 4 (perspective
  correction) as the last group's mapping has it, 17 and 18 (the filters)
  one above the texture quality, and 27, 29 and 41.

Light:

- A lit group is black without lights. One with a quality that has the
  light off shows its vertices' own colors ("Light off" in
  `fixtures/probe-d3drm-builder`). It is black here, where the group was
  lit when it was first drawn. The device's quality doesn't change that.
  The flat quality takes the color of a triangle's first vertex.
- An ambient light's color multiplies the group's. A directional light
  shines along its frame's Z axis, a point light from its frame's place,
  a parallel point light from there to the place of the mesh's frame.
- A normal's own length counts, the frame's turn too, but not its scale,
  also when it differs between the axes.
- A spot light is a point light with a cone. It is whole inside the
  umbra and fades to the penumbra in step with the cosine. Both angles
  are across the cone, 0.4 and 0.5 for a new light. Its range is 256 and
  its attenuations are 1, 0 and 0. A penumbra smaller than the umbra
  takes the umbra along.
- Ambient lights add up to 1 at most, before the group's color multiplies
  them. Others go past it (`fixtures/probe-d3drm-objects`).
  Three quarters of white give 192 at least. The cosine of 10 degrees
  gives 251 at most, so a product is rounded to the nearest, and a
  light's color isn't.
- Render uses the lights of the whole scene, wherever they are, and draws
  a frame of it at its place. The lights of a frame that is only among
  the visuals don't count.
- SetGroupMaterial with a power of 5 gives a highlight: a red group that
  faces the light turns white.

Color and texture:

- The material mode 0 takes the group's color and texture, 2 the
  frame's, also without a texture there, and 1 what the frame above
  takes. At the frame that Render gets, 1 takes the group's.
- A color's alpha draws nothing through on a new device. After Device2's
  SetRenderMode with 1 the group is blended with what is behind it, and
  stays so in the other modes ("Render modes" in
  `fixtures/probe-d3drm-builder`).
- Linear fog mixes the fog's color in by the depth, half of it at 10 for
  a range of 5 to 15.
- A texture multiplies the lit color. Without the mapping flag 4 it isn't
  corrected for perspective.
- New pixels in the image show after Changed. A new palette doesn't: it
  shows when the texture quality goes to 2 or more, or back below, which
  makes the picture again. Going up takes the image's palette as it is,
  also without Changed. Going down takes the one of the last Changed or
  of the last picture made, whichever is later. Two textures of one image
  share that one.
- SetDecalTransparency takes out black, or the color of
  SetDecalTransparentColor. On a texture that was drawn already it shows
  after Changed.
- Images with 16, 24 and 32 bits and masks show their colors. So do those
  that aren't square, whose sides aren't a power of two, and one 512
  pixels wide.
- Texture qualities 1, 3 and 5 filter between pixels when they magnify,
  0, 2 and 4 don't.
- A texture among a frame's visuals is a rectangle, 1 by 1 in the scene or
  as SetDecalSize says. The pixel of SetDecalOrigin is at the frame's
  place, the top left one at first. With SetDecalScale turned off it has
  the image's size in pixels.
- Frame3's GetTexture gives the texture's third interface.

Shape:

- A frame among another's visuals moves with that one.
- Faces turned away aren't drawn, a nearer one wins in any order, and
  what lies before the front plane is cut off.

GetPosition without a reference gives the place in the scene. The frame
itself as the reference gives 0x88760316. GetName of a mesh without a name
gives an empty string and the size 0, and 0x80070057 without a size.

AddUpdateCallback's function runs in Update with rectangles of what was
drawn. Pick lists the near square first. `fixtures/probe-d3drm-objects`
has more on Pick and on materials.

The logs don't settle these, and rust-dos made a choice: wireframe and
points, texture qualities that shrink a picture, whether Changed with only
the palette counts for a later change of the quality, whether textures
share a palette by their image or by something wider, the steps of a
light's color between quarters, whether a larger umbra takes the penumbra
along, and whether a light ends at its range. For a decal they don't tell
whether it turns with its frame or with the camera, what light does to it,
and which render states it leaves. How large it is without SetDecalScale is
in `moving.c` in `fixtures/probe-d3drm-places`, where fog is too.

rust-dos doesn't have update callbacks and the background image in Clear
yet.
