# DrawDibDraw source-rectangle origin on Windows 98 SE

Air Commanders (1995) (`PLAYER07.EXE`, Win16) draws partial sub-rectangles
of bottom-up DIBs through `MSVIDEO.DrawDibDraw` (which forwards to
`MSVFW32.DrawDibDraw`). This probe verifies `ySrc` coordinate orientation,
independent `-1` size resolution, `DDF_SAME_HDC`/`DDF_SAME_DRAW`/`DDF_UPDATE`,
compressed streams (`CRAM` and `BI_RLE8`), top-down DIBs (`biHeight < 0`),
and 16-bit `MSVIDEO.DrawDibDraw` on real Windows 98 SE.

## Repeating the reference run

Build `prb.c` (Win32) and `prb16.c` (Win16) with Open Watcom 2.0 and run
both on Windows 98 SE in 86Box via `tools/guest_probe.py`:

```sh
wcl386 -bt=nt -l=nt_win prb.c
wcl -bt=windows -l=windows -zW prb16.c
rust-dos-lock shared --name probe-drawdib-ysrc -- \
    python ../../tools/guest_probe.py \
    --kind windows --image w98se.img \
    --put 'prb.exe=C:\PRB\PRBDD.EXE' \
    --put 'prb16.exe=C:\PRB\PRBDD16.EXE' \
    --run 'C:\PRB\PRBDD.EXE' --log 'C:\PRB\PRBDD.TXT' --done done \
    --out results-win98se-86box.txt
```

## Results

- `StretchDIBits` with `ySrc = 0, dySrc = 8` on a 16x16 bottom-up DIB
  (top half red, bottom half blue) draws blue (bottom-up `ySrc`).
- Both 32-bit `MSVFW32.DrawDibDraw` and 16-bit `MSVIDEO.DrawDibDraw` with
  `ySrc = 0, dySrc = 8` draw red (top half), `ySrc = 8, dySrc = 8` draw
  blue (bottom half), and `ySrc = 4, dySrc = 8` draw top 4 rows red and
  bottom 4 rows blue — across 24-bit `BI_RGB`, 8-bit palettized `BI_RGB`,
  compressed 16-bit Microsoft Video 1 (`CRAM`), and `BI_RLE8`.
- Independent `-1` sizes resolve per axis: `dxSrc = -1` uses `biWidth`,
  `dySrc = -1` uses `|biHeight|`, `dxDst = -1` uses the resolved `dxSrc`
  (8x8 partial source draws an 8x8 destination, not 16x16), and
  `dyDst = -1` uses the resolved `dySrc`.
- With `DDF_SAME_HDC` (`0x0004`), switching to a shorter 16x8 DIB uses the
  new DIB's height (8) for top-down `ySrc` (`ySrc=0 -> green`, `ySrc=4 -> red`).
- On a fresh `HDRAWDIB`, a top-down DIB (`biHeight = -16`) returns `TRUE`
  from both `DrawDibBegin` and `DrawDibDraw` without blitting (destination
  remains black).

## API references

- Microsoft Platform SDK / Win32 API Reference, Multimedia -> Video for
  Windows -> DrawDib -> DrawDib Reference -> DrawDib Functions ->
  `DrawDibDraw`: `ySrc` is the "y-coordinate, in DIBs, of the upper-left
  corner of the source rectangle" (matching `draw_cinepak_8` and the
  conversion to `StretchDIBits`'s lower-left `ySrc` in `msvfw32.rs`).
- Microsoft Video for Windows 1.1 Development Kit Programmer's Guide,
  `DrawDibDraw`: same upper-left `ySrc` definition for 16-bit `MSVIDEO.DLL`.
