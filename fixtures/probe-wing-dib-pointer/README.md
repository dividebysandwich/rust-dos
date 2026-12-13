# WinGGetDIBPointer's header on Windows 98 SE

This probe was for #4160. Eyewitness Virtual Reality Dinosaur Hunter
calls WinGGetDIBPointer with a pHeader and works out the length of the
rows from the BITMAPINFOHEADER it gets back. The built-in WING.DLL wrote
nothing there. The probe asks WinG on Windows 98 SE what it writes at
pHeader, and checks WinGGetDIBColorTable and WinGSetDIBColorTable, which
go through GDI.

- `wingdib.c` (WINGDIB.EXE, 16-bit, built by `build.sh` with Open
  Watcom, WinG's functions imported from WING.DLL by ordinal through
  `wing.lnk`) makes two 8-bit WinG bitmaps, 37 x -11 and 21 x 5, with
  biClrUsed 0 and a 256-entry color table. For each it fills a
  BITMAPINFO with 0CCh bytes, calls WinGGetDIBPointer and logs whether
  the pointer is the bits WinGCreateBitmap gave, the header's fields,
  how many bytes past the header changed, and the call with a null
  pHeader. It then calls WinGGetDIBPointer for a plain bitmap from
  CreateBitmap, and with the first bitmap selected in the WinG DC, reads
  entries 2 to 5 of its color table, sets entries 2 and 3, reads them
  again, and logs pHeader's entry 2 after the set. The log is
  `WINGDIB.TXT` beside the program.
- `wing32p.c` (WING32P.EXE, 32-bit, built by `build.cmd` with Visual
  Studio 2019's compiler in an x86 developer command prompt, without the
  C runtime) makes the same checks of WinGGetDIBPointer through
  WING32.DLL for the 37 x -11 bitmap and a plain bitmap. The log is
  `C:\WNG\WING32P.TXT`.

## The runs

Windows 98 SE ran in 86Box 6.0 on the standard machine of
[guest-probes.md](../../docs/guest-probes.md), from a copy of an
installed disk image, with WinG 1.0's WING.DLL, WING32.DLL, WINGDE.DLL,
WINGDIB.DRV and WINGPAL.WND copied into `C:\WINDOWS\SYSTEM`, as a game's
setup installs them (the probe used the copies on the Dinosaur Hunter
CD):

```
rust-dos-lock shared --name guest-probe-wing -- \
    python tools/guest_probe.py --kind windows --image w98se.img \
    --put WING.DLL='C:\WINDOWS\SYSTEM\WING.DLL' \
    (and the other four WinG files) \
    --put fixtures/probe-wing-dib-pointer/WINGDIB.EXE='C:\WNG\WINGDIB.EXE' \
    --run 'C:\WNG\WINGDIB.EXE' --log 'C:\WNG\WINGDIB.TXT' --done done \
    --timeout 300 \
    --out fixtures/probe-wing-dib-pointer/results-win98se-86box.txt \
    --rust-dos RUST_DOS_EXE \
    --rust-dos-out fixtures/probe-wing-dib-pointer/results-rust-dos.txt
```

WING32P.EXE ran the same way, with `C:\WNG\WING32P.TXT` as its log and
`results-wing32-*.txt` as its results. The rust-dos runs use the
built-in WinG and no WinG files: the `-main` results come from main,
the `-branch` ones from this branch. The 16-bit program's GetVersion
gives the DOS version too, which differs between the two systems.

## Results

- WinGGetDIBPointer returns the bits WinGCreateBitmap gave, with pHeader
  given or null.
- WING.DLL writes the 40 bytes of the header at pHeader and nothing
  after it. WING32.DLL writes 44: the header and one color entry of 0.
- The header has biSize 40; the width, height (negative for a top-down
  bitmap), planes, bit count and compression the bitmap was made with;
  biSizeImage the bytes of the rows, each padded to a multiple of 4
  (440 for 37 x -11, 120 for 21 x 5); a resolution of 0; biClrUsed 256,
  although the bitmap was made with 0; and biClrImportant 0.
- For a bitmap that isn't a WinG bitmap it returns null, and writes 40
  zero bytes (WING.DLL) or 44 (WING32.DLL).
- WinGGetDIBColorTable and WinGSetDIBColorTable return the number of
  entries, read the entries the bitmap was made with, and set them, with
  rgbReserved read back as 0. Main already did this.
