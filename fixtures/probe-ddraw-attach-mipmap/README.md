# AddAttachedSurface of textures, mipmaps and plain surfaces

Panzer Commander makes the levels of its ground's textures one by one in
system memory, attaches each to the one above it, and loads the result
(IDirect3DTexture2's Load) into a complex mipmap in video memory. This
probe asks what AddAttachedSurface does on Windows 98 SE for such
surfaces: which pairs it joins, the caps and the mipmap counts it leaves,
and what GetAttachedSurface, DeleteAttachedSurface, Flip and Load make of
them.

`ddmip.c` runs in a normal (windowed) cooperative level. For each line
`a <- b` it makes both surfaces, attaches b to a, logs the result, both
descriptions and the levels that GetAttachedSurface finds, and detaches
b again. Chains of four levels, complex mipmaps, flips between surfaces,
and the interfaces of DirectX 6 and 7 follow, then flipping chains of
three and four surfaces, pairs of two depths, complex mipmaps with
textures of their size, DuplicateSurface and SetSurfaceDesc of attached
surfaces, and surfaces made with DDSCAPS_FRONTBUFFER or
DDSCAPS_BACKBUFFER. The log is `C:\PRB\DDMIP.TXT`.

`ddmip2.c` uses the helpers of `ddmip.c` for the cases beside those:
attaching and detaching the other way round, GetAttachedSurface,
EnumAttachedSurfaces and GetFlipStatus along a chain, surfaces of two
kinds on a pair that flips, mipmap counts after a detach, duplicates,
SetSurfaceDesc that keeps the size, Load through IDirect3DTexture and of
levels that don't halve or have other formats, what Flip moves, the
formats and all the caps words through IDirectDrawSurface4 and 7, a
primary surface with others attached in exclusive mode, surfaces that a
mode change loses, and a back buffer released once too often. Its log is
`C:\PRB\DDMIP2.TXT`.

`ddmip3.c` uses the helpers of both. It attaches the buffers of a chain of
three to each other, flips mipmaps whose levels have back buffers, asks
GetAttachedSurface without caps and with two matches, releases each buffer
of a chain once too often, and loads textures of other formats. Then it
attaches depth buffers and plain surfaces to primary surfaces, render
targets and a flipping back buffer, in a window and in exclusive mode,
the latter in a second process of the same program. Its log is
`C:\PRB\DDMIP3.TXT`.

`build.cmd` builds `DDMIP.EXE`, `DDMIP2.EXE` and `DDMIP3.EXE` with Visual
Studio 2019's compiler in an x86 developer command prompt, without the C
runtime, and sets their subsystem version to 4.0 with
`../probe-kernel32-win98/subsys.py`.

## The runs

Windows 98 SE in 86Box on the standard machine, with
`tools/guest_probe.py`:

```
python tools/guest_probe.py --kind windows --image w98se.img \
    --put ddmip.exe='C:\PRB\DDMIP.EXE' --run 'C:\PRB\DDMIP.EXE' \
    --log 'C:\PRB\DDMIP.TXT' --done done --settle 40 --timeout 400
```

- `results-win98se-86box.txt`: with DirectX 6.1, which Windows 98 SE
  brings.
- `results-win98se-dx8a-86box.txt`: with DirectX 8.0a installed. The
  same, plus the part on IDirectDrawSurface7.
- `more-win98se-86box.txt` and `more-win98se-dx8a-86box.txt`:
  `DDMIP2.EXE` on the same two, with its names in the command.
- `more2-win98se-86box.txt` and `more2-win98se-dx8a-86box.txt`:
  `DDMIP3.EXE` in the same way.
- `results-rust-dos.txt`, `more-rust-dos.txt` and `more2-rust-dos.txt`:
  the three programs on rust-dos with this change.

The standard machine's card is an S3 ViRGE, whose driver has no texture
memory, so every texture here is in system memory. What video memory
does is known for plain surfaces, depth buffers and the primary surface
only.

## What Windows does

- A mipmap (DDSCAPS_MIPMAP) attaches to another whose width and height
  are both at least its own, a quarter or the same included. The formats
  make no difference in the pairs tried: 565, 4444, 8888, P8 and DXT1.
  A parent takes one level. A second one, and a larger one, get
  DDERR_CANNOTATTACHSURFACE. The caps stay, and a mipmap's dwMipMapCount
  is one more than its level's, up the whole chain, also after a detach
  further down.
- Two other surfaces of one kind attach only at one size, and flip then:
  the first gets DDSCAPS_FLIP and DDSCAPS_FRONTBUFFER, the second
  DDSCAPS_FLIP and DDSCAPS_BACKBUFFER, until they are detached. One kind
  are textures, and the other plain surfaces, primary surfaces and
  surfaces made as back buffers. A mipmap with a texture that isn't one
  counts here too.
- A plain surface attached to any surface of such a chain goes into the
  chain right after it, so the last one attached to the front is the back
  buffer. Only the first behind the front has DDSCAPS_BACKBUFFER. The
  others have DDSCAPS_FLIP alone. Detached, a surface made as a back
  buffer has DDSCAPS_BACKBUFFER again. A texture that flips takes no
  third texture, and a surface that is in a chain goes behind no other:
  both get DDERR_CANNOTATTACHSURFACE. The chain's surfaces say no back
  buffer count.
- The last surface of a chain has the front one attached, for
  GetAttachedSurface, EnumAttachedSurfaces and AddAttachedSurface
  (DDERR_SURFACEALREADYATTACHED). DeleteAttachedSurface of the front from
  it fails with DDERR_CANNOTDETACHSURFACE. Any other surface that isn't
  the next one gets DDERR_SURFACENOTATTACHED, and to attach it gets
  DDERR_CANNOTATTACHSURFACE.
- GetAttachedSurface without any caps finds nothing (DDERR_NOTFOUND). Of
  a mipmap's level and the back buffer attached after it, which both
  match DDSCAPS_TEXTURE, it gives the back buffer.
- Flip moves the surfaces' memory one place along the whole chain. Color
  keys and palettes stay. Two surfaces of different depths flip too, each
  keeping its own depth and pitch. Flip to the front buffer itself
  succeeds and moves nothing, for a complex primary surface too. To a
  surface outside the chain it fails with DDERR_NOTFLIPPABLE. With a lost
  surface in the chain it fails with DDERR_SURFACELOST until all are
  restored.
- A mipmap flips with all its levels where each has a back buffer, each
  in its own chain. Where one has none, Flip of any above it fails with
  DDERR_NOTFLIPPABLE.
- A buffer that goes away ends its whole chain: the others have no
  DDSCAPS_FLIP, and attach again.
- A primary surface takes plain surfaces and back buffers in exclusive
  mode only. In a window they get DDERR_NOEXCLUSIVEMODE, in system
  memory too, and so does a depth buffer in system memory. Behind a
  plain surface in video memory it attaches, and Flip of that surface
  succeeds. In exclusive mode the two then have each other's pixels. In a
  window the primary surface keeps its own, and the other one gets them
  too.
- After a flip with the primary surface in exclusive mode, the back
  buffer reads the primary surface's old pixels with DirectX 8.0a, and
  7FFF with 6.1.
- SetSurfaceDesc fails with DDERR_INVALIDCAPS on a surface of a flipping
  chain, and on a mipmap that is attached or has one attached, also when
  it gives the same size and format or the memory alone. A complex mipmap
  attached to a larger one still takes it, as do a texture and a plain
  surface attached to each other.
- DuplicateSurface copies the caps of a surface that flips, and nothing
  attaches to the copy, nor the copy to another. The copy of a mipmap has
  no level and a mipmap count of 0, which is right again once something
  is attached to it or it to another.
- A texture and a plain surface attach at any sizes, each to the other at
  once too, with no change to their caps.
- A surface in system memory and one in video memory, the primary surface
  included, don't attach.
- A depth buffer (DDSCAPS_ZBUFFER) of the surface's size attaches to a
  primary surface in exclusive mode, to the back buffer of a flipping
  chain, and to a render target, in a window too, with no change to any
  caps. One in system memory goes on a surface in video memory, and one
  in video memory on none in system memory. A second one, and one of
  another size, get DDERR_CANNOTATTACHSURFACE. Where both are in one kind
  of memory, the surface attaches to its depth buffer as well. The card
  has no depth buffer in video memory at the desktop's depth, so that
  isn't known for a window.
- IDirectDrawSurface7 refuses all of these, and IDirectDrawSurface
  attaches the same two surfaces.
- Load copies every level of an attached chain, into the destination's
  level of the same place, whatever its size. At a level of another
  format than the destination's, the alpha bits included, it fails with
  E_NOTIMPL (80004001), with the levels before it copied. Between 565 and
  DXT1 it converts. Of the palettes of 8-bit levels it takes
  the source's top level's alone, into the palette of the destination's
  top level, and fails with DDERR_NOPALETTEATTACHED (8876023C) before it
  copies anything if only the source's has one. The palettes of the
  levels below make no difference. IDirect3DTexture's Load does the same.

Two mipmaps of one size, each attached to the other, are left out of the
probe.

## Where rust-dos differs

- It refuses to attach a mipmap to one of its own levels of its size,
  with DDERR_CANNOTATTACHSURFACE. No evidence says what Windows does.
- Two surfaces of different depths attach without flipping (#4411).
  Windows swaps the memory of the two, so the deeper one then has less
  memory than its pixels take.
- A complex mipmap, or a level of one, attaches to a texture of its size
  without flipping (#4411), since its levels can lie in its own block of
  memory, which Flip would swap. On Windows a level, or a complex mipmap
  behind a texture, swaps its pixels with the texture, and a complex
  mipmap in front gets the caps and fails Flip with DDERR_NOTFLIPPABLE.
- A texture made with DDSCAPS_BACKBUFFER loses it when it is detached,
  and one with another attached to it gets no DDSCAPS_FLIP. A surface made
  with DDSCAPS_FRONTBUFFER loses it when it goes behind another. Windows
  keeps both (#4411).
- A surface made with DDSCAPS_BACKBUFFER doesn't flip with one attached
  to it. On Windows it becomes the back buffer of the attached one
  (#4411).
- A primary surface behind a plain one doesn't flip with it (#4411).
- A depth buffer in video memory attaches to a surface in system memory,
  and no surface attaches to its own depth buffer, with
  DDERR_SURFACEALREADYATTACHED (#4411).
- The last buffer of a complex chain doesn't have the front one attached
  (#4411).
- Load leaves a level as it was, and succeeds, where one side is DXT and
  the other has another format and the same size (#4411). At another size
  it fails.
- CreateSurface makes a plain surface with DDSCAPS_BACKBUFFER, which
  Windows refuses with DDERR_INVALIDCAPS (#4411).
- On Windows the front buffer has one reference more after a buffer
  behind the first one is detached. Here it has none (#4411).
- A primary surface in a window takes a depth buffer (#4411).
- A plain surface attached to a complex primary surface doesn't join its
  chain (#4411).
- SetSurfaceDesc works on a duplicate of a mipmap, which Windows refuses
  with DDERR_INVALIDCAPS (#4411), and fails with another size on a
  complex surface (#2207).
