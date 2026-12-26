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
minimized window and ShowWindowAsync are there too, and windows that answer
WM_ACTIVATE themselves, are disabled or have the capture. It logs the
messages that the window and the main window get, with `!` where another
thread sent them, and the window in front, the window thread's active
window and focus, and the window's size before the call and after 500 ms
of messages. A window that isn't the probe's has its class for a name. It
writes
`C:\SHOWOTH.TXT`. Build it with OpenWatcom:

    wcl386 -bt=nt -l=nt_win showoth.c user32.lib gdi32.lib

`results-win98se-86box.txt` is its log from Windows 98 SE in 86Box, on
`tools/guest_probe.py`'s machine with a Voodoo3 and a 640x480 desktop. All
63 cases end alike for another process and another thread.

## A minimized window restored or maximized

After its WM_SIZE a top-level window is sent WM_ACTIVATE with WA_ACTIVE,
whichever command restores it and whatever is active by then (1 to 11, 25
to 37).

- **Another thread's window** gets the focus from DefWindowProc, which
  answers that message with SetFocus. So it has none where the window
  procedure returns 0 for it (25 to 28), and a child that the procedure
  gives the focus keeps it (29 to 31).
- **The caller's own window** gets SetFocus before the message, also where
  a child had the focus already (`own 29`) and where the procedure answers
  the message itself (`own 25` to `own 28`).
- The focus makes the window its queue's active one, behind the front where
  the command is SW_SHOWNOACTIVATE (9), and in the place of another window
  of its thread that was active (32 and 33). With SW_SHOWNOACTIVATE behind,
  its thread's windows get WM_ACTIVATEAPP with TRUE. Without the focus it
  isn't active (26, 27).
- With the two threads' input queues attached, SW_SHOWNOACTIVATE brings the
  window in front (59).
- A disabled window gets the message and no focus (36 and 37).

## A window in front minimized or hidden

- SW_MINIMIZE from another thread brings the caller's window in front, also
  where another window of the window's thread, or one of a third thread,
  was active before (12, 13, 38 and 39). Of two windows of the caller's it
  is the one that was active before, though the other is over it (52). The
  window's thread has no active window and no focus then. With the caller's
  window hidden, the second window of the thread (53) or the third thread's
  (54) comes in front, or else the taskbar (40). From its own
  thread the window active before does (`own 38` and `own 39`), but of a
  thread with two windows the one on top (`own 52`).
- Its window with the capture gets WM_CANCELMODE from its own thread, just
  before that deactivates it (41).
- SW_SHOWMINIMIZED and SW_SHOWMINNOACTIVE from another thread leave the
  window in front, active and with the focus as it was (14 to 16), and so
  does SW_HIDE, which leaves the capture too (17, 18 and 42). From its own
  thread the first two take the focus away, and SW_HIDE brings another
  window in front. A window that is active behind the front stays active in
  both (55 and 56).

## ShowWindowAsync

It returns TRUE at once, for a hidden window too, and the window's thread
does as with its own ShowWindow when it next looks for messages (43 to 51).
That is also so where the window's thread is the caller, and where it
sleeps: the window stays as it was until then (50 and 51). A window that
comes in front is activated first (47).

A program in front brings back the minimized window of the one that started
it so (63). No case shows a window that isn't in front for a caller that
isn't either.

## SetWindowPos

It leaves a minimized window's size as it is (21 and 22).

## What rust-dos does

`results-rust-dos.txt` is the log of a quick build of f09a61e3a, on the
built-in Windows 98 SE with a Voodoo3. After each case it has the same
window in front, and the same active window, focus and capture, as Windows,
apart from four (#5413):

- 26: SetWindowPos has another thread's window activated by its thread. On
  Windows only DefWindowProc's SetFocus does that, so a window that answers
  WM_ACTIVATE itself isn't activated, and none is in front.
- 40: there is no taskbar, so no window is in front.
- `own 52`: the caller's window that was active before comes in front, in
  place of the one on top.
- `own 56`: the window active behind that its thread hides is no longer
  active.

SetWindowPos gives a minimized window the size it is called with (21 and
22, #3336). Some messages come in another order or with other flags; #5413
lists these.
