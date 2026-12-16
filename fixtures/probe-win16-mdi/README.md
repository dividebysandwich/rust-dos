# Win16 MDI message translation on Windows 98 SE

Air Commanders (1995) (`PLAYER07.EXE`, Win16) navigates between sections
by opening and activating MDI child windows and depends on Win16
`WM_MDIACTIVATE`, `WM_MDIGETACTIVE`, `WM_MDISETMENU`, and
`WM_MDIREFRESHMENU` layouts. This probe observes those messages in a
16-bit MDI application (`prb.c`) and Win32 `WM_MDISETMENU` null-argument
behaviour in a 32-bit MDI application (`prb32.c`) on Windows 98 SE.

## Repeating the reference run

Build `prb.c` (Win16) and `prb32.c` (Win32) with Open Watcom 2.0 and run
each on Windows 98 SE in 86Box via `tools/guest_probe.py`:

```sh
wcl -bt=windows -l=windows -zW prb.c
wcl386 -bt=nt -l=nt_win prb32.c
rust-dos-lock shared --name probe-win16-mdi -- \
    python ../../tools/guest_probe.py \
    --kind windows --image w98se.img \
    --put 'prb.exe=C:\PRB\PRBMDI.EXE' \
    --run 'C:\PRB\PRBMDI.EXE' --log 'C:\PRB\PRBMDI.TXT' --done done \
    --out results-win16.txt
rust-dos-lock shared --name probe-win32-mdi -- \
    python ../../tools/guest_probe.py \
    --kind windows --image w98se.img \
    --put 'prb32.exe=C:\PRB\PRBMDI32.EXE' \
    --run 'C:\PRB\PRBMDI32.EXE' --log 'C:\PRB\PRBMDI32.TXT' --done done \
    --out results-win32.txt
```

`results-win98se-86box.txt` concatenates both logs verbatim.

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
- `WM_MDISETMENU` with `wParam = 0, lParam = MAKELPARAM(hmenuFrame, hmenuWindow)`
  (and Win32 `WM_MDISETMENU(hmenuFrame, hmenuWindow)` in `prb32.c`):
  - Returns `MAKELONG(old_frame_menu, old_window_menu)` (with `HIWORD = 0`
    when no Window menu was active) on Windows 98 SE in both Win16
    (`setmenu_swap: raw=0x00B400B0`, `setmenu_win_only: raw=0x00BC00B8`,
    `setmenu_frame_only: raw=0x00B400B8`, `setmenu_both_null: raw=0x000000B0`,
    `setmenu_both_null_active: raw=0x00B400B0` with `hMain=0x00B0, hWin=0x00B4,
    hAlt=0x00B8, hAltWin=0x00BC`) and Win32 (`prb32.c`: `0xDC00D8`, `0xE0`,
    `0xE400E0`, `0xE400E0`, `0xDC00E0`). `src/win16/message.rs` matches this
    exact `MAKELONG(old_frame, old_win)` return for Win16 `WM_MDISETMENU`;
    Win32 `mdi.rs` returns the documented Platform SDK frame `HMENU`
    (`ci.frame_menu`, which carries `MENU_BASE = 0x0002_0000` in its upper
    16 bits).
  - Replaces the frame menu only when `hmenuFrame != 0` and different from
    the current frame menu.
  - Always updates the Window popup menu to `hmenuWindow` (even when
    `hmenuFrame == 0` or `hmenuFrame == current_frame`): a non-NULL
    `hmenuWindow` receives the child window list (`win=4 -> 1, altwin=1 -> 4`),
    and `hmenuWindow == 0` (including `WM_MDISETMENU(0, 0)` while a Window
    menu is active, `before_both_null_active: win=6` -> `win=3`,
    `setmenu_same_frame_nullwin`, and Win32 `w32_frame_nullwin`,
    `w32_both_null`, and `w32_sameframe_nullwin`) removes the child items
    from the old Window menu and clears the Window menu pointer.
