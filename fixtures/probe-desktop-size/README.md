# The desktop's size on Windows 95

This probe was for #4363, which starts the built-in Windows 95 at an
800x600 desktop, as 98 and 98 SE start. Das Geheimnis der Ringe's
launcher opens an 800x600 window and doesn't change the screen's size,
so on a 640x480 desktop it shows only its top left part. The probe asks
Windows 95 what a program sees of the desktop's size on a fresh install,
and after the screen is set to 800x600.

`dsize.c` writes to `C:\PRB\PRB.TXT`, at its start and after
`ChangeDisplaySettings` with `CDS_UPDATEREGISTRY` to 800x600, 1024x768,
1152x864, 1280x1024, 800x600 at 16, 24 and 32 bits a pixel and back to
800x600 at 8, each line prefixed with the stage:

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
- `MM_ISOTROPIC` on a screen DC: eighteen window extents, each with a
  viewport extent set after it: wide, tall, negative on either axis or
  in the window, fractional, and ties that are exact in floating point
  (2.5) and ties that aren't (7.5 as 5 * 3 / 2);
- a viewport fitted to 0 (1 by 1000 on a 3 by 1 window, 1000 by 1 on 1
  by 3): `LPtoDP` and `DPtoLP` on it, the same window extent set again
  and another one; and one with window and viewport origins and a
  window extent of -1;
- the extents after `SetMapMode(MM_ISOTROPIC)`, then a viewport set
  before the window, windows set after it that are square and that
  aren't, `ScaleViewportExtEx` and `ScaleWindowExtEx` with results that
  a fit undoes and that need rounding, each with what it returns; the
  extents `MM_ANISOTROPIC` and `MM_TEXT` start with;
- in `MM_ANISOTROPIC`, where no fit follows, scaling to 2.5, -1.5 and
  4.67 and to 0 on one axis and on both;
- `LPtoDP` of five points along y with a window y extent of 1 and -1,
  window and viewport y origins of 0 and 20 and 0 and 5, on a viewport
  fitted to 0 and on a 1 by 1 viewport;
- `Resolution` and `BitsPerPixel` of `HKEY_CURRENT_CONFIG\Display\Settings`,
  and `Resolution` of `HKEY_LOCAL_MACHINE\Config\0001\Display\Settings`;
- the rectangle of a `CW_USEDEFAULT` overlapped window, and of the same
  window maximized;
- what `dsize16.c`, a Win16 program it starts with `WinExec`, writes:
  its `GetVersion`, the screen's and a full-screen window's size,
  `GetDeviceCaps` as above without `BITSPIXEL`, the desktop window, the
  eighteen `MM_ISOTROPIC` cases, and a `CW_USEDEFAULT` window and the
  same maximized;
- once, after the start: the display modes, `EnumDisplaySettings` from
  mode 0 on, with `dmSize` 148;
- at the end: `GetDeviceCaps`' `HORZRES`, `VERTRES`, `HORZSIZE` and
  `VERTSIZE` while DirectDraw holds 320x240, 640x400 and 320x200 at 8
  bits, set with `SetDisplayMode` in exclusive full-screen mode;
- `done` at the end.

With a file `C:\PRB\DEPTH24.TXT`, `DSIZE.EXE` instead sets 800x600 at
24 bits with `CDS_UPDATEREGISTRY`, which Windows 95 takes only at its
next start, deletes the file and stops (WIN.INI's `run=` line passes no
arguments).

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

Each of these copies of the Windows 95 install was then booted again
from the copy a first run kept (`guest_probe.py --keep --work DIR`, then
`--image DIR/disk.img`):

- `results-win95-osr25-boot800-86box.txt`: the copy a run left at
  800x600 (its last change, kept in the registry), so Windows 95 started
  at 800x600 rather than switching to it. This run predates the probe's
  cases from the 0 extents on.
- `results-win95-osr25-boot800x24-86box.txt`: the copy a run with
  `DEPTH24.TXT` left at 800x600 and 24 bits.
- `results-win95-osr25-trio64-86box.txt`: the install with the card
  changed to an S3 Trio64 (`--set Video.gfxcard=s3_trio64_pci`), the
  chip of rust-dos's `machine=svga_s3`. Windows 95 found it at the first
  start and installed its own Trio64 driver from `C:\WIN95`, so that
  run wrote no log; the second start ran the probe on that driver (its
  mode list is the Trio64's). This run predates the probe's cases from
  the inexact ties on, and the depth changes need a restart on it.

`results-wfw311-vga-86box.txt` and `results-wfw311-stealth64-86box.txt`
are `DSIZE16.EXE`'s logs on Windows for Workgroups 3.11 (on MS-DOS
6.22), installed earlier on another machine for other probes, run on the
standard DOS machine as `WIN C:\PRB\DSIZE16.EXE C:\PRB\PRB.TXT` in
AUTOEXEC.BAT (`--kind dos`). It isn't a fresh install, so it shows
nothing of Windows 3.1's starting screen; its GDI and the drivers' values
at a given size don't depend on that. The copies had AUTOEXEC.BAT's line
that runs `A:\GO.BAT` taken out, as it stops at "Not ready reading drive
A". The first ran Windows 3.1's own `vga.drv`, as the image is set, on
the S3 ViRGE at 640x480; the second Diamond's Stealth 64 VRAM driver
1.33 at 800x600 and 256 colors, as Diamond's setup had left it in
SYSTEM.INI (`display.drv=stlth64.drv`, `386grabber=stlth64.3gr`,
`display=vstlth64.386`), on 86Box's Diamond Stealth 64 VRAM
(`stealth64v_pci`).

