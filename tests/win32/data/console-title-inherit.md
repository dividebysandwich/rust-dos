# Win32 console attachment and inheritance

`console-title-inherit.c` runs as a GUI parent or as its console child.
The parent records the title before allocation, then creates children
that inherit the console, begin suspended, request a new console or
run detached. Each console child can set a different title. The parent
also replaces its standard handles with an inherited NUL handle,
checks console allocation while attached, and frees the console. GUI
children check detached FreeConsole and whether AllocConsole preserves
their redirected stdout. The second GUI child receives a startup title.

The Windows 98 SE run in 86Box shows that an inheriting console child
shares the parent's title. The title changes once the child starts
running. It uses the startup title when supplied, or the child's
executable base name. A new console has its own title, and a detached
child has none. Specifying both creation flags fails with
ERROR_INVALID_PARAMETER (87). A GUI child stays detached even with
CREATE_NEW_CONSOLE, and AllocConsole uses its supplied startup title.

Replacing an attached process's standard handles leaves it attached.
AllocConsole then fails with ERROR_INVALID_FUNCTION (1). When detached,
it succeeds, clears last error, and preserves any redirected standard
handles. FreeConsole fails with error 1 when detached. When attached,
it succeeds, clears last error and preserves redirected handles.

Build both forms in a scratch directory with Open Watcom:

```sh
wcl386 -bt=nt -l=nt_win -zq -w4 -we -fe=SHARE2.EXE console-title-inherit.c
wcl386 -bt=nt -l=nt -zq -w4 -we -DCONSOLE -fe=CHILD.EXE console-title-inherit.c
```

With a prepared Windows 98 SE disk and 86Box:

```sh
rust-dos-lock shared --name guest-probe-console-inherit -- \
    python tools/guest_probe.py --kind windows --image w98se.img \
    --put 'SHARE2.EXE=C:\TITLE\SHARE2.EXE' \
    --put 'CHILD.EXE=C:\TITLE\CHILD.EXE' --run 'C:\TITLE\SHARE2.EXE' \
    --log 'C:\TITLE\SHARE2.TXT' --done done \
    --out tests/win32/data/console-title-inherit-win98se-86box.txt
```
