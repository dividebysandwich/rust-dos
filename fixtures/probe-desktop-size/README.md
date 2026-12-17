# The desktop's size on Windows 95

This probe was for #4363, which starts the built-in Windows 95 at an
800x600 desktop, as 98 and 98 SE start. Das Geheimnis der Ringe's
launcher opens an 800x600 window and doesn't change the screen's size,
so on a 640x480 desktop it shows only its top left part. The probe asks
Windows 95 what a program sees of the desktop's size on a fresh install,
and after the screen is set to 800x600.

`dsize.c` writes to `C:\PRB\PRB.TXT`, once at its start and once after
`ChangeDisplaySettings` to 800x600 with `CDS_UPDATEREGISTRY`, each line
prefixed with the stage:

- `GetSystemMetrics` for the screen, a full-screen window's client area,
  a maximized window and the largest window size;
- `SPI_GETWORKAREA`, and `GetDeviceCaps`' `HORZRES`, `VERTRES` and
  `BITSPIXEL` for the screen;
- `EnumDisplaySettings(NULL, ENUM_REGISTRY_SETTINGS)`: the result and
  the size and depth it gives;
- `Resolution` and `BitsPerPixel` of `HKEY_CURRENT_CONFIG\Display\Settings`,
  and `Resolution` of `HKEY_LOCAL_MACHINE\Config\0001\Display\Settings`;
- the rectangle of a `CW_USEDEFAULT` overlapped window, and of the same
  window maximized;
- what `dsize16.c`, a Win16 program it starts with `WinExec`, writes:
  its `GetVersion`, the screen's and a full-screen window's size,
  `GetDeviceCaps`, and a `CW_USEDEFAULT` window and the same maximized;
- `done` at the end.

`build.sh` builds `DSIZE.EXE` with MinGW-w64's i686 compiler, without
the C library, with subsystem and OS version 4.0, and `DSIZE16.EXE` with
Open Watcom, marked for Windows 3.10.

## The runs

`results-win95-osr25-86box.txt` is its log from Windows 95 OSR2.5 (the
typical setup, with Internet Explorer 4.0), installed
from its CD on the standard machine of
[guest-probes.md](../../docs/guest-probes.md), S3 ViRGE, with nothing set
after the setup, with CRLF turned into LF:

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

## Results

- **A fresh Windows 95 starts at 640x480.** The screen, `GetDeviceCaps`
  and both registry keys' `Resolution` ("640,480") say so, and the Win16
  program gets the same screen. rust-dos's built-in Windows 95 gave
  640x480 before #4363.
- **At 800x600, Windows 95 gives a program 800x600** everywhere: the
  screen's metrics, `GetDeviceCaps`, `Resolution` ("800,600" in both
  keys) and a maximized window's width (-4 to 804), for the Win32 and the
  Win16 program. rust-dos's built-in Windows 95 now starts there: with
  #4363 it gives these values from the start.
- **The taskbar comes off the work area** on Windows 95 (`SPI_GETWORKAREA`
  bottom 452 at 640x480, 572 at 800x600), and so off a full-screen
  window's height and a maximized window's. The built-in Windows has no
  taskbar, and its work area is the whole screen, at either size.
- **`EnumDisplaySettings` with `ENUM_REGISTRY_SETTINGS`** returns TRUE
  on Windows 95 but leaves the DEVMODE's size and depth as garbage
  (17280x4294951332, 16384 bits, both times). The built-in Windows gives
  the desktop's size and depth.
- **The registry follows `CDS_UPDATEREGISTRY`** on Windows 95; on
  rust-dos before #4363 the `Resolution` value stayed "640,480" after the
  change to 800x600.
- `GetVersion` is `c0000004` on both, 4.0 with the high bit for Windows
  95; the Win16 program's is `070a5f03` on Windows 95 (DOS 7.10) and
  `05005f03` on rust-dos (DOS 5.0).
- Windows 95 is the only version this probe ran on: the image is OSR2.5,
  as no first-release Windows 95 image was at hand.
