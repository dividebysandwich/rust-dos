# VWIN32 Find Swap File on Windows 98 SE

`win98-vwin32-swap-file.c` opens `\\.\VWIN32` and sends
`DIOC_DOS_IOCTL`. It requests Find Swap File with INT 21h AX=440Dh and
CX=086Eh or 486Eh. Get Drive Map Info (CX=086Fh) is the control. See
Ralf Brown's Interrupt List, Release 61, INT 21h AX=440Dh/CX=086Eh,
for the register and buffer layout.

Build in an x86 Visual Studio developer command prompt from the
repository root. The command below uses the C compiler and Kernel32
without a C runtime:

```cmd
cl /nologo /Od /GS- tests\win32\data\win98-vwin32-swap-file.c /link /NODEFAULTLIB /ENTRY:start /SUBSYSTEM:WINDOWS /FIXED /SAFESEH:NO kernel32.lib /OUT:VWINPRB.EXE
python fixtures\probe-kernel32-win98\subsys.py VWINPRB.EXE
```

The probe ran from `WIN.INI` on Windows 98 SE (`GetVersion` C0000A04)
in 86Box 6.0 with the standard AX6BC, Pentium II, 128 MB and S3 ViRGE
configuration. Two IDE CD-ROM drives matched the installed system: an
empty drive at 1:0 and the Windows 98 SE disc at 1:1.

```text
rust-dos-lock shared --name guest-probe-swap-file -- python tools/guest_probe.py --kind windows --image w98se.img --put 'VWINPRB.EXE=C:\PRB\VWINPRB.EXE' --run 'C:\PRB\VWINPRB.EXE' --log 'C:\PRB\PRB.TXT' --done done --set 'Floppy and CD-ROM drives.cdrom_01_ide_channel=1:0' --set 'Floppy and CD-ROM drives.cdrom_01_parameters=8, atapi' --set 'Floppy and CD-ROM drives.cdrom_02_ide_channel=1:1' --set 'Floppy and CD-ROM drives.cdrom_02_parameters=8, atapi' --set 'Floppy and CD-ROM drives.cdrom_02_image_path=w98se.iso'
```

`win98-vwin32-swap-file.txt` has the results with trailing spaces
removed. In order, the columns are the control code, input AX, CX, BX,
and flags, the DeviceIoControl return, last error, returned byte count,
output EAX, EBX, ECX, a comparison of EDX with the input buffer address,
EDI, ESI, flags, and the end offset of the changed bytes. For Find Swap
File the last field is the pathname when it was terminated with a NUL.

Both categories report a protected-mode pager, with 1800h 4 KiB pages
in this reference guest. The output ends with a NUL after the pathname.
For CX=086Eh, the tested drive numbers and input flags do not change
the result. The probe leaves ESI, EDI and the high words of EAX, EBX
and ECX at zero on input. It does not show how Windows handles
nonzero values there. The size is the one `WIN386.SWP` has at the
moment: `fixtures/probe-win32-memory-status` has it equal to the file's
length as that grows with the committed memory. It started at 1C00h
pages in those runs, and what sets the first size is unknown. The
built-in Windows gives the size that follows from the memory in use,
1C00h pages at least. The filename describes the guest page file; the
emulator keeps its pages in memory.
