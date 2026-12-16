# MCIWnd WM_CREATE lpCreateParams, rect, and timer messages on Windows 98 SE

Air Commanders (1995) (`PLAYER07.EXE`, Win16) creates its intro video
window directly via `CreateWindow("MCIWndClass", ..., lpParam = filename)`
instead of `MCIWndCreate`, then queries `MCIWNDM_GETDEVICEID`,
`MCIWNDM_GET_SOURCE`, `MCIWNDM_GET_DEST`, and the active/inactive update
timers. This probe verifies `WM_CREATE`, autosizing, zoom, rect messages
(and direct `MCI_PUT` on non-positive/out-of-range/negative origins), and
update timer messages in both 16-bit (`prb16.c`) and 32-bit (`prb32.c`)
Windows 98 SE.

## Repeating the reference run

Build `prb16.c` (Win16) and `prb32.c` (Win32) with Open Watcom 2.0 and run
each on Windows 98 SE in 86Box via `tools/guest_probe.py`:

```sh
wcl -bt=windows -l=windows -zW prb16.c mmsystem.lib
wcl386 -bt=nt -l=nt_win prb32.c winmm.lib
rust-dos-lock shared --name probe-mciwnd-create -- \
    python ../../tools/guest_probe.py \
    --kind windows --image w98se.img \
    --put 'prb16.exe=C:\PRB\PRBMCI16.EXE' \
    --put 'prb32.exe=C:\PRB\PRBMCI32.EXE' \
    ...
```

`prb16.c` writes minimal valid `16x12` (`C:\PRB\T.AVI`), `160x2`
(`C:\PRB\W.AVI`), and PCM `.WAV` (`C:\PRB\T.WAV`) files before testing.
`results-win98se-86box.txt` records observations from both logs.

To repeat the cropped-source Win32 check, build the Win16 helper with
`-dRUN_WIN32_PROBE` and stage both helpers as shown above. Set
`--run 'C:\PRB\PRBMCI16.EXE'`, `--log 'C:\PRB\PRBMCI32.TXT'`, and
`--done done`. The Win16 helper writes the test media and runs the
Win32 helper in the same guest. For the Win16 check, build without the
define and read `C:\PRB\PRBMCI16.TXT`.

## Results

- Direct `CreateWindow("MCIWndClass", ..., lpParam = "C:\\PRB\\T.AVI")`
  opens `T.AVI` during `WM_CREATE` in both Win16 and Win32 (`dev_nz=1`,
  `src=0,0,16,12`). A missing file (`NOPE.AVI`) or empty string (`""`)
  still returns a valid `HWND` with `dev=0`.
