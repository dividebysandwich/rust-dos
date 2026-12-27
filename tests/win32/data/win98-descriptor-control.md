# GetSecurityDescriptorControl on Windows 98 SE

The Greek Erevnites CD of My Amazing Human Body uses an InstallShield
launcher. Its bundled Java bootstrapper exits when GetProcAddress fails
to find GetSecurityDescriptorControl in ADVAPI32.DLL. This probe checks
the export by name and ordinal and calls it with our own data.

Run from the repository root in an x86 Visual Studio 2022 developer
prompt with Python on PATH and an existing empty output folder.

~~~bat
cl /nologo /Od /GS- /Fo"%OUT%\control.obj" tests\win32\data\win98-descriptor-control.c /link /NODEFAULTLIB /ENTRY:start /SUBSYSTEM:WINDOWS /FIXED /SAFESEH:NO kernel32.lib user32.lib /OUT:"%OUT%\control.exe"
python fixtures\probe-kernel32-win98\subsys.py "%OUT%\control.exe"
~~~

With RUST_DOS_86BOX set, run from the root in a shell with the run lock.

~~~sh
rust-dos-lock shared --name descriptor-control -- python tools/guest_probe.py \
    --kind windows --image w98se.img --put "$OUT/control.exe=C:\PRB\CONTROL.EXE" \
    --run 'C:\PRB\CONTROL.EXE' --log 'C:\PRB\CONTROL.TXT' --done done \
    --out tests/win32/data/win98-descriptor-control.txt
~~~

The adjacent results are from Windows 98 SE on the standard 86Box 6.0
machine. The first line uses GetVersion, whose high word here is 49152.
The name and ordinal 131 resolve to the same function. Case 0 supplies
a revision 1 descriptor. The bits of nulls replace the descriptor (1),
control (2) or revision (4) pointer with NULL. Case 1 calls by ordinal
with an all-zero descriptor. Case 2 calls by name with a descriptor
filled with CC. The initial last error is 1234.

Every call returns FALSE with ERROR_CALL_NOT_IMPLEMENTED (120). A one
in same, control or revision means the corresponding test data stayed
unchanged.
