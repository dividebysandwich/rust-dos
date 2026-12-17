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

`build.cmd` builds `DDMIP.EXE` and `DDMIP2.EXE` with Visual Studio 2019's
compiler in an x86 developer command prompt, without the C runtime, and
sets their subsystem version to 4.0 with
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
- `results-rust-dos.txt` and `more-rust-dos.txt`: both programs on
  rust-dos with this change.

The standard machine's card is an S3 ViRGE, whose driver has no texture
memory, so every texture here is in system memory. What video memory
does is known for plain surfaces and the primary surface only.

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
  the next one gets DDERR_SURFACENOTATTACHED.
- Flip moves the surfaces' memory one place along the whole chain. Color
  keys and palettes stay. Two surfaces of different depths flip too, each
  keeping its own depth and pitch. Flip to the front buffer itself
  succeeds and moves nothing. To a surface outside the chain, and of a
  mipmap that has a level under it, it fails with DDERR_NOTFLIPPABLE.
  With a lost surface in the chain it fails with DDERR_SURFACELOST until
  all are restored.
- A back buffer that goes away leaves the front one with no
  DDSCAPS_FLIP, and another can be attached.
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
- IDirectDrawSurface7 refuses all of these, and IDirectDrawSurface
  attaches the same two surfaces.
- Load copies every level of an attached chain, into the destination's
  level of the same place, whatever its size. At a level of another
  format than the destination's it fails with E_NOTIMPL (80004001), with
  the levels before it copied. Of the palettes of 8-bit levels it takes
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
- CreateSurface makes a plain surface with DDSCAPS_BACKBUFFER, which
  Windows refuses with DDERR_INVALIDCAPS (#4411).
- On Windows the front buffer has one reference more after a buffer
  behind the first one is detached. Here it has none (#4411).
- A plain surface attached to a complex primary surface doesn't join its
  chain (#4411).
- SetSurfaceDesc works on a duplicate of a mipmap, which Windows refuses
  with DDERR_INVALIDCAPS (#4411), and fails with another size on a
  complex surface (#2207).
