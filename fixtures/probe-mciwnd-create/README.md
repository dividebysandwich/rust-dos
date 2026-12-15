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
`C:\PRB\T.AVI`, or via a launcher that appends `PRBMCI16.TXT` and
`PRBMCI32.TXT` into one file.)

## Results

- Direct `CreateWindow("MCIWndClass", ..., lpParam = "C:\\PRB\\T.AVI")`
  opens `T.AVI` during `WM_CREATE` in both Win16 and Win32 (`dev_nz=1`,
  `src=0,0,16,12`). A missing file (`NOPE.AVI`) or empty string (`""`)
  still returns a valid `HWND` with `dev=0`.
- `MCIWNDM_GET_SOURCE` and `MCIWNDM_GET_DEST` return `0` and fill a
  `RECT` (`[left, top, right, bottom]`), converting to/from MCI's
  `[x, y, width, height]`: after `PUT_DEST(1, 2, 17, 14)`,
  `mciSendCommand(dev, MCI_WHERE, MCI_DGV_WHERE_DESTINATION, ...)` reports
  `xywh=1,2,16,12` and `GET_DEST` reports `1,2,17,14`; after
  `PUT_SOURCE(2, 2, 10, 8)`, `MCI_WHERE` reports `xywh=2,2,8,6` and
  `GET_SOURCE` reports `2,2,10,8`.
- `MoveWindow` after `PUT_DEST` resets the destination rectangle to the
  client area (`0,0,40,30`), while `PUT_SOURCE` leaves client size
  unchanged (`cli=40,30`).
- On an empty window (`dev=0`), `GET_SOURCE`/`GET_DEST` return `0` and
  overwrite the caller's `RECT` with uninitialized stack data (so callers
  cannot rely on the output buffer when no device is open; `rust-dos`
  returns `0` without writing garbage); `PUT_SOURCE`/`PUT_DEST` return `0`.
  Passing `NULL` as `lParam` on an open window faults in Windows 98 SE
  `MSVFW32.DLL`; `rust-dos` guards `lParam == 0` cleanly.
- Default update timers are `active=500`, `inactive=2000`.
  `MCIWNDM_SETACTIVETIMER`, `MCIWNDM_SETINACTIVETIMER`, and
  `MCIWNDM_SETTIMERS` (`WM_USER + 129`, `wParam = active`,
  `lParam = inactive`) all return `0`, treat `0` arguments as no-ops
  (leaving the existing interval unchanged), accept full 32-bit values
  (`70000`) in Win32, and persist across `MCI_CLOSE`.
- Note on pre-existing `autosize()`: on Windows 98 SE, opening a `16x12`
  AVI without `MCIWNDF_NOAUTOSIZEWINDOW` yields `cli=104,12` (a 104 px
  minimum width floor, while `MCIWNDF_NOAUTOSIZEWINDOW` keeps `20,20`).
  `mciwnd.rs`'s pre-existing `autosize()` uses the video's `16x12` size
  without that minimum floor.

## API references

- Microsoft Platform SDK / Win32 API Reference, Multimedia -> Video for
  Windows -> MCIWnd Window Class -> MCIWnd Reference: `MCIWndCreate`
  (filename or `-1` open-dialog sentinel), `MCIWNDM_GET_SOURCE`,
  `MCIWNDM_PUT_SOURCE`, `MCIWNDM_GET_DEST`, `MCIWNDM_PUT_DEST`,
  `MCIWNDM_SETTIMERS`, `MCIWNDM_SETACTIVETIMER`,
  `MCIWNDM_SETINACTIVETIMER`, `MCIWNDM_GETACTIVETIMER`,
  `MCIWNDM_GETINACTIVETIMER`, and `MCI_DGV_RECT_PARMS`.
