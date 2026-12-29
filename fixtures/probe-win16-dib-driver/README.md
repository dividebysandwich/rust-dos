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

Build dibrefs.c as DIBREFS.EXE and run it the same way. Collect
C:\PRB\DIBWEP.TXT as results-dibrefs-win98se-86box.txt. It uses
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

## A driver that rejects initialization

Assemble reject.asm with Open Watcom WASM and run WLINK with
reject.lnk to make DIB.DRV. Build dibfail.c as DIBFAIL.EXE using
the Win16 compiler. Put both in C:\PRB in a fresh Windows 98 SE
image and collect C:\PRB\DIBFAIL.TXT. Each call uses a valid
8-bit packed bitmap and a synthetic driver with the expected
exports. LibMain writes a marker and returns false. WEP writes the
argument to another file. CreateDC and CreateIC both return zero,
leave the driver unloaded, and finish the WEP callback with
argument zero before returning.

### Rejection by an imported library

In the import directory, assemble bad.asm and withimp.asm using WASM.
Link them with bad.lnk and withimp.lnk to make BAD.DLL and DIB.DRV.
Build dibimp.c as DIBIMP.EXE and run it with both libraries in C:\PRB
on a fresh image. Collect DIBFAIL.TXT. BAD's LibMain rejects the
load before DIB's LibMain runs. The DC and IC calls both return zero.
Both modules are gone at the return, and neither WEP wrote a marker.

### Windows 4.0 driver entry point

In the win4 directory, assemble winfour.asm with WASM and link with
winfour.lnk for a nonresident DllEntryPoint at ordinal 30. Use
ordinal1.lnk for the same nonresident name at ordinal 1, or
resident.lnk to make the name resident at ordinal 30. Build dibfour.c
as DIB4ABI.EXE. To declare Windows 4.0 for the synthetic driver, set
the word at NE header offset 3Eh to 0400h. In the absent-LibMain
control, also set the four bytes at NE offset 14h to zero. Use
`wasm -q -dREJECT_WIN4 winfour.asm` to return zero from DllEntryPoint.
Run each driver separately beside DIB4ABI.EXE and collect DIBFAIL.TXT.

Windows 98 SE calls the resident DllEntryPoint and skips the
nonresident export for either ordinal. A driver without LibMain
can still reach device initialization. These controls have Enable
return zero. The packed context creation then fails and the
module is gone without WEP, even after successful library
initialization.

### Device capability query and callback rejection

The enable directory instruments the same synthetic driver's
Enable entry. Assemble winfour.asm, link with resident.lnk,
declare Windows 4.0 as above, and build enable.c as ENABLE.EXE.
The log has the original packed bitmap pointer, a nonzero
GDIINFO buffer pointer, null device and output strings, and
style 0001h for CreateDC or 8001h for CreateIC. The addresses
are tested in the guest and only presence or equality is logged.

Enable returns zero in this control. Windows returns no context,
unloads the module, and does not run WEP. Building the same
driver with REJECT_WIN4 instead makes the resident DllEntryPoint
return zero. Windows stops before Enable, unloads the driver,
and again does not call WEP. A failed LibMain itself is the
distinct WEP case measured above.

### Strings, initialized imports and the original driver

Build enable.c with PROBE_STRINGS defined and run beside the
accepted resident Win4 driver. The extra case passes sample
device and output strings with the same bitmap. The Windows 98 SE 86Box log
shows nonnull device and output pointers for both queries.

In enable/extended, assemble badwin.asm and build BAD.DLL using
either bad-resident.lnk or bad-nonresident.lnk. Set the synthetic
DLL's expected version to 0400h as above. Build import4.c as
IMPORT4.EXE and run it with BAD.DLL and the importing DIB.DRV
built in the import directory. Each C:\PRB\DIBFAIL.TXT shows a
successful imported LibMain. Windows calls the imported
DllEntryPoint for the resident export and skips the nonresident
one.

Build realqry.c as REALQRY.EXE and run it beside the genuine
DIB.DRV from A to Zap. Collect C:\PRB\REALQRY.TXT. For both
query styles the original driver returns 110 and gives 32x32,
8 bits and one plane for the probe's packed bitmap. After the
capability query accepts the device, the emulator supplies the
packed bitmap context and its drawing through built-in GDI.

The final emulator's synthetic logs matched the native Enable
rejection, resident DllEntryPoint rejection, named strings, and
both imported callback cases. Run the same programs using
tools/guest_probe.py with --no-86box and --rust-dos.

## Play the original CD games

For a-to-zap, put the Sunburst CD edition's installed ATOZAP
directory and its WINDOWS\ATOZAP.INI in the input drive directory.
Use the CUE with its original track as the disc. Use the Barbie and
Her Magical House CD ISO and its original WINDOWS\DIRDIB.DRV in a
separate input drive directory for barbie. In both plans C: is
copied, D: is read-only, and the built-in Windows 98 SE display
is 640x480 in 256 colors on S3 at 80000 cycles.

```sh
python -I fixtures/run.py \
  fixtures/probe-win16-dib-driver/a-to-zap/a-to-zap.plan.json \
  --setup zap --exe PATH_TO_RUST_DOS --work PATH_TO_RUNS --name zap \
  --arg game=PATH_TO_INPUT_DRIVE --arg disc=PATH_TO_CUE \
  --limit 220 --no-state-cache

python -I fixtures/run.py \
  fixtures/probe-win16-dib-driver/barbie/barbie.plan.json \
  --setup barbie --exe PATH_TO_RUST_DOS --work PATH_TO_RUNS --name barbie \
  --arg game=PATH_TO_INPUT_DRIVE --arg disc=PATH_TO_ISO \
  --limit 90 --no-state-cache
```

On main b38f7938d A to Zap returns to DOS before the title.
The candidate reaches the animated Sunburst title and letter
menu, shows Bird and Zap for the two selections, and returns to
DOS after Quit and Yes. The log shows the Win16 DIB entry point
and WEP, and both activities have mixer output.

Barbie starts from the original CD. Its DIRDIB driver has the
same SHA-256 as A to Zap's DIB driver. Both builds reach the intro
and draw through the packed bitmap path. The six sampled frames
and named answers match. One sampled audio peak differs at 20 s.
See the CreateDC, DIB entry point, WEP, and drawing calls in the
candidate's trace.
