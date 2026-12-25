# Windows' screen while a Voodoo3's Glide is open

Game, Net & Match! places its pointer by GetSystemMetrics' screen size. With
its Glide renderer on a Voodoo3 and an 800x600 desktop, the pointer has to
reach the whole of Glide's 640x480. `glscreen.c` opens 3dfx's Glide 2 on its
window, without a window and in a larger mode, and logs the screen's size and
what its windows are sent. Then a copy of it gives the foreground away with
Glide open and returns from WinMain without closing it, and two more copies
open Glide, to end by returning from WinMain and by TerminateProcess. It
writes `C:\GLSCREEN.TXT`.

`glmore.c` goes on with windows of other places and styles, a child window,
no valid window, another window in front, small modes, opens over an open
display, grGlideShutdown, ChangeDisplaySettings and grSstControl while Glide
is open, desktops of 8 and 32 bits, and Glide 3. It writes `C:\GLMORE.TXT`.
Both load 3dfx's DLLs themselves. Build them with OpenWatcom:

    wcl386 -bt=nt -l=nt_win glscreen.c user32.lib gdi32.lib
    wcl386 -bt=nt -l=nt_win glmore.c user32.lib gdi32.lib

`results-win98se-voodoo3-86box.txt` and
`results-more-win98se-voodoo3-86box.txt` are Windows 98 SE's logs, with
3dfx's driver in 86Box, on `tools/guest_probe.py`'s machine with
`Video.gfxcard=voodoo3_3k_pci`:

- While Glide is open, GetSystemMetrics, GetDeviceCaps, the desktop window
  and EnumDisplaySettings give Glide's mode, of 16 bits, and the cursor
  reaches all of it.
- grSstWinOpen first brings the window it is given, or the foreground window
  for 0, to the front as a topmost window that covers the desktop. A
  maximized window is restored, a hidden one shown. Then the mode is set, and
  the window gets WM_SIZE for its size. The metrics are the mode's by then,
  and ClipCursor's rectangle is the whole new screen. Then every top-level
  window gets WM_DISPLAYCHANGE, unless the desktop had this mode, before the
  call returns.
- grSstWinOpen returns 0 for a child window and for a handle that is no
  window.
- grSstWinClose gives the desktop's mode back and sends the two messages in
  the same order, WM_DISPLAYCHANGE also after an 800x600 mode on the 800x600
  desktop. grGlideShutdown without a close does the same. The window that
  Glide made 640x480 is then as large as the desktop, whatever size it had
  before; the one that it made 1024x768 stays so. It isn't topmost any more.
- A second grSstWinOpen on the same window sends nothing in the same mode.
  In another mode it resizes the window and sends WM_DISPLAYCHANGE once,
  without the desktop's mode in between.
- Glide 3 does the same as Glide 2, and so does a desktop of 8 or 32 bits.
- 320x240 is the screen's size too, 400x256 fails, and 400x300 gives a mode
  of 1600x1200.
- grSstControl and Glide 3's GR_PASSTHRU change neither mode nor windows.
- ChangeDisplaySettings while Glide is open sets its mode, resizes Glide's
  window, and that mode is the desktop's afterwards.
- When another program's window comes to the front, the display stays in
  Glide's mode, and Glide's window is minimized.
- When a program ends without grSstWinClose, the display stays in Glide's
  mode: the first copy ended so, with its window minimized. The two copies
  after it got no mode of their own, and the log has neither what their
  grSstWinOpen returned nor their end, so it doesn't show what
  TerminateProcess does with Glide open. ChangeDisplaySettings gave the
  desktop's mode back in the end.

rust-dos does the first six, with these differences, some of them in
#5360:

- It shows 320x200 to 400x300 doubled, and the screen has the doubled size.
- grSstControl and GR_PASSTHRU give the desktop's mode back until Glide takes
  the display again, on purpose (`display::give_back`).
- A mode set with ChangeDisplaySettings waits until Glide closes.
- Another program's window coming to the front doesn't minimize Glide's.
- When the program ends, the desktop's mode comes back, so that the player
  gets a usable desktop.
