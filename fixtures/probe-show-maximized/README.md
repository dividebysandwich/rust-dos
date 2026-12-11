# ShowWindow(SW_SHOWMAXIMIZED) of a window that is maximized already

Wine's msg.c (`test_showwindow`) makes a hidden WS_POPUP window with
WS_MAXIMIZE, moves it back to 200 by 200 with SetWindowPos, and shows
it with ShowWindow(SW_SHOWMAXIMIZED). It expects the window to be
maximized again, covering the screen, and the sequence to start with
the CBT hook's HCBT_MINMAX and WM_GETMINMAXINFO. The built-in Windows
showed it where it was, 200 by 200. This probe asks Windows 98 SE.

`smprb.c` installs a WH_CBT hook on its thread and, for each case, logs
what the window gets while ShowWindow runs and until the queue is
empty: HCBT_MINMAX, HCBT_ACTIVATE, HCBT_SETFOCUS and HCBT_MOVESIZE from
the hook; WM_GETMINMAXINFO with the sizes Windows offers; each
WM_WINDOWPOSCHANGING and WM_WINDOWPOSCHANGED with its WINDOWPOS (place,
size and flags); WM_MOVE and WM_SIZE; WM_SHOWWINDOW; the activation,
focus and paint messages. Then ShowWindow's result and where the window
is.

- A: a hidden WS_POPUP | WS_MAXIMIZE window, moved to 10,10 200x200,
  shown with SW_SHOWMAXIMIZED (Wine's test 1).
- B: the same without the move (Wine's test 2).
- C: a shown WS_POPUP | WS_MAXIMIZE window, moved, shown maximized
  again.
- D: an overlapped window maximized with SW_MAXIMIZE, hidden, moved,
  shown with SW_SHOWMAXIMIZED.
- E: an overlapped window maximized and shown, moved, maximized again.
- F: as A, with WM_GETMINMAXINFO answering 300x200 at 5,7.
- G: as A, shown with SW_SHOW, which doesn't maximize.

SW_MAXIMIZE is SW_SHOWMAXIMIZED, 3, so it is the same call.

`build.cmd` builds `SMPRB.EXE` with Visual Studio 2019's compiler in an
x86 developer command prompt, without the C runtime.

## The run

Windows 98 SE (GetVersion C0000A04) ran in 86Box 6.0 through
`tools/guest_probe.py`, on its standard Windows machine, from a copy of
an installed disk image. Its log is `results-win98se-86box.txt`.

## Results

- **Every SW_SHOWMAXIMIZED** goes through the CBT hook's HCBT_MINMAX,
  also for a window that is maximized already.
- **A shown window that is maximized already** (C, E) gets nothing
  after the hook: no WM_GETMINMAXINFO, no WM_WINDOWPOSCHANGING. It stays
  where it was moved, 200 by 200, and ShowWindow returns nonzero (16).
- **A hidden window that is maximized already** (A, B, D, F) is
  maximized again. WM_GETMINMAXINFO offers the maximized size at the
  window's place now (ptMaxPosition 10,10 after the move, 0,0 without
  it). The popup goes where ptMaxPosition says at ptMaxSize: 10,10, 640
  by 480 (A), or 5,7, 300 by 200 when the window procedure says so (F).
  The overlapped window goes to the work area's corner, -4,-4, sized to
  the work area, 648 by 460, whatever ptMaxPosition said (D). The
  WM_WINDOWPOSCHANGING has SWP_SHOWWINDOW | SWP_FRAMECHANGED (60h) and
  no SWP_NOSIZE or SWP_NOMOVE, and WM_SIZE comes with SIZE_MAXIMIZED
  when the size changed (A, D, F), none when it didn't (B).
- SW_SHOW of such a window (G) shows it where it is.

The rest of each sequence (HCBT_ACTIVATE, WM_QUERYNEWPALETTE, the
activation's second WM_WINDOWPOSCHANGING) is the activation of a shown
window, which this probe doesn't change.

The built-in Windows of main (a2843f360) called no hook and sent no
WM_GETMINMAXINFO in A to F, and showed each window where it was, 200
by 200, with SWP_NOSIZE | SWP_NOMOVE. For the shown windows (C, E) it
sent a WM_WINDOWPOSCHANGING and WM_WINDOWPOSCHANGED with
SWP_FRAMECHANGED.
