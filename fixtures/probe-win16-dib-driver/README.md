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
same guest filename as the driver. This run on Windows 98 SE yielded
no completed log. It does not establish a Windows return value. The
emulator chooses to reject this unsupported library. Requiring named
device entry points is a recognition rule for the supplied driver.

## Driver lifetime and header boundaries

Build `bounds.c` as above and run BOUNDS.EXE twice on separate clean
copies, collecting BOUNDS.TXT. For `results-system.txt` put the driver
in the system directory as above. For `results-private.txt` put it only
at `C:\PACKED\DIRDIB.DRV`, outside the search path.

The probe asks GetModuleHandle for DIB and DIRDIB.DRV before creation,
while the context exists and after DeleteDC. Both names find the driver
during the context. With only the system copy neither name finds it
before or after. With the private copy the first CreateDC fails. An
explicit LoadLibrary then makes the driver available. DeleteDC leaves
it loaded until FreeLibrary. The emulator takes a module reference for
the context and implements the drawing itself.

On Windows 98 SE, GDI ordinal 462 returns 7 for the desktop window DC.
The information contexts for 1 and 4 bits per pixel and for a negative
height report the bitmap dimensions and an empty clip. Their compatible
bitmaps have the device depth. The capability values reported here are
for this reference setup. The probes do not vary the display mode.

A zero or negative width gives an empty clip and keeps the signed size.
A width of 5 with no rows gives a simple clip with bottom 0. A genuine
BITMAPCOREHEADER fails. For positive drawing sizes, `first` is the
first nonzero byte at or beyond offset 48 in the supplied block after
drawing red at the top left. With 257, 17 and 3 colour entries it is
1084, 116 and 60 respectively. Each offset includes the 40-byte header,
the full declared table and two padded rows.

## The DIB.DRV supplied by A to Zap!

A to Zap! passes the bare driver name DIB with a packed bitmap and
ships DIB.DRV beside its executable. On the same Windows 98 SE
reference machine, build `dib.c` as ZAPDIB.EXE so the probe's module
name differs from the driver's. Run it from `C:\PRB` first with the
game's original DIB.DRV beside it and then from a clean image with no
driver supplied. The paired results are in `results-dib-adjacent.txt`
and `results-dib-absent.txt`. Only the requested DIB name succeeds
with that driver. The file stays local.

For the other four logs, privately copy `more.c`, `top.c` and
`bounds.c` and replace DIRDIB with DIB in each copy. Build and run
the copies by the same method. Place the original DIB.DRV beside
MORE and TOP. For the two BOUNDS cases put it in the system folder
and in `C:\PACKED`, respectively. The companion logs are
`results-dib-more.txt`, `results-dib-top.txt`,
`results-dib-system.txt` and `results-dib-private.txt`.

The DIB results match the DIRDIB results for the tested bitmap
formats, clipping, drawing, device capabilities and module lifetime.
An off-path DIB.DRV becomes usable after LoadLibrary, and remains
loaded after DeleteDC until the probe calls FreeLibrary.

## A live context can supply the DIB module name

Build coexist.c as COEXIST.EXE and run it from C:\PRB on the same
reference image. Repeat on separate clean images with the original
DIB driver beside it under both filenames, under DIRDIB.DRV alone
and under DIB.DRV alone. The driver image is the same in all cases
and has the resident name DIB. The logs are results-coexist-both.txt,
results-coexist-dirdib-only.txt and results-coexist-dib-only.txt.

A live context made with DIRDIB supplies the later bare DIB request,
even with only DIRDIB.DRV present. This reuses the loaded module and
increments its usage count. Starting with DIB first gives DIRDIB its
own module when DIRDIB.DRV is present. With only DIB.DRV, that second
request fails. The later LoadLibrary calls hold their own references
after DeleteDC, and FreeLibrary releases those references.

## Initializing a driver from CreateDC

Assemble marker.asm with Open Watcom WASM and link marker.obj with
WLINK using `system windows dll name DIB.DRV file marker.obj export
WEP=wep`. Build lifetime.c as LIFETIME.EXE by the same method as
dib.c. Install the two files in C:\PRB on a clean copy of the
reference image and collect LIFETIME.TXT.

The synthetic driver's library entry point creates an empty marker
file and returns zero. The first CreateDC call returns zero and the
marker is present, confirming that Windows ran the entry point
during CreateDC. The explicit LoadLibrary call also returns an error.

Build dibwep.c as DIBWEP.EXE and run it next to the original DIB.DRV
in a fresh copy of the reference system. The probe substitutes a
counter for the driver's WEP in guest memory after creating two
contexts. It leaves the driver file intact. Collect DIBWEP.TXT.
On Windows 98 SE, deleting the first context by DeleteDC leaves
the driver loaded and does not call WEP. Deleting the remaining
context by DeleteObject returns true, calls WEP once with zero,
and releases the module.

See ../probe-win16-freed-library/README.md for the failed LibMain
probe. The Windows 98 SE log there records WEP with argument zero
before the failed load returns.

Build dibrefs.c as DIBREFS.EXE and run it the same way. It uses
distinct buffers for the two contexts and tests both two DCs and
a DC with an IC. Same-name contexts share one module use. An
explicit LoadLibrary adds a separate use. Deleting the two
contexts drops their use together, and FreeLibrary drops the
last use and calls WEP once. The zero on the late-load line
means the returned instance and module handles differ. The
usage count and successful subsequent release show the load.

The coexistence logs show separate uses for DIB and DIRDIB
requests even when the two names share a resident module.
A previously saved packed context keeps its individual module
use until deleted.
