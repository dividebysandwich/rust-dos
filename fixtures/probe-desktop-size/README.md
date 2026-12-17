# The desktop's size on Windows 95

This probe was for #4363, which starts the built-in Windows 95 at an
800x600 desktop, as 98 and 98 SE start. Das Geheimnis der Ringe's
launcher opens an 800x600 window and doesn't change the screen's size,
so on a 640x480 desktop it shows only its top left part. The probe asks
Windows 95 what a program sees of the desktop's size on a fresh install,
and after the screen is set to 800x600.

`dsize.c` writes to `C:\PRB\PRB.TXT`, at its start and after
`ChangeDisplaySettings` with `CDS_UPDATEREGISTRY` to 800x600, 1024x768,
1152x864, 1280x1024 and back to 800x600, each line prefixed with the
stage:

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
- `MM_ISOTROPIC` on a screen DC: nine window extents, each with a
  viewport extent set after it, wide, tall, negative and fractional
  ones, then a viewport set before the window, then
  `ScaleViewportExtEx` and `ScaleWindowExtEx`, each read back;
- `Resolution` and `BitsPerPixel` of `HKEY_CURRENT_CONFIG\Display\Settings`,
  and `Resolution` of `HKEY_LOCAL_MACHINE\Config\0001\Display\Settings`;
- the rectangle of a `CW_USEDEFAULT` overlapped window, and of the same
  window maximized;
- what `dsize16.c`, a Win16 program it starts with `WinExec`, writes:
  its `GetVersion`, the screen's and a full-screen window's size,
  `GetDeviceCaps` as above without `BITSPIXEL`, the desktop window, the
  `MM_ISOTROPIC` cases, and a
  `CW_USEDEFAULT` window and the same maximized;
- once, after the start: the display modes, `EnumDisplaySettings` from
  mode 0 on, with `dmSize` 148;
- at the end: `GetDeviceCaps`' `HORZRES`, `VERTRES`, `HORZSIZE` and
  `VERTSIZE` while DirectDraw holds 320x240, 640x400 and 320x200 at 8
  bits, set with `SetDisplayMode` in exclusive full-screen mode;
- `done` at the end.

`build.sh` builds `DSIZE.EXE` with MinGW-w64's i686 compiler, without
the C library, with subsystem and OS version 4.0, and `DSIZE16.EXE` with
Open Watcom, marked for Windows 3.10. `DSIZE16.EXE FILE` alone writes
FILE.

## The runs

`results-win95-osr25-86box.txt` is its log from Windows 95 OSR2.5 (the
typical setup, with Internet Explorer 4.0), installed from its CD, and
`results-win98se-86box.txt` from Windows 98 SE (the typical setup), each
on the standard machine of [guest-probes.md](../../docs/guest-probes.md),
S3 ViRGE, with nothing set after the setup, with CRLF turned into LF:

```
rust-dos-lock shared --name guest-probe-dsize -- \
    python tools/guest_probe.py --kind windows --image w95osr25.img \
    --put fixtures/probe-desktop-size/DSIZE.EXE='C:\PRB\DSIZE.EXE' \
    --put fixtures/probe-desktop-size/DSIZE16.EXE='C:\PRB\DSIZE16.EXE' \
    --run 'C:\PRB\DSIZE.EXE' --log 'C:\PRB\PRB.TXT' --done done \
    --out fixtures/probe-desktop-size/results-win95-osr25-86box.txt
```

`results-win95-osr25-boot800-86box.txt` is its log from a copy of the
Windows 95 install that the run above left at 800x600 (its last
change, kept in the registry), booted again: Windows 95 started at
800x600, not switched to it (`guest_probe.py --keep --work DIR`, then
`--image DIR/disk.img`).

`results-rust-dos-main.txt` and `results-rust-dos-branch.txt` are its
logs on rust-dos's built-in Windows 95, Windows builds of main at
c3edb6580 and of #4363 at 3ec736b37, with the settings Windows 95 starts
with: `win32=true`, `machine=svga_s3`, `cpu=pentium_ii`, `memsize=64`
and no `win32_version` or `win32_desktop` (guest_probe.py's own rust-dos
run sets 98 SE at 640x480, so these ran by hand, with `C:\PRB\DSIZE.EXE`
in `[autoexec]`). `results-rust-dos-main-win31.txt` and
`results-rust-dos-branch-win31.txt` are `DSIZE16.EXE`'s on the same
builds with `win32_shims=win31` added. No Windows 3.1 install was at hand
to run it on (#4388).

## Results

- **A fresh Windows 95 starts at 640x480.** Every value above that
  follows the screen says so, the registry's `Resolution` is "640,480",
  and the Win16 program gets the same. rust-dos's built-in Windows 95
  gave 640x480 before #4363.
- **At each size it is set to, Windows 95 gives a program that size**
  in the screen's metrics, `GetDeviceCaps`' `HORZRES` and `VERTRES`, the
  desktop window, DirectDraw's mode, a maximized window's width and the
  registry's `Resolution`, for the Win32 and the Win16 program. The
  built-in Windows 95 now starts at 800x600 and gives that size in each
  of these but the registry (below), at 1024x768 too.
- **Booted at 800x600, Windows 95 gives the same** as when it switched
  to 800x600, in every value above that follows the screen, the work
  area and the windows' sizes included. The built-in Windows 95 gives
  the same at its start, but for the taskbar's part and the depth
  (below).
- **`HORZSIZE` and `VERTSIZE` are rounded down** on Windows 95 and 98 SE
  alike: 169x127 mm at 640x480, 211x158 at 800x600, 270x203 at
  1024x768, 304x228 at 1152x864, 338x270 at 1280x1024, and 84x63,
  169x105 and 84x52 in DirectDraw's 320x240, 640x400 and 320x200, 96
  pixels an inch; `ASPECTX`, `ASPECTY` 36 and `LOGPIXELSX`, `LOGPIXELSY`
  96 at each. rust-dos rounded to the nearest (212x159 at 800x600),
  which shows only away from 640x480; at 3ec736b37 it rounds down. The
  probe ran on the S3 ViRGE only, at 8 bits a pixel on 95 and 16 on 98
  SE; rust-dos has no 1152x864 or 1280x1024 mode on its S3 card.
- **`MM_ISOTROPIC` fits the viewport to square pixels** on Windows 95 and
  98 SE, at every size and from Win16 alike: a 1000 by 1000 window on an
  800 by 600 viewport gives 600 by 600, whichever is set first. The
  fitted extent is rounded half away from zero, and nothing keeps it
  from 0: -100 by 5 on a 1 by 2 window gives -3 by 5, 1 by 1000 on 3 by
  1 gives 1 by 0. `ScaleViewportExtEx` and `ScaleWindowExtEx` fit again
  after scaling. rust-dos took the ratio from `HORZSIZE` and `VERTSIZE`
  (601 by 600 and 1000 by 998 at 640x480), rounded half up and kept the
  extent at 1 or -1; at 3ec736b37 it gives Windows' values in each case.
- **The depth differs:** `BITSPIXEL` is 8 on the Windows 95 install, 16
  on the 98 SE one, and 32 on rust-dos, which takes it from
  `win32_depth`.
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
- The Windows 95 image is OSR2.5, as no first-release Windows 95 image
  was at hand. Windows 98 SE starts at 640x480 too, and gives the same
  values as 95 at each size but for its depth, its `GetVersion`
  (`c0000a04`), its mode list, `EnumDisplaySettings`' special modes and
  where its `CW_USEDEFAULT` windows go.
