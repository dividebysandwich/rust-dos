# Minimized popup and minimized disabled owner on Windows 98 SE

This probe is for #4293 (and #3520). In Air Warrior II, opening Help from
the modal User Preferences dialog launches WinHelp over the fullscreen
DirectDraw game window (`WS_POPUP | WS_VISIBLE`, borderless, disabled by
the modal dialog). DirectDraw minimizes the game window when WinHelp
activates, which hides its owned modal dialog. Closing WinHelp leaves
only the minimized, disabled game window and its hidden modal dialog. On
the built-in Windows, the minimized borderless popup draws as a blank
black 160x24 box and cannot be restored by clicking or double-clicking
it. This probe asks Windows 98 SE how minimized borderless popups,
`GetLastActivePopup`, window-close activation fallback, and restore calls
on a minimized disabled owner behave.

`mdprb.c` runs four groups of checks:

- `P1`: Minimizes a borderless `WS_POPUP | WS_VISIBLE` window with
  `ShowWindow(..., SW_SHOWMINNOACTIVE)`, logs its style, window rect,
  client rect, `WM_NCHITTEST` across the middle and right edge, and
  whether `SendMessageA(..., WM_NCLBUTTONDBLCLK, HTCAPTION, ...)`
  restores it.
- `P2a`: Destroys the active `OTHER` window when the only remaining
  window is a minimized, enabled `OWNER`.
- `P2b`: Destroys the active `OTHER` window when `OWNER` is minimized
  and disabled (`WS_DISABLED`) with a hidden owned modal popup `DLG`,
  logging `GetActiveWindow`, `GetForegroundWindow`, and
  `GetLastActivePopup(OWNER)`.
- `P3a` to `P3f`: Tests `WM_SYSCOMMAND(SC_RESTORE)`,
  `WM_NCLBUTTONDBLCLK(HTCAPTION)`, `SetForegroundWindow(OWNER)`,
  `ShowWindow(OWNER, SW_RESTORE)`, `SwitchToThisWindow(OWNER, TRUE)`, and
  `SetForegroundWindow(OWNER)` while restored, on a disabled `OWNER` with
  owned popup `DLG`.
- `P4`: Sends a real mouse click via `mouse_event` onto the restored
  disabled `OWNER` while `OTHER` is active.

It writes `C:\MDPRB\MDPRB.TXT`. `build.cmd` builds `MDPRB.EXE` with
Visual Studio 2019's x86 compiler without the C runtime and sets
subsystem 4.0.

## The runs

Windows 98 SE (`GetVersion C0000A04`) ran in 86Box 6.0 through
`tools/guest_probe.py` on its standard Windows machine, from a copy of an
installed disk image. Its log is `results-win98se-86box.txt`. The
built-in Windows of main (`c054321da`) ran the same program; its log is
`results-rust-dos-main.txt`.

## Results on Windows 98 SE

- **Borderless `WS_POPUP` minimized (`P1`)**: shrinks to 160x24 with a
  0x0 client rect; `WM_NCHITTEST` returns `HTCAPTION` (2) across both
  the middle and right edge (no caption buttons); `WM_NCLBUTTONDBLCLK`
  with `HTCAPTION` restores it (`iconic=0`).
- **Closing the active window with a minimized enabled window (`P2a`)**:
  activates the minimized enabled `OWNER` (`act=OWNER`, `fg=OWNER`, with
  the iconic flag in `WM_NCACTIVATE` and `WM_ACTIVATE`). Main left
  `act=NULL`, `fg=NULL`.
- **Closing the active window with a minimized disabled owner (`P2b`)**:
  leaves `act=NULL`, `fg=NULL`, and `GetLastActivePopup(OWNER)` returns
  `DLG` (main returned `OWNER`).
- **Restoring a minimized disabled owner (`P3a` to `P3f`)**:
  `DefWindowProc` ignores `WM_SYSCOMMAND(SC_RESTORE)` (`P3a`) and
  `WM_NCLBUTTONDBLCLK(HTCAPTION)` (`P3b`) when disabled, and
  `SwitchToThisWindow(OWNER, TRUE)` (`P3e`) also leaves it minimized.
  `ShowWindow(OWNER, SW_RESTORE)` (`P3d`) restores `OWNER` (`min=0`) and
  shows its owned popup `DLG` (`vis=1`, `WM_SHOWWINDOW` with
  `SW_PARENTOPENING`).
- **Clicking a restored disabled owner (`P4`)**: sends `WM_SETCURSOR`
  with `HTERROR` (`0xFFFE`) and leaves `OTHER` active.
