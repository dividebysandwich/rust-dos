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
