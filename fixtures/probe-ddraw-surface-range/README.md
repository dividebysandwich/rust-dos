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

On Windows 98 SE with DirectX 7, windowed on a desktop of 8 bits a pixel
and at 640x480x16 alike:

- Every surface has its pixels in a block of the process heap: textures
  of 8 to 32 bits a pixel, each level of a mipmap in its own block, a
  compressed texture, one with DDSCAPS_ALLOCONLOAD, a Z buffer, an
  off-screen render target, and a surface whose caps name system memory
  alone.
- The row after the last one could be read and written for all but the
  render target, which had 180h bytes after it and a pitch of 280h. The
  compressed texture's wasn't tried; it had 198h bytes after it.
- The block is 8 bytes larger than the pixels, or 10h for the 2x2 level
  of a mipmap, and they start 4 or 8 bytes into it. For the surface
  that names system memory alone, the block is as large as the pixels and
  starts with them.

What wasn't measured: surfaces that go to system memory because video
memory is full, managed textures, compressed textures asked for without a
memory, and Direct3D 8's. The built-in Windows gives those pages of their
own. Every surface that a program asks CreateSurface for in system memory
gets a block with a range of its own, as above, its size always 8 bytes
more than the pixels. A 3dfx card's own DirectDraw device is the
exception: its surfaces in system memory have pages of their own. The
memory after a block ends with the page that holds the 16 bytes after it,
so at some sizes less than a row can be read there. In
`src/win32/ddraw/heap_tests.rs`,
`a_programs_system_memory_surfaces_are_heap_blocks` checks the blocks.
