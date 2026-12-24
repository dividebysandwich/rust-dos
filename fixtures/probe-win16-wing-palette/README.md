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
with 55h bytes before a call. Both also ask about a bitmap whose header
has a resolution and colour counts, a bitmap compatible with WinG's DC, a
deleted one and handles that aren't bitmaps. `wingpal.c` realizes both
palettes on a display of 256 colours, and a copy of WinG's without its
flags. `wingpal32.c` then sets the display to 16 bits a pixel and runs
`wingpal.exe` there, whose results follow its own. Last it runs a copy of
itself at 16, 24 and 32 bits, which loads WING32.DLL at that depth. The
86Box machine's display has no mode of 32 bits.

`build.sh` builds the first with Open Watcom 2.0 beta (the build of
2026-10-01), and `build.cmd` the second with Visual Studio 2019.

## Where it ran

- **Windows 98 SE** (English) at 256 colours, on 86Box 6.0, the standard
  machine of `tools/guest_probe.py`: `results-win98se-86box.txt` and
  `results-win98se-86box-32.txt`. WinG's files (WING.DLL, WING32.DLL,
  WINGDE.DLL, WINGDIB.DRV, WINGPAL.WND and DVA.386, from a game's
  installation, not committed) were copied to `C:\WINDOWS\SYSTEM`.
- **rust-dos**, this pull request's branch, on the built-in Windows at
  256 colours: `results-rust-dos-branch.txt` and
  `results-rust-dos-branch-32.txt`. They differ from Windows 98 SE's where
  a handle isn't a bitmap (below), in the lines on GDI's own section,
  which the built-in GDI can't make (#4750), and in how many entries of
  the system palette RealizePalette says it changed (#5284). Its display
  has a mode of 32 bits and none of 24, the other way round from 86Box's.

## What Windows 98 SE does

- WinG's palette has 256 entries, the same through both DLLs, and each
  call makes a new one. It is GDI's halftone palette but for entries 22
  to 28 and 233.
- In both palettes the entries 10 to 245 have the flag PC_NOCOLLAPSE (4),
  and the static colours at the ends have none. At 16 bits a pixel all of
  WING.DLL's have it. WING32.DLL's are the same at 8, 16 and 24 bits.
- CreateHalftonePalette gives 256 entries for no DC, and for a DC of a
  display of 256 colours. For the screen's DC at 16 and 24 bits a pixel,
  and a memory DC at 16, it gives the stock palette of 20, and for a
  handle that isn't a DC 0, with the last error as it was.
- Realized at 256 colours, each entry of both palettes is at its own
  index, in front, in the background and in front again. So is each of
  WinG's without the flags: no other palette the probe realizes has one of
  its colours, so it doesn't show what the flag does.
- WinGGetDIBPointer writes the bitmap's BITMAPINFOHEADER, with
  biSizeImage and biClrUsed filled in, and the resolution and
  biClrImportant as the program gave them. WING.DLL leaves the colours after
  it alone. WING32.DLL writes one colour of 0.
- For a bitmap that isn't a DIB section it returns 0 and writes a header
  of zeros. For a deleted bitmap, no handle or a palette it gives the
  answer of an earlier call again. rust-dos gives 0 and zeros there too.
- A bitmap compatible with WinG's DC, with WinG's bitmap selected in it,
  is a DIB section with that bitmap's colours and resolution, and has a
  16:16 pointer.
- CreateHalftonePalette is export 529 of its GDI.EXE, by the names in
  that file's tables.
