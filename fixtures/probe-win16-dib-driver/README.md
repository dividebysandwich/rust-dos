# Win16 GDI and a packed bitmap

InventorLabs (1996) calls CreateDC with the DIRDIB driver it puts in
the Windows directory. Its fourth argument points to a BITMAPINFOHEADER,
an RGBQUAD table and the pixels, in one block. The two calls that fail
on main request 8 bits per pixel with 2 and 256 colours.

Build our Win16 program with Open Watcom 2.0 for Windows.

    wcl -bt=windows -l=windows -zW dib.c

Run it with tools/guest_probe.py as in docs/guest-probes.md. Give it
the program as `C:\PRB\DIB.EXE` and the copy of DIRDIB.DRV the projector
installs as `C:\WINDOWS\SYSTEM\DIRDIB.DRV`. Run the program and collect
`C:\PRB\DIB.TXT` up to the line `done`. The driver stays local.

The program supplies its own bottom-up bitmaps. SetPixel writes red at
the top left. The log shows its return, the GetPixel result and the
first byte of both the bottom and top rows in the original memory.

On Windows 98 SE in 86Box, DIRDIB accepts 1, 4 and 8 bits per pixel,
reports the bitmap dimensions and depth, and writes the index for
red in the top row. Its information context reports the same size and
an empty clip. Higher depths fail, as do the other driver names on
this installation. See `results-win98se-86box.txt`. On built-in Windows
98 SE at 1ad5abebced46015c9d3a348d9f15167fd4bdf69 every call failed
(`results-main.txt`).

## Controls and other device properties

Build `more.c` and `top.c` with the same command, substituting the source
name. Repeat the run above, replacing DIB.EXE and DIB.TXT with MORE.EXE
and MORE.TXT or TOP.EXE and TOP.TXT. The additional results below are
from the same Windows 98 SE reference. Trailing spaces are stripped.

- `results-more.txt` shows the capabilities by index, the object type
  from GDI ordinal 462, and the depth and row width of a 7 by 9 compatible
  bitmap. Neither a DC nor an IC lets SelectObject replace the bitmap.
  For a 5 by 3 bitmap the probe checks byte offsets 0, 8 and 16 of the
  rows before and after DeleteDC. At 1 and 4 bits per pixel the top row
  starts at 8. At 8 bits per pixel it starts at 16, including when
  biClrUsed is zero. Two planes, compression 1 and header sizes 12 and
  44 all fail.
- `results-top.txt` shows the signed bottom of a negative-height bitmap.
  Both pixel calls return CLR_INVALID. Ordinary DCs, an IC and other
  objects show the Win16 object type numbers. On built-in Windows on
  main, ordinal 462 returns Win32 numbers (`results-top-main.txt`).
- `results-absent.txt` is MORE.EXE without the driver on a clean copy of
  the image. No call succeeds.

As a separate negative control, build a Win16 library with no exports.

    wasm empty.asm
    wlink format windows dll name DIB.DLL file empty.obj

Run MORE.EXE on another isolated copy with DIB.DLL supplied under the
same guest filename as the driver. On Windows 98 SE the program stopped
with an illegal operation before completing a result. The emulator
rejects this unsupported library. Its driver check looks for named
device entry points. This is a recognition rule, not a claim about
which subset of exports suffices for Windows to load a driver.
