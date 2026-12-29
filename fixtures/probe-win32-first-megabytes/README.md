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
  With `DOS=LOW` these addresses show the first 64 KB again.
- 00110000 to 0011FFFF: the same memory as the high memory area. With
  `DOS=LOW` it isn't what 00100000 shows.
- 00120000 to 00124FFF, and 001A0000 to 001BFFFF: a program reads and
  writes these too, and all of them held something. On the pages tried, a
  changed byte stays, and doesn't show in another of them or in the video
  memory. At 00124FE0 and 001A0FE0, a second process finds what the first
  wrote and can change it for the first. `win98-first-megabyte.txt`, from
  another machine, has 001C0000 as well.
- The rest up to 00400000 faults.
- A dword or word read across 000FFFFF gives the bytes on both sides, and
  a dword can be written there.
- The pages below 0000A000 (00010000 with `DOS=LOW`, 00008000 with
  `EMM386.EXE`) fault on a program's first read. The second map shows that
  nearly all of them can be read later, and a write faults still. When
  that changes, the probe doesn't show. rust-dos has them fault on every
  read.
- VirtualQuery calls free all that isn't allocated, whether it can be read
  or not. For free memory it gives type MEM_PRIVATE and leaves the
  Protect field as it was. The AllocationBase is the end of the block
  before the free memory; below 00400000, where the probe's image is, it
  is 0. From C0000000 on it returns 0 and writes nothing.
- IsBadReadPtr and IsBadWritePtr go by whether the page is there, from
  0000A000 on. (`win98-first-megabyte.txt` has them call 00001000 good
  and 00000000 bad.)
- VirtualAlloc of one page fails with error 8, ERROR_NOT_ENOUGH_MEMORY, at
  the addresses tried below 00400000, in the image and in a view. In a
  block that the program reserved, MEM_COMMIT alone works, and reserving
  the page again fails with error 8. So does MEM_COMMIT where nothing is
  reserved, and a range that runs out of a private block, or across
  00400000 or 80000000. At C0000000, D0000000 and FFFF0000 a page fails
  with error 487, ERROR_INVALID_ADDRESS. At 9F000000 and BE000000 the
  program gets it.
- A block of one page takes 64 KB: the pages after it are reserved too.

rust-dos has the high memory area in both places. It has one page of zeros
for all the pages from 00120000 and 001A0000 on, one for each process, so
that a write to one of them shows in the others and in no other process
(#5668).
Its VirtualQuery and VirtualAlloc answer some of these calls otherwise
(#4504).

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
