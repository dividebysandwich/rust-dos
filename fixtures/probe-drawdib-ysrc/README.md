# DrawDibDraw source-rectangle origin on Windows 98 SE

Air Commanders (1995) (`PLAYER07.EXE`, Win16) draws partial sub-rectangles
of bottom-up DIBs through `MSVIDEO.DrawDibDraw` (which forwards to
`MSVFW32.DrawDibDraw`). This probe verifies `ySrc` coordinate orientation,
`-1` full-image size resolution, `DDF_SAME_HDC` vs `DDF_SAME_DRAW` setup
caching, `DDF_UPDATE` replay (uncompressed, non-zero `(xDst, yDst)`,
after `DDF_DONTDRAW`, and 4-quadrant compressed `CRAM`), top-down DIB
(`biHeight < 0`) behaviour, compressed 16-bit Microsoft Video 1 (`CRAM`)
sub-rectangles, and 16-bit `MSVIDEO.DrawDibDraw` on real Windows 98 SE.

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

`results-win98se-86box.txt` contains both logs (each ending with
`done`) and the derived historical top-down result.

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
  draw the caller's `BITMAPINFOHEADER` size (`16x16` red/blue; `12x8`
  under `DDF_SAME_HDC` draws `(10,2)` green, `(14,2)` white, `(4,6)` red,
  `(4,10)` white; `12x8` under `DDF_SAME_DRAW` both before and after
  `12x4` calls paints `(4,2)` and `(4,6)` cyan from `short_buf.guard`
  while leaving `(14,2)`, `(4,10)`, and `(4,14)` white).
- `DDF_SAME_HDC` (`0x0004`) alone re-runs setup for a new DIB size (`12x8`
  after `16x16`): `ySrc = 0, dySrc = 4` draws green, `ySrc = 4, dySrc = 4`
  draws red, `-1` sizes draw `12x8`, and an immediately following
  `DDF_SAME_DRAW` inherits the updated `12x8` cached dimensions (`ys0`
  green, `ys4` red).
- `DDF_SAME_DRAW` (`0x0008`) right after a `16x16` setup skips setup and
  keeps the cached `16x16` height: on a `12x8` DIB, `ySrc = 8, dySrc = 4`
  (`16 - 8 - 4 = 4`) draws green and `ySrc = 12, dySrc = 4` (`16 - 12 - 4
  = 0`) draws red. On `ySrc = 0, dySrc = 4` (`y_src = 12 >= 8`) and `-1`
  sizes (`12x8`, `y_src = 8 >= 8`), Windows 98 SE reads past
  `short_buf.bits` into the cyan `short_buf.guard` buffer (`R=0 G=255
  B=255`) while leaving `(14,2)`, `(4,10)`, and `(4,14)` white; `rust-dos`
  resolves `-1` to `lpbi`'s `12x8` (so `(14,2)`, `(4,10)`, and `(4,14)`
  stay white) and passes `lpbi` to `StretchDIBits`, clipping out-of-bounds
  rows safely rather than over-reading guest memory.
- `DDF_UPDATE` (`0x0002`) with `lpbi = NULL, lpBits = NULL`:
  - Draws at the `DDF_UPDATE` call's `(xDst, yDst)` (`upd_org_0_0`:
    `(4,4)` yellow, `(12,12)` white; `upd_org_16_0`: `(20,4)` yellow,
    `(4,4)` and `(12,12)` white, after drawing at `(8,8,8,8)`).
  - On a 4-quadrant uncompressed DIB after drawing BR `(8,8,8,8)` (yellow)
    at `(0,0,8,8)`, `DDF_UPDATE` replays both destination size `8x8` and
    source rect `(8,8,8,8)` whether called with `(0,0,8,8)`, `(0,0,0,0)`,
    or `(0,0,16,16)` (`(4,4)` yellow, `(12,12)` white). After
    `DDF_DONTDRAW` of TL `(0,0,8,8)` (red), `DDF_UPDATE` draws red.
  - On a 4-quadrant compressed `CRAM` frame after drawing BR `(8,8,8,8)`
    (yellow) at `(0,0,8,8)`, `DDF_UPDATE` replays the `8x8` destination
    and source sizes while using the `DDF_UPDATE` call's `(xSrc, ySrc)`:
    `cram4q_upd_zeros` (`0,0,0,0`) draws TL red at `(4,4)` and leaves
    `(12,4)/(4,12)/(12,12)` white; `cram4q_upd_args` (`dxd=16, dyd=16,
    xs=8, ys=8, dxs=8, dys=8`) draws BR yellow at `(4,4)` and leaves
    `(12,12)` white; `cram4q_upd_dontdraw` (`DDF_DONTDRAW` TR green then
    `DDF_UPDATE` `0,0,0,0`) draws TL red at `(4,4)` and leaves `(12,4)`
    white.
- In the historical top-down DIB observation, Windows 98 SE
  reported success and the sampled output differed from the authored
  colors. The recorded result preserves only that mismatch.

## Bounded follow-up

`follow.c` uses fully initialized 16x16 RGB24, indexed and Microsoft
Video 1 inputs. The stock Windows 98 SE/S3 guest began at 8 bpp. The
mixed flag run also switched to 16 bpp and verified its actual depth.

Start with the normal build and scripted reference run below. Then
rebuild with `-dPROBE_MIXED_FLAGS` and repeat the reference run with
`--out results-mixed-win98se.txt`.

