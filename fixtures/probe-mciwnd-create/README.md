# MCIWnd CreateWindow lpParam, source/dest rects, and timers on Windows 98 SE

Air Commanders (1995) (`PLAYER07.EXE`, Win16) creates `MCIWndClass`
windows directly with `CreateWindow("MCIWndClass", ..., lpParam = filename)`
and drives playback with `MCIWNDM_GET_SOURCE`, `MCIWNDM_PUT_SOURCE`,
`MCIWNDM_GET_DEST`, `MCIWNDM_PUT_DEST`, and the active/inactive timer
messages. These probes observe both 16-bit (`MSVIDEO.DLL`) and 32-bit
(`MSVFW32.DLL`) behaviour on Windows 98 SE.

## Repeating the reference run

Build `prb16.c` (16-bit) and `prb32.c` (32-bit) with Open Watcom 2.0 and
run both on Windows 98 SE in 86Box via `tools/guest_probe.py`:

```sh
wcl -bt=windows -l=windows -zW prb16.c mmsystem.lib
wcl386 -bt=nt -l=nt_win prb32.c winmm.lib
rust-dos-lock shared --name probe-mciwnd-create -- \
    python ../../tools/guest_probe.py \
    --kind windows --image w98se.img \
    --put 'prb16.exe=C:\PRB\PRBMCI16.EXE' \
    --put 'prb32.exe=C:\PRB\PRBMCI32.EXE' \
    --run 'C:\PRB\PRBMCI16.EXE' --log 'C:\PRB\PRBMCI16.TXT' --done done \
    --out results-win98se-86box.txt
```

(Run `PRBMCI32.EXE` in the same session after `PRBMCI16.EXE` writes
`C:\PRB\T.AVI`, `W.AVI`, and `T.WAV`, or via a launcher that appends
`PRBMCI16.TXT` and `PRBMCI32.TXT` into one file.)

## Results

- Direct `CreateWindow("MCIWndClass", ..., lpParam = "C:\\PRB\\T.AVI")`
  opens `T.AVI` during `WM_CREATE` in both Win16 and Win32 (`dev_nz=1`,
  `src=0,0,16,12`). A missing file (`NOPE.AVI`) or empty string (`""`)
  still returns a valid `HWND` with `dev=0`.
- Autosizing: opening a narrow `16x12` AVI without `MCIWNDF_NOAUTOSIZEWINDOW`
  yields `cli=104,12` and `dst=0,0,104,12` (`SM_CXMIN = 112`), while a
  wider `160x2` AVI yields `cli=160,2`, and `MCIWNDF_NOAUTOSIZEWINDOW`
  keeps the caller's size (`cli=20,20`).
- `MCIWNDM_GET_SOURCE` and `MCIWNDM_GET_DEST` return `0` and fill a
  `RECT` (`[left, top, right, bottom]`), converting to/from MCI's
  `[x, y, width, height]`: after `PUT_DEST(1, 2, 17, 14)`,
  `mciSendCommand(dev, MCI_WHERE, MCI_DGV_WHERE_DESTINATION, ...)` reports
  `xywh=1,2,16,12` and `GET_DEST` reports `1,2,17,14`; after
  `PUT_SOURCE(2, 2, 10, 8)`, `MCI_WHERE` reports `xywh=2,2,8,6` and
  `GET_SOURCE` reports `2,2,10,8`. Inverted rects (`10,10,2,2`) return `0`.
- `MoveWindow` after `PUT_DEST` resets the destination rectangle to the
  client area (`0,0,40,30`), while `PUT_SOURCE` leaves client size
  unchanged (`cli=40,30`). With `MCIWNDF_NOAUTOSIZEMOVIE`, `MoveWindow`
  keeps the destination rectangle fixed both before (`0,0,104,12`) and
  after (`1,2,17,14`) an explicit `PUT_DEST`.
- On an open non-video `.WAV` device, `GET_SOURCE` zeroes the caller's
  `RECT` (`0,0,0,0`) and returns `0`, while `PUT_SOURCE` returns `261`
  (`MCIERR_UNRECOGNIZED_KEYWORD`).
- On an empty window (`dev=0`), `GET_SOURCE`/`GET_DEST` return `0` and
  overwrite the caller's `RECT` with uninitialized stack data (so callers
  cannot rely on the output buffer when no device is open; `rust-dos`
  returns `0` without writing garbage); `PUT_SOURCE`/`PUT_DEST` return `0`.
- Default update timers are `active=500`, `inactive=2000`.
  `MCIWNDM_SETACTIVETIMER`, `MCIWNDM_SETINACTIVETIMER`, and
  `MCIWNDM_SETTIMERS` (`WM_USER + 129`, `wParam = active`,
  `lParam = inactive`) all return `0`, treat `0` arguments as no-ops
  (leaving the existing interval unchanged), accept full 32-bit values
  (`70000`) in Win32 while truncating `lParam` to 16 bits (`4464`) in
  Win16 `MSVIDEO.DLL`, and persist across `MCI_CLOSE`.

## API references

- Microsoft Platform SDK / Win32 API Reference, Multimedia -> Video for
  Windows -> MCIWnd Window Class -> MCIWnd Reference: `MCIWNDM_OPEN` /
  `MCIWndOpenDialog` (`-1` open-dialog sentinel), `MCIWNDM_GET_SOURCE`,
  `MCIWNDM_PUT_SOURCE`, `MCIWNDM_GET_DEST`, `MCIWNDM_PUT_DEST`,
  `MCIWNDM_SETTIMERS`, `MCIWNDM_SETACTIVETIMER`,
  `MCIWNDM_SETINACTIVETIMER`, `MCIWNDM_GETACTIVETIMER`,
  `MCIWNDM_GETINACTIVETIMER`, `MCIWNDF_NOAUTOSIZEMOVIE`, and
  `MCI_DGV_RECT_PARMS`.
- Unprobed edge cases (`lpCreateParams == -1` on `WM_CREATE` and
  `lParam == 0` under SEH on `GET/PUT_SOURCE/DEST`) are tracked in #4312.
