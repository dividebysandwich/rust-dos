# DrawDibDraw source-rectangle origin on Windows 98 SE

Air Commanders (1995) (`PLAYER07.EXE`, Win16) draws partial sub-rectangles
of bottom-up DIBs through `MSVIDEO.DrawDibDraw` (which forwards to
`MSVFW32.DrawDibDraw`). This probe verifies `ySrc` coordinate orientation,
`-1` full-image size resolution, `DDF_SAME_HDC` vs `DDF_SAME_DRAW` setup
caching, `DDF_UPDATE` replay (uncompressed, after `DDF_DONTDRAW`, and
compressed `CRAM`), top-down DIB (`biHeight < 0`) behaviour, compressed
16-bit Microsoft Video 1 (`CRAM`) sub-rectangles, and 16-bit
`MSVIDEO.DrawDibDraw` on real Windows 98 SE.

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
  draw the full image (`16x16` red/blue; `12x8` under `DDF_SAME_HDC`
  draws `(10,2)` green, `(14,2)` white, `(4,6)` red, `(4,10)` white).
- `DDF_SAME_HDC` (`0x0004`) alone re-runs setup for a new DIB size (`12x8`
  after `16x16`): `ySrc = 0, dySrc = 4` draws green, `ySrc = 4, dySrc = 4`
  draws red, `-1` sizes draw `12x8`, and an immediately following
  `DDF_SAME_DRAW` inherits the updated `12x8` cached dimensions (`ys0`
  green, `ys4` red).
- `DDF_SAME_DRAW` (`0x0008`) right after a `16x16` setup skips setup and
  keeps the cached `16x16` height: on a `12x8` DIB, `ySrc = 8, dySrc = 4`
  (`16 - 8 - 4 = 4`) draws green and `ySrc = 12, dySrc = 4` (`16 - 12 - 4
  = 0`) draws red. On `ySrc = 0, dySrc = 4` (`y_src = 12 >= 8`) and `-1`
  sizes, Windows 98 SE reuses its cached 16-row header and reads past
  `short_buf.bits` into the cyan `short_buf.guard` buffer (`R=0 G=255
  B=255`); `rust-dos` passes the caller's `BITMAPINFOHEADER` to
  `StretchDIBits`, clipping out-of-bounds rows safely rather than
  over-reading guest memory.
- `DDF_UPDATE` (`0x0002`) with `lpbi = NULL, lpBits = NULL`:
  - On a 4-quadrant uncompressed DIB after drawing BR `(8,8,8,8)` (yellow)
    at `(0,0,8,8)`, `DDF_UPDATE` replays both destination size `8x8` and
    source rect `(8,8,8,8)` whether called with `(0,0,8,8)`, `(0,0,0,0)`,
    or `(0,0,16,16)` (`(4,4)` yellow, `(12,12)` white). After
    `DDF_DONTDRAW` of TL `(0,0,8,8)` (red), `DDF_UPDATE` draws red.
  - On compressed `CRAM` after `cram16_ys8` (blue), `DDF_UPDATE` with
    either `ySrc = 0` or `0,0,0,0` draws red (replaying from `(0, 0)` of
    the decoded buffer).
- Top-down DIBs (`biHeight = -16`, `td24_*`): Windows 98 SE returns `1`
  but reads out-of-bounds memory completely outside `td_buf` (producing
  non-test colors `R=222 G=90 B=8` and `R=74 G=33 B=8` even with guard
  buffers before and after `td_buf.bits`). `rust-dos` keeps safe
  `unsigned_abs()` bounds instead of reproducing the out-of-bounds read.

## API references

- Microsoft Platform SDK / Win32 API Reference, Multimedia -> Video for
  Windows -> DrawDib -> DrawDib Reference -> DrawDib Functions ->
  `DrawDibDraw`: `ySrc` is the "y-coordinate, in pixels, of the upper-left
  corner of the source rectangle".
- Microsoft Video for Windows 1.1 Development Kit Programmer's Guide,
  `DrawDibDraw`: same upper-left `ySrc` definition for 16-bit `MSVIDEO.DLL`.
