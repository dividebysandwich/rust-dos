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
- H: as E, with another window made active over it first; logs whether
  it is active and on top before and after.
- I: as A, a WS_POPUP | WS_CAPTION window.
- J: as A, a WS_POPUP | WS_THICKFRAME window.
- K: as D, with WM_GETMINMAXINFO moving ptMaxPosition to 5,7 and keeping
  the size.
- L: a WS_CHILD | WS_OVERLAPPEDWINDOW child of a shown window, maximized,
  hidden, moved to 10,10 in its parent and shown maximized.
- M: CreateWindow of a WS_POPUP | WS_MAXIMIZE | WS_VISIBLE window,
  logged from its first message (Wine's test 3).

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
- **A shown window that is maximized already** (C, E, H) gets nothing
  after the hook: no WM_GETMINMAXINFO, no WM_WINDOWPOSCHANGING. It stays
  where it was moved, 200 by 200, and ShowWindow returns nonzero (16).
  One behind another window (H) isn't activated or raised.
- **A hidden window that is maximized already** (A, B, D, F) is
  maximized again. WM_GETMINMAXINFO offers the maximized size at the
  window's place now (ptMaxPosition 10,10 after the move, 0,0 without
  it). The popup goes where ptMaxPosition says at ptMaxSize: 10,10, 640
  by 480 (A), or 5,7, 300 by 200 when the window procedure says so (F).
  The popup with a caption stays at 10,10 too (I). A window with a
  sizing border goes to where a first maximize puts it when its window
  procedure leaves ptMaxPosition as offered: the popup to -3,-3 (J), the
  overlapped window to the work area's corner, -4,-4 (D). When the
  window procedure moves ptMaxPosition, the window goes there (K, 5,7).
  The overlapped window's size is cut to the work area, 648 by 460 (D,
  K), which the built-in Windows, with no taskbar, doesn't have. The
  child goes to the ptMaxPosition offered, its place in the parent
  (L). The
  WM_WINDOWPOSCHANGING has SWP_SHOWWINDOW | SWP_FRAMECHANGED (60h) and
  no SWP_NOSIZE or SWP_NOMOVE, and WM_SIZE comes with SIZE_MAXIMIZED
  when the size changed (A, D, F), none when it didn't (B).
- SW_SHOW of such a window (G) shows it where it is.
- CreateWindow of a shown maximized window (M) maximizes it once, with
  HCBT_MINMAX and WM_GETMINMAXINFO, then shows it as SW_SHOW does:
  WM_SHOWWINDOW and a WM_WINDOWPOSCHANGING with SWP_SHOWWINDOW |
  SWP_NOSIZE | SWP_NOMOVE. Main called ShowWindow(SW_SHOWMAXIMIZED)
  there, which on the branch would maximize it a second time; the
  branch shows it with SW_SHOW.
- The second WM_GETMINMAXINFO in D, J, K and L comes from
  DefWindowProc's WM_WINDOWPOSCHANGING for a window with a sizing
  border.

The rest of each sequence (HCBT_ACTIVATE, WM_QUERYNEWPALETTE, the
activation's second WM_WINDOWPOSCHANGING) is the activation of a shown
window, which this probe doesn't change.

The built-in Windows of main (a2843f360) sent no HCBT_MINMAX and no
WM_GETMINMAXINFO in A to F, and showed each window where it was (10,10,
200 by 200, after the move; B at 0,0, 640 by 480) with SWP_NOSIZE |
SWP_NOMOVE. For the shown windows (C, E) it sent a WM_WINDOWPOSCHANGING
and WM_WINDOWPOSCHANGED with SWP_FRAMECHANGED.

The branch's log is `results-rust-dos.txt`. It matches Windows 98 SE
in what this probe is about: HCBT_MINMAX in every case, nothing more
for a shown window that is maximized already (C, E, H), the
WM_GETMINMAXINFO and the place and size of a hidden one maximized again
(A, B, D, F, I, K), and SW_SHOW at CreateWindow (M). What still differs
is the same on main: the activation, the work area (the built-in
Windows has no taskbar, so 648 by 488 where Windows 98 SE cuts to 648
by 460), SWP_NOMOVE added when the place doesn't change, and the frame
of a WS_POPUP | WS_THICKFRAME window (J) and of a captioned child (L),
which are #3833.

## DirectShow: the renderer's window at the graph's last Release

Formula 1 (1997) plays its intro film through a DirectShow graph in its
maximized window, gives the video window back to the desktop with
put_Owner(NULL), releases the graph and calls
ShowWindow(SW_SHOWMAXIMIZED) on its window. Once that ShowWindow no
longer activates a window that is maximized and shown already (case H),
the program's window has to be active again by then on its own.

`dsprb.c` does the same with `TEST.AVI`, a film of 20 uncompressed 64
by 48 frames that `mkavi.py` writes, and logs the active, foreground
and focus windows at each step, and whether the renderer's window is
there, shown, whose child it is and whose thread it belongs to. Its
logs are `results-dsprb-win98se-86box.txt`,
`results-dsprb-rust-dos-main.txt` (main, c22963f72) and
`results-dsprb-rust-dos.txt` (the branch).

On Windows 98 SE, put_Owner(NULL) makes the renderer's window, which
belongs to quartz's own thread, top-level and active. The graph's last
Release destroys it, and the program's window is active again before
Release returns. ShowWindow then finds it active.

The built-in Windows of main left the renderer's window in place at the
Release, still active: closing the graph's device posted it WM_CLOSE,
which waits for the program's message loop. Main's
ShowWindow(SW_SHOWMAXIMIZED) then activated the program's window. With
the branch's ShowWindow, which leaves a shown maximized window as it is
(case H), the renderer's window would stay active until a message loop
took the WM_CLOSE, which Formula 1's didn't in the run on the branch's
earlier commit: its menu stayed black. The branch destroys the window at
the last Release, and the program's window is active again there, as on
Windows 98 SE.

Other differences in these logs stay as they are on main: Run returns
S_FALSE on Windows 98 SE, which goes on to the running state on quartz's
thread, and S_OK on the built-in one; while the film plays, the focus is
on the renderer's window on Windows 98 SE and on the program's on the
built-in one; the renderer's window belongs to the program's thread on
the built-in Windows; and ShowWindow of a shown window returns 16 on
Windows 98 SE and 1 on the built-in one (both nonzero).
