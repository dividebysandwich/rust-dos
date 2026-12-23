# What SetWindowPlacement does

`place2.c` calls SetWindowPlacement on a window that is hidden, shown,
minimized and maximized, with each show command from 0 to 12, and logs
to `PLACE2.TXT` beside itself what the call returns, the messages the
window gets, where it is and what GetWindowPlacement says. Then it does
the same after SW_SHOWNORMAL. Last, it sets ptMinPosition with and
without WPF_SETMINPOSITION, gives normal rectangles partly and wholly
off the screen, places a child window, and passes wrong lengths.

`place3.c` goes on to `PLACE3.TXT`: SW_SHOWDEFAULT in a process started
with several show commands, rectangles that mix 16-bit and 32-bit
numbers, popups and a tool window, commands past 12, when
WPF_RESTORETOMAXIMIZED counts, and minimized children.

Microsoft Flight Simulator 2000 creates its window at 20000, 20000 and
gives it its place with SetWindowPlacement and the show command from
WinMain, which is 10 (SW_SHOWDEFAULT) when a DOS box starts it.

## Building

With OpenWatcom:

    wcl386 -bt=nt -l=nt_win -fe=place2.exe place2.c
    wcl386 -bt=nt -l=nt_win -fe=place3.exe place3.c

## The run

Windows 98 SE (GetVersion C0000A04) ran in 86Box 6.0 through
`tools/guest_probe.py`, on its standard Windows machine at 640x480. Its
log is `results-win98se-86box.txt`. The work area is 640x452, above the
taskbar.

## Results

- A window that is neither minimized nor maximized goes to
  rcNormalPosition first (SetWindowPos with SWP_NOZORDER and
  SWP_NOACTIVATE), whatever the show command, and even if it is hidden.
  Then comes what ShowWindow does with the show command. Show commands
  11 and 12 do nothing more in any of the four states, and nothing at all
  in ShowWindow itself, nor does 13. The command's low word counts
  (10001h is 1, 1000Bh is 11), and -1 minimizes the window. 256 showed it,
  which rust-dos doesn't do.
- A minimized or maximized window keeps rcNormalPosition for when it is
  restored, and only does what ShowWindow does.
- A top-level window's rectangle that lies beyond an edge of the work
  area moves the least that brings it back on: 20000, 20000 becomes
  340, 252 for 300x200. One that touches the edge or reaches over it
  stays as given. So do a child window's rectangle and a tool window's
  (WS_EX_TOOLWINDOW). Each edge is its signed low word: 65531, 65515 to
  200, 150 is -5, -21 with 205x171.
- ptMinPosition is given back by GetWindowPlacement until the window is
  minimized. A top-level window with a taskbar button is minimized to 3000,
  3000 with WPF_SETMINPOSITION and without, and GetWindowPlacement gives
  that place from then on. A tool window went to the bottom left of the work
  area. The probe didn't set its ptMinPosition or minimize two of them.
  rust-dos puts every top-level window there. A child window is minimized to
  its ptMinPosition with the flag, which GetWindowPlacement then gives too,
  and one that is minimized already moves there. Without it, the child goes
  to the first place that no minimized sibling covers, from the bottom left
  of its parent's client area to the right and then up.
- WPF_RESTORETOMAXIMIZED (2) counts for a window that the call leaves
  minimized: SW_RESTORE then maximizes it. The call clears it in every
  other case, also from a window minimized from its maximized size, which
  the show commands 1, 4, 9 and 10 then give its normal size.
  GetWindowPlacement still gives 2 while the window is maximized.
- The first ShowWindow with SW_SHOWDEFAULT in a process uses the show
  command it was started with, and a later one shows the window at its
  normal size, as SetWindowPlacement did after it. The probe has no
  process whose first call is SetWindowPlacement. rust-dos takes the
  command as SW_SHOWNORMAL each time.
- With a length other than 44 (0, 1, 22, 40, 43, 45, 48 and 100) it
  returns 0 and does nothing.
