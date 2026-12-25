# Windows' screen while a Voodoo3's Glide 2 is open

Game, Net & Match! places its pointer by GetSystemMetrics' screen size. With
its Glide renderer on a Voodoo3 and an 800x600 desktop, the pointer has to
reach the whole of Glide's 640x480. `glscreen.c` (GLSCREEN.EXE, built by
`build.sh`) opens 3dfx's Glide 2 on its window, without a window and in a
larger mode, and logs the screen's size and what its windows are sent. Then a
copy of it gives the foreground away with Glide open and returns from
WinMain without closing it, and two more copies open Glide, to end by
returning from WinMain and by TerminateProcess. It loads `glide2x.dll` itself
and writes `C:\GLSCREEN.TXT`.

`results-win98se-voodoo3-86box.txt` is Windows 98 SE's log, with 3dfx's
driver in 86Box, on `tools/guest_probe.py`'s machine with
`Video.gfxcard=voodoo3_3k_pci`:

- While Glide is open, GetSystemMetrics, GetDeviceCaps, the desktop window
  and EnumDisplaySettings give Glide's mode, and the cursor reaches all of
  it.
- In grSstWinOpen the window it is given, or the foreground window for 0,
  gets WM_SIZE for the mode's size. The metrics are the mode's by then, and
  ClipCursor's rectangle is the whole new screen. Then every top-level window
  gets WM_DISPLAYCHANGE, before the call returns.
- grSstWinClose gives the desktop's mode back and sends the two messages in
  the same order, WM_DISPLAYCHANGE also after an 800x600 mode on the 800x600
  desktop. The window that Glide made 640x480 is then as large as the
  desktop; the one that it made 1024x768 stays so.
- The window's own size doesn't come back. The 1024x768 window that Glide
  opened 640x480 on (`open 640x480, then 800x600 without a close`) first got
  WM_SIZE for the desktop's 800x600, then for 640x480. It was 800x600 once
  that mode ended, and stayed so.
- When another program's window comes to the front, the display stays in
  Glide's mode, and Glide's window is minimized.
- When a program ends without grSstWinClose, the display stays in Glide's
  mode: the first copy ended so, with its window minimized. The two copies
  after it got no mode of their own, and the log has neither what their
  grSstWinOpen returned nor their end, so it doesn't show what
  TerminateProcess does with Glide open. ChangeDisplaySettings gave the
  desktop's mode back in the end.

rust-dos does the first four, but for the WM_SIZE for the desktop's size that
a window of another size gets first. It gives the desktop's mode back when
the program ends, as it did before, so that the player gets a usable desktop.
