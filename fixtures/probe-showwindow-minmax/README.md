# ShowWindow's minimize, restore and maximize, in Wine's order

Wine's msg.c `test_ShowWindow` sends one WS_POPUP window with a caption,
a system menu and minimize and maximize boxes 57 ShowWindow commands in
a fixed order, and checks each one's result, the style after it and its
messages. Its expectations are Windows NT's, with some of Windows 9x's
marked optional. This probe asks Windows 98 SE the same.

`swprb.c` makes the window at 120,120, 90 by 90, installs a WH_CBT hook
on its thread, and for each command logs the style before, then what
the window gets until the queue is empty: the hook's HCBT_MINMAX (with
the command), HCBT_ACTIVATE, HCBT_SETFOCUS and HCBT_MOVESIZE;
WM_SHOWWINDOW; each WM_WINDOWPOSCHANGING and WM_WINDOWPOSCHANGED with
its place, size and flags; WM_GETMINMAXINFO, WM_NCCALCSIZE, WM_MOVE,
WM_SIZE and WM_QUERYOPEN; the activation, focus and paint messages.
Then ShowWindow's result, the style, the window's rectangle and whether
it is the active window. Before the commands it reads the style with
GetWindowLongW, which Wine's test uses. It waits 8 seconds first, as
Windows 98 gives the foreground to the desktop for a while after it
starts a program from WIN.INI.

`build.cmd` builds `SWPRB.EXE` with Visual Studio 2019's compiler in an
x86 developer command prompt, without the C runtime.

## The runs

Windows 98 SE (GetVersion C0000A04) ran in 86Box 6.0 through
`tools/guest_probe.py`, from a copy of an installed disk image:
`results-win98se-86box.txt`. An earlier run gave the same lines but for
the brush and region handles in WM_ERASEBKGND and WM_NCPAINT. The
built-in Windows of main ran it as `results-rust-dos-main.txt`, and
that of the branch as `results-rust-dos.txt`.

## Results on Windows 98 SE

- **SW_MINIMIZE of the foreground window gives the activation away**
  (19, 44): after HCBT_MINMAX the window loses the focus
  (WM_KILLFOCUS) before it moves, and after its WM_SIZE (SIZE_MINIMIZED)
  it gets WM_NCACTIVATE and WM_ACTIVATE (WA_INACTIVE, minimized) and
  WM_ACTIVATEAPP (FALSE), as no other window is there to activate. It
  isn't the active window after. SW_SHOWMINIMIZED activates the window
  (5), and SW_SHOWMINNOACTIVE leaves the activation alone (22). The
  Win32 SDK's ShowWindow entry says SW_MINIMIZE "minimizes the
  specified window and activates the next top-level window in the Z
  order". In 40 GetActiveWindow gives the window, and it gets no
  WM_KILLFOCUS or deactivation: it is there after the hide of 32, which
  left it active but hidden (below). The probe doesn't log the
  foreground window, so this goes by the branch's rule that only the
  foreground window gives the activation away.
- **A command that minimizes, given a window minimized already**, goes
  by the hook's HCBT_MINMAX and does nothing else for a shown window
  (20, 23, 41, 45), and returns nonzero. A hidden one is shown where it
  is, with no WM_SHOWWINDOW and no frame change (22: flags 57h,
  SWP_SHOWWINDOW, SWP_NOACTIVATE, SWP_NOZORDER, SWP_NOMOVE and
  SWP_NOSIZE).
- **A minimized window restored or maximized gets WM_QUERYOPEN**, after
  HCBT_MINMAX and the WM_GETMINMAXINFO of a maximize, before it moves
  (9, 30, 42, 46, 56). The Win32 SDK's WM_QUERYOPEN entry says a window
  that returns FALSE stays minimized. DefWindowProc returns TRUE.
- **GetWindowLongW** returns 0, with no error, on Windows 98 SE, as in
  the built-in Windows. So Wine's test_messages, which asks
  GetWindowLongW whether its window is minimized before it restores it,
  doesn't restore it on Windows 98 SE either.

## Main and the branch

Main left the window active through SW_MINIMIZE, took its focus away
only after WM_SIZE, gave a window minimized already a SetWindowPos with
a frame change (WM_NCCALCSIZE, WM_NCPAINT) and no HCBT_MINMAX, sent the
hidden one WM_SHOWWINDOW, and sent no WM_QUERYOPEN. The branch does
these as Windows 98 SE does.

These differences stay, and the change leaves them alone:

- A minimized window goes to 3000,3000 on Windows 98 SE, where the
  taskbar stands for it. The built-in Windows has no taskbar and puts
  its minimized caption at the bottom left of the screen (0,456). Its
  maximized size is the whole screen: Windows 98 SE's work area leaves
  out the taskbar (646x458).
- ShowWindow returns 16 for a window that was visible on Windows 98 SE,
  1 in the built-in Windows; both are nonzero.
- Windows 98 SE gives WM_WINDOWPOSCHANGING no place and size (0,0 0x0)
  when the flags have SWP_NOMOVE and SWP_NOSIZE, and adds
  SWP_NOCOPYBITS (100h) to some flags; its WM_ACTIVATE for a minimized
  window has 20h in the high word where the built-in Windows has 1. A
  minimized window shown again gets a WM_NCPAINT in the built-in
  Windows (22) and none on Windows 98 SE.
- SW_SHOWNOACTIVATE of a minimized hidden window (56) activates it on
  Windows 98 SE, after it is restored. Restoring a window from
  minimized gives it WM_NCACTIVATE (0) then WM_ACTIVATE (1) there (30),
  and a second WM_ACTIVATE after WM_SIZE (9, 30, 42, 46).
- After a window restored from minimized is hidden (32), Windows 98 SE
  keeps it the active window, and SW_NORMALNA (CCh) does nothing (34,
  35); the built-in Windows deactivates it and shows it.
- The HCBT_ACTIVATE lines are #3846's.