- `WM_MDISETMENU` with `wParam != 0` (tested with `wParam = 2` and a
  non-zero `lParam`) ignores `lParam`, refreshes the current Window menu
  (`altwin` 3 -> 6 after removing an item), and returns
  `MAKELONG(cur_frame_menu, cur_window_menu)` (`raw=0x00BC00B8`).
- `WM_MDIREFRESHMENU` (`0x0234`) sent from 16-bit code refreshes the
  Window menu (`win` 3 -> 6) and returns `MAKELONG(cur_frame_menu, 0)`
  (`raw=0x000000B8`). During `WM_MDIDESTROY`, Windows 98 SE delivers
  `0x0234` (`wp=0, lp=0`) to a 16-bit subclass of `MDIClient`.
- `PostMessage` + `PeekMessage` + `DispatchMessage` on `MDIClient`:
  - `WM_MDISETMENU(0, MAKELPARAM(hAltMenu, hAltWinMenu))` returns `1`,
    `PeekMessage` reads `(wp=0, lo_eq_alt=1, hi_eq_altwin=1)`, and
    `DispatchMessage` switches the frame menu to `hAltMenu`.
  - `WM_MDISETMENU(1, MAKELPARAM(hAltMenu, hAltWinMenu))` returns `1`,
    `PeekMessage` reads `(msg=0x0230, wp=1, lo_eq_alt=1, hi_eq_altwin=1)`,
    and `DispatchMessage` delivers `(msg=0x0230, wp=1, lo=184 [0xB8=hAlt],
    hi=188 [0xBC=hAltWin])` to the 16-bit subclass `ClientSubProc`,
    leaving the frame menu as `hMainMenu` (`cur_eq_main=1`) and refreshing
    the Window menu (`win` 5 -> 8 after removing item `500`).
  - `WM_MDIREFRESHMENU(0, 0)` returns `1`, `PeekMessage` reads
    `(msg=0x0234, wp=0, lo=0, hi=0)`, and `DispatchMessage` delivers
    `(msg=0x0234, wp=0, lo=0, hi=0)` to `ClientSubProc`, keeping
    `hMainMenu` (`cur_eq_main=1`) and refreshing the Window menu (`win`
    7 -> 10 after removing item `500`).
  - `PostMessage(client, WM_MDIGETACTIVE, 0, 0)` returns `1`.
- On a non-MDI window (`g_plain`), `SendMessage` (and `PostMessage` for
  `WM_MDIACTIVATE`) with valid or zero handles passes `WM_MDIACTIVATE`,
  `WM_MDIGETACTIVE`, `WM_MDISETMENU`, and `WM_MDIREFRESHMENU` through
  untouched (`0x12345678` returned).

## Switching maximized children

`mdisw.c` makes two Win16 MDI children on stock Windows 98 SE in 86Box.
It sends `WM_MDIMAXIMIZE`, `WM_MDIACTIVATE`, and `WM_MDINEXT` to the
client, with the old child maximized, and records the child callbacks.
The controls maximize a child that is already maximized and switch
between children from normal state. The probe also queries
`WM_MDIGETACTIVE` in each activation callback.

Build with Open Watcom 2.0 and run against the standard probe machine:

```sh
sh build-switch.sh
rust-dos-lock shared --name probe-win16-mdi-switch -- \
    python ../../tools/guest_probe.py \
    --kind windows --image w98se.img \
    --put 'mdisw.exe=C:\PRB\MDISW.EXE' \
    --run 'C:\PRB\MDISW.EXE' --log 'C:\PRB\MDISW.TXT' --done done \
    --out results-switch-win98se-86box.txt
```

