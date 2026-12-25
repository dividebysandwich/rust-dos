# ShowWindow on another thread's window

GTA 2 minimizes itself for its Options and starts its Manager. When the
player clicks GTA2 there, the Manager calls SetForegroundWindow and
ShowWindow(SW_SHOWNORMAL) on the game's window, and the game goes on when
that window gets WM_SETFOCUS (#4237).

`showoth.c` makes a window in another process, then in another thread of
its own process, and calls ShowWindow on it from the main thread: minimized
and brought to the front first, minimized behind the main window, in front,
behind and hidden, each with the commands that apply. In a third round
(`own`) the window's own thread makes the same calls. SetWindowPos on a
minimized window is there too. It logs the messages that the window and the
main window get, with `!` where another thread sent them, and the window in
front, the window thread's active window and focus, and the window's size
before and after. It writes `C:\SHOWOTH.TXT`. Build it with OpenWatcom:

    wcl386 -bt=nt -l=nt_win showoth.c user32.lib gdi32.lib

`results-win98se-86box.txt` is its log from Windows 98 SE in 86Box, on
`tools/guest_probe.py`'s machine with a Voodoo3 and a 640x480 desktop. The
cases end alike for another process and another thread:

- A minimized window that is restored or maximized has the focus afterwards
  (1 to 8, 10 and 11), with WM_ACTIVATE and WM_SETFOCUS after its WM_SIZE,
  before ShowWindow returns. The window itself gets it, also where its child
  had the focus before it was minimized (3).
- SW_SHOWNOACTIVATE leaves it behind the main window, and still makes it its
  thread's active window with the focus (9).
- SW_MINIMIZE of the window in front brings the main window in front, and
  the window's thread has no active window and no focus then (12 and 13).
- SW_SHOWMINIMIZED and SW_SHOWMINNOACTIVE leave the window in front, active
  and with the focus as it was (14 to 16), and so does SW_HIDE (17 and 18).
- SetWindowPos leaves a minimized window's size as it is (21 and 22).

When the window's own thread calls ShowWindow, SW_SHOWMINIMIZED and
SW_SHOWMINNOACTIVE take the focus away, and SW_HIDE brings another window in
front.

rust-dos does all but the last of these, SetWindowPos (#3336). It differs in
when the messages come: another thread's window gets its WM_SETFOCUS when
its thread next looks for messages, which can be after ShowWindow has
returned, and without the second WM_ACTIVATE.
