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
- 00120000 to 00124FFF: data of the system's.
- 001A0000 to 001BFFFF: the system's too. In `win98-first-megabyte.txt`,
  from another machine, such a block is at 00190000 to 001C0FFF.
- The rest up to 00400000 faults.
- A dword or word read across 000FFFFF gives the bytes on both sides, and
  a dword can be written there.
- The first page a program may read below 000A0000 depends on
  `CONFIG.SYS` too: 0000A000, 00010000 with `DOS=LOW`, 00008000 with
  `EMM386.EXE`.
- VirtualQuery calls all of it free, and IsBadReadPtr and IsBadWritePtr
  go by whether the page is there.

rust-dos has the pages up to 00124FFF. Those from 00120000 on are zeros
there. It doesn't have the block at 001A0000, whose place differs.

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
