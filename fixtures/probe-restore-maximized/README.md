# Restoring a window that was maximized, on Windows 98 SE

This probe was for #3789, Iron Helix (1993), a Windows 3.1 program. It
maximizes its main window, a popup made with no size, and its Pause
button minimizes it. A double click on the minimized window brought it
back on the built-in Windows at its normal size, 0 by 0, so the game was
gone from the screen and couldn't go on. The probe asks Windows 98 SE
which ways of restoring a window that was maximized when it was
minimized maximize it again, and what GetWindowPlacement says about it
meanwhile.

`rmprb.c` makes two windows in turn: an overlapped window
(WS_OVERLAPPEDWINDOW) at 50,50, 300 by 200, and a popup (WS_POPUP) at
0,0 with no size, as Iron Helix makes its window. For each it maximizes
the window with ShowWindow, minimizes it, and restores it, in each of
these ways, maximizing and minimizing it again before each:
ShowWindow's SW_RESTORE (twice: the second from maximized),
SW_SHOWNORMAL, SW_SHOWNOACTIVATE, SW_SHOWDEFAULT and SW_SHOW,
WM_SYSCOMMAND's SC_RESTORE, a WM_NCLBUTTONDBLCLK with HTCAPTION to
DefWindowProcA, and OpenIcon. Then it restores the window after it was
maximized from minimized, and after it was minimized from its normal
size. Last, it calls SetWindowPlacement with SW_SHOWMINIMIZED and
WPF_RESTORETOMAXIMIZED on the window at its normal size, and with
SW_SHOWMINIMIZED and no flags on the window minimized from maximized,
and restores each with SW_RESTORE.

After each step it logs to `C:\RMPRB\RMPRB.TXT` IsIconic, IsZoomed,
IsWindowVisible, the window's rectangle (when it isn't minimized), and
GetWindowPlacement's flags, showCmd, ptMaxPosition and
rcNormalPosition.

`build.cmd` builds `RMPRB.EXE` with Visual Studio 2019's compiler in an
x86 developer command prompt, without the C runtime.

## The run

Windows 98 SE (GetVersion C0000A04) ran in 86Box 6.0 through
`tools/guest_probe.py`, on its standard Windows machine, from a copy of
an installed disk image. Its log is `results-win98se-86box.txt`.

## Results

- **A window minimized from maximized** comes back maximized from
  SW_RESTORE, SW_SHOWNOACTIVATE, SC_RESTORE and a double click on its
  caption. SW_SHOWNORMAL, SW_SHOWDEFAULT and OpenIcon give it its normal
  size. SW_SHOW leaves it minimized.
- **GetWindowPlacement's WPF_RESTORETOMAXIMIZED** (2) is set from the
  moment the window is maximized, and stays set after it is restored to
  its normal size. Only minimizing it from its normal size clears it.
- **SetWindowPlacement** sets the flag of a window it minimizes from the
  flags it is given, and clears it when they don't have it: the next
  SW_RESTORE follows them.
- A window maximized from minimized and then restored gets its normal
  size, and so does one minimized from its normal size.
- The popup is maximized to the whole screen, 640 by 480, and restored
  to 0 by 0. The overlapped window's maximized height, 460, leaves room
  for the taskbar, which the built-in Windows doesn't have.

The built-in Windows of main (6b5e1d704) restored the window to its
normal size in every case and always gave flags 0.
