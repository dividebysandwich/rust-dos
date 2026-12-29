# Win16 OleFlushClipboard

The probe calls OLE2 ordinal 76 before and after COM and OLE
initialization. It flushes an empty clipboard and one with ordinary
Win16 CF_TEXT data, and checks that the bytes remain available.

Build with Open Watcom's Win16 compiler.

    wcl -q -bt=windows -l=windows -ml -fe=CLIP16.EXE clip16.c

Run CLIP16.EXE in Windows 98 SE on the standard Windows machine in
86Box 6.0 build 9001. Use a disposable guest drive. Read CLP16.TXT
from the root of C: after the final line, done. The pointer-free
results record the HRESULTs and whether CF_TEXT remained intact.

Before initialization Windows returned CO_E_NOTINITIALIZED. Once
the task had initialized COM, it returned the 16-bit E_FAIL for
these clipboards, including after uninitialization. The text
supplied through the ordinary Win16 clipboard API remained intact.
