# Win16 integer window classes

BattleStar 1.4 passes the integer 500 as WNDCLASS.lpszClassName.
This probe uses its own window procedure and class names to check
registration, duplicate detection, GetClassInfo, CreateWindow,
FindWindow, GetClassName, and UnregisterClass through USER.

The Windows 98 SE runs in 86Box use the same probe with two NE headers.
The Windows 3.10 target matches BattleStar. RegisterClass returns the
integer atom for decimal names 1 through 49151, and a string atom for
names such as `#+500`. Exact numeric text and integer form find the same
class. The Windows 3.0 target returns a Boolean from RegisterClass,
including for a named class. The registered class module determines
which form is returned. The two-module test registers the same local
class number with menu IDs 23 and 24. Removing the second class leaves
the first menu ID intact. The probe's Windows 3.0 "atom lookup"
lines use that return value, so they look up class 1 after success.

Build with Open Watcom 2.0 beta (2026-10-01) and Python. Set WATCOM
to its install directory and run `sh build.sh` in Git Bash on Windows.
The second executable changes only the NE expected Windows version.

Use the installed Windows 98 SE image with `tools/guest_probe.py
--kind windows`. Copy the selected CLASS30.EXE or CLASS31.EXE to
C:\PRB\CLASS.EXE, use C:\PRB\CLASS.EXE as the command line, and read
C:\PRB\CLSFIX.TXT with `--done done`.

CLSEXTRA.EXE targets Windows 3.10. Copy it and OWNER.DLL to C:\PRB
and run CLSEXTRA.EXE instead of CLASS.EXE. The library registers
integer class 503 with a menu name distinct from the application's.
FreeLibrary removes the library's class without changing the
application's menu. A live named-class atom fails as the registration
name of a class owned by the other module. Null and invalid owning
instances also fail. The additional observations on named atom
values describe the lifetime of entries in Windows' wider USER atom
table.

CLSSCOPE.EXE and OWNER.DLL test a direct CreateWindowEx call and a
local class looked up by a different owner. The same probe observes
the supplied spelling in GetClassInfo and WM_NCCREATE. Unregistering
a class with a live window fails. A built-in class remains available
after an application attempts to unregister its decimal name. The
library can register its numeric class again after unloading and
reloading.

CLSSYS.EXE checks the system menu and dialog classes. Windows
refuses to unregister the dialog class when FindWindow finds no
window of that class. Raw atoms from RegisterWindowMessage and
RegisterClipboardFormat both fail when passed to RegisterClass.
