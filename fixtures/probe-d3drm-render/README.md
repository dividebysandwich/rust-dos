# Retained Mode rendering

`render.c` draws small scenes with a Direct3D Retained Mode viewport and
logs nine pixels of the back buffer after each, as 565 words, on Windows
98 SE with DirectX 6.1 and the Voodoo3 3000 PCI driver 4.11.01.1151 in
86Box. The log is `render-win98se.txt`. The points are the middle, four
near the square's corners, two on its edges' middles, and two outside
it. The later parts of `more.c` in `fixtures/probe-d3drm-scene` draw more
in the same way (`more-win98se.txt` there).

The interfaces and constants come from the d3drm.h, d3drmobj.h and
d3drmdef.h of MinGW-w64. `guard.h` of `fixtures/probe-d3drm-scene` writes
each line to the disk at once.

## Build and run

In this folder, with MinGW-w64:

```sh
i686-w64-mingw32-gcc-win32 -O1 -ffloat-store -mwindows -o "$build/render.exe" render.c -luuid
rust-dos-lock shared --name render-probe -- python "$root/tools/guest_probe.py" --kind windows --image $image --86box $box --set Video.gfxcard=voodoo3_3k_pci --put "$build/render.exe=C:\RENDER.EXE" --run 'C:\RENDER.EXE' --log 'C:\RENDER.TXT' --done done --work $work --out "$build/render.txt"
```

Before it reads a pixel the program waits for the card and then 200 ms
more: a lock came back while the card still drew.

## What the log shows

Clear, Render and Update:

- Clear fills the viewport's part of the target with the background of
  the camera's scene, also after a Render of a part of it. No test had
  the camera in another scene than the one rendered. With
  SetSceneBackgroundImage it stretches the image over the viewport.
  Render clears nothing.
- Update leaves the back buffer as it is.
- ForceUpdate refuses a rectangle with both corners the wrong way round,
  and one past the target both ways, with 0x88760316.
- A Render leaves the device's render states 4, 27, 29 and 41 changed. 4
  (perspective correction) was read after a group with the mapping 4.

Light:

- A group is black without lights, and with a quality that has the
  lights off. The device's quality doesn't change that.
- An ambient light's color multiplies the group's. A directional light
  shines along its frame's Z axis, a point light from its frame's place.
  A normal's own length counts (the longer ones of `more.c` give more
  light), a frame's scale of a half doesn't. No lit face was on a turned
  frame.
- Half a light on 255 and on 127 gives at least 128 and 64, so the light's
  color isn't rounded down before it multiplies.
- Lights add up. Render of a frame inside a scene uses the lights on the
  frames above it, and draws the frame at its place there.
- A new spot light 10 units away leaves a square black whose corners are
  23 degrees from its middle. A parallel point light at the place of the
  square's frame leaves it black too.
- SetGroupMaterial with a power of 5 gives a highlight: a red group that
  faces the light turns white.

Color and texture:

- The material mode 0 takes the group's color and texture, 2 the
  frame's, and 1 what the frame above takes.
- A color's alpha draws nothing through in the render mode 0. After
  Device2's SetRenderMode with 1, 2 or 3 it blends the group with what is
  behind it.
- Linear fog mixes the fog's color in by the depth, half of it at 10 for
  a range of 5 to 15.
- A texture multiplies the lit color.
- New pixels in the image show after Changed. A new palette doesn't show
  after Changed, only from a draw with the texture quality 2 on, and it
  stays when the quality goes back to 0. SetDecalTransparency on a
  texture that was drawn already doesn't show without Changed. Before the
  first draw it takes out black, or the color of
  SetDecalTransparentColor.
- Images with 16, 24 and 32 bits and masks show their colors. So do those
  that aren't square, whose sides aren't a power of two, and one 512
  pixels wide.
- Texture quality 1 filters between pixels when it magnifies, 0 and 2
  don't.

Shape:

- A frame among another's visuals moves with that one.
- Faces turned away aren't drawn, a nearer one wins in any order, and
  what lies before the front plane is cut off.

AddUpdateCallback's function runs in Update with rectangles of what was
drawn. Pick lists the near square first.

The log doesn't settle these, and rust-dos made a choice: how a spot light
fades, which way a parallel point light shines, the lights of frames
beside the one rendered, texture qualities 3 to 5, wireframe and points,
flat shading of vertices with different colors, several lights over the
full brightness, and a frame with the material mode 2 and no texture. A
texture among a frame's visuals isn't drawn.

rust-dos doesn't have Pick, fog, group materials, update callbacks and
the background image in Clear yet.
