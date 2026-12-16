# DrawDibDraw source-rectangle origin on Windows 98 SE

Air Commanders (1995) (`PLAYER07.EXE`, Win16) draws partial sub-rectangles
of bottom-up DIBs through `MSVIDEO.DrawDibDraw` (which forwards to
`MSVFW32.DrawDibDraw`). This probe verifies `ySrc` coordinate orientation,
`-1` size resolution, `DDF_SAME_HDC`, `DDF_SAME_DRAW`, `DDF_UPDATE`,
compressed streams (`CRAM` and `BI_RLE8`), uncompressed top-down DIBs
(`biHeight < 0`), and 16-bit `MSVIDEO.DrawDibDraw` on real Windows 98 SE.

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
  draws top 4 rows red and bottom 4 rows blue.
- 16-bit `MSVIDEO.DrawDibDraw` (`prb16.c`) on 24-bit `BI_RGB` with
  `ySrc = 0, dySrc = 8` draws red and `ySrc = 8, dySrc = 8` draws blue.
- `-1` sizes (`prb.c` on 4-quadrant 16x16 24-bit `BI_RGB`):
  - `dxSrc = -1` uses `biWidth`; `dySrc = -1` uses `|biHeight|`.
  - `dxDst = -1, dyDst = -1` with partial `8x8` source draws `8x8` (uses
    resolved `dxSrc`/`dySrc`, not `biWidth`/`biHeight`).
  - `dxDst = 16, dyDst = -1` with `8x8` source draws `16x8` (`dyDst` takes
    `dySrc`).
  - `dxDst = -1` with explicit `dyDst` (`8x8` source): `dyDst = 16` draws
    `8x8` (`(4,12)` black) and `dyDst = 4` draws `8x4` (`(4,2)` red,
    `(4,6)` black) — i.e., `dxDst = dxSrc` and `dyDst = min(dyDst, dySrc)`.
- `DDF_SAME_HDC` (`0x0004`) alone with a shorter 16x8 DIB uses the new
  DIB's height (8): `ySrc = 0, dySrc = 4` draws green (top 4 rows) and
  `ySrc = 4, dySrc = 4` draws red (bottom 4 rows).
- `DDF_SAME_DRAW` (`0x0008`), alone or combined with `DDF_SAME_HDC`, keeps
  the cached height from setup (16): on a 16x16 DIB `ySrc = 8, dySrc = 8`
  draws blue; on a 16x8 DIB `ySrc = 8, dySrc = 4` (`16 - 8 - 4 = 4`) draws
  green while `ySrc = 0, dySrc = 4` (`16 - 0 - 4 = 12`, out of bounds)
  draws black.
- `DDF_UPDATE` (`0x0002`) with `lpbi = NULL, lpBits = NULL` replays the
  previous draw's rectangles (after a 16x16 draw, calling `DDF_UPDATE`
  with `dyd = 8, ySrc = 8` still redraws full 16x16 red+blue; after a
  `ySrc = 8, dySrc = 8` draw, calling `DDF_UPDATE` with `ySrc = 0` still
  redraws blue).
- On a fresh `HDRAWDIB`, an uncompressed top-down 24-bit DIB
  (`biHeight = -16`) returns `TRUE` from both `DrawDibBegin` and
  `DrawDibDraw` without blitting (destination remains black).

## API references

- Microsoft Platform SDK / Win32 API Reference, Multimedia -> Video for
  Windows -> DrawDib -> DrawDib Reference -> DrawDib Functions ->
  `DrawDibDraw`: `ySrc` is the "y-coordinate, in DIBs, of the upper-left
  corner of the source rectangle" (matching `draw_cinepak_8` and the
  conversion to `StretchDIBits`'s lower-left `ySrc` in `msvfw32.rs`).
- Microsoft Video for Windows 1.1 Development Kit Programmer's Guide,
  `DrawDibDraw`: same upper-left `ySrc` definition for 16-bit `MSVIDEO.DLL`.