`results-rust-dos-main.txt` and `results-rust-dos-branch.txt` are its logs
on rust-dos's built-in Windows 95, Windows builds of main at c3edb6580 and
of #4363 at b65620af6, with the settings Windows 95 starts with:
`builtin_windows=true`, `machine=svga_s3`, `cpu=pentium_ii`, `memsize=64`
and no `windows_version` or `windows_resolution` (guest_probe.py's own
rust-dos run sets 98 SE at 640x480, so these ran by hand, with
`C:\PRB\DSIZE.EXE` in `[autoexec]`). `results-rust-dos-main-win31.txt` and
`results-rust-dos-branch-win31.txt` are `DSIZE16.EXE`'s on the same builds
with `windows_shims=win31` added.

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
  the same at its start, but for the taskbar's part, the depth and
  `LPtoDP` (below).
- **`HORZSIZE` and `VERTSIZE` are rounded down** on Windows 95 and 98 SE
  alike: 169x127 mm at 640x480, 211x158 at 800x600, 270x203 at
  1024x768, 304x228 at 1152x864 (95; 98 SE refused that mode and stayed
  at 1024x768), 338x270 at 1280x1024, and 84x63, 169x105 and 84x52 in
  DirectDraw's 320x240, 640x400 and 320x200, 96 pixels an inch;
  `ASPECTX`, `ASPECTY` 36 and `LOGPIXELSX`, `LOGPIXELSY` 96 at each. The
  same on the S3 ViRGE and the S3 Trio64 drivers on 95, at 8, 16 and 24
  bits on 98 SE, and at 24 bits on 95 booted so. rust-dos rounded to the
  nearest (212x159 at 800x600), which shows only away from 640x480; now
  it rounds down. rust-dos has no 1152x864 or 1280x1024 mode on its S3
  card.
- **On Windows for Workgroups 3.11 the driver gives its own
  millimeters:** 208x156 from `vga.drv` at 640x480, and 195x135 with
  `ASPECTX`, `ASPECTY` 10 from the Stealth 64 driver at 800x600, 96
  pixels an inch both. rust-dos under `windows_shims=win31` gives Windows
  95's values, 169x127 at 640x480 on main too.
- **`MM_ISOTROPIC` fits the viewport to square pixels** on Windows 95,
  98 SE and Windows for Workgroups 3.11, at every size, on every driver
  and from Win16 alike: the longer axis takes |viewport y| * |window x| /
  |window y| (or the other way round), keeping its sign, rounded half
  away from zero, ties that floating point misses included, and nothing
  keeps it from 0: -100 by 5 on a 1 by 2 window gives -3 by 5, 14 by 5
  on 3 by 2 8 by 5, 1 by 1000 on 3 by 1 1 by 0. `SetMapMode` starts it
  at a window of 254 by -254 on a viewport of 96 by 96. Setting the
  window refits the viewport, so it only shrinks (600 by 600, then 600
  by 300 for a 1000 by 500 window, then 300 by 300 for 1000 by 1000
  again), but setting the window to the extent it has does nothing.
  Both scale calls refit after scaling. rust-dos took the ratio from
  `HORZSIZE` and `VERTSIZE` (601 by 600 and 1000 by 998 at 640x480),
  rounded half up in floating point, kept the extent at 1 or -1 and
  refit on the same window; now it gives Windows' values in each case.
- **Scaling rounds half away from zero:** 5 by -5 halved is 3 by -3,
  2000/3 is 667, and a result of 0 on either axis leaves the extents as
  they were, returning TRUE. rust-dos truncated and returned FALSE for
  a 0.
- **On a viewport extent of 0** `DPtoLP` returns TRUE and gives 32767
  along that axis, or -32768 where the point's offset from the viewport
  origin times the window extent is negative, with no window origin
  added. rust-dos returned FALSE; now it gives these.
- **`LPtoDP` is one lower where the window and viewport extents have
  opposite signs** on Windows 95 and 98 SE: y 5 maps to -6 on a 1 by -1
  window over a 1 by 1 viewport, 0 to -1, and an axis fitted to 0 maps
  to the viewport origin less 1 with a window extent of -1 (to the
  origin with 1). rust-dos maps to -5 and 0, on main too.
- **Win16 programs' full screen is one caption lower:** Windows 95 and
  98 SE give `SM_CYFULLSCREEN` 432 at 640x480 and 552 at 800x600 to a
  Win16 program, 433 and 553 to a Win32 one; Windows for Workgroups 3.11
  460 and 580, the screen less a caption of 20, with no taskbar. rust-dos
  gave a Win16 program the Win32 value; now one less.
- **The depth differs:** `BITSPIXEL` is 8 on the Windows 95 install, 16 on
  the 98 SE one, and 32 on rust-dos, which takes it from
  `windows_color_depth`. A depth change on Windows 95 returns 1 and waits
  for a restart; 98 SE makes it at once.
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
  values as 95 at each size it reached but for its depth, its `GetVersion`
  (`c0000a04`), its mode list, `EnumDisplaySettings`' special modes and
  where its `CW_USEDEFAULT` windows go.
