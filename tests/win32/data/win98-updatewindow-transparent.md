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

Windows 98 leaves the transparent foreground pending if a sibling
below it has a paint of its own. This includes transparent siblings
and internal paints. A paint pending only on the sibling's child
doesn't defer the foreground. An update of the parent continues on
to the lower sibling without revisiting the foreground in that call.
The [Extended Window Styles reference][styles] specifies the
same-thread restriction in its `WS_EX_TRANSPARENT` entry.

[styles]: https://learn.microsoft.com/en-us/windows/win32/winmsg/extended-window-styles
