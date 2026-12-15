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
  `PostMessage(client, WM_MDIACTIVATE, child, 0)` activates the child.
- `WM_MDIGETACTIVE` returns `MAKELONG(hwndActive, fMaximized)`: `0` when
  no child exists (including after destroying the last child), `HIWORD = 0`
  when normal/restored, and `HIWORD = 1` when maximized.
- `WM_MDISETMENU` with `wParam = 0, lParam = MAKELPARAM(hmenuFrame, hmenuWindow)`
  replaces the frame menu, moves the child window list from the previous
  Window popup menu to `hmenuWindow` (`win=4, altwin=1` -> `win=1, altwin=4`),
  and returns the previous frame menu handle.
- `WM_MDISETMENU` with `wParam = 1` ignores a non-zero `lParam` (keeps the
  current frame and Window menus) and returns the current frame menu handle.
- Partial-NULL `WM_MDISETMENU(0, MAKELPARAM(0, hWinMenu))` keeps the current
  frame menu, moves the Window menu items to `hWinMenu`, and returns the
  current frame menu handle.
- Sending `WM_MDIREFRESHMENU` (`0x0234`) from 16-bit code reaches a 16-bit
  subclass of `MDIClient` as `0x0234` and returns the 16-bit current frame
  menu handle.

## Win32 API references

Win32 layouts that `src/win16/message.rs` translates to/from are defined in
Microsoft Platform SDK / Win32 API Reference, User Interface Services ->
Windowing -> Multiple Document Interface -> Multiple Document Interface
Reference -> Multiple Document Interface Messages:
- `WM_MDIACTIVATE` (MDI client: `wParam = hwndChildAct`, `lParam = 0`;
  MDI child: `wParam = hwndChildDeact`, `lParam = hwndChildAct`).
- `WM_MDIGETACTIVE` (`wParam = 0`, `lParam = lpfMaximized`; returns active
  child `HWND`).
- `WM_MDISETMENU` (`wParam = hmenuFrame`, `lParam = hmenuWindow`; returns
  previous frame `HMENU`).
- `WM_MDIREFRESHMENU` (`0x0234`, `wParam = 0`, `lParam = 0`; returns
  current frame `HMENU`).
