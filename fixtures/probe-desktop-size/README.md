# The desktop's size on Windows 95

This probe was for #4363, which starts the built-in Windows 95 at an
800x600 desktop, as 98 and 98 SE start. Das Geheimnis der Ringe's
launcher opens an 800x600 window and doesn't change the screen's size,
so on a 640x480 desktop it shows only its top left part. The probe asks
Windows 95 what a program sees of the desktop's size on a fresh install,
and after the screen is set to 800x600.

`dsize.c` writes to `C:\PRB\PRB.TXT`, at its start and after
`ChangeDisplaySettings` with `CDS_UPDATEREGISTRY` to 800x600 and then to
1024x768, each line prefixed with the stage:

- `GetSystemMetrics` for the screen, a full-screen window's client area,
  a maximized window and the largest window size;
- `SPI_GETWORKAREA`, and `GetDeviceCaps`' `HORZRES`, `VERTRES`,
  `BITSPIXEL`, `HORZSIZE`, `VERTSIZE`, `ASPECTX`, `ASPECTY`, `LOGPIXELSX`
  and `LOGPIXELSY` for the screen;
- `EnumDisplaySettings(NULL, ENUM_REGISTRY_SETTINGS)` into a DEVMODE
  filled with 0xA5 and with `dmSize` 124 (the fields up to
  `dmDisplayFrequency`), 148 (the size Windows 95 writes) and 156
  (MinGW-w64's DEVMODEA), and `ENUM_CURRENT_SETTINGS` with 148: the
  result, the `dmSize` and `dmFields` it leaves, and the size, depth and
  rate;
- the desktop window's rectangle and client rectangle;
- DirectDraw's `GetDisplayMode` (DirectDraw found with `LoadLibrary`);
- `Resolution` and `BitsPerPixel` of `HKEY_CURRENT_CONFIG\Display\Settings`,
  and `Resolution` of `HKEY_LOCAL_MACHINE\Config\0001\Display\Settings`;
- the rectangle of a `CW_USEDEFAULT` overlapped window, and of the same
  window maximized;
- what `dsize16.c`, a Win16 program it starts with `WinExec`, writes:
  its `GetVersion`, the screen's and a full-screen window's size,
  `GetDeviceCaps` as above without `BITSPIXEL`, the desktop window, and a
  `CW_USEDEFAULT` window and the same maximized;
- once, after the start: the display modes, `EnumDisplaySettings` from
  mode 0 on, with `dmSize` 148;
- `done` at the end.

`build.sh` builds `DSIZE.EXE` with MinGW-w64's i686 compiler, without
the C library, with subsystem and OS version 4.0, and `DSIZE16.EXE` with
Open Watcom, marked for Windows 3.10. `DSIZE16.EXE FILE` alone writes
FILE.

## The runs

`results-win95-osr25-86box.txt` is its log from Windows 95 OSR2.5 (the
typical setup, with Internet Explorer 4.0), installed from its CD on the
standard machine of [guest-probes.md](../../docs/guest-probes.md), S3
ViRGE, with nothing set after the setup, with CRLF turned into LF:

```
rust-dos-lock shared --name guest-probe-dsize -- \
    python tools/guest_probe.py --kind windows --image w95osr25.img \
    --put fixtures/probe-desktop-size/DSIZE.EXE='C:\PRB\DSIZE.EXE' \
    --put fixtures/probe-desktop-size/DSIZE16.EXE='C:\PRB\DSIZE16.EXE' \
    --run 'C:\PRB\DSIZE.EXE' --log 'C:\PRB\PRB.TXT' --done done \
    --out fixtures/probe-desktop-size/results-win95-osr25-86box.txt
```

`results-rust-dos-main.txt` and `results-rust-dos-branch.txt` are its
logs on rust-dos's built-in Windows 95 before and after #4363, Windows
builds, with the settings Windows 95 starts with: `win32=true`,
`machine=svga_s3`, `cpu=pentium_ii`, `memsize=64` and no `win32_version`
or `win32_desktop` (guest_probe.py's own rust-dos run sets 98 SE at
640x480, so these ran by hand, with `C:\PRB\DSIZE.EXE` in `[autoexec]`).
`results-rust-dos-main-win31.txt` and `results-rust-dos-branch-win31.txt`
are `DSIZE16.EXE`'s with `win32_shims=win31` added. No Windows 3.1
install was at hand to run it on (#4388).

## Results

- **A fresh Windows 95 starts at 640x480.** Every value above that
  follows the screen says so, the registry's `Resolution` is "640,480",
  and the Win16 program gets the same. rust-dos's built-in Windows 95
  gave 640x480 before #4363.
- **At 800x600 and at 1024x768, Windows 95 gives a program that size**
  in each value that follows the screen: its metrics, `GetDeviceCaps`,
  the desktop window, DirectDraw's mode, a maximized window's width and
  the registry's `Resolution`, for the Win32 and the Win16 program.
  rust-dos's built-in Windows 95 now starts at 800x600 and gives these
  values from the start, and the same at 1024x768.
- **`HORZSIZE` and `VERTSIZE` are rounded down:** 169x127 mm at 640x480,
  211x158 at 800x600, 270x203 at 1024x768, 96 pixels an inch;
  `ASPECTX`, `ASPECTY` 36 and `LOGPIXELSX`, `LOGPIXELSY` 96 at each.
  rust-dos rounded to the nearest (212x159 at 800x600) before #4363,
  which shows only away from 640x480; it now rounds down.
- **The taskbar comes off the work area** on Windows 95 (`SPI_GETWORKAREA`
  bottom 452 at 640x480, 572 at 800x600), and so off a full-screen
  window's height and a maximized window's. The built-in Windows has no
  taskbar, and its work area is the whole screen, at each size.
- **The registry follows `CDS_UPDATEREGISTRY`** on Windows 95: "1024,768"
  after the change to 1024x768. rust-dos keeps the desktop's own size
  there, before and after #4363 (#3364).
- **`EnumDisplaySettings` differs apart from the size** (#4389): on
  Windows 95 the special modes `ENUM_REGISTRY_SETTINGS` and
  `ENUM_CURRENT_SETTINGS` return TRUE and write `dmSize` 148 and
  `dmFields` 001c0000 whatever `dmSize` was given, but sizes that aren't
  the mode's; its modes are the S3 ViRGE driver's, 4 to 24 bits, rate 0.
  rust-dos writes `dmSize` 124, `dmFields` 005c0000 and the mode, its
  modes are 8, 16 and 32 bits at 60 Hz, before and after #4363.
- `GetVersion` is `c0000004` on both, 4.0 with the high bit for Windows
  95; the Win16 program's is `070a5f03` on Windows 95 (DOS 7.10) and
  `05005f03` on rust-dos (DOS 5.0).
- Windows 95 is the only version this probe ran on: the image is OSR2.5,
  as no first-release Windows 95 image was at hand.
