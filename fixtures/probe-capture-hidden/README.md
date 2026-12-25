# A window with the capture that hides

Does a window that has the mouse's capture keep it when it is hidden? The
buttons of Dare to Dream (1993), a Visual Basic program, are pictures: the
pressed one hides itself, and the click comes with the button's release.
On rust-dos hiding a window took the capture, so the release went
elsewhere and the buttons did nothing.

## The programs

`caphid32.c` is a Win32 program and `caphid16.c` a Win16 one. Both include
`caphide.h`. A child of the window "frame", or the second top-level window
"top", takes the capture, once as the mouse's button goes down on it and
once with SetCapture alone. Then the program does one of 17 things, moves
the mouse off the window, lets the button go and takes the messages. It
writes three lines for each to `C:\PRB\CAPHID32.TXT` or `CAPHID16.TXT`: the
button, what was done, and which window got which message, with what
GetCapture and GetActiveWindow gave before, right after, once the messages
were taken, and at the end.

`nextwin.c` is a Win32 program about what becomes active as the active
window A goes: with 44 arrangements of other windows it hides A with
ShowWindow or SetWindowPos, destroys it or minimizes it. Then it does the
same with a capture in A's child, in a popup that A owns and in a dialog,
and hides a combo box, or closes its list, with the mouse's button held. It
logs to `C:\PRB\NEXTWIN.TXT`.

`build.cmd` builds the Win32 programs with the Visual Studio 2019 Build
Tools, `build.sh` the Win16 one with Open Watcom.

## Where it ran

- **Windows 98 SE** (English) on 86Box 6.0, the standard machine of
  `tools/guest_probe.py`: `results-win98se-86box-32.txt`, `-16.txt` and
  `-nextwin.txt`.
- **rust-dos** with the fix: `results-rust-dos-branch-32.txt`, `-16.txt`
  and `-nextwin.txt`.

## What Windows 98 SE does

- A window that is hidden keeps the capture, with the button down or not,
  hidden by ShowWindow or by SetWindowPos, a child or a top-level window.
  A child also keeps it when SetWindowPos hides its parent or ShowWindow
  minimizes it. With the button held, the window gets the move and the
  button's release.
- ShowWindow(SW_HIDE) that leaves the program with no active window sends
  WM_CANCELMODE to the window with the capture, and DefWindowProc lets the
  capture go. SetWindowPos(SWP_HIDEWINDOW) of the same window doesn't.
- EnableWindow(FALSE) of the window takes its capture, through
  WM_CANCELMODE. EnableWindow(FALSE) of its parent sends the parent the
  message, and the capture stays.
- DestroyWindow takes the capture and tells the window nothing.
- A 32-bit window hears WM_CAPTURECHANGED as it loses the capture, a
  16-bit one doesn't.

From `nextwin.c`:

- As ShowWindow hides A or DestroyWindow destroys it, the window that was
  active before A becomes active, wherever it is in the Z order: also with
  C above it or above A, and also when it is a tool window or minimized by
  then. So where the desktop's Progman was active before A, the program is
  left with no active window, though B is there, and even where B owns A.
- If the window active before was destroyed, the Z order decides, also for
  an overlapped A with an owner. As A hides, the topmost window becomes
  active, and as A is destroyed, the next one under it. A disabled one is
  passed over too. That the next one under A follows a disabled one as well
  is assumed: C, which became active there, was also the topmost.
- A popup (WS_POPUP) with an owner goes to the owner instead, whether
  Progman or another window of the program was active before ("owner of the
  popup A" and the two cases like it). Every window that goes in `gone.c` of
  `fixtures/probe-thread-msgbox` is such a popup.
- In the second case, "popup, shown after it", hiding A activates B, which
  wasn't active before: the window that was, in the case before it, had
  gone by then, so the Z order decides, as after "the C active before
  destroyed".
- SetWindowPos(SWP_HIDEWINDOW) leaves A active.
- A minimize goes back to the window active before too, also when C is above
  it, and also when A is a popup with an owner. If that is the desktop's
  Progman, a tool window, or a disabled or minimized window, it goes by the
  Z order, and passes over such windows and a popup that A owns there too.
- A program that is left with no active window gets WM_CANCELMODE for the
  window with the capture. One in the background, which had none before,
  keeps the capture.
- A dialog that hides itself or ends keeps its capture.
- A drop-down list hidden by ShowWindow with the button held closes its list
  (CBN_SELENDCANCEL, CBN_CLOSEUP, CBN_KILLFOCUS) and lets the capture go.
  A drop-down combo box, whose edit has the focus, sends nothing and keeps
  its list open and the capture.
- CB_SHOWDROPDOWN with 0 while the button is held closes the list, and the
  combo box keeps the capture.

In the 32-bit program's first case Windows sent the child WM_CANCELMODE
though the program did nothing. The same case in the 16-bit program and
the one without the button don't show it, so I put it down to the desktop,
which starts the program at that moment.

## What rust-dos does differently

- The built-in Windows has no desktop program, so no Progman that was
  active before the program's first window. Where Windows goes back to it
  and leaves the program with no active window, rust-dos activates the
  owner of the window that goes, else the next window in the Z order: "top"
  as "frame" hides, and B in 40 of the 176 cases of `nextwin.c` and in
  three of its capture cases. The capture ends there as on Windows. In the
  other cases the same window ends up active on both.
- A minimize puts the window at the bottom of the Z order on Windows and
  leaves it in place in rust-dos ("minimized while it was active").
- `nextwin.c` doesn't get its program into the background in rust-dos, where
  there is no taskbar to bring to the front. So the case of the capture of a
  program in the background shows nothing about rust-dos.
- As ShowWindow hides the window of a combo box whose list is open, Windows
  sends CBN_SELENDCANCEL twice, and rust-dos once.
- A drop-down combo box that ShowWindow hides with the button held closes
  its list, with the three notifications: ShowWindow takes the focus from
  its edit, which Windows seems to leave there.
- 16-bit windows get WM_CAPTURECHANGED.
- With no button held, Windows gives the window with the capture nothing
  as the pointer moves outside the program's windows (the parent hidden by
  SetWindowPos or minimized, "top" hidden). rust-dos gives it the move.
- The moves that a window appearing or going under the pointer brings come
  at other moments in some cases.
