# OLE menu descriptors on Windows 98 SE

`probe.c` resolves the three menu-descriptor entry points by name and
ordinal. It creates a descriptor for its own menu, sets and removes it
on its own frame, and checks the global handle before and after
destruction. It also checks creation with a null menu and an invalid
menu handle, and destruction with a null descriptor and a block
allocated by the caller.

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

`results.txt` contains only the probe's own observations. The menu
descriptor is a 52-byte global allocation, and destroying it makes
the handle invalid. The API also frees a zeroed moveable block of 52
bytes that the caller allocated, which holds no menu. Destroying a null
descriptor returns `E_HANDLE`. The probe checks the return from
`OleSetMenuDescriptor`; it does not test dispatching menu messages.
