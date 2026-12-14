# Which instance a window gets

F1 World Grand Prix's launcher passes a null instance to DialogBoxParamA.
Its static control needs a bitmap from the program's resources (#4254).

The probe creates a popup and child of its own class and compares
GWL_HINSTANCE and CREATESTRUCTA.hInstance with the executable module at
WM_NCCREATE and WM_CREATE. It also checks the dialog and static control
at WM_INITDIALOG in all four combinations of modal or modeless and
direct or indirect templates. A separate static child uses the same
bitmap name on a plain window. Each case takes a null instance first
and then the executable's module explicitly.

In `results.txt`, 1 means the executable, 0 null and 2 another handle.
The width is from GetObjectA on STM_GETIMAGE's result, or 0 on failure.
Windows 98 SE in 86Box gave the executable in these cases and loaded the
three-pixel bitmap in every case. The static child has an explicit
executable instance on its parent in both runs.

The `hook` lines compare the same two handles at HCBT_CREATEWND in a
thread-local CBT hook. For the MDI child, the two numbers give the
CREATESTRUCTA instance and MDICREATESTRUCTA owner at each message.
The hook and both MDI messages report the executable twice with either
input.

The two registration flags show that a local Static class could shadow
the system class, and that two local classes with the same name could
be registered for different modules. The probe uses GDI32's module
handle for the first of those two, then the executable's. It creates
each window by name and by atom. The first number gives the window's
GWL_HINSTANCE and the second the class's GCL_HMODULE, where 2 denotes
GDI32 and 3 a different non-null module in this second column.

A null instance chose the executable's local class in both cases,
just as an explicit executable handle did. An explicit GDI32 handle
chose a different class in both cases. This distinguishes the lookup
from a fallback to the system Static or the first local registration.

## Repeating it

In this folder with the x86 MSVC tools on PATH, make a 3 by 1 bitmap
of our own, compile the resources and build the program.
The program's XXH3-128 was
`f92b633a31ebbd79b7a690813b7c83a7`. A rebuild may have a different hash.

```
python -c "import struct;open('own.bmp','wb').write(struct.pack('<2sIHHIIiiHH6I',b'BM',66,0,0,54,40,3,1,1,24,0,12,0,0,0,0)+bytes(range(12)))"
rc /fo probe.res probe.rc
cl /nologo /GS- /Os /W3 /Feprobe.exe probe.c probe.res kernel32.lib user32.lib gdi32.lib /link /nodefaultlib /entry:entry /subsystem:windows
python ../probe-kernel32-win98/subsys.py probe.exe
```

From the repository root with the Windows 98 SE image described in
`docs/guest-probes.md` and 86Box 6.0 with its ROMs, run the command below.

```sh
rust-dos-lock shared --name window-instance -- \
    python tools/guest_probe.py --kind windows --image IMAGE --86box BOX \
    --put 'fixtures/probe-window-instance/probe.exe=C:\DTEST\PRB.EXE' \
    --run 'C:\DTEST\PRB.EXE' --log 'C:\DTEST\OUT.TXT' --done done \
    --out results.txt --work WORK
```
