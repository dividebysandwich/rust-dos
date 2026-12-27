# When WM_DISPLAYCHANGE arrives, on Windows 98 SE

`dchange.c` is a Win32 program with two popup windows: one of its main
thread, and one of a second thread that runs its own messages. The main
thread changes the display's mode with DirectDraw (SetDisplayMode, then
RestoreDisplayMode) and with ChangeDisplaySettings (to the mode, then
back with NULL), to 800x600x16 on a 640x480 desktop (else 640x480x16).
Then it broadcasts with SendNotifyMessageA: WM_APP, a message of
RegisterWindowMessageA's and WM_USER + 1, then WM_APP + 1 with
PostMessageA and WM_APP + 2 with SendMessageA. Each window procedure logs
the messages it gets (but WM_NCHITTEST, WM_SETCURSOR and WM_MOUSEMOVE),
with InSendMessage and whether the main thread was inside one of those
calls then. After each call the main thread runs its messages for half a
second. A Fork in the Tale stops its intro film when it gets
WM_DISPLAYCHANGE (#3823), which made this a question.

`build.sh` builds `DCHANGE.EXE` with Open Watcom (`WATCOM` set to its
folder). `tools/guest_probe.py` ran it on Windows 98 SE in 86Box and on
rust-dos, as `C:\DCHANGE.EXE` with its log `C:\DCHANGE.TXT`:
`results-win98se-86box.txt` is Windows 98 SE's log and
`results-rust-dos-branch.txt` the log of #3830 at 3e9f0810d. On
rust-dos's main (a2843f360) both windows got every WM_DISPLAYCHANGE and
every SendNotifyMessageA's message after the call returned, as posted
messages, and the broadcasts from WM_USER to 0xBFFF reached both
windows. With #3830 the calling thread's window gets them within the
call, the other thread's after it, and the private-range broadcasts
reach no window. Where Windows 98 SE gave RestoreDisplayMode's
message to the other thread's window while the main thread was still
inside the call, the branch gives it after the call returned.

What Windows 98 SE does:

- **SetDisplayMode and RestoreDisplayMode send WM_DISPLAYCHANGE before
  they return,** to the calling thread's window after its
  WM_WINDOWPOSCHANGED and WM_SIZE, with InSendMessage 0. The other
  thread's window got it with InSendMessage 1, after SetDisplayMode
  returned and while the main thread was still inside
  RestoreDisplayMode: as SendNotifyMessageA does, the other thread
  taking it when it next ran.
- **ChangeDisplaySettings sends it to the calling thread's window
  before it returns,** and the other thread's window gets it after the
  call returned, with InSendMessage 1: as SendNotifyMessageA does.
- **SendNotifyMessageA to HWND_BROADCAST** sent the registered message
  to the calling thread's window before it returned, with InSendMessage
  0, and to the other thread's window after, with InSendMessage 1.
- **A broadcast of a message from WM_USER to 0xBFFF reaches no window,**
  with SendNotifyMessageA, PostMessageA and SendMessageA alike: the
  probe tried WM_USER + 1, WM_APP, WM_APP + 1 and WM_APP + 2. Each
  returned 1.
- wParam is the new mode's bits a pixel and lParam its width and height.
