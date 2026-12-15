# DrawDibDraw source-rectangle `ySrc` origin on Windows 98 SE

Air Commanders (1995) restores hovered label areas with partial
`DrawDibDraw` blits (`xSrc == xDst`, `ySrc == yDst`). This probe compares
`StretchDIBits` and `MSVFW32.DrawDibDraw` on 16x16 bottom-up 24-bit and
8-bit DIBs (top 8 rows red, bottom 8 rows blue), plus a 16x16 top-down
24-bit DIB (`biHeight = -16`, top 8 rows green, bottom 8 rows yellow) on
Windows 98 SE.

## Repeating the reference run

Build `prb.c` with Open Watcom 2.0 (`wcl386 -bt=nt -l=nt_win prb.c`) and
run it on Windows 98 SE in 86Box via `tools/guest_probe.py`:

```sh
wcl386 -bt=nt -l=nt_win prb.c
rust-dos-lock shared --name probe-drawdib-ysrc -- \
    python ../../tools/guest_probe.py \
    --kind windows --image w98se.img \
    --put 'prb.exe=C:\PRB\PRBDD.EXE' \
    --run 'C:\PRB\PRBDD.EXE' --log 'C:\PRB\PRBDD.TXT' --done done \
    --out results-win98se-86box.txt
```

## Results

- `StretchDIBits` with `ySrc = 0, dySrc = 8` on the 16x16 bottom-up 24-bit
  DIB draws blue (the bottom 8 rows).
- `DrawDibDraw` with `ySrc = 0, dySrc = 8` draws red (the top 8 rows) on
  both the 24-bit and 8-bit bottom-up DIBs, and with `ySrc = 8, dySrc = 8`
  draws blue (the bottom 8 rows).
- `DrawDibDraw` with `ySrc = 4, dySrc = 8` draws the middle 8 rows: red on
  row 1 and blue on row 6.
- `DrawDibDraw` with `dxSrc = -1, dySrc = -1` draws the full 16x16 image
  (top red, bottom blue).
- For the top-down 24-bit DIB (`biHeight = -16`), Windows 98 SE's
  `DrawDibDraw` returns 1 but does not render the green/yellow pixels
  (`ySrc = 0` yields black `0,0,0` and `ySrc = 8` yields `102,0,204`,
  consistent with Win98 SE `DrawDib` not supporting negative `biHeight`
  normally). Built-in `DrawDibDraw` keeps `abs_height()` as before so
  existing top-down callers continue to render top-down.
