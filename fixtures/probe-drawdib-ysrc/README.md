# DrawDibDraw source-rectangle origin on Windows 98 SE

Air Commanders (1995) (`PLAYER07.EXE`, Win16) draws partial sub-rectangles
of bottom-up DIBs through `MSVIDEO.DrawDibDraw` (which forwards to
`MSVFW32.DrawDibDraw`). This probe verifies `ySrc` coordinate orientation,
`-1` full-image size resolution, `DDF_SAME_HDC` vs `DDF_SAME_DRAW` height
lookup, `DDF_UPDATE` source-rect replay, compressed 16-bit Microsoft
Video 1 (`CRAM`) sub-rectangles, and 16-bit `MSVIDEO.DrawDibDraw` on real
Windows 98 SE.

## Repeating the reference run

Build `prb.c` (Win32) and `prb16.c` (Win16) with Open Watcom 2.0 and run
each on Windows 98 SE in 86Box via `tools/guest_probe.py`:

```sh
wcl386 -bt=nt -l=nt_win prb.c
wcl -bt=windows -l=windows -zW prb16.c
rust-dos-lock shared --name probe-drawdib-ysrc -- \
    python ../../tools/guest_probe.py \
    --kind windows --image w98se.img \
    --put 'prb.exe=C:\PRB\PRBDD.EXE' \
    --run 'C:\PRB\PRBDD.EXE' --log 'C:\PRB\PRBDD.TXT' --done done \
    --out results-win32.txt
rust-dos-lock shared --name probe-drawdib-ysrc16 -- \
    python ../../tools/guest_probe.py \
    --kind windows --image w98se.img \
    --put 'prb16.exe=C:\PRB\PRBDD16.EXE' \
    --run 'C:\PRB\PRBDD16.EXE' --log 'C:\PRB\PRBDD16.TXT' --done done \
    --out results-win16.txt
```

`results-win98se-86box.txt` concatenates both logs verbatim (each ending
with `done`).

## Results

- `StretchDIBits` with `ySrc = 0, dySrc = 8` on a 16x16 bottom-up DIB
  (top half red, bottom half blue) draws blue (bottom-up `ySrc`).
- 32-bit `MSVFW32.DrawDibDraw` (`prb.c`) with `ySrc = 0, dySrc = 8` draws
  red (top half) and `ySrc = 8, dySrc = 8` draws blue (bottom half) for
  24-bit `BI_RGB`, 8-bit palettized `BI_RGB`, and compressed 16-bit
  Microsoft Video 1 (`CRAM`); for 24-bit `BI_RGB`, `ySrc = 4, dySrc = 8`
  draws top 4 rows red and bottom 4 rows blue.
- 16-bit `MSVIDEO.DrawDibDraw` (`prb16.c`) on 24-bit `BI_RGB` with
  `ySrc = 0, dySrc = 8` draws red and `ySrc = 8, dySrc = 8` draws blue.
- All-`-1` sizes (`dxSrc = dySrc = dxDst = dyDst = -1`) at `ySrc = 0`
  draw the full 16x16 image (top red, bottom blue).
- `DDF_SAME_HDC` (`0x0004`) alone with a shorter 16x8 DIB uses the new
  DIB's height (8): `ySrc = 0, dySrc = 4` draws green (top) and `ySrc = 4,
  dySrc = 4` draws red (bottom).
- `DDF_SAME_DRAW` (`0x0008`) with a shorter 16x8 DIB keeps the cached
  16x16 setup height (16): `ySrc = 8, dySrc = 4` (`16 - 8 - 4 = 4`) draws
  green while `ySrc = 0, dySrc = 4` (`16 - 0 - 4 = 12`, out of bounds)
  draws black.
- `DDF_UPDATE` (`0x0002`) with `lpbi = NULL, lpBits = NULL` after a
  `ySrc = 8, dySrc = 8` draw replays the cached `ySrc = 8` (blue) source
  rectangle whether the `DDF_UPDATE` call passes `ySrc = 0` or `ySrc = 8`.
- Top-down uncompressed DIBs (`biHeight < 0`) are unchanged from `main`
  and not probed here (tracked in #4322).

## API references

- Microsoft Platform SDK / Win32 API Reference, Multimedia -> Video for
  Windows -> DrawDib -> DrawDib Reference -> DrawDib Functions ->
  `DrawDibDraw`: `ySrc` is the "y-coordinate, in pixels, of the upper-left
  corner of the source rectangle".
- Microsoft Video for Windows 1.1 Development Kit Programmer's Guide,
  `DrawDibDraw`: same upper-left `ySrc` definition for 16-bit `MSVIDEO.DLL`.
