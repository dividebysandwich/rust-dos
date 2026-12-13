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
The section that SetDIBitsToDevice and StretchDIBits draw on is filled
with 11h before each call. The codes sit at the end of a committed page
whose next page is only reserved, so that a read past the
end-of-bitmap code faults (IsBadReadPtr on the next byte is logged),
with biSizeImage 16 and 0; and in the middle of a page, with 64 bytes
of FFh after them, with biSizeImage 0, so that a read of the plain
rows' size finds memory. Then it loads the same RLE8 bitmap, also with
biSizeImage 0, as its resource 101 through LoadBitmapA, LoadImageA,
LoadImageA with LR_CREATEDIBSECTION, a dialog with an SS_BITMAP static
control, as Deus Ex's splash has, and CreateMappedBitmap. It writes the
resource out as a BMP file and loads that with LoadImageA and
LR_LOADFROMFILE, with and without LR_CREATEDIBSECTION, and with
OleLoadPicture. It writes `C:\RLESZ\RLESZ.TXT` and shuts Windows
down.

Build it with MinGW (WSL's was used), after `mkbmp.py` writes
`rle.bmp`:

```sh
python mkbmp.py rle.bmp
i686-w64-mingw32-windres rlesz.rc -O coff -o rlesz.res
i686-w64-mingw32-gcc -march=i386 -Wall -Wextra -Werror -Os -nostdlib \
    -Wl,--entry,_entry -Wl,--subsystem,windows rlesz.c rlesz.res \
    -o RLESZ.EXE -lgdi32 -lkernel32 -luser32 -lcomctl32 -lole32 \
    -loleaut32
```

## The run

`results-win98se-s3.txt`: Windows 98 SE (GetVersion C0000A04),
installed on a disk image and booted inside rust-dos on a Pentium II
with 128 MB and an S3 Trio64 with Windows' own driver, ran the probe
from the `run=` line of its WIN.INI. The log was read from the disk
image after the run, with CRLF turned into LF.

## Results

- With biSizeImage 16, every call draws the four gray rows, RLE8 and
  RLE4 alike, and the pattern brush is made.
- With biSizeImage 0, GDI takes none of the codes, at the page end and
  in the middle of the page, RLE8 and RLE4: CreateDIBitmap(CBM_INIT)
  and CreateDIBPatternBrushPt fail, SetDIBits returns 0 and leaves the
  bitmap as it was, SetDIBitsToDevice returns 0 and StretchDIBits -1
  (GDI_ERROR), both leaving the section's 11h. Nothing faults.
- LoadBitmapA, LoadImageA, LoadImageA with LR_CREATEDIBSECTION and the
  dialog's static control load the resource with biSizeImage 0, 16x4,
  and so does LoadImageA with LR_LOADFROMFILE from the file. GetDIBits
  gives the bitmaps the same rows as the one CreateDIBitmap made with
  biSizeImage 16, and the DIB sections the indices 1 to 4.
- CreateMappedBitmap makes a 16x4 bitmap but draws none of the codes
  into it: its rows aren't the bitmap's.
- OleLoadPicture fails with 800A01E1 (CTL_E_INVALIDPICTURE).
