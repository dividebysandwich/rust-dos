# RLE8 codes with biSizeImage 0

This probe was for Deus Ex, whose splash screen is an RLE8 bitmap
resource with biSizeImage 0 (#3893). A static control with SS_BITMAP
loads it with LoadBitmap. The built-in Windows read the codes for as
many bytes as the plain rows would take, which ran past the end of the
game's image and faulted. The question was how far Windows reads such
codes, and whether GDI draws them at all.

`rlesz.c` puts the codes of a 16x4 RLE8 DIB at the end of a committed
page whose next page is only reserved, so that a read past the
end-of-bitmap code faults. With biSizeImage 16 (the codes' size) and
with 0, it calls CreateDIBitmap(CBM_INIT) and reads the bitmap back
with GetDIBits, then draws the DIB with SetDIBitsToDevice and
StretchDIBits onto a 24-bit DIB section and logs the first pixel of
each row. Then it loads the same bitmap, also with biSizeImage 0, as
its resource 101 through LoadBitmapA, LoadImageA, LoadImageA with
LR_CREATEDIBSECTION, and a dialog with an SS_BITMAP static control, as
Deus Ex's splash has. It writes `C:\RLESZ\RLESZ.TXT` and shuts Windows
down.

Build it with MinGW (WSL's was used), after `mkbmp.py` writes
`rle.bmp`:

```sh
python mkbmp.py rle.bmp
i686-w64-mingw32-windres rlesz.rc -O coff -o rlesz.res
i686-w64-mingw32-gcc -march=i386 -Wall -Wextra -Werror -Os -nostdlib \
    -Wl,--entry,_entry -Wl,--subsystem,windows rlesz.c rlesz.res \
    -o RLESZ.EXE -lgdi32 -lkernel32 -luser32
```

## The run

`results-win98se-s3.txt`: Windows 98 SE (GetVersion C0000A04),
installed on a disk image and booted inside rust-dos on a Pentium II
with 128 MB and an S3 Trio64 with Windows' own driver, ran the probe
from the `run=` line of its WIN.INI. The log was read from the disk
image after the run, with CRLF turned into LF.

## Results

- With biSizeImage 16, every call draws the four gray rows.
- With biSizeImage 0, CreateDIBitmap(CBM_INIT) makes no bitmap,
  SetDIBitsToDevice returns 0 and StretchDIBits returns -1
  (GDI_ERROR), which leaves the section as it was. Nothing faults.
  SetDIBitsToDevice still changed the section: its upper three rows
  came out right and its bottom row a color that isn't in the table
  (cef00c here, ced00c in an earlier run of the same probe). rust-dos
  draws nothing there, since the count it returns says no rows were
  drawn.
- LoadBitmapA, LoadImageA, LoadImageA with LR_CREATEDIBSECTION and the
  dialog's static control all load the resource with biSizeImage 0,
  16x4. GetDIBits gives the bitmaps the same rows as the one
  CreateDIBitmap made with biSizeImage 16, and the DIB section the
  indices 1 to 4. The resource's size bounds the codes.
