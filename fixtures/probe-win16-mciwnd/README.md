# Win16 and Win32 MCIWnd registration, creation, messages, and class styles

Air Commanders (1995) calls `MSVIDEO._MCIWndRegisterClass`, creates an
`MCIWndClass` window, subclasses it in 16-bit code, and drives it with
MCIWnd messages. This probe observes both 16-bit `MSVIDEO.DLL` (`prb.c`)
and 32-bit `MSVFW32.DLL` + `USER32` `GetClassInfoA`/`GetClassInfoExA`/
`GetClassLongA` (`prb32.c`) on Windows 98 SE. It writes a short silent
PCM WAV file of its own; no game files are used.

## Repeating the reference run

Build `prb.c` (16-bit Windows) and `prb32.c` (32-bit Windows) with Open
Watcom 2.0. From this directory, after setting up the standard Windows 98
SE machine as in [guest-probes.md](../../docs/guest-probes.md), run:

```sh
wcl -bt=windows -l=windows -zW prb.c
wcl386 -bt=nt -l=nt_win prb32.c
rust-dos-lock shared --name probe-win16-mciwnd -- \
    python ../../tools/guest_probe.py \
    --kind windows --image w98se.img \
    --put 'prb.exe=C:\PRB\PRB.EXE' --put 'prb32.exe=C:\PRB\PRB32.EXE' \
    --run 'C:\PRB\PRB.EXE' --log 'C:\PRB\PRB.TXT' --done done \
    --out results-win98se-86box.txt
```

## Results

### Win16 `MSVIDEO.DLL` (`prb.c`)
- Exports `_MCIWndCreate` at ordinal 250 and `_MCIWndRegisterClass` at
  ordinal 251 (both `VFWAPIV` / `__cdecl` per Microsoft Video for Windows
  / Platform SDK `vfw.h`; ordinal 250's 4-arg `__cdecl` calls succeed in
  the probe).
- Before `_MCIWndRegisterClass()`, `MCIWndClass` is not registered.
  Calling `_MCIWndRegisterClass()` returns `1`.
- `GetClassInfo` finds `MCIWndClass` for `hInstance = 0`, the caller's
  instance, and `MSVIDEO.DLL`'s handle: `style = 402Bh` (`CS_VREDRAW |
  CS_HREDRAW | CS_DBLCLKS | CS_OWNDC | CS_GLOBALCLASS`), `cbClsExtra = 0`,
  `cbWndExtra = 4`, `hbrBackground = 6` (`COLOR_WINDOW + 1`), `hIcon = 0`,
  `hCursor = IDC_ARROW`, `lpszMenuName = 0`.
- Direct `CreateWindow("MCIWndClass", ...)` keeps the caller's style
  (`40004002h`, without adding `WS_CLIPCHILDREN | WS_CLIPSIBLINGS`).
- Empty window: `MCIWNDM_GETDEVICEID` returns `0`, `MCIWNDM_GETZOOM`
  returns `100`, `MCIWNDM_SETZOOM(200)` returns `0` and sets zoom to
  `200`, `MCIWNDM_GETMODE` returns `524` (`MCI_MODE_NOT_READY`) with `""`
  (and returns `524` when `lParam == 0`), `MCIWNDM_GETPOSITION` returns
  `0` with `""`, `MCIWNDM_GETSTART`, `MCIWNDM_GETLENGTH`,
  `MCIWNDM_GETEND`, and `MCI_CLOSE` return `0`.
- `WM_USER + 153` (`MCIWNDM_OPENA`) returns `0` and does nothing in
  16-bit `MSVIDEO.DLL` (both when empty and while open).
- `MCI_OPEN` (`0x0803`) returns `292` (`MCIERR_MISSING_DEVICE_NAME`) for
  `lParam == 0` (leaving any already-open device open), nonzero for a
  missing file, and `0` for `C:\PRB\TEST.WAV` (including through a 16-bit
  `CallWindowProc` subclass and when reopening over an already open
  device).
- Open WAV window: `MCIWNDM_GETDEVICEID` nonzero, `MCIWNDM_GETMODE`
  returns `525` (`MCI_MODE_STOP`) with `"stopped"` (truncated to `"sto"`
  for `wParam = 4`, `525` for `lParam = 0`), `MCIWNDM_GETSTART = 0`,
  `MCIWNDM_GETLENGTH > 0`, `MCIWNDM_GETEND > 0`, `MCIWNDM_GETPOSITION = 0`
  with `"0"`, `MCI_PLAY = 0`, `MCI_STOP = 0`, `MCI_SEEK` to end/start = 0,
  `MCI_CLOSE = 0` (`devid = 0`).
- `_MCIWndCreate` unconditionally adds `WS_CLIPCHILDREN | WS_CLIPSIBLINGS`
  (`46004002h` for `WS_CHILD | MCIWNDF_NOPLAYBAR | MCIWNDF_NOERRORDLG`),
  and when `HIWORD(dwStyle) == 0` adds `WS_OVERLAPPEDWINDOW | WS_VISIBLE`
  (`16CF0000h` / `16CF0002h`) or `WS_CHILD | WS_BORDER | WS_VISIBLE`
  (`56800000h`). Passing `hInstance = 0`, a missing file, or `""` still
  creates the window (with `devid = 0` for missing/`""`).

### Win32 `MSVFW32.DLL` and `USER32` class styles (`prb32.c`)
- `GetClassInfoA`, `GetClassInfoExA`, and `GetClassLongA(GCL_STYLE)` all
  report the stored style of non-system classes verbatim, reflecting
  `SetClassLongA(GCL_STYLE, ...)` setting or clearing `CS_GLOBALCLASS`
  (`00000008` <-> `00004008`), while USER32 system classes (`Button`)
  omit `CS_GLOBALCLASS` (`0000008B`).
- 32-bit `MSVFW32.DLL` matches 16-bit `MSVIDEO.DLL` on `MCIWndClass`
  (`style = 402Bh`, `cbClsExtra = 0`, `cbWndExtra = 4`, `bg = 6`,
  `hIcon = 0`, `hCursor = IDC_ARROW`, `lpszMenuName = 0`), direct
  `CreateWindowA` (`40004002h`), empty-window queries (`MCIWNDM_GETMODEA`
  returns `524` with `""` and `524` for `lParam = 0`, `MCIWNDM_GETDEVICEID
  = 0`, `MCIWNDM_GETZOOM = 100`, `MCIWNDM_SETZOOM(200) = 0`,
  `MCIWNDM_GETPOSITIONA = 0` with `""`, `MCIWNDM_GETSTART = 0`,
  `MCIWNDM_GETLENGTH = 0`, `MCIWNDM_GETEND = 0`, `MCI_CLOSE = 0`), and
  `MCIWndCreateA` styles (`16CF0000h`, `56800000h`, `16CF0002h`,
  `46004002h`).
- Unlike 16-bit `MSVIDEO.DLL`, 32-bit `MSVFW32.DLL` ignores `MCI_OPEN`
  both when empty (`w32_mci_open=0 devid=0`) and while open
  (`w32_mci_open_while_open=0 devid_nz=1`), and opens via `MCIWNDM_OPENA`
  (`WM_USER+153`), returning `292` for `lParam == 0` while leaving any
  open device open.
