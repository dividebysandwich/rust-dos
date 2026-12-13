# The screen while a GUI program has no window yet

This probe is for #4117. Etherlords II, on its first start after its
files were copied, spends about a minute building the caches of its
maps before it makes its first window. On the built-in Windows the DOS
prompt the game was started from stayed on the screen for that minute,
and the game seemed not to start. The probe shows what Windows 98 SE
shows in such a gap.

`nowin.c` is a program for the GUI subsystem. It logs Windows' version,
sleeps 60 s without having made a window or called anything of USER's
or GDI's, then logs the screen's size and depth and the pixel in its
middle against the desktop's colour, makes and shows a window, logs that
it did and ends. It writes `C:\NOWIN\NOWIN.TXT`. The pictures of the
screen are taken from outside while it sleeps.

`build.cmd` builds `NOWIN.EXE` with Visual Studio 2019's compiler (14.29)
in an x86 developer command prompt, without the C runtime.

## The run

Windows 98 SE (GetVersion C0000A04) ran in 86Box 6.0 on the standard
machine of [guest-probes.md](../../docs/guest-probes.md), from a copy of
an installed disk image. The program ran from the `run=` line of
`WIN.INI`:

```
rust-dos-lock shared --name guest-probe-nowin -- \
    python tools/guest_probe.py --kind windows --image w98se.img \
    --put fixtures/probe-desktop-before-window/nowin.exe='C:\NOWIN\NOWIN.EXE' \
    --run 'C:\NOWIN\NOWIN.EXE' --log 'C:\NOWIN\NOWIN.TXT' --done done \
    --out fixtures/probe-desktop-before-window/results-win98se-86box.txt
```

Its log is `results-win98se-86box.txt`, with CRLF turned into LF.
`tools/window_shot.py` took a picture of 86Box's window every 5 s from
86Box's start until it stopped (22 pictures, kept locally).

## Results

- **The desktop stays on the screen.** Every picture from the end of
  Windows' start to the end of the run shows the desktop, with its icons,
  the taskbar and the "Welcome to Windows 98" window that the first start
  of the image opens. The probe, which slept for 60 s of that time, has no
  window and no button on the taskbar, and nothing on the screen changes
  while it runs.
- The logged pixel is in the Welcome window, which covers the middle of
  the screen, so it isn't the desktop's colour there. The log shows that
  the probe ran its whole sleep, and that its window could be made and
  shown after it.

On the built-in Windows 98 SE of rust-dos main (b2c274677), with a
ToadForce, started from `[autoexec]` with `--deterministic` at 100,000
cycles, `/api/status` gave the VGA's `Text80x25Color` and the screen
showed the DOS prompt at 10, 30 and 70 s: the prompt stayed until the
probe's GetDC brought the desktop up after its sleep. With #4117's
change the desktop's 640x480 mode is on the screen from the probe's
start.
