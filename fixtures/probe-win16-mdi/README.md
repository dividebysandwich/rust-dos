# Win16 MDI message translation on Windows 98 SE

Air Commanders (1995) (`PLAYER07.EXE`, Win16) navigates between sections
by opening and activating MDI child windows and depends on Win16
`WM_MDIACTIVATE`, `WM_MDIGETACTIVE`, `WM_MDISETMENU`, and
`WM_MDIREFRESHMENU` layouts. This probe observes those messages in a
16-bit MDI application on Windows 98 SE.

## Repeating the reference run

Build `prb.c` with Open Watcom 2.0 (`wcl -bt=windows -l=windows -zW prb.c`)
and run it on Windows 98 SE in 86Box via `tools/guest_probe.py`:

```sh
wcl -bt=windows -l=windows -zW prb.c
rust-dos-lock shared --name probe-win16-mdi -- \
    python ../../tools/guest_probe.py \
    --kind windows --image w98se.img \
    --put 'prb.exe=C:\PRB\PRBMDI.EXE' \
    --run 'C:\PRB\PRBMDI.EXE' --log 'C:\PRB\PRBMDI.TXT' --done done \
    --out results-win98se-86box.txt
```

## Results

- `WM_MDIACTIVATE` delivered to an MDI child has `wParam = 1` when that
  child is being activated and `wParam = 0` when deactivated, with
  `LOWORD(lParam) = hwndActivate` and `HIWORD(lParam) = hwndDeactivate`
  (including destroying the last child, where `LOWORD(lParam) = 0`).
  `PostMessage(client, WM_MDIACTIVATE, child, 0)` activates the child,
  and `PostMessage(child, WM_MDIACTIVATE, 1, MAKELPARAM(c1, c2))`
  delivers `(wp=1, lo=c1, hi=c2)` to the child.
- `WM_MDIGETACTIVE` returns `MAKELONG(hwndActive, fMaximized)`: `0` when
  no child exists (including after destroying the last child), `HIWORD = 0`
  when normal/restored, and `HIWORD = 1` when maximized.
- `WM_MDISETMENU` with `wParam = 0, lParam = MAKELPARAM(hmenuFrame, hmenuWindow)`:
  - Always returns the previous (or current, when `hmenuFrame == 0` or
    unchanged) frame menu handle.
  - Replaces the frame menu only when `hmenuFrame != 0` and different from
    the current frame menu.
  - Always updates the Window popup menu to `hmenuWindow` (even when
    `hmenuFrame == 0` or `hmenuFrame == current_frame`): a non-NULL
    `hmenuWindow` receives the child window list (`win=4 -> 1, altwin=1 -> 4`),
    and `hmenuWindow == 0` (including `WM_MDISETMENU(0, 0)` while a Window
    menu is active, `before_both_null_active: win=6` -> `win=3`, and
    `setmenu_same_frame_nullwin`) removes the child items from the old
    Window menu and clears the Window menu pointer.
- `WM_MDISETMENU` with `wParam != 0` (tested with `wParam = 2` and a
  non-zero `lParam`) ignores `lParam`, refreshes the current Window menu
  (`altwin` 3 -> 6 after removing an item), and returns the current frame
  menu handle.
- `WM_MDIREFRESHMENU` (`0x0234`) sent from 16-bit code refreshes the
  Window menu (`win` 3 -> 6) and returns the 16-bit current frame menu.
  During `WM_MDIDESTROY`, Windows 98 SE delivers `0x0234` (`wp=0, lp=0`)
  to a 16-bit subclass of `MDIClient`.
- `PostMessage(client, WM_MDISETMENU, 0, MAKELPARAM(hAltMenu, hAltWinMenu))`
  returns `1`, `PeekMessage` reads `(wp=0, lo=hAltMenu, hi=hAltWinMenu)`,
  and `DispatchMessage` switches the frame menu to `hAltMenu`.
  `PostMessage` of `WM_MDIREFRESHMENU` and `WM_MDIGETACTIVE` return `1`.
- On a non-MDI window (`g_plain`), `SendMessage` (and `PostMessage` for
  `WM_MDIACTIVATE`) with valid or zero handles passes `WM_MDIACTIVATE`,
  `WM_MDIGETACTIVE`, `WM_MDISETMENU`, and `WM_MDIREFRESHMENU` through
  untouched (`0x12345678` returned).

## API references

- Microsoft Windows 3.1 SDK Programmer's Reference, Volume 3: Messages,
  Structures, and Macros: `WM_MDIACTIVATE`, `WM_MDIGETACTIVE`,
  `WM_MDISETMENU` (Win16 `wParam = fRefresh`, `LOWORD(lParam) = hmenuFrame`,
  `HIWORD(lParam) = hmenuWindow`).
- Microsoft Platform SDK / Win32 API Reference, User Interface Services ->
  Windowing -> Multiple Document Interface -> Multiple Document Interface
  Reference -> Multiple Document Interface Messages:
  - `WM_MDIACTIVATE` (MDI client: `wParam = hwndChildAct`, `lParam = 0`;
    MDI child: `wParam = hwndChildDeact`, `lParam = hwndChildAct`).
  - `WM_MDIGETACTIVE` (`wParam = 0`, `lParam = lpfMaximized`; returns
    active child `HWND`).
  - `WM_MDISETMENU` (`wParam = hmenuFrame`, `lParam = hmenuWindow`;
    returns previous frame `HMENU`).
  - `WM_MDIREFRESHMENU` (`0x0234`, `wParam = 0`, `lParam = 0`; returns
    current frame `HMENU`).
