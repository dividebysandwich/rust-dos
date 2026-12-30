# Win16 OLE file moniker

Build the probe with the Open Watcom Win16 compiler.

    wcl -q -bt=windows -l=windows -ml -fe=FILEMK.EXE filemk.c

Run C:\FILEMK.EXE in Windows 98 SE on the standard Windows machine in
86Box 6.0 build 9001. Use a disposable guest drive. Read FILEMK.TXT
from C: after the final line, done.

The probe checks CreateFileMoniker before and after OLE initialization,
the file class and kind, display names, and comparison of equivalent
paths. It uses only invented paths.

Build filemk-paths.c as FILEMK.EXE and run it the same way. It checks
normalization of dot components, parent components, forward and
repeated separators, and drive-relative paths. It also checks
GetDisplayName with a null bind context, IsDirty, Hash and GetSizeMax.

Build rot-table.c as FILEMK.EXE and run it the same way. It checks
GetRunningObjectTable before initialization and with a reserved value,
table identity and Release, equivalent file names, distinct duplicate
cookies, flags 0 through 2 individually, and stale cookies. Registration
and revocation leave the caller's visible Win16 reference counts alone
for the separate file monikers used by the probe. Lookups return distinct
file-moniker wrappers, including after the original wrapper is released.
A Win16 application object looked up in its own task returns the same
pointer with no change to its visible reference count.

Build link-descriptor.c as LINKDESC.EXE to check the file, item and
composite monikers a saved Bricks model can publish. It records
class, bind context, display names and exact serialization of
invented paths. Read LINKMON.TXT after its final done line.
