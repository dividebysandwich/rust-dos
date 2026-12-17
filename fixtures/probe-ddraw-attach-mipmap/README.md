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

`ddmip4.c` asks what those three leave open where a card has texture
memory: mipmap levels in video memory, Load from attached levels in
system memory into a mipmap in video memory, with and without palettes,
textures in video memory that flip, the references and the links that a
ring of buffers has, pairs of two depths, the pitch and the memory that a
surface keeps over flips, and what a primary surface behind a plain one
shows. Last, in a process of its own, it attaches two mipmaps of one size
to each other, and writes whether the call returned within 10 seconds.
Its log is `C:\PRB\DDMIP4.TXT`.

`ddmip5.c` draws with the textures that Load has filled, full screen
through IDirect3DDevice2 and 3, since nothing else gives a Voodoo 3's
texels. It loads each level with bytes of its own into complex and into
attached levels, and between formats, and looks for those bytes in the
card's memory, which a lock of the render target maps. For pairs of
formats with other sizes a pixel it then writes which of the source's
bytes the destination's pixels have. Its log is `C:\PRB\DDMIP5.TXT`.

`build.cmd` builds the five programs with Visual Studio 2019's compiler in
an x86 developer command prompt, without the C runtime, and sets their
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
- `more-win98se-86box.txt` and `more-win98se-dx8a-86box.txt`:
  `DDMIP2.EXE` on the same two, with its names in the command.
- `more2-win98se-86box.txt` and `more2-win98se-dx8a-86box.txt`:
  `DDMIP3.EXE` in the same way.
- `voodoo3-3-win98se-86box.txt`, `voodoo3-4-win98se-86box.txt` and
  `voodoo3-5-win98se-86box.txt`: `DDMIP3.EXE` to `DDMIP5.EXE` with a
  Voodoo 3 3000 PCI (`--set Video.gfxcard=voodoo3_3k_pci`) and 3dfx's
  driver 4.11.01.1151, with DirectX 6.1's DirectDraw and Direct3D
  (4.06.03.0518). That image has DirectSound from DirectX 7.
- `voodoo3-4-win98se-dx8a-86box.txt` and
  `voodoo3-5-win98se-dx8a-86box.txt`: the same with DirectX 8.0a installed
  over it (`ddraw.dll` 4.08.00.0400, `d3dim.dll` 4.07.00.0700).

`DDMIP.EXE` and `DDMIP2.EXE` gave the same logs with the Voodoo 3 as with
the ViRGE, with both versions of DirectX, and `DDMIP3.EXE` the same on the
Voodoo 3 with both, so those aren't here twice.

The standard machine's card is an S3 ViRGE, whose driver has no texture
memory: in its logs every texture is in system memory.

## What Windows does

- A mipmap (DDSCAPS_MIPMAP) attaches to another whose width and height
  are both at least its own, a quarter or the same included. The formats
  make no difference in the pairs tried: 565, 4444, 8888, P8 and DXT1.
  A parent takes one level. A second one, a larger one, and the level that
  a complex mipmap was made with, attached to that mipmap again, get
  DDERR_CANNOTATTACHSURFACE. The caps stay, and a mipmap's dwMipMapCount
  is one more than its level's, up the whole chain, also after a detach
  further down. DeleteAttachedSurface of a mipmap that isn't attached
  fails with DDERR_SURFACENOTATTACHED.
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

### With a Voodoo 3

- Mipmap levels in video memory attach, count and detach as those in
  system memory do. A level in system memory doesn't attach to one in
  video memory, nor the other way round.
- Load copies every level of a mipmap in system memory into video memory,
  whether the levels on either side are attached or of a complex mipmap.
  Lock, Blt and Load out of such a level fail with 80004001. An attached
  level that is drawn as a texture of its own has its own pixels (565,
  1555 and 4444; the 8-bit ones weren't drawn so), but a level of a
  complex mipmap gives the top one's. The card's memory shows both kinds:
  next to no dwords with a level's bytes before Load, and after it 4096,
  1024, 256 and 64 for 64x64 to 8x8 in 16 bits, and half as many in 8
  bits. That is each level's size twice (why twice isn't known), plus a
  few that other surfaces left in the first cases, and the render target's
  where the pixel drawn is the same word.
- The palettes count as in system memory: the source's top level's goes
  into the destination's top level's. Without one there Load fails with
  DDERR_NOPALETTEATTACHED. With fewer levels than the source Load fills
  those and fails with DDERR_NOTFOUND. With more, the last ones keep what
  they had.
- Between two formats Load succeeds, where it fails in system memory. It
  copies bytes and converts nothing: a row of the destination takes as
  many as it has itself, from the start of the source's row. 8888 into
  565 gives the first half of each row, and P8 into 565 each row and the
  one after it, the last one with what follows the source in memory. This
  is 3dfx's driver's answer. Another driver can give another.
- The driver draws textures made as 888 and 8888 with 16 bits a pixel, and
  Load fills them so. DXT1 can't be made in video memory, and Load of it
  into 565 fails: with DirectX 6.1 with DDERR_EXCEPTION (88760037), after
  which the next call doesn't return, and with 8.0a with 80004001.
- Every draw took the top level, with TEXTUREMIN MIPNEAREST, MIPLINEAR and
  LINEARMIPLINEAR, with MIPMAPLODBIAS 1, and with the stage states MINFILTER
  and MIPFILTER POINT and MAXMIPLEVEL 0, on squares of 64 down to 8 pixels.
  So these logs don't show which level a card takes, and whether 86Box or
  the driver is behind it isn't known.
- Two textures in video memory of any two formats flip, each keeping its
  format and pitch.
- A depth buffer in video memory attaches to a surface in video memory
  and the surface to it, and not to one in system memory. In a window a
  primary surface takes none (DDERR_NOEXCLUSIVEMODE).
- In a window, a flip of a plain surface in front of the primary one swaps
  the two's pixels. The ViRGE left the primary surface's as they were.
- After a flip in exclusive mode the back buffer reads the primary
  surface's old pixels. The 7FFF above is the ViRGE's with DirectX 6.1.

AddAttachedSurface of two mipmaps of one size, each to the other, never
returns from the second call.

## Where rust-dos differs

Mipmaps and Load do what the logs show, except:

- The second of two mipmaps of one size attached to each other gets
  DDERR_CANNOTATTACHSURFACE, as a call that never returns helps nobody.
- Load leaves a level as it was, and succeeds, where one side is DXT and
  the other has another format and the same size. At another size it
  fails.
- In video memory, the last row of P8 into 565 ends in zeros where the
  source's bytes end.
- A level of 24 or 32 bits a pixel in video memory has rows of that many,
  where 3dfx's driver keeps 16. So Load of another format fills each of
  its rows from more of the source than the driver does.
- Where two levels differ both in format and in size, Load into video
  memory stretches the source's bytes if both formats have as many bits a
  pixel, and fails with E_NOTIMPL if not. No log has that pair.
- DeleteAttachedSurface of the level that a complex mipmap was made with
  gives DDERR_CANNOTDETACHSURFACE, as it did in `ddmip.c`, which makes the
  mipmap through IDirectDraw. For those that `ddmip4.c` makes through
  IDirectDraw4 it gave DDERR_SURFACENOTATTACHED, in system memory and in
  video memory.

Flipping pairs, plain surfaces, depth buffers, SetSurfaceDesc and
CreateSurface's caps differ in more places, which #4411 lists.
