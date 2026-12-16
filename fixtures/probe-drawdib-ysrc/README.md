# DrawDibDraw source-rectangle origin on Windows 98 SE

Air Commanders (1995) (`PLAYER07.EXE`, Win16) draws partial sub-rectangles
of bottom-up DIBs through `MSVIDEO.DrawDibDraw` (which forwards to
`MSVFW32.DrawDibDraw`). This probe verifies `ySrc` coordinate orientation,
`-1` size resolution, `DDF_SAME_HDC`, `DDF_SAME_DRAW`, `DDF_UPDATE`,
`DDF_DONTDRAW`, compressed streams (`CRAM`, `BI_RLE8`, `BI_RLE4`,
`BI_BITFIELDS`), and 16-bit `MSVIDEO.DrawDibDraw` on real Windows 98 SE.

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

`results-win98se-86box.txt` concatenates both logs.

## Results

- `StretchDIBits` with `ySrc = 0, dySrc = 8` on a 16x16 bottom-up DIB
  (top half red, bottom half blue) draws blue (bottom-up `ySrc`).
- 32-bit `MSVFW32.DrawDibDraw` (`prb.c`) with `ySrc = 0, dySrc = 8` draws
  red (top half) and `ySrc = 8, dySrc = 8` draws blue (bottom half) for
  24-bit `BI_RGB`, 8-bit palettized `BI_RGB`, compressed 16-bit Microsoft
  Video 1 (`CRAM`), and `BI_RLE8`; for 24-bit `BI_RGB`, `ySrc = 4, dySrc = 8`
  draws top 4 rows red and bottom 4 rows blue. `BI_RLE4` and `BI_BITFIELDS`
  both return `FALSE` (`0`). (`BI_RLE8` with `biSizeImage = 0` also succeeds
  on Windows 98 SE; `gdi32/bitmap.rs` currently requires `biSizeImage != 0`,
  tracked in #4316.)
- 16-bit `MSVIDEO.DrawDibDraw` (`prb16.c`) on 24-bit `BI_RGB` with
  `ySrc = 0, dySrc = 8` draws red and `ySrc = 8, dySrc = 8` draws blue.
- `-1` sizes (`prb.c`):
  - `dxSrc = -1` resolves to `biWidth - xSrc` (`xSrc = 8, dxSrc = -1`
    draws the green right half); `dySrc = -1` resolves to `|biHeight| - ySrc`
    (`ySrc = 8, dySrc = -1` draws the blue bottom half).
  - `dxDst = -1, dyDst = -1` with partial `8x8` source draws `8x8`.
  - `dxDst = 16, dyDst = -1` with `8x8` source draws `16x8`.
  - `dxDst = -1` with explicit `dyDst` on a two-band `8x8` source (top 4
    red, bottom 4 blue): `dyDst = 4` stretches to `8x4` (`(4,1)` red,
    `(4,3)` blue, `(7,1)` red, `(8,1)` black, `(4,5)` black), `dyDst = 12`
    stretches to `8x12` (`(4,1)` red, `(4,7..10)` blue), and `dyDst = 16`
    (`== biHeight`) falls into Windows 98 SE's 1:1 `SetDIBitsToDevice`
    path drawing `8x8` (`(4,12)` black).
- `DDF_SAME_HDC` (`0x0004`) alone with a shorter 16x8 DIB uses the new
  DIB's height (8): `ySrc = 0, dySrc = 4` draws green and `ySrc = 4, dySrc = 4`
  draws red.
- `DDF_SAME_DRAW` (`0x0008`), alone, combined with `DDF_SAME_HDC`, or on
  a different compatible DC (`dc2`), keeps the cached setup height (16):
  on a 16x16 DIB `ySrc = 8, dySrc = 8` draws blue; on a 16x8 DIB
  `ySrc = 8, dySrc = 4` (`16 - 8 - 4 = 4`) draws green while
  `ySrc = 0, dySrc = 4` (`16 - 0 - 4 = 12`, out of bounds) draws black.
- `DDF_UPDATE` (`0x0002`) with `lpbi = NULL, lpBits = NULL` replays the
  previous draw's destination size and source rect (including after
  `DDF_DONTDRAW` and on `CRAM`) at the caller's new `(xDst, yDst)`:
  `DrawDibDraw(hdd, dc, 8, 8, 0, 0, NULL, NULL, 0, 0, 0, 0, DDF_UPDATE)`
  draws at `(8, 8)` (`(4,4)` black, `(12,12)` blue after `ySrc=8`, red
  after `DDF_DONTDRAW` with `ySrc=0`).
- Top-down DIBs (`biHeight = -16`): Windows 98 SE's `DrawDibDraw` does not
  handle negative `biHeight` (it reads out-of-bounds before `bits_td` into
  the preceding stack buffer `bits24`, producing `bits24`'s red/blue instead
  of `bits_td`'s green/yellow).

## API references

- Microsoft Platform SDK / Win32 API Reference, Multimedia -> Video for
  Windows -> DrawDib -> DrawDib Reference -> DrawDib Functions ->
  `DrawDibDraw` and `DrawDibUpdate`: `ySrc` is the "y-coordinate, in DIBs,
  of the upper-left corner of the source rectangle", and `DrawDibUpdate`
  updates at the given `(x, y)`.
- Microsoft Video for Windows 1.1 Development Kit Programmer's Guide,
  `DrawDibDraw`: same upper-left `ySrc` definition for 16-bit `MSVIDEO.DLL`.
