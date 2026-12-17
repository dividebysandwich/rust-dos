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

`build.cmd` builds `DDMIP.EXE` with Visual Studio 2019's compiler in an
x86 developer command prompt, without the C runtime, and sets its
subsystem version to 4.0 with `../probe-kernel32-win98/subsys.py`.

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
- `results-rust-dos.txt`: rust-dos with this change.

## What Windows does

- A mipmap (DDSCAPS_MIPMAP) attaches to another whose width and height
  are both at least its own, a quarter or the same included, whatever
  the formats. A parent takes one level. A second one, and a larger one,
  get DDERR_CANNOTATTACHSURFACE. The caps stay, and the parent's
  dwMipMapCount becomes one more than its level's, up the whole chain.
- Two other surfaces of one kind, texture or plain, attach only at one
  size, and flip then: the first gets DDSCAPS_FLIP and
  DDSCAPS_FRONTBUFFER, the second DDSCAPS_FLIP and DDSCAPS_BACKBUFFER,
  until they are detached. A mipmap with a texture that isn't one counts
  here too.
- A plain surface attached to any surface of such a chain goes into the
  chain right after it, so the last one attached to the front is the back
  buffer. Only the first behind the front has DDSCAPS_BACKBUFFER. The
  others have DDSCAPS_FLIP alone. Flip moves the pixels one place along
  the whole chain. DeleteAttachedSurface takes a surface only from the one
  before it (others get DDERR_SURFACENOTATTACHED, 887601CC), and the rest
  go on flipping. A texture that flips takes no third surface, and a
  surface that is in a chain goes behind no other: both get
  DDERR_CANNOTATTACHSURFACE. The chain's surfaces say no back buffer
  count.
- Two surfaces of different depths flip too, and swap their pixels'
  memory, each keeping its own depth and pitch.
- Flip to a surface outside the chain fails with DDERR_NOTFLIPPABLE.
- SetSurfaceDesc with another size fails with DDERR_INVALIDCAPS on a
  surface of a flipping chain, and on a mipmap that is attached or has one
  attached.
- DuplicateSurface copies the caps of a surface that flips, and gives a
  copy of a mipmap with levels attached a mipmap count of 0. Nothing is
  attached to the copy.
- A texture and a plain surface attach at any sizes, with no change to
  their caps.
- A surface in system memory and one in video memory don't attach.
- IDirectDrawSurface7 refuses all of these, and IDirectDrawSurface
  attaches the same two surfaces.
- Load copies every level of an attached chain. Of the palettes of 8-bit
  levels it takes the source's top level's alone, into the palette of the
  destination's top level, and fails with DDERR_NOPALETTEATTACHED
  (8876023C) before it copies anything if only the source's has one. The
  palettes of the levels below make no difference.

Attaching two mipmaps of one size each to the other is left out of the
probe: the second call never returned on Windows with DirectX 8.0a.

## Where rust-dos differs

- It refuses that second call with DDERR_CANNOTATTACHSURFACE.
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
