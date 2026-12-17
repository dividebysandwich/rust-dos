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
