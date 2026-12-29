# Win16 ReleaseStgMedium

AFL Finals Fever passes an empty storage medium when opening
the coin toss. Win16 OLE2 ordinal 32 takes a far pointer to a
twelve-byte STGMEDIUM. The type and value fields each occupy
four bytes, including for a word-sized global handle.

The global probe allocates a block and calls ReleaseStgMedium,
first without an owner and then with a probe-owned IUnknown.
It checks the size before and after the call and counts calls
to the owner. Windows 98 SE clears the type in both cases.
The block, union value and owner pointer remain, with no owner
callback. The stream probe uses a probe-owned IUnknown in the
stream slot and observes a cleared type with no callback.

Build with Open Watcom for 16-bit Windows:

    wcl -q -bt=windows -l=windows -mm -zu -zWs -wx -k8192 -fe=MOWNER.EXE global.c ole2.lib compobj.lib
    wcl -q -bt=windows -l=windows -mm -zu -zWs -wx -k8192 -fe=MSTREAM.EXE stream.c ole2.lib compobj.lib

Place the executables on a private CD at D:. Create C:PRB and
run them. Retrieve C:PRBMOWNER.TXT and C:PRBMSTREAM.TXT
after their final lines, "done".

The reference runs booted the installed Windows 98 SE image
from C: in rust-dos b38f7938d with separate overlays, built-in
Windows disabled and game fixes disabled. They use the boot
configuration in fixtures/probe-win16-read-class-stream/README.md.
The boot log reports "[BOOT] Booting from drive C: at startup".
The FAT reader extracts only the two probe output files.
