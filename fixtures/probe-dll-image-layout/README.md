# What the system DLLs' images look like on Windows 95 and 98 SE

This probe is for #5729. Before Monaco Grand Prix Racing Simulation 2
looks for its CD, it checks through KERNEL32's module handle that
KERNEL32 looks like Windows' own: how far into it the functions it
imports are, and the SizeOfCode in its header. The built-in KERNEL32 was
a few pages long, so the game never looked for the CD and said that it
can't run without one. That was found by following the game's
instructions from its call of GetModuleHandleA to where the runs on
Windows 98 SE and on the built-in Windows part.

`imgshape.c` logs, for KERNEL32, USER32, GDI32 and ADVAPI32 as they are
in memory, the sizes in the header, the export and import directories'
places, the section table, the pages that can't be read, and for each
export by name its RVA, its section, and whether GetProcAddress gives
that address. It logs numbers and names only. The log is `IMGSHAPE.TXT`
beside the program, and `build.cmd` builds the program.

## The runs

Both in 86Box 6.0, under `rust-dos-lock shared`:

```
python tools/guest_probe.py --kind windows --image IMAGE \
    --put fixtures/probe-dll-image-layout/imgshape.exe='C:\PRB\IMGSHAPE.EXE' \
    --run 'C:\PRB\IMGSHAPE.EXE' --log 'C:\PRB\IMGSHAPE.TXT' --done done \
    --out OUT
```

- `results-win98se-86box.txt`: Windows 98 SE on the standard machine.
- `results-win95-86box.txt`: Windows 95 OSR2.5, with
  `--set Video.gfxcard=voodoo3_3k_pci`, the card it was installed with.

## Results

| KERNEL32 | Windows 95 OSR2.5 | Windows 98 SE | Built-in, before |
|---|---|---|---|
| SizeOfCode | 4A200h | 56000h | 2000h |
| SizeOfImage | 68000h | 73000h | 8000h |
| `_FREQASM` | 1000h to 7EF4h | 1000h to 8004h | none |
| `.text` | 8000h to 49548h | 9000h to 55905h | 1000h to 2641h |
| Exports by name | 18E2h to 42FCBh | 17E5h to 49908h | 1008h to 2633h |
| Pages that can't be read | `_INIT`'s two | `_INIT`'s three | none |

GetProcAddress gives the export table's address for every name in all
four DLLs, on both systems.

The built-in KERNEL32 now has these SizeOfCode, SizeOfInitializedData,
BaseOfData and SizeOfImage, and `.text` ends where Windows' does. It
starts at 9000h under each version, and holds every export. The rest
differs from Windows (#5746):

- An export isn't at the RVA Windows has it at, and none is in
  `_FREQASM`, which is as long as the built-in DLL's stubs.
- There is no `_INIT`, `.data` or `.rsrc`: the export directory has a
  section of its own after `.text`, and zeros that can be read follow it.
  Windows' pages of `_INIT` there can't be read.
- SizeOfHeaders is 1000h, where Windows has 400h.
- Windows 98's first edition wasn't measured, and gets 98 SE's sizes.
- USER32, GDI32 and ADVAPI32 are shorter than Windows' too. No program
  is known to measure them.
