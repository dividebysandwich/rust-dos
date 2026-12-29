# Win16 Automation active objects

The probe calls OLE2DISP's active-object functions on Windows 98 SE
with a minimal IUnknown. It writes HRESULTs, output-pointer changes,
reference counts and queried interfaces to C:\PRB\ACTOBJ.TXT.

The probe covers calls before COM initialization, a class with no
active object, strong and weak registrations, other flag values,
reserved arguments, first-registration lookup, duplicate cookies
for the same object and for distinct objects, registration under
two CLSIDs, missing output and object arguments, revocation, and
cleanup after the last CoUninitialize. The object offers IUnknown.
Its Release callback tests lookup and reentrant initialization.

Build with Open Watcom for 16-bit Windows:

    wcl -q -2 -bt=windows -ml -zW -zu -l=windows -fe=ACTOBJ.EXE active.c
    wrc -q -31 -t ACTOBJ.EXE

Run using tools/guest_probe.py as described in docs/guest-probes.md.
Put ACTOBJ.EXE in C:\PRB, run it and wait for "done" in ACTOBJ.TXT.
The reference result came from 86Box 6.0 with Windows 98 SE.

Build the two-task variant with the same compiler options. Link
active-tasks.c with ole2.lib, compobj.lib and ole2disp.lib, output
ACTTASK.EXE, and mark it as a Windows 3.1 executable with wrc.
Place copies of that one executable at C:\PRB\ACTTASK.EXE and
C:\PRB\ACTCHILD.EXE. Run ACTTASK.EXE and wait for "done" in
C:\PRB\ACTTASK.TXT.

The owner pumps messages while the child looks up the owner's
object and attempts to revoke its cookie. A successful child
lookup yields a different pointer. The child cannot revoke the
owner's cookie, and registering its own object for the same
class reports a duplicate. Lookup still selects the first
registration across tasks.
