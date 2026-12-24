# WinG's halftone palette and WinGGetDIBPointer's header

Comet Busters! (#5225) draws with the palette that WinG's
WinGCreateHalftonePalette gives. The built-in 16-bit WING.DLL gave the
stock palette of 20 colours (#1147), and nobody had measured which
colours the built-in WING32.DLL should give (#1735). This probe reads
both from WinG 1.0's own DLLs on Windows 98 SE, beside GDI's halftone
palette, and what WinGGetDIBPointer writes at its second argument.

## The programs

`wingpal.c` is a Win16 program that calls WING.DLL by its ordinals and
the 16-bit GDI. It writes `C:\PRB\WINGPAL.TXT`. `wingpal32.c` does the
same with WING32.DLL and GDI32, and writes `C:\PRB\WINGPA32.TXT`. Each
entry of a palette is red, green, blue and the flags. A buffer is filled
with 55h bytes before a call.

`build.sh` builds the first with Open Watcom 2.0 beta (the build of
2026-10-01), and `build.cmd` the second with Visual Studio 2019.

## Where it ran

- **Windows 98 SE** (English) at 256 colours, on 86Box 6.0, the standard
  machine of `tools/guest_probe.py`: `results-win98se-86box.txt` and
  `results-win98se-86box-32.txt`. WinG's files (WING.DLL, WING32.DLL,
  WINGDE.DLL, WINGDIB.DRV, WINGPAL.WND and DVA.386, from a game's
  installation, not committed) were copied to `C:\WINDOWS\SYSTEM`.
- **rust-dos**, this pull request's branch, on the built-in Windows:
  `results-rust-dos-branch.txt` and `results-rust-dos-branch-32.txt`.
  They differ from Windows 98 SE's in the first line only, as this
  desktop has 32 bits a pixel.

## What Windows 98 SE does

- WinG's palette has 256 entries, the same through both DLLs, and each
  call makes a new one. It is GDI's halftone palette but for entries 22
  to 28 and 233.
- In both palettes the entries 10 to 245 have the flag PC_NOCOLLAPSE (4),
  and the static colours at the ends have none.
- WinGGetDIBPointer writes the bitmap's BITMAPINFOHEADER, with
  biSizeImage and biClrUsed filled in. WING.DLL leaves the colours after
  it alone. WING32.DLL writes one colour of 0.
- For a bitmap that isn't a DIB section it returns 0 and writes a header
  of zeros.
- CreateHalftonePalette is export 529 of its GDI.EXE, by the names in
  that file's tables.
