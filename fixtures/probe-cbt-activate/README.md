# The CBT hook's HCBT_ACTIVATE

Wine's msg.c expects a WH_CBT hook to be called with HCBT_ACTIVATE
before a window is activated, in the sequences of ShowWindow,
SetActiveWindow, SetForegroundWindow and DestroyWindow among others.
The built-in Windows called the hook with HCBT_SETFOCUS but never with
HCBT_ACTIVATE, so a hook that refuses activations (as a program that
keeps a window of its own in front does) couldn't. This probe asks
Windows 98 SE when the hook is called, what its CBTACTIVATESTRUCT
holds, and what a nonzero answer stops.

`actprb.c` makes three overlapped windows, A, B and C, of one thread,
installs a WH_CBT hook on the thread, and for each case logs, until the
queue is empty: the hook's HCBT_ACTIVATE with the window, `fMouse` and
`hWndActive`, and HCBT_SETFOCUS with the window and the one that had
the focus; WM_ACTIVATEAPP, WM_NCACTIVATE, WM_ACTIVATE, WM_SETFOCUS,
WM_KILLFOCUS, WM_QUERYNEWPALETTE, WM_SHOWWINDOW and the
WM_WINDOWPOSCHANGING and WM_WINDOWPOSCHANGED flags each window gets.
Then the call's result and the active, foreground and focus windows. In
cases 5 to 8 and 14 the hook returns 1 for HCBT_ACTIVATE.

1. ShowWindow(A, SW_SHOW), with no window active.
2. ShowWindow(B, SW_SHOWNORMAL) over A.
3. SetActiveWindow(A).
4. SetActiveWindow(A) again.
5. SetActiveWindow(B), refused.
6. ShowWindow(C, SW_SHOW), refused.
7. SetFocus(B), refused.
8. SetForegroundWindow(B), refused.
9. SetFocus(B).
10. SetForegroundWindow(C).
11. SetActiveWindow(NULL).
12. SetActiveWindow(A).
13. DestroyWindow(A), the active window.
14. ShowWindow(B, SW_HIDE) of the active window, the activation of the
    next one refused.

The probe waits 8 seconds before it starts, as Windows 98 gives the
foreground back to the desktop for a while after it starts a program
from WIN.INI's `run=` line, which would deactivate the windows in the
first cases.

`build.cmd` builds `ACTPRB.EXE` with Visual Studio 2019's compiler in an
x86 developer command prompt, without the C runtime.

## The runs

Windows 98 SE (GetVersion C0000A04) ran in 86Box 6.0 through
`tools/guest_probe.py`, on its standard Windows machine, from a copy of
an installed disk image: `results-win98se-86box.txt`. The built-in
Windows of main ran it as `results-rust-dos-main.txt`, and that of the
branch as `results-rust-dos.txt`.

## Results on Windows 98 SE

- **When:** the hook gets HCBT_ACTIVATE for each activation that
  changes the active window, first, before the window that was active
  gets WM_NCACTIVATE and WM_ACTIVATE and before anything else of the
  activation (2, 3, 9 to 13). ShowWindow calls it after WM_SHOWWINDOW
  and the first WM_WINDOWPOSCHANGING (1, 2, 6). SetFocus to a window
  of an inactive top-level window calls HCBT_SETFOCUS, then
  HCBT_ACTIVATE for the activation, then HCBT_SETFOCUS again (7, 9).
  SetActiveWindow of the active window calls nothing (4).
- **What:** `wParam` is the window to be activated. The
  CBTACTIVATESTRUCT has `fMouse` 0 for these calls, and `hWndActive`
  the window active until then, or NULL for none (1).
- **A nonzero answer** stops the activation before any message: the
  active window, the foreground and the focus stay as they were.
  SetActiveWindow then returns the window that stays active (5),
  SetForegroundWindow returns FALSE (8), SetFocus returns NULL and
  gives no focus (7). ShowWindow still shows the window, inactive (6).
  When the active window is hidden and the next one's activation is
  refused (14), the hidden window stays the active one and loses the
  focus (HCBT_SETFOCUS of NULL, WM_KILLFOCUS).

## Main and the branch

Main never calls HCBT_ACTIVATE, so cases 5 to 8 and 14 activate the
window anyway. The branch calls it at the same place as Windows 98 SE,
with the same CBTACTIVATESTRUCT, and a refusal leaves everything as
Windows 98 SE does, in all five cases.

These differences stay, and aren't about the hook:

- Windows 98 SE sends WM_QUERYNEWPALETTE, as the 86Box machine's
  desktop has 256 colours. The built-in Windows sends it on a palette
  device too.
- In the activation, Windows 98 SE moves the window to the top with a
  WM_WINDOWPOSCHANGING of SWP_NOSIZE | SWP_NOMOVE (3), also when it is
  there already; the built-in Windows does it only when it isn't, and
  with SWP_NOACTIVATE (13h).
- After SetFocus(B) activates B (9), Windows 98 SE sends B a second
  WM_KILLFOCUS and WM_SETFOCUS, each with B itself in wParam, after
  the WM_KILLFOCUS to A and the WM_SETFOCUS to B; the built-in Windows
  sends only the first pair.
- SetActiveWindow(NULL) (11) activates the next window on Windows 98
  SE, where Windows NT and the built-in Windows leave none active. The
  windows' order differs from there on, so DestroyWindow(A) (13)
  activates another window in each.
- ShowWindow(SW_HIDE) returns 16 on Windows 98 SE and 1 in the built-in
  Windows (14); both are nonzero.
