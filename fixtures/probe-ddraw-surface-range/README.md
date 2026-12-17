# What is in front of a DirectDraw surface's pixels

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
- The memory in front of the pixels can be written down to the start of
  the region. While the heap held little else, the first region had a
  second part in use, 100000h bytes into it, and the page in front of that
  part couldn't be written: there the memory can be written down to the
  start of the part. So a write to the row in front of a surface works,
  and changes whatever block of the heap is there.
- Only the first block of a region, or of that second part, can have less
  than a row in front of it: 10h bytes, or 80h in the heap's first region.
  That was the case for the 1024x768 surfaces, for the 1600x1200 ones with
  16 bits a pixel, and while the heap held little else for the very first
  surface and, with 16 bits a pixel, the 16x16 one. With 128 KB in use, as
  a program that has run for a moment has, each 320x240 surface had at
  least 1B670h bytes in front of it.
- The rest of the page that the pixels end in can be written. The page
  after it couldn't in any of the looks.

The built-in Windows gives the block of such a surface a range of its own,
whatever its size, so that all of its memory goes back when the surface is
released. The range has two pages in front of the block that can be
written, so that a row of up to 2000h bytes in front of a surface is there
as it nearly always is on Windows. In `src/win32/ddraw/heap_tests.rs`,
`the_row_in_front_of_a_surface_can_be_written` checks it.
