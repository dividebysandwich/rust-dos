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

`build.cmd` builds the first with the Visual Studio 2019 Build Tools,
`build.sh` the second with Open Watcom.

## Where it ran

- **Windows 98 SE** (English) on 86Box 6.0, the standard machine of
  `tools/guest_probe.py`: `results-win98se-86box-32.txt` and `-16.txt`.
- **rust-dos** with the fix: `results-rust-dos-branch-32.txt` and `-16.txt`.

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

In the 32-bit program's first case Windows sent the child WM_CANCELMODE
though the program did nothing. The same case in the 16-bit program and
the one without the button don't show it, so I put it down to the desktop,
which starts the program at that moment.

## What rust-dos does differently

- When ShowWindow hides "frame" while it is active, Windows activates none
  of the program's windows, though "top" is still there. rust-dos
  activates "top", so the capture stays. (When "top" hides while it is
  active, both activate "frame".)
- 16-bit windows get WM_CAPTURECHANGED.
- With no button held, Windows gives the window with the capture nothing
  as the pointer moves outside the program's windows (the parent hidden by
  SetWindowPos or minimized, "top" hidden). rust-dos gives it the move.
- The moves that a window appearing or going under the pointer brings come
  at other moments in some cases.
