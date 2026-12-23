# What is in front of and after a DirectDraw surface's pixels

This probe is for #4418. Metal Gear Solid's software renderer draws lines
into a 320x240 surface in system memory, and clips them a row too high:
now and then it writes to the row in front of the first. On the built-in
Windows that surface had an address range of its own that began 8 bytes
before the pixels, so the write faulted and the game closed.

`ddrange.c` makes eight plain off-screen surfaces of six sizes in system
memory, and for each one says where the pixels are, in which region of
the address space, and how many bytes directly in front of them and after
them can be written. It writes to the row in front where one fits,
restores it, and then does the same look at blocks of those sizes from
`HeapAlloc`. It does this three times: windowed with a heap that holds
little else, again after 32 blocks of 4000 bytes, and at 640x480x16 in
exclusive mode. Build it with `build.cmd`, and run it in 86Box as
[guest-probes.md](../../docs/guest-probes.md) says:

```
python tools/guest_probe.py --kind windows --image IMAGE \
    --put ddrange.exe='C:\PRB\DDRANGE.EXE' --run 'C:\PRB\DDRANGE.EXE' \
    --log 'C:\PRB\DDRANGE.TXT' --done done --out LOG
```

## What Windows does

The desktop had 8 bits a pixel on Windows 98 SE, and 16 on Windows 95
OSR2.5. Both show the same:

- A surface's pixels are in the same regions as the blocks that
  `HeapAlloc` gives from the process heap, between them: the heap's first
  region, of 110000h bytes, or an added one of 400000h.
- In these looks, the memory in front of the pixels can be written down to
  the start of the region. While the heap held little else, the first
  region had a second part in use, 100000h bytes into it, and the page in
  front of that part couldn't be written: there the memory can be written
  down to the start of the part.
- So a write to the row in front of a surface mostly doesn't fault, and
  changes whatever is there: the block's own header and the heap's memory
  before it. A row of the surface's pitch fitted in 19 of the 24 looks on
  Windows 98 SE and in 16 of the 24 on Windows 95. For 320x240, the size
  Metal Gear Solid uses, it fitted in 16 of the 18 looks on both. The two
  misses are the very first surface on each, made while the heap held
  nothing else. With about 128 KB in use, as a program that has run for a
  moment has, there were at least 1B670h bytes in front of it.
- Where it didn't fit, the surface was the first block of a region or of
  that second part, with 10h bytes in front of it, or 80h in the heap's
  first region. That was the case for all the 1024x768 surfaces, most of
  the 1600x1200 ones and, with 16 bits a pixel, the 16x16 one.
- The rest of the page that the pixels end in can be written. The page
  after it couldn't in any of the looks.

What wasn't measured: a surface behind memory that the heap had freed,
whose pages Windows may have taken back, a surface in another format than
the screen's, and what the heap does after a program has changed the
memory in front. The probe puts it back at once. The logs have the
versions of Windows and not those of DirectX.

The built-in Windows gives the block of such a surface a range of its own,
whatever its size, so that all of its memory goes back when the surface is
released. The range has two pages of zeros in front of the block that can
be written, also where Windows had only 10h bytes there. In
`src/win32/ddraw/heap_tests.rs`,
`the_row_in_front_of_a_surface_can_be_written` checks it.

## Textures and the other kinds

`ddkinds.c` asks the same about surfaces in system memory that aren't
plain off-screen ones, for M.I.A.: Missing in Action. While that game
loads a mission it reads the pixel in row 64 of a 64x64 texture, one row
past its end. On the built-in Windows a texture had pages of its own,
which ended there, so the read faulted and the game closed. The probe also
looks up each surface's block with Toolhelp's heap walk, and reads and
writes the row after the last one. Build it with OpenWatcom and run it as
above, with its own names:

```
wcl386 -bt=nt -l=nt_win -fe=ddkinds.exe ddkinds.c
```

`results-kinds-win98se-86box.txt` is Windows 98 SE's log, with DirectX 7
(DDRAW.DLL 4.7.0.700) and a Voodoo3 with 3dfx's driver. The probe makes the
kinds four times: windowed on a desktop of 8 bits a pixel with a heap that
nothing has used, with one that holds 128 KB and with one that has freed
blocks, and at 640x480x16.

- Every surface has its pixels in a block of the process heap: textures
  of 8 to 32 bits a pixel and up to 1024x1024, each level of a mipmap in
  its own block, compressed textures and mipmaps, one with
  DDSCAPS_ALLOCONLOAD, one with DDSCAPS2_HINTDYNAMIC, Z buffers of 16 and
  32 bits, render targets, a surface with DDSCAPS_OWNDC, and a surface
  whose caps name system memory alone. So do the back buffers of a flip
  chain, those of a primary surface, the faces of a cube map, and
  IDirectDraw 1's surfaces. The primary surface itself is video memory.
- The row after the last one could be read and written after every texture
  that isn't compressed, in each of the four rounds. Compressed ones had
  18h bytes or more after them, which wasn't read. A Z buffer, render
  targets and the surface with DDSCAPS_OWNDC, all 320x240, had less than a
  row after them in some rounds (D8h to 168h bytes), as it depends on
  where in the heap the block ends.
- The block is 8 bytes larger than the pixels, or more for the smallest
  levels of a mipmap, and they start 4 or 8 bytes into it. For the
  surface that names system memory alone, and IDirectDraw 1's back
  buffer, the block is as large as the pixels and starts with them. So it
  is for a render target whose caps name only DDSCAPS_3DDEVICE and system
  memory.
- The two back buffers of the primary surface are at the same address, each
  locked and unlocked before the other. Whether they share the memory or
  have it only while locked wasn't tried. Those of a flip chain in system
  memory have an address each.
- HeapSize gives the block's size for its address. After Release the first
  page of the pixels is still committed, and others are not.

A surface that names system memory alone can't be made at 5-6-5 on the 8-bit
desktop, and can at 640x480x16.

`results-kinds-rust-dos.txt` is the built-in Windows' log, with a Voodoo3
and a desktop of 8 bits a pixel too. Every surface that a program asks
CreateSurface for in system memory has a block there too, and the row after
the last can be read. What differs:

- A block has a range of its own. Its size is always 8 bytes more than the
  pixels, which start 8 bytes into it, also for the surfaces whose blocks
  hold the pixels alone on Windows. No program at hand looks at that.
- A row can be read after every surface, also after the 320x240 ones and
  the compressed one that had less on Windows.
- The primary surface's two back buffers have an address each.
- After Release the whole range is free, so a read of released pixels
  faults. On Windows some of them can still be read.
- HeapFree and HeapReAlloc leave the blocks alone. What Windows does then
  wasn't tried.
- HeapSize gives FFFFFFFFh for an address that no block starts at, and 0
  on Windows.
- CreateSurface makes no cube map with a Voodoo3. With the ToadForce it
  does. The log of such a run has this for the first face, and the same
  with other addresses for the other five:

  ```
  level 0, 64x64, pitch 128, caps 00001808: at 01532008, region 01530000 of 5000h bytes, 2008h into it; writable: 2008h in front, FF8h after
    in a block of the process heap: 8h into it, 2008h bytes, 0h after the pixels, flags 1
    the row after the last can be read and written
  ```

What wasn't measured: surfaces that go to system memory because video
memory is full, managed textures, compressed textures asked for without a
memory, and Direct3D 8's. The built-in Windows gives those pages of their
own, and also those in system memory of a 3dfx card's own DirectDraw
device. In `src/win32/ddraw/heap_tests.rs`,
`a_programs_system_memory_surfaces_are_heap_blocks` checks the blocks.
