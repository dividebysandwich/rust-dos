# Retained Mode textures from a surface

`surf.c` makes Direct3D Retained Mode textures with
CreateTextureFromSurface, draws a square with them, and logs what they
hold and nine pixels of the back buffer after each step, on Windows 98 SE
with DirectX 6.1 and the Voodoo3 3000 PCI driver 4.11.01.1151 in 86Box.
The log is `surf-win98se.txt`. It includes `render.c` of
`fixtures/probe-d3drm-render`, whose README says where the points are.

The first part does what LEGO Island does: a surface with 8 bits a pixel
in system memory, made as a texture, with a palette of 256 colors.

## Build and run

In this folder, with MinGW-w64:

```sh
i686-w64-mingw32-gcc-win32 -O1 -ffloat-store -mwindows -o "$build/surf.exe" surf.c -luuid
rust-dos-lock shared --name surf-probe -- python "$root/tools/guest_probe.py" --kind windows --image $image --86box $box --set Video.gfxcard=voodoo3_3k_pci --put "$build/surf.exe=C:\SURF.EXE" --run 'C:\SURF.EXE' --log 'C:\SURF.TXT' --done done --work $work --out "$build/surf.txt"
```

## What the log shows

- The texture holds a reference to the surface until it goes. The program
  can give up its own while it uses the texture. Once drawn, the texture
  holds two more. Two textures of one surface are two objects.
- GetImage gives a null pointer. Texture3's GetSurface gives the surface.
- Changed, the texture quality and SetDecalTransparency work as for a
  texture of an image: new pixels show after Changed, and a new palette
  when the quality goes to 2.
- Surfaces with 8, 16 and 32 bits show their colors, on the card too, and
  so do those of 6 by 6, 64 by 8 and 512 by 512 pixels. Nothing of a plain
  offscreen surface shows. The scene is black there, so the log can't tell
  a black square from none.
- A null surface, a null output and a surface with 8 bits and no palette
  give 0x88760316. The first sets the output to 0.
- The version of the root decides the interface that comes back, seen for
  the third.

The log doesn't have GetSurface of a texture made from an image, what a
surface without a palette leaves in the output, or a new palette when the
quality goes back from 2, which `shade-win98se.txt` in
`fixtures/probe-d3drm-render` has for images. rust-dos answers GetSurface
with 0x88760311 and a null pointer, sets the output to 0, and treats the
palette as an image's.

The program ends the parts for a palette set later and for a locked
surface early, since it gets no texture without a palette.
