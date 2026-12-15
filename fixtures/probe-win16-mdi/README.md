# Win16 MDI message translation on Windows 98 SE

Air Commanders (1995) (`PLAYER07.EXE`, Win16) navigates between sections
by opening and activating MDI child windows and depends on Win16
`WM_MDIACTIVATE`, `WM_MDIGETACTIVE`, and `WM_MDISETMENU` layouts. This
probe observes those messages in a 16-bit MDI application on Windows 98 SE.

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
  `LOWORD(lParam) = hwndActivate` and `HIWORD(lParam) = hwndDeactivate`.
- `WM_MDIGETACTIVE` returns `MAKELONG(hwndActive, fMaximized)`: `0` when
  no child exists, `HIWORD = 0` when normal/restored, and `HIWORD = 1`
  when maximized.
- `WM_MDISETMENU` with `wParam = 0, lParam = MAKELPARAM(hmenuFrame, hmenuWindow)`
  replaces the frame menu and returns the previous frame menu handle;
  with `wParam = 1` it refreshes the menu and returns the current frame
  menu handle.
