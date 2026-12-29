# Win16 OLE clipboard

The probe calls OLE2 ordinals 50 and 76 with empty and ordinary
CF_TEXT clipboards. It checks COM initialization in the calling and
a second task, format queries, data copies, canonical formats,
object release and enumeration, including the synthesized formats.
The GetClipboard output markers mean unchanged (0), null (1), and
set to an object (2).

Build with Open Watcom's Win16 compiler.

    wcl -q -bt=windows -l=windows -ml -fe=CLIP16.EXE clip16.c

Run C:\CLIP16.EXE in Windows 98 SE on the standard Windows machine
in 86Box 6.0 build 9001. Use a disposable guest drive. Read CLP16.TXT
from the root of C: after the final line, done. The probe launches a
second copy as an independent Win16 task and gathers its results.

Build clipraw.c the same way, with output CLIPRAW.EXE. Run it at
C:\CLIPRAW.EXE and read CLPRAW.TXT. It verifies the plain Win16
clipboard preserves the supplied HGLOBAL until EmptyClipboard
releases it, with no change to the text bytes.
