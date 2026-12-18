# Synchronous transparent window painting on Windows 98 SE

The probes ran on Windows 98 SE in 86Box with the standard AX6BC
reference machine. Build with Open Watcom 2.0 and its Win32 headers
in the include path. From the repository root, run:

```sh
wcl386 -bt=nt -l=nt_win -zq -w4 -we -fe=UPO.EXE \
    tests/win32/data/win98-updatewindow-transparent.c
wcl386 -bt=nt -l=nt_win -zq -w4 -we -fe=UPN.EXE \
    tests/win32/data/win98-updatewindow-transparent-siblings.c

rust-dos-lock shared --name probe-transparent-order -- \
    python tools/guest_probe.py --kind windows --image w98se.img \
    --put 'UPO.EXE=C:\PRB\UPO.EXE' \
    --run 'C:\PRB\UPO.EXE' --log 'C:\PRB\UPT.TXT' --done done \
    --out tests/win32/data/win98-updatewindow-transparent.txt

rust-dos-lock shared --name probe-transparent-siblings -- \
    python tools/guest_probe.py --kind windows --image w98se.img \
    --put 'UPN.EXE=C:\PRB\UPN.EXE' \
    --run 'C:\PRB\UPN.EXE' --log 'C:\PRB\UPN.TXT' --done done \
    --out tests/win32/data/win98-updatewindow-transparent-siblings.txt
```

In both logs, operations 0, 1 and 2 update the parent, redraw it
synchronously with all children, and directly update the foreground
child, respectively. In the sibling probe, modes 0, 1 and 2 give a
lower transparent sibling a dirty region, give a child of a clean
lower sibling a dirty region, and give the lower sibling an internal
paint, respectively.

Windows 98 leaves a dirty transparent window (child or top-level) and
its descendants pending in `UpdateWindow` and `RedrawWindow` with
`RDW_UPDATENOW` (including `RDW_UPDATENOW | RDW_ERASENOW`) if a sibling
below it has a paint of its own. This includes transparent siblings,
internal paints, and a lower sibling whose `WS_VISIBLE` bit was cleared
without validating its update region (`SetWindowLongA`), and preserves
an internal paint on the deferred transparent window. When the transparent window itself is clean, `UpdateWindow(parent)` and
`RedrawWindow(parent, ..., RDW_UPDATENOW | RDW_ALLCHILDREN)` still
descend to paint its dirty children, whereas `UpdateWindow(foreground)`
and `RedrawWindow(foreground, ..., RDW_UPDATENOW | RDW_ALLCHILDREN)`
directly on the clean transparent root still defer its subtree (while
`UpdateWindow` on a clean opaque root paints its dirty child). A paint pending only on the lower
sibling's child, a lower sibling hidden via `ShowWindow(SW_HIDE)` (which
clears its pending paint), a dirty sibling above the transparent window,
or `RedrawWindow` with `RDW_ERASENOW` alone doesn't defer it.
An update of the parent continues on to the lower sibling without
revisiting the skipped subtree in that call.
`win98-updatewindow-transparent-edges.c` / `.txt` covers these edge
cases on the same Windows 98 SE AX6BC 86Box guest.
The [Extended Window Styles reference][styles] specifies the
same-thread restriction in its `WS_EX_TRANSPARENT` entry.

[styles]: https://learn.microsoft.com/en-us/windows/win32/winmsg/extended-window-styles
