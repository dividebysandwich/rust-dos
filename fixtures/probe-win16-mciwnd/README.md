# Win16 MCIWnd registration, creation, and messages

Air Commanders (1995) calls `MSVIDEO._MCIWndRegisterClass`, creates an
`MCIWndClass` window, subclasses it in 16-bit code, and drives it with
MCIWnd messages. This probe observes `MSVIDEO.DLL`'s `_MCIWndRegisterClass`
(ordinal 251) and `_MCIWndCreate` (ordinal 250) on Windows 98 SE. It writes
a short silent PCM WAV file of its own; no game files are used.

## Repeating the reference run

Build `prb.c` with Open Watcom 2.0 for Windows 3.1. From this directory,
after setting up the standard Windows 98 SE machine as in
[guest-probes.md](../../docs/guest-probes.md), run:

```sh
wcl -bt=windows -l=windows -zW prb.c
rust-dos-lock shared --name probe-win16-mciwnd -- \
    python ../../tools/guest_probe.py \
    --kind windows --image w98se.img --put 'prb.exe=C:\PRB\PRB.EXE' \
    --run 'C:\PRB\PRB.EXE' --log 'C:\PRB\PRB.TXT' --done done \
    --out results-win98se-86box.txt
```

## Results

- `MSVIDEO.DLL` exports `_MCIWndCreate` at ordinal 250 and
  `_MCIWndRegisterClass` at ordinal 251, both `__cdecl`.
- Before `_MCIWndRegisterClass()`, `MCIWndClass` is not registered. Calling
  `_MCIWndRegisterClass()` once or twice returns `1`.
- `GetClassInfo` finds `MCIWndClass` for `hInstance = 0`, the caller's
  instance, and `MSVIDEO.DLL`'s handle (`CS_GLOBALCLASS`): `style = 402Bh`
  (`CS_VREDRAW | CS_HREDRAW | CS_DBLCLKS | CS_OWNDC | CS_GLOBALCLASS`),
  `cbClsExtra = 0`, `cbWndExtra = 4`, `hbrBackground = 6`
  (`COLOR_WINDOW + 1`). Note: rust-dos's shared 32-bit `mciwnd.rs` keeps
  `cbWndExtra = 8` (for device id and zoom in save states).
- On a window created directly with `CreateWindow("MCIWndClass", ...)`:
  - Empty window: `MCIWNDM_GETDEVICEID` returns `0`, `MCIWNDM_GETZOOM`
    returns `100`, `MCIWNDM_SETZOOM(200)` updates zoom to `200`, and
    `MCIWNDM_GETMODE` returns `524` (`MCI_MODE_NOT_READY`) with an empty
    string.
  - `WM_USER + 153` (`MCIWNDM_OPENA`, added in Win32) returns `0` and opens
    nothing in 16-bit `MSVIDEO.DLL`.
  - `MCI_OPEN` (`0x0803`) with a 16:16 far path pointer returns nonzero for
    a missing file and `0` for `C:\PRB\TEST.WAV` (including when forwarded
    through a 16-bit subclass with `CallWindowProc`).
  - Once open, `MCIWNDM_GETDEVICEID` is nonzero, `MCIWNDM_GETMODE` returns
    `525` (`MCI_MODE_STOP`) with `"stopped"`, `MCIWNDM_GETSTART` is `0`,
    `MCIWNDM_GETLENGTH` and `MCIWNDM_GETEND` are positive,
    `MCIWNDM_GETPOSITION` returns `0` with `"0"`, `MCI_SEEK` moves to end
    and back to start, and `MCI_CLOSE` closes the device (`devid = 0`).
- `_MCIWndCreate` with `dwStyle = 0` sets `style = 16CF0000h` for a
  top-level window (`WS_OVERLAPPEDWINDOW | WS_VISIBLE | WS_CLIPCHILDREN |
  WS_CLIPSIBLINGS`) and `56800000h` for a child (`WS_CHILD | WS_BORDER |
  WS_VISIBLE | WS_CLIPCHILDREN | WS_CLIPSIBLINGS`), and opens a passed file
  path immediately.
