# Console titles on Windows 98 SE

The GUI probe in `console-title.c` starts with no console, allocates
one, changes and reads its title, and detaches. It records return
values, last errors and the bytes written to a buffer filled with
dots. It also checks the wide exports and reads back a long title.

Windows 98 SE in 86Box gives the executable's base name, TITLE, as the
new console's title. The ANSI getter returns the number of bytes
copied, which excludes the terminating zero. It writes that zero only
if the caller has room after the title. A zero-sized buffer is
untouched, and an empty title receives a zero when the buffer has
room. With no console, the ANSI calls return zero, set
ERROR_INVALID_FUNCTION (1), and leave the getter's buffer alone.
With a console, the ANSI title calls leave last error alone. The ANSI
setter succeeds for long strings and the stored title holds up to
259 bytes. Both wide exports fail with ERROR_CALL_NOT_IMPLEMENTED
(120), and leave the title and getter buffer alone.

Build the probe in a scratch directory with Open Watcom:

```sh
wcl386 -bt=nt -l=nt_win -zq -w4 -we -fe=TITLE.EXE console-title.c
```

With a prepared Windows 98 SE disk and 86Box, run it under the shared
run lock:

```sh
rust-dos-lock shared --name guest-probe-console-title -- \
    python tools/guest_probe.py --kind windows --image w98se.img \
    --put 'TITLE.EXE=C:\TITLE\TITLE.EXE' --run 'C:\TITLE\TITLE.EXE' \
    --log 'C:\TITLE\TITLE.TXT' --done done \
    --out tests/win32/data/console-title-win98se-86box.txt
```
