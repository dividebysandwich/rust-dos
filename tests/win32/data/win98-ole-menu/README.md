# OLE menu descriptors on Windows 98 SE

`probe.c` resolves the three menu-descriptor entry points by name and
ordinal. It creates a descriptor for its own menu, sets and removes it
on its own frame, and checks the global handle before and after
destruction. It also checks creation with a null menu and an invalid
menu handle, and destruction with invalid handles and caller-allocated
blocks.

Build with the x86 MSVC 2022 tools:

```text
cl /nologo /W4 /wd4191 /wd4996 /GS- /Zl /O2 /arch:IA32 /TC probe.c /link /nodefaultlib /entry:probe /subsystem:windows /out:MENUPRB.EXE kernel32.lib user32.lib
python fixtures/probe-kernel32-win98/subsys.py MENUPRB.EXE
```

In the second command, use the path from the repository root. Run the
probe under the shared run lock with `tools/guest_probe.py`, `--kind
windows`, `--put MENUPRB.EXE=C:\MENUPRB.EXE`, `--run C:\MENUPRB.EXE`,
`--log C:\MENUPRB.TXT` and `--done done` on a prepared Windows 98 SE
image. The result here is from 86Box 6.0 with the AOpen AX6BC, S3
ViRGE PCI, and Windows 98 SE 4.10.2222 A.

`results.txt` contains the probe's observations. A menu descriptor is
a 52-byte global allocation. Destruction frees it and caller-allocated
global blocks with data, including a fixed allocation requested at
8 bytes. A null or invalid handle returns `E_HANDLE`. A zero-size
moveable allocation returns a handle, and destroying it returns
`E_HANDLE` and leaves the handle valid. The probe checks the return
from `OleSetMenuDescriptor`; it does not test dispatching menu messages.
