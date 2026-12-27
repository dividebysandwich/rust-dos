# The screen while a GUI program has no window yet

This probe is for #4117. Etherlords II, on its first start after its
files were copied, spends about a minute building the caches of its
maps before it makes its first window. On the built-in Windows the DOS
prompt the game was started from stayed on the screen for that minute,
and the game seemed not to start. The probe shows what Windows 98 SE
has on the screen while a program for the GUI subsystem runs and no
window is shown.

The built-in Windows starts when DOS starts a Windows program, and ends
with the last one: each such start stands for Windows starting with
that program (`src/win32/boot.rs`). So the probe runs as Windows 98's
shell, SYSTEM.INI's `shell=` line, in place of Explorer: it is the only
program Windows starts, and nothing else shows a window. Microsoft's
Win32 documentation says what is on the screen then ("About Windows",
section "Desktop Window",
https://learn.microsoft.com/en-us/windows/win32/winmsg/about-windows):
"When you start the system, it automatically creates the desktop
window. The desktop window is a system-defined window that paints the
background of the screen and serves as the base for all windows
displayed by all applications."

`nowin.c` is a program for the GUI subsystem. Its main thread sleeps
60 s without making a window, then makes and shows one, and the program
ends. A second thread, which makes no window either, logs every 5 s of
the sleep the display mode (EnumDisplaySettings), the pixel near the
screen's top right corner against the desktop's colour (GetPixel,
GetSysColor(COLOR_DESKTOP)) and the visible top-level windows
(EnumWindows), those of the probe's process among them. It does the
same once its window shows. It writes `C:\NOWIN\NOWIN.TXT`. A second
copy started from WIN.INI's `run=` line, which the script sets, ends at
once (a named mutex).

`build.cmd` builds `NOWIN.EXE` with Visual Studio 2019's compiler (14.29)
in an x86 developer command prompt, without the C runtime.

## The run

Windows 98 SE (GetVersion C0000A04) ran in 86Box 6.0 on the standard
machine of [guest-probes.md](../../docs/guest-probes.md), from a copy of
an installed disk image, with the image's own `SYSTEM.INI` changed only
in its `shell=` line, from `Explorer.exe` to `C:\NOWIN\NOWIN.EXE`:

```
rust-dos-lock shared --name guest-probe-nowin -- \
    python tools/guest_probe.py --kind windows --image w98se.img \
    --put fixtures/probe-desktop-before-window/nowin.exe='C:\NOWIN\NOWIN.EXE' \
    --put SYSTEM.INI='C:\WINDOWS\SYSTEM.INI' \
    --run 'C:\NOWIN\NOWIN.EXE' --log 'C:\NOWIN\NOWIN.TXT' --done done \
    --out fixtures/probe-desktop-before-window/results-win98se-86box.txt
```

Its log is `results-win98se-86box.txt`, with CRLF turned into LF.

## Results

- **The desktop is on the screen while no window is.** At each of the 11
  readings of the sleep, the display was in Windows' 640x480 mode at 8
  bits a pixel (the standard machine's S3 ViRGE with the image's
  settings), the pixel was the desktop's colour (808000, the default
  teal), and no window was visible. Pictures of 86Box's window, taken
  every 5 s with `tools/window_shot.py` and kept locally, show the plain
  teal screen with the mouse pointer for the whole sleep.
- Once the probe's window shows, it is the one visible window, and the
  pixel in it is its background's.

On the built-in Windows 98 SE of rust-dos main (b2c274677), the session's
GUI program left the VGA's text mode, and the DOS prompt, on the screen
until something brought the desktop up: a window shown, or a call that
draws on the screen, such as the probe's GetPixel.
