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

`glmin.c` closes Glide 2 while its window is minimized, hidden, maximized or
behind another one, shows the window again, and opens Glide on a minimized
window. Cases 22 to 29 do the main ones with Glide 3. GTA 2 minimizes itself
and closes Glide for its Options. It writes `C:\GLMIN.TXT`.

All three load 3dfx's DLLs themselves. Build them with OpenWatcom:

    wcl386 -bt=nt -l=nt_win glscreen.c user32.lib gdi32.lib
    wcl386 -bt=nt -l=nt_win glmore.c user32.lib gdi32.lib
    wcl386 -bt=nt -l=nt_win glmin.c user32.lib gdi32.lib

`results-win98se-voodoo3-86box.txt`,
`results-more-win98se-voodoo3-86box.txt` and
`results-min-win98se-voodoo3-86box.txt` are Windows 98 SE's logs, with
3dfx's driver in 86Box, on `tools/guest_probe.py`'s machine with
`Video.gfxcard=voodoo3_3k_pci`. `results-min-rust-dos.txt` is rust-dos's log
of `glmin.c` on its built-in Windows with a Voodoo3 (build of bee73262f).
The logs show:

- While Glide is open, GetSystemMetrics, GetDeviceCaps, the desktop window
  and EnumDisplaySettings give Glide's mode, of 16 bits, and the cursor
  reaches all of it.
- grSstWinOpen first makes the window it is given, or the foreground window
  for 0, a topmost window that covers the desktop, shows it if it was hidden
  and brings it to the front. A maximized window is restored to its own size
  instead. Then the mode is set, and the window gets WM_SIZE for its size.
  The metrics are the mode's by then, and ClipCursor's rectangle is the whole
  screen, also when the desktop had this mode. Then every top-level window
  gets WM_DISPLAYCHANGE, unless the desktop had this mode, before the call
  returns.
- grSstWinOpen returns 0 for a child window and for a handle that is no
  window.
- grSstWinClose gives the desktop's mode back and sends the two messages in
  the same order, WM_DISPLAYCHANGE also after an 800x600 mode on the 800x600
  desktop. grGlideShutdown without a close gives the mode back too, with
  WM_DISPLAYCHANGE and a window of the desktop's size. That session logged
  no WM_SIZE and no size in between. The window that Glide made 640x480 is
  as large as the desktop afterwards, whatever size it had before; the one
  that it made 1024x768 stays so. It isn't topmost any more.
- A second grSstWinOpen on the same window sends nothing in the same mode.
  In another mode it resizes the window and sends WM_DISPLAYCHANGE once,
  without the desktop's mode in between.
- Glide 3 does the same as Glide 2 for a 640x480 open and close, the only one
  tried, and so does Glide 2 on a desktop of 8 or 32 bits.
- 320x240 is the screen's size too, and 400x256 fails. The line of 400x300 is
  1600x1200's: the program gives the number of that mode.
- The program's other window is moved by a few pixels when the mode changes.
  After a mode larger than the one before, Glide's window gets one more
  WM_ACTIVATEAPP.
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

- A window minimized while Glide 2 or 3 is open keeps its minimized place
  and size when Glide closes, by grSstWinClose or grGlideShutdown, after
  smaller and larger modes, and is still minimized. Glide does ask Windows
  to resize it (WM_WINDOWPOSCHANGING with the desktop's size), and Windows
  doesn't. Its normal place stays Glide's mode at 0,0, and it is restored
  to that. A second grSstWinOpen leaves it minimized too.
- After 1024x768 the window is as large as the 800x600 desktop, whether it
  is in front, hidden or behind another one (cases 13, 18, 20 and 25 to 27).
  In `glscreen.c` and `glmore.c` it kept 1024x768. There it got one more
  WM_ACTIVATEAPP as Glide opened, which it didn't in `glmin.c`.
- A maximized window is resized while Glide closes, and then restored: it
  ends at Glide's 640x480, not maximized.
- grSstWinOpen on a minimized window sets the mode and leaves the window
  minimized.

rust-dos does the first six, and what is said of a minimized window when
Glide closes, with these differences. #5360 has them,
but for those on purpose, and the cases that weren't tried.

- A maximized window stays maximized when Glide closes, at the desktop's
  size, and grSstWinOpen restores a window that was minimized before it.
- After a mode larger than the desktop, the window always keeps its size, as
  in `glscreen.c`.
- A minimized window is a caption at the bottom left of Glide's mode, since
  there is no taskbar, and stays there on a larger desktop. When Glide
  closes, and at a second grSstWinOpen, its WM_WINDOWPOSCHANGING has
  SWP_NOSIZE and SWP_NOMOVE, which Windows' first one doesn't, and it
  doesn't get the WM_MOVE that Windows sends it.
- It shows 320x200 to 400x300 doubled, and the screen has the doubled size.
- Other windows aren't moved, and the additional WM_ACTIVATEAPP doesn't come.
- grSstControl and GR_PASSTHRU give the desktop's mode back until Glide takes
  the display again, on purpose (`display::give_back`).
- A mode set with ChangeDisplaySettings waits until Glide closes.
- Another program's window coming to the front doesn't minimize Glide's.
- When the program ends, the desktop's mode comes back, on purpose, so that
  the player gets a usable desktop.
- A window of another process, or none in front, is taken as no window. The
  display opens, and no window is changed.
