# Console-title edge cases on Windows 98 SE

The edge probe starts mixed-case executable names directly and by
their short aliases. Console startup keeps the case of the launched
name and removes dots and the extension. AllocConsole uses the long
name in uppercase, including when started by its short alias. The
raw ANSI bytes survive setting or passing a title. STARTUPINFOA keeps
127 bytes and allows an empty title. A reallocation uses the startup
title again and leaves last error alone.

The six fields on each std entry are validity, file type, console
mode availability, equality with the parent's handle number, and
the parent's handle number's file type and console mode availability
in the child. New and detached console children lose access to the
parent's console handles. Redirected streams are still present
under both flags. FreeConsole invalidates copied and directly opened
console handles in the calling process while a child sharing that
console can still read its title. Redirected streams remain open. The
original standard-output handle and its duplicate establish invalidation.
The separate CONOUT$ result
records what Windows does for the alias. Built-in CreateFile support
for CONOUT$ and CONIN$ is tracked in #2658.

Build the two programs with Open Watcom in a scratch directory:

```sh
wcl386 -bt=nt -l=nt_win -zq -w4 -we -fe=EDGE.EXE console-title-edges.c
wcl386 -bt=nt -l=nt -zq -w4 -we -DCONSOLE -fe=CHILD.EXE console-title-edges.c
```

With a prepared Windows 98 SE disk and 86Box:

```sh
rust-dos-lock shared --name guest-probe-console-title-edges -- \
    python tools/guest_probe.py --kind windows --image w98se.img \
    --put 'EDGE.EXE=C:\TITLE\EDGE.EXE' \
    --put 'CHILD.EXE=C:\TITLE\CHILD.EXE' --run 'C:\TITLE\EDGE.EXE' \
    --log 'C:\TITLE\EDGE.TXT' --done done \
    --out tests/win32/data/console-title-edges-win98se-86box.txt
```