- Autosizing and zoom: opening a narrow `16x12` AVI without
  `MCIWNDF_NOAUTOSIZEWINDOW` applies a 104-px minimum client width floor
  before zoom only (not re-applied after zoom):
  - `T.AVI` (`16x12`) at 100%: borderless `cli=104,12`, `WS_BORDER`
    `cli=104,12, win=106,14`.
  - `T.AVI` at 200%: `cli=208,24, win=210,26`.
  - `T.AVI` at 50%: `cli=52,6, dst=0,0,52,6`.
  - `W.AVI` (`160x2`) at 100%: `cli=160,2`; at 50%: `cli=80,1, dst=0,0,80,1`.
  - `MCIWNDF_NOAUTOSIZEWINDOW` keeps the caller's size (`cli=20,20,
    dst=0,0,20,20`).
- `MCIWNDM_GET_SOURCE` and `MCIWNDM_GET_DEST` return `0` and fill a
  `RECT` (`[left, top, right, bottom]`), converting to/from MCI's
  `[x, y, width, height]`: after `PUT_DEST(1, 2, 17, 14)`,
  `mciSendCommand(dev, MCI_WHERE, MCI_DGV_WHERE_DESTINATION, ...)` reports
  `xywh=1,2,16,12` and `GET_DEST` reports `1,2,17,14`; after
  `PUT_SOURCE(2, 2, 10, 8)`, `MCI_WHERE` reports `xywh=2,2,8,6` and
  `GET_SOURCE` reports `2,2,10,8`.
- Non-positive extents and boundary/negative origins in direct
  `mciSendCommand(dev, MCI_PUT, ...)` and `MCIWNDM_PUT_SOURCE`/`PUT_DEST`
  produce identical results in Win16 and Win32 (probing from distinct
  prior rects `src=0,0,6,4` in `16x12` AVI and `dst=1,2,26,20` [`25x18`]
  in `40x30` client):
  - `MCI_DGV_PUT_SOURCE`: non-positive width/height extends to the media
    right/bottom edge (`mw`, `mh`), then the rectangle is intersected with
    `[0, 0, mw, mh]`; an empty intersection returns `282`
    (`MCIERR_OUTOFRANGE`) and keeps `0,0,6,4` (`at_w_zero` `16,0`,
    `at_w_pos` `16,0,4,4`, `at_h_pos` `0,12,4,4`, `past` `20,20`,
    `past_pos` `20,20,4,4`, `past_x_pos` `20,2,4,4`, `neg_off_lt`
    `-6,-6,4,4`, `neg_off_eq` `-4,-4,4,4`). Otherwise the intersected
    rectangle is stored (`inv`/`zero` -> `2,2,14,10`, `neg_h` ->
    `2,2,8,10`, `neg_w` -> `2,2,14,6`, `neg_orig_z`/`neg_neg_ext` ->
    `0,0,16,12`, `neg_orig_p` `-2,-2,6,6` -> `0,0,4,4`, `over_in`
    `10,2,10,6` -> `10,2,6,6`, `over_neg` `-2,-2,26,22` -> `0,0,16,12`).
  - `MCI_DGV_PUT_DESTINATION`: non-positive width/height is replaced
    per-axis with the current destination width/height (`25x18`, distinct
    from `16x12` media and `40x30` client): `inv` and `zero` ->
    `2,2,25,18`, `neg_h` -> `2,2,8,18`, `neg_w` -> `2,2,25,6`, `past` ->
    `20,20,25,18`, `at_w_zero` -> `16,0,25,18`, `neg_orig_z`/`neg_neg_ext`
    -> `-2,-2,25,18`; after resizing `w2` to `44x34` (`WM_SIZE` resets
    `dest` to the client area), `after_move` -> `2,2,44,34`.
- `MoveWindow` after `PUT_DEST` resets the destination rectangle to the
  client area (`0,0,40,30`), while `PUT_SOURCE` leaves client size
  unchanged (`cli=40,30`). With `MCIWNDF_NOAUTOSIZEMOVIE` (alone or
  combined with `MCIWNDF_NOAUTOSIZEWINDOW`), `open()` sets the initial
  destination rect to the zoomed min-floored movie size (`0,0,104,12` at
  100%, `0,0,208,24` at 200% before `MCI_OPEN` in Win16 and `MCIWNDM_OPENA`
  in Win32), and `MoveWindow` keeps the destination rectangle fixed both
  before (`0,0,104,12`) and after (`1,2,17,14`) an explicit `PUT_DEST`.
- For the tested AVI windows, `MCIWNDM_SETZOOM` sets the destination
  rectangle to the zoomed min-floored movie size regardless of
  `MCIWNDF_NOAUTOSIZEMOVIE`,
  `MCIWNDF_NOAUTOSIZEWINDOW`, or whether the window resized
  (`samesize_zoom100: dst=0,0,104,12`, `noautosizemovie_samesize_zoom200:
  dst=0,0,208,24`, `noautosize_zoom200: cli=20,20 dst=0,0,208,24`,
  `noautosize_both_zoom200: cli=40,30 dst=0,0,208,24`, identical in Win16
  and Win32).
- Cropping the `160x2` AVI to `0,0,80,2` and setting zoom to 200% and
  then 100% sizes the client and destination to `320x4` and `160x2`
  respectively. The source rectangle stays at `0,0,80,2` throughout.
  This matches in Win16 and Win32
  (`results-crop-zoom-win98se-86box.txt`).

- On the tested open `.WAV` device, `GET_SOURCE` and `GET_DEST` both
  zero the caller's `RECT` (`0,0,0,0`) and return `0`, while `PUT_SOURCE`
  and `PUT_DEST` both return `261` (`MCIERR_UNRECOGNIZED_COMMAND`).
- On an empty window (`dev=0`), `GET_SOURCE`/`GET_DEST` return `0` and
  change the caller's sentinel rectangle. rust-dos returns success and
  writes an empty rectangle because there is no defined geometry.
  `PUT_SOURCE`/`PUT_DEST` return `0`.
- Passing `lParam == 0` (`NULL`) to `MCIWNDM_GET_SOURCE`, `PUT_SOURCE`,
  `GET_DEST`, or `PUT_DEST` faults (`fault=1` under SEH in `prb32.c`) on
  both empty and open windows.
- Default update timers are `active=500`, `inactive=2000`.
  `MCIWNDM_SETACTIVETIMER`, `MCIWNDM_SETINACTIVETIMER`, and
  `MCIWNDM_SETTIMERS` (`WM_USER + 129`, `wParam = active`,
  `lParam = inactive`) all return `0`, treat `0` arguments as no-ops
  (leaving the existing interval unchanged), accept full 32-bit values
  (`70000`..`70003`) across all three messages in Win32 while truncating
  `lParam` to 16 bits (`4464`) in Win16 `MSVIDEO.DLL`, and both active
  and inactive intervals persist across `MCI_CLOSE`.

## API references

- Microsoft Platform SDK / Win32 API Reference, Multimedia -> Video for
  Windows -> MCIWnd Window Class -> MCIWnd Reference (`MCIWNDM_OPEN`,
  `MCIWndOpenDialog`, `MCIWNDM_GET_SOURCE`, `MCIWNDM_PUT_SOURCE`,
  `MCIWNDM_GET_DEST`, `MCIWNDM_PUT_DEST`, `MCIWNDM_SETTIMERS`,
  `MCIWNDM_SETACTIVETIMER`, `MCIWNDM_SETINACTIVETIMER`,
  `MCIWNDM_GETACTIVETIMER`, `MCIWNDM_GETINACTIVETIMER`,
  `MCIWNDF_NOAUTOSIZEMOVIE`, `MCI_DGV_RECT_PARMS`).

## Class identity and callback results

Build `bridge16.c` and `bridge32.c` with the same Watcom flags as the
original Win16 and Win32 helpers. Stage them as `C:\PRB\BR16.EXE` and
`C:\PRB\BR32.EXE`. Run the Win16 helper and read `C:\PRB\BR16.TXT`
with `--done done`. The bridge helper reuses the authored AVI writer.
Building both helpers with `-dPROBE_NEW_CASES_ONLY` selects the local
class and nested-control cases without the cross-bitness RECT check.

- Win16 `CreateWindow` opens the built-in class by name and by the atom
  read with `GetClassWord`. A private class of the same name preserves
  its own creation parameter and application message parameter for
  both forms.
- A Win32 sender's GET_DEST and PUT_DEST each reach the Win16 subclass
  once. The receiver checks the pointer before accessing a rectangle
  and returns its authored sentinel 9320 because the parameter is not
  writable as a Win16 RECT. The sender does not get the requested
  geometry, and the surrounding guard values remain intact.
- The Win32 parent receives one WM_PARENTNOTIFY for the control
  created by MCIWndCreateA and receives zero notifications for internal
  video children. Its control notification handler opens a second
  MCIWnd. Both controls report a nonzero device ID.

The selected observations are in `results-bridge-win98se-86box.txt`.

## Direct child notifications and concurrent class names

Build `scope16.c` and `scope32.c` with the same Watcom flags as the
original helpers. Stage them as `C:\PRB\SCOPE16.EXE` and
`C:\PRB\SCOPE32.EXE`. Run the Win16 helper and read `C:\PRB\SCOPE.TXT`
with `--done done`.

- With a direct `CreateWindowA` call specifying `WS_CHILD` and the
  probe's parent, the authored AVI opens. The parent records one
  control creation notification and zero other child notifications.
- When the built-in Win16 class is registered first, the reference
  permits the application to register a private `MCIWndClass` in the
  same process. Creation by name or by the private class's atom
  reaches its procedure and preserves the probe's parameters. The
  separate null-instance attempt reports device zero. The emulator's
  generic registration-order difference is tracked in #4361.

The selected observations are in `results-scopes-win98se-86box.txt`.
