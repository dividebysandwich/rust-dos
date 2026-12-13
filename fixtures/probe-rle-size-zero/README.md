# RLE codes with biSizeImage 0

This probe was for Deus Ex, whose splash screen is an RLE8 bitmap
resource with biSizeImage 0 (#3893). A static control with SS_BITMAP
loads it with LoadBitmap. The built-in Windows read the codes for as
many bytes as the plain rows would take, which ran past the end of the
game's image and faulted. The question was how far Windows reads such
codes, and whether GDI draws them at all.

`rlesz.c` tries the codes of a 16x4 DIB, RLE8 and RLE4, with
CreateDIBitmap(CBM_INIT), SetDIBits, SetDIBitsToDevice, StretchDIBits
and CreateDIBPatternBrushPt, and reads back what each made or drew.
SetDIBits draws into an 8-bit DIB section of the probe's, filled with
index 7 first, and SetDIBitsToDevice and StretchDIBits into a 24-bit
one, filled with 11h before each call. The codes sit at the end of a committed page
whose next page is only reserved, so that a read past the
end-of-bitmap code faults (IsBadReadPtr on the next byte is logged),
with biSizeImage 16 and 0; and in the middle of a page, with 64 bytes
of FFh after them, with biSizeImage 0, so that a read of the plain
rows' size finds memory. Then it loads the same RLE8 bitmap, also with
biSizeImage 0, as its resource 101 through LoadBitmapA, LoadImageA,
LoadImageA with LR_CREATEDIBSECTION, a dialog with an SS_BITMAP static
control, as Deus Ex's splash has, and CreateMappedBitmap; resource 102
is the same bitmap with biSizeImage 16, loaded with CreateMappedBitmap
and LoadBitmapA for comparison. It writes the
resource out as a BMP file and loads that with LoadImageA and
LR_LOADFROMFILE, with and without LR_CREATEDIBSECTION, and with
OleLoadPicture. It writes `C:\RLESZ\RLESZ.TXT` and shuts Windows
down.

Build it with MinGW (WSL's was used), after `mkbmp.py` writes
`rle.bmp` and `rle16.bmp`:

```sh
python mkbmp.py rle.bmp rle16.bmp
i686-w64-mingw32-windres rlesz.rc -O coff -o rlesz.res
i686-w64-mingw32-gcc -march=i386 -Wall -Wextra -Werror -Os -nostdlib \
    -Wl,--entry,_entry -Wl,--subsystem,windows rlesz.c rlesz.res \
    -o RLESZ.EXE -lgdi32 -lkernel32 -luser32 -lcomctl32 -lole32 \
    -loleaut32
```

## The runs

Real Windows 98 SE (GetVersion C0000A04), booted inside rust-dos, ran
the probe from the `run=` line of its WIN.INI and shut down. Both runs
used main's build at b2c274677, and a Pentium II with 128 MB:

- `results-win98se-booted-voodoo3.txt`: a Voodoo3 (`svga_voodoo3`),
  with 3dfx's driver, on a copy made for the run of an installed image
  that hadn't run the probe before.
- `results-win98se-booted-s3.txt`: an S3 Trio64 (`svga_s3`), with
  Windows' own driver, on a copy of another installed image that had
  run earlier versions of the probe. The probe writes its log anew and
  makes its other files before it reads them.

Each copy was the boot drive, `C=COPY -boot -inplace`, with
`game_fixes=false`, and the rust-dos log of each run has
`[BOOT] Booting from drive C: at startup`. The probe's log was read
from the copy after the run with a FAT reader, with CRLF turned into
LF; it ends with `done`.

What each result is, as "Real systems booted in rust-dos" in
docs/real-behaviour.md sorts them:

- What each call returns (CreateDIBitmap's and
  CreateDIBPatternBrushPt's handle, SetDIBits', SetDIBitsToDevice's
  and StretchDIBits' counts, the loads' handles and their sizes from
  GetObject, OleLoadPicture's HRESULT) is the first kind. The probe
  chose every input, and the calls read nothing of the machine.
- The rows of the DIB sections the probe made, which SetDIBits,
  SetDIBitsToDevice and StretchDIBits drew into, are the fourth kind,
  read through the sections' own pointers.
- None of these rests on the CPU, the clock, the devices or the disks.
  GDI's DIB engine draws into a DIB section without the display
  driver, and both machines give the same results.

These rest on what the second list excludes, and settle nothing:

- `IsBadReadPtr after the page: 1` rests on the CPU's fault. The
  refusal doesn't depend on it, as the codes mid-page, with readable
  memory after them, are refused the same.
- The rows that GetDIBits reads from a bitmap of the screen's format
  (CreateDIBitmap's, LoadBitmapA's, LoadImageA's without
  LR_CREATEDIBSECTION, STM_GETIMAGE's, CreateMappedBitmap's) pass
  through the display driver. CreateMappedBitmap's bitmap of resource
  101 differs between the two: the Voodoo3's driver draws the codes and
  the S3's leaves the bitmap undrawn, while resource 102 comes out
  drawn on both. Windows' own GDI refuses the codes, so the driver is
  what draws them there.

## Results

The two runs give the same results, but for CreateMappedBitmap's rows.

- With biSizeImage 16, every call draws the four gray rows, RLE8 and
  RLE4 alike, and the pattern brush is made.
- With biSizeImage 0, GDI takes none of the codes, at the page end and
  in the middle of the page, RLE8 and RLE4: CreateDIBitmap(CBM_INIT)
  and CreateDIBPatternBrushPt fail, SetDIBits and SetDIBitsToDevice
  return 0 and StretchDIBits -1 (GDI_ERROR), and none of them changes
  its section.
- LoadBitmapA, LoadImageA, LoadImageA with LR_CREATEDIBSECTION and the
  dialog's static control load the resource with biSizeImage 0, 16x4,
  and so does LoadImageA with LR_LOADFROMFILE from the file, with and
  without LR_CREATEDIBSECTION. The DIB sections hold the indices 1 to
  4.
- CreateMappedBitmap makes a 16x4 bitmap. Whether the codes are drawn
  into it is the display driver's doing (above).
- OleLoadPicture fails the file with 800A01E1 (CTL_E_INVALIDPICTURE).