Every switch in `results-switch-win98se-86box.txt` delivers one
`WM_MDIACTIVATE` to the old child, followed by a focus transfer and one
`WM_MDIACTIVATE` to the new child. The old child still reads itself as
active. When switching away from a maximized child with
`WM_MDIACTIVATE` or `WM_MDINEXT`, the target receives a second
`WM_CHILDACTIVATE` and already reads itself as active during it.
Maximizing a different child produces one `WM_CHILDACTIVATE` in both
the maximized and normal cases. Maximizing the already maximized
active child produces neither activation message.

The release output in `results-switch-rust-dos.txt` comes from
`1526504f336ba78d885524b769e24655d73bebf7`. All six switch cases match
the native activation pairs, active-child state in those callbacks,
focus transfer and final state. The normal activate, normal maximize
and already-maximized controls have identical recorded traces.

Maximizing a different child from a maximized state delivers one
`WM_CHILDACTIVATE`; explicit activation delivers two. During the
explicit switch's second callback the new child is already active,
before the focus transfer, as on Windows 98 SE. Position callbacks
differ: the previous child is restored earlier in rust-dos, and the
target has an extra `WM_WINDOWPOSCHANGING`. During `WM_MDINEXT`
Windows delivers two `WM_CHILDACTIVATE` callbacks before focus moves.
rust-dos delivers three, two after focus moves. The `WM_MDINEXT` trace
was identical on the earlier draft and the new release.

## Destroying the active maximized child

`build-switch.sh` also builds `mdidel.exe` from the same probe.
It destroys the active maximized child while a sibling survives.
The probe compares activation, focus, child lifetime and Window menu
item count.

```sh
rust-dos-lock shared --name probe-win16-mdi-destroy -- \
    python ../../tools/guest_probe.py \
    --kind windows --image w98se.img \
    --put 'mdidel.exe=C:\PRB\MDIDEL.EXE' \
    --run 'C:\PRB\MDIDEL.EXE' --log 'C:\PRB\MDIDEL.TXT' --done done \
    --out results-destroy-win98se-86box.txt
```

Both traces deliver one MDI deactivation and one activation, with
focus transferred in between. The old child is destroyed and the
survivor becomes maximized, active and focused. The frame keeps its
menu and the child list loses one entry. Windows delivers two
`WM_CHILDACTIVATE` callbacks before focus moves. The rust-dos release
trace is byte-identical to the earlier draft `abf1ac5b0`: it delivers
three, two after focus, and has different position callbacks from
Windows.

## Win16 post to a Win32 MDI message loop

`mdipost.c` makes a Win32 MDI client and two alternate menus.
`mdisend.c` posts `WM_MDISETMENU` to that client with each refresh flag
(1 and 2) and the alternate menu pair packed in `lParam`. The host
removes the original Window menu's child item before dispatch and
checks whether it returns. As a control, the host sends each
received tuple directly with `SendMessageA` after removing the item
again. All window and menu handles are reported as symbolic labels.

```sh
sh build-post.sh
rust-dos-lock shared --name probe-win16-mdi-post -- \
    python ../../tools/guest_probe.py \
    --kind windows --image w98se.img \
    --put 'mdipost.exe=C:\PRB\MDIPOST.EXE' \
    --put 'mdisend.exe=C:\PRB\MDISEND.EXE' \
    --run 'C:\PRB\MDIPOST.EXE' --log 'C:\PRB\MDIPOST.TXT' --done done \
    --out results-post-win98se-86box.txt
```

On stock Windows 98 SE in 86Box, `GetMessageA` receives
`WM_MDISETMENU` with the flag in `HIWORD(wParam)`, the alternate
frame-menu word in `LOWORD(wParam)`, and the alternate Window menu in
`lParam`. Both dispatch and a direct send restore the child item in
the original Window menu and keep the original frame menu.

On rust-dos at `abf1ac5b0`, `GetMessageA` receives the original Win16
parameters, and the child item remains absent. The flag-2 tuple
overlaps the emulator's full Win32 frame `HMENU` representation.
Issue #4358 tracks this separately from the MDI activation change.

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
