# MCIWnd `WM_CREATE` open, source/dest rectangles, and timers on Windows 98 SE

Air Commanders (1995) creates `MCIWndClass` windows directly via
`CreateWindow("MCIWndClass", ..., lpParam = filename)` and queries
`MCIWNDM_GET_SOURCE`, `MCIWNDM_GET_DEST`, and `MCIWNDM_GETACTIVETIMER`.
This probe observes both 16-bit `MSVIDEO.DLL` (`prb16.c`) and 32-bit
`MSVFW32.DLL` (`prb32.c`) on Windows 98 SE. It writes a 1-frame 16x12
uncompressed AVI of its own; no game files are used.

## Repeating the reference run

Build `prb16.c` (Win16) and `prb32.c` (Win32) with Open Watcom 2.0 and
run them on Windows 98 SE in 86Box via `tools/guest_probe.py`:

```sh
wcl -bt=windows -l=windows -zW prb16.c
wcl386 -bt=nt -l=nt_win prb32.c
```

## Results

Both 16-bit `MSVIDEO.DLL` and 32-bit `MSVFW32.DLL` behave identically:
- Direct `CreateWindow("MCIWndClass", ..., lpParam = filename)` opens
  the AVI file during `WM_CREATE` (`dev_nz = 1`). When `lpParam` names
  a missing file, `CreateWindow` still succeeds with `dev = 0`.
- `MCIWNDM_GET_SOURCE` and `MCIWNDM_GET_DEST` return `0` when empty;
  when open they return `0` and fill a `RECT` (`[left, top, right, bottom]`):
  source `(0, 0, 16, 12)` and dest matching the client area (`(0, 0, 104, 12)`
  initially, `(0, 0, 32, 24)` after `MoveWindow(32, 24)`).
- `MCIWNDM_PUT_DEST` and `MCIWNDM_PUT_SOURCE` return `0` and update the
  rectangles returned by `MCIWNDM_GET_DEST` and `MCIWNDM_GET_SOURCE`.
- `MCIWNDM_GETACTIVETIMER` defaults to `500` and `MCIWNDM_GETINACTIVETIMER`
  defaults to `2000`; `MCIWNDM_SETACTIVETIMER` and
  `MCIWNDM_SETINACTIVETIMER` update them.