```sh
wcl386 -bt=nt -l=nt_win follow.c
rust-dos-lock shared --name probe-drawdib-follow -- \
    python ../../tools/guest_probe.py \
    --kind windows --image w98se.img \
    --put 'follow.exe=C:\PRB\FOLLOW.EXE' \
    --run 'C:\PRB\FOLLOW.EXE' --log 'C:\PRB\DDMORE.TXT' --done done \
    --out results-follow-win98se.txt
```

Each result contains the return value and symbolic sampled colors. The
samples, in order, are `(2,2), (6,6), (12,12), (10,2), (2,10), (5,7),
(9,9), (14,8), (15,11)`. `R/G/B/Y` are the authored quadrant colors
and `W` is the white target sentinel.

- In the RGB24 follow-up, each `-1` source dimension used the
  matching header dimension. Each `-1` destination dimension used the
  matching source dimension.
- RGB24 and CRAM UPDATE requesting 16x16 after an 8x8 draw both replayed
  the earlier 8x8 sizes.
- RGB24 DONTDRAW painted at 8 and 16 bpp. Indexed DONTDRAW painted at
  8 bpp. CRAM DONTDRAW at 8 bpp left the target white. The RGB24 and CRAM
  UPDATE rows at `(4,6)` picked up the 12x4 size from DONTDRAW.
- At 8 bpp, an indexed draw without DDF_BUFFER left nothing for UPDATE
  to replay. It returned zero and left the cleared target white even
  when UPDATE specified DDF_BUFFER. Buffering the initial draw let a
  plain UPDATE replay it.

## Cinepak crop and deferred CRAM frame

`codec.c` uses a fully initialized 16x16 Cinepak frame with dark upper
and light lower halves. The crop starts at the top and the UPDATE asks
for the bottom half, with a larger source and destination width than the
initial draw. The same program also draws an authored red CRAM frame,
submits a separate authored green frame with DONTDRAW, and asks UPDATE
to redraw it. The stock Windows 98 SE/S3 guest tested Cinepak at verified
8 and 16 bpp and CRAM at 8 bpp.

```sh
wcl386 -bt=nt -l=nt_win codec.c
rust-dos-lock shared --name probe-drawdib-codec -- \
    python ../../tools/guest_probe.py \
    --kind windows --image w98se.img \
    --put 'codec.exe=C:\PRB\CODEC.EXE' \
    --run 'C:\PRB\CODEC.EXE' --log 'C:\PRB\DDCODEC.TXT' --done done \
    --out results-codec-win98se.txt
```

The samples are `(2,2), (6,6), (10,2), (2,10)`. `D/L` are dark and
light samples from the Cinepak halves, `R/G` are authored CRAM colors,
and `W` is the white target sentinel.

- Both Cinepak modes returned success, showing dark in the ordinary
  top crop and light in UPDATE. UPDATE honored the new source origin
  and replayed the previous 8x8 destination size.
- CRAM DONTDRAW returned success and left the target white. The next
  UPDATE replayed the new green frame, distinct from the initial red
  frame.

## Air Commanders menu replay

The [hover plan](../air-commanders/drawdib-hover.plan.json) uses the
original CD, installation and setup described in the
[Air Commanders fixture](../air-commanders/README.md). The plan waits
through the narration to 60 seconds, moves onto the helicopter, then
moves away 500 ms later.
The helicopter shows SPECIAL OPERATIONS & COMBAT RESCUE. The last
sample is at 61 seconds, after the label has been erased.

```sh
python fixtures/run.py fixtures/air-commanders/drawdib-hover.plan.json --setup voodoo3 --exe RUST-DOS --work WORK --name NAME --arg game=DIR --arg disc=ISO
```

The two private Windows release builds share the fixes from #4359 and
#4304, so the original launch reaches the menu on both sides. The
baseline was `1bb519edc61095ac64e76e9fca466ea7827b00ff` and the
candidate `82a9b4bb976daf0acae748b15ff1e16d78c06456` adds the
published DrawDib change. Both call `MSVFW32.DrawDibDraw` successfully
to restore the source and destination rectangle `(232,173,241,32)`
with flags `0x0200`.

Compared with each build's own clean menu, moving off changes
7,096 of the 7,712 pixels in the baseline's rectangle and zero in
the candidate's. The candidate's only remaining before-to-after
differences are 210 pointer pixels outside the rectangle. Both builds
recorded the same emulated stop times, guest instruction counts, input
send and delivery times, named answers and audio peaks.

Across builds, 19 of 22 pictures differ. The first difference is at
59,899,116 ns, immediately after the draw requests a 640×439 source at
`(0,0)`. The cover aligns 41 source rows apart in the overlapping
interior checked, with only pointer pixels differing there after
alignment. In the clean menu, sampled background regions align one
row apart and the sampled interior of the 295-pixel-wide star overlay
matches at the same coordinates. The toolbar first differs directly
after its own 640×40 draw from `(0,0)`, consistent with the new source
origin choosing different rows for it as well.

The separate nominal opening pair used main `6c6b7754b` and
the DrawDib branch at `2be683329` with no extra fixes. Both runs
reached two DrawDib calls before the missing USER ordinal 231 ended the
player. The only sampled picture differences were the two early
opening draws. The emulated stop times, guest instruction counts,
named answers and audio peaks matched at all 16 stops.

## API references

- Microsoft Platform SDK / Win32 API Reference, Multimedia -> Video for
  Windows -> DrawDib -> DrawDib Reference -> DrawDib Functions ->
  `DrawDibDraw`: `ySrc` is the "y-coordinate, in pixels, of the upper-left
  corner of the source rectangle".
- Microsoft Video for Windows 1.1 Development Kit Programmer's Guide,
  `DrawDibDraw`: same upper-left `ySrc` definition for 16-bit `MSVIDEO.DLL`.
