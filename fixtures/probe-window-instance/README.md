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
thread-local CBT hook. For the MDI child, `mdi` calls CreateMDIWindowA
and `message` sends WM_MDICREATE. The `mdi-window` pair gives the
window and class modules. The next pair gives CREATESTRUCTA.hInstance
and MDICREATESTRUCTA.hOwner. In both paths the two creation messages
and both inputs give the executable in all four places.

The `other parent` pair confirms the parent has GDI32's module handle
and that the probe registered OtherOnly under that handle. The child
uses the executable's Observe class. With a null or explicit executable
instance it gets the executable in both creation messages and in
GWL_HINSTANCE, even with this parent. Passing GDI32 explicitly fails.

The `foreign` cases try OtherOnly by name and atom. Only an explicit
GDI32 instance succeeds. Both creation messages report non-null,
non-executable handles, and the class module is GDI32. The
`failed` rows and `unknown class` give the null window and GetLastError.
Creating a window of a local class registered only for another module
and creating one of an unknown class both leave the initial 12345 alone.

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

## Menu handles during creation

Wine's user32 win.c test_params creates a ListBox with menu handle 1.
With the executable now in GWL_HINSTANCE, its later z-order checks
count that window if it survives. The probe checks the same style and
menu argument with a null and an explicit executable instance. Each
created/error line gives success and the last error, set to 12345
before the call. Each instance line gives GWL_HINSTANCE and a zero
placeholder.

Windows 98 SE refuses the window with either instance, leaving the
last error unchanged and sending no HCBT_CREATEWND. The same holds for
a popup ListBox and for our own popup class with a window handle or
42 as the menu. Valid menus and a null menu succeed. A child accepts
ID 1. With WS_CHILD and WS_POPUP together, the window still succeeds
with 1 even though it has no parent.

## Parents and invalid menus

A popup with a bad menu still fails before HCBT_CREATEWND, with
unchanged last error, when the parent is invalid or HWND_MESSAGE.
With no menu, the bad parent still fails without changing the last
error. The HWND_MESSAGE case succeeds. A child with ID 1 fails for
the bad parent alone among the parents tried here.

Windows 98 SE uses the same hidden Message window for HWND_MESSAGE
and its short form 0xfffd. Both give 0xfffd in CREATESTRUCT. An
explicit desktop handle also reaches both creation messages as given.
In `given` and `parent/owner` (GetParent and GetWindow with GW_OWNER),
0 means null, 1 HWND_MESSAGE, 2 the desktop, 3 the short form and
4 another handle.

The `listed` lines check the child lists of the desktop and Message
through GW_CHILD and GW_HWNDNEXT. The first popup predates discovery
of the Message handle, so its second value is -1. The later popup and
child with the short handle appear under Message alone. So do the
child, overlapped and combined WS_CHILD | WS_POPUP windows created
with HWND_MESSAGE. GetParent returns the real Message handle for a
plain child and zero for the other styles.

For a real parent other than the desktop, `same/real` compares the
handle with the first one found and calls IsChild with that handle.
The parent has style 0x86000000 and no parent of its own. Its class
is Message, it is absent from the desktop's list (`message/listed`),
and it survives destruction of the test windows. The `valid/child`
pair checks IsWindow on GetParent's result and IsChild with the
original parent argument. The `desktop/child` pair checks IsChild
with the desktop and the window's WS_CHILD bit.

## Repeating it

In this folder with the x86 MSVC tools on PATH, make a 3 by 1 bitmap
of our own, compile the resources and build the program.
The program's XXH3-128 was
`6b5e59f152ff589477b6de9a0225411c`. A rebuild may have a different hash.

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
