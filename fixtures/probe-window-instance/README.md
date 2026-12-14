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
Windows 98 SE in 86Box gave the executable throughout and loaded the
three-pixel bitmap in every case. The static child has an explicit
executable instance on its parent in both runs.

## Repeating it

In this folder with the x86 MSVC tools on PATH, make a 3 by 1 bitmap
of our own, compile the resources and build the program.
The program's XXH3-128 was
`b0059e37be3b0b2561961a10c7f5e93d`. A rebuild may have a different hash.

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
