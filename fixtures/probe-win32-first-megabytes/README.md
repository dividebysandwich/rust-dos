# What a Win32 program finds from 1 MB to 4 MB on Windows 98

`LOWMAP.EXE` maps the pages below its own image and looks at what the
ones after the first megabyte are; its source says how. It starts
`HMADOS.COM`, which looks at the high memory area as a DOS program sees
it. `win98-first-megabyte.txt` in `tests/win32/data` had shown that some
of these pages can be read.

Run with `tools/guest_probe.py` on Windows 98 SE in 86Box, with three
different `CONFIG.SYS` files:

| Log | `CONFIG.SYS` |
|---|---|
| `results-win98se-86box.txt` | none, as Windows 98 SE is installed |
| `results-win98se-86box-dos-low.txt` | `HIMEM.SYS`, `DOS=LOW` |
| `results-win98se-86box-emm386.txt` | `HIMEM.SYS`, `EMM386.EXE RAM`, `DOS=HIGH,UMB` |

Each log begins with the lines of `CONFIG.SYS` that the probe found.
What they show, in all three unless said otherwise:

- 00100000 to 0010FFFF, the high memory area: a program reads and writes
  it. A byte written there is there for a second process and for a DOS
  program at FFFF:FFF0, and what those write is there for the first.
  With `DOS=LOW` the A20 line is closed, and the area is the first 64 KB
  again.
- 00110000 to 0011FFFF: the same memory as the high memory area. With
  `DOS=LOW` it isn't what 00100000 shows.
- 00120000 to 00124FFF, and 001A0000 to 001BFFFF: a program reads and
  writes these too, and most of the pages hold something. A changed byte
  stays, and a second process finds it and can change it for the first. It
  doesn't show in another of these pages, nor in the video memory.
  `win98-first-megabyte.txt`, from another machine, has 001C0000 as well.
- The rest up to 00400000 faults.
- A dword or word read across 000FFFFF gives the bytes on both sides, and
  a dword can be written there.
- The pages below 0000A000 (00010000 with `DOS=LOW`, 00008000 with
  `EMM386.EXE`) fault on a program's first read. The second map, made
  after the probe read every byte below 00110000 that it could, shows
  that nearly all of them can be read then, and a write faults still.
  When exactly that changes, the probe doesn't show. rust-dos has them
  fault on every read.
- VirtualQuery calls free all that isn't allocated, whether it can be read
  or not. For free memory it gives type MEM_PRIVATE and leaves the
  Protect field as it was. The AllocationBase is where the free block
  begins, which is the end of the block before it, and 0 below 00400000.
  From C0000000 on it returns 0 and writes nothing.
  IsBadReadPtr and IsBadWritePtr go by whether the page is there. (Below
  0000A000, `win98-first-megabyte.txt` has them call 00001000 good.)
- VirtualAlloc fails with error 8, ERROR_NOT_ENOUGH_MEMORY, for an
  address below 00400000, for one in a block, an image or a view, for a
  range that runs out of its block or its arena, and for MEM_COMMIT where
  nothing is reserved. From C0000000 on it fails with error 487,
  ERROR_INVALID_ADDRESS. It gives a program memory it asks for by address
  between 80000000 and BFFFFFFF, where that is free.

rust-dos has the high memory area in both places. It has one page of zeros
for all the pages from 00120000 and 001A0000 on, one for each process, so
that a write to one of them shows in the others and in no other process.
`results-rust-dos.txt` is the probe's log there. It still differs from
Windows in these answers (#4504): it refuses addresses from 80000000 to
BFFFFFFF, with error 8, it commits pages of an image and of a view again,
where Windows fails with error 8, and a block that a program reserves ends
at its last page, where Windows gives it all of its last 64 KB.
IsBadReadPtr and IsBadWritePtr call C0000000 good there.

## Building

With OpenWatcom:

```
wcl386 -bt=nt -l=nt -fe=lowmap.exe lowmap.c
wcl -mt -bt=com -l=com -fe=hmados.com hmados.c
```

## Running

```
rust-dos-lock shared --name guest-probe-first-megabytes -- \
    python tools/guest_probe.py --kind windows --image w98se.img \
    --put fixtures/probe-win32-first-megabytes/lowmap.exe='C:\PRB\LOWMAP.EXE' \
    --put fixtures/probe-win32-first-megabytes/hmados.com='C:\PRB\HMADOS.COM' \
    --run 'C:\PRB\LOWMAP.EXE' --log 'C:\PRB\LOWMAP.TXT' --done done \
    --out fixtures/probe-win32-first-megabytes/results-win98se-86box.txt
```

For the others, `--put CONFIG='C:\CONFIG.SYS'` adds a file with the lines
in the table, the drivers from `C:\WINDOWS`.
