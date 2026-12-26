# Which windows a Win16 program's broadcasts reach

On Windows 98 SE a Win32 program's SendMessageA, PostMessageA and
SendNotifyMessageA to HWND_BROADCAST give a message from WM_USER to
0xBFFF to no window (`fixtures/probe-display-change-sent`). The
launcher that Civilization II Multiplayer Gold's IVI_95NT.EXE starts
is a Win16 program that broadcasts WM_USER with SendMessage, which
rust-dos's 16-bit USER hands on to SendMessageA. The question is
whether a Win16 program's broadcasts of private messages reach the
windows.

`wbcast.c` starts a second copy of itself (`WBCAST.EXE recv`), another
Win16 task, and `W32RECV.EXE` (`w32recv.c`), a Win32 program. Each
makes a top-level window and logs the messages it gets to a file of its
own. Once both windows are there, `WBCAST.EXE` makes its own window and
broadcasts WM_USER+1 with SendMessage, WM_USER+2 with PostMessage and a
message from RegisterWindowMessage with SendMessage, to HWND_BROADCAST
(FFFFh). It logs what each call returned and which messages its window
got, waits for the other two to end, and copies their logs into its
own.

`build.sh` builds `WBCAST.EXE` with Open Watcom (`WATCOM` set to its
folder), marks it for Windows 3.10, and builds `W32RECV.EXE`.
`tools/guest_probe.py` ran them on Windows 98 SE in 86Box as
`C:\WBCAST.EXE` and `C:\W32RECV.EXE`, with the log `C:\WBCAST.TXT`:
`results-win98se-86box.txt` is that log.

What Windows 98 SE does:

- The private messages, WM_USER+1 and WM_USER+2, reach the windows of
  both Win16 tasks and not the Win32 program's window. The sender's
  own window gets the WM_USER+1 of SendMessage inside the call, the
  other task's window with InSendMessage 1; the WM_USER+2 of
  PostMessage comes when each task next takes messages.
- The registered message reaches all three windows.
- Each call returns 1.

A Win32 program's broadcasts of private messages reach no window, its
own included (`fixtures/probe-display-change-sent`).

`results-rust-dos-branch.txt` is the log of the same run on rust-dos's
built-in Windows 98 SE with #3834 at 96a5f7f1d. Apart from the
handles WinExec returned, it is the same as Windows 98 SE's.
