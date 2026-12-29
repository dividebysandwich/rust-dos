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

What they show, in all three unless said otherwise:

- 00100000 to 0010FFFF, the high memory area: a program reads and writes
  it. A byte written there is there for a second process and for a DOS
  program at FFFF:FFF0, and what those write is there for the first.
  With `DOS=LOW` the A20 line is closed, and the area is the first 64 KB
  again.
- 00110000 to 0011FFFF: the same memory as the high memory area. With
  `DOS=LOW` it isn't what 00100000 shows.
- 00120000 to 00124FFF, and 001A0000 to 001BFFFF: a program reads and
  writes these too. They hold data of the system's.
  `win98-first-megabyte.txt`, from another machine, has 001C0000 as well.
- The rest up to 00400000 faults.
- A dword or word read across 000FFFFF gives the bytes on both sides, and
  a dword can be written there.
- The pages below 0000A000 (00010000 with `DOS=LOW`, 00008000 with
  `EMM386.EXE`) fault on a program's first read. Nearly all of them can be
  read after that, as the second map shows, and a write faults still.
  That is why the log for `DOS=LOW` can compare the high memory area with
  them. rust-dos has them fault on every read.
- VirtualQuery calls free all that isn't allocated, whether it can be read
  or not, with protection 0 and type MEM_PRIVATE. Above 00400000 it gives
  an AllocationBase too, whose meaning the probe doesn't show.
  IsBadReadPtr and IsBadWritePtr go by whether the page is there. (Below
  0000A000, `win98-first-megabyte.txt` has them call 00001000 good.)
- VirtualAlloc of an address below 00400000, of one that is taken, and
  MEM_COMMIT where nothing is reserved fail with error 8,
  ERROR_NOT_ENOUGH_MEMORY.

rust-dos has the high memory area in both places, and one page of zeros
for all pages of the system's data, so that a write to one of them shows
in the others.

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
