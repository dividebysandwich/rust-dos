# What is in front of a DirectDraw surface's pixels

This probe is for #4418. Metal Gear Solid's software renderer draws lines
into a 320x240 surface in system memory, and clips them a row too high:
now and then it writes to the row in front of the first. On the built-in
Windows that surface had an address range of its own that began 8 bytes
before the pixels, so the write faulted and the game closed.

`ddrange.c` makes plain off-screen surfaces of eight sizes in system
memory, and for each one says where the pixels are, in which region of
the address space, and how many bytes directly in front of them and after
them can be written. It writes to the row in front where one fits,
restores it, and then does the same look at blocks of those sizes from
`HeapAlloc`. It does this three times: windowed with a heap that holds
little else, again after 32 blocks of 4000 bytes, and at 640x480x16 in
exclusive mode. Build it with `build.cmd`, and run it as
[probe-document-classes](../probe-document-classes/README.md) says, with
`DDRANGE` in place of `DOCCLASS`.

## What Windows does

The desktop had 8 bits a pixel on Windows 98 SE, and 16 on Windows 95
OSR2.5. Both show the same:

- A surface's pixels are in the same regions as the blocks that
  `HeapAlloc` gives from the process heap, between them: the heap's first
  region, of 110000h bytes, or one of 400000h for larger ones.
- The memory in front of the pixels can be written down to the start of
  the region. So a write to the row in front of a surface works, and
  changes whatever block of the heap is there.
- Only the first block of a region has less than a row in front of it:
  10h bytes in an added one, 80h in the heap's first. That was the case
  for the 1024x768 surfaces, and for the very first surface while the
  heap held nothing else. With 128 KB in use, as a program that has run
  for a moment has, each 320x240 surface had at least 1B670h bytes in
  front of it.
- All of the pages after the pixels that the last one ends in can be
  written, and some more.

The built-in Windows gives a large block a range of its own, which keeps
the rest of the heap in one piece. It now has two pages in front of the
block that can be written, so that a row in front of a surface is there as
it nearly always is on Windows. `the_row_in_front_of_a_surface_can_be_written`
in `src/win32/ddraw/heap_tests.rs` checks it.
