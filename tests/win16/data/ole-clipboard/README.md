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

Build clipshare.c the same way, with output CLPSHR.EXE. Run it at
C:\CLPSHR.EXE and read CLPSHR.TXT. It uses two tasks to hold and
replace the clipboard. OleGetClipboard, GetData, GetDataHere and
EnumFormatEtc fail with CLIPBRD_E_CANT_OPEN while it is open.
QueryGetData still sees the format, and the retained object reads the
new text once the clipboard closes. The raw setter accepts a second
window's data without making that window the clipboard owner.

Build clipmatrix.c the same way, with output CLPMAT.EXE. Run it at
C:\CLPMAT.EXE and read CLPMAT.TXT. It checks GetClipboard after COM
teardown, reference counts, canonical formats with a target device,
storage arguments and all bytes of the failure output, OEM text
conversion, and the enumerator's records and cursor. The ANSI marker uses CP1252 byte E9.
The synthesized OEM format carries CP437 byte 82 at the same position.

For the mixed Win16 and Win32 probe, build clip16mix.c as CLP16MIX.EXE
and compile clip32.c from an x86 Visual Studio developer shell:

    cl /nologo /c /GS- /Zl /O1 clip32.c
    link /NOLOGO /MACHINE:X86 /SUBSYSTEM:WINDOWS /NODEFAULTLIB /SAFESEH:NO /ENTRY:entry /OUT:CLP32.EXE clip32.obj kernel32.lib user32.lib

The Microsoft linker selects a newer PE subsystem version. Set the
authored probe's operating system and subsystem versions to 4.0 before
running it on Windows 98 SE:

    from pathlib import Path
    from struct import pack_into, unpack_from

    path = Path("CLP32.EXE")
    exe = bytearray(path.read_bytes())
    header = unpack_from("<I", exe, 0x3c)[0]
    assert exe[header:header + 4] == b"PE\0\0"
    assert unpack_from("<H", exe, header + 24)[0] == 0x10b
    for offset in (40, 48):
        pack_into("<HH", exe, header + 24 + offset, 4, 0)
    path.write_bytes(exe)

Copy both probes to a fresh disposable C: drive and run CLP32.EXE.
Read CLP32.TXT after its final line, done. The Win16 reader gets a
stable HGLOBAL for text from a Win32 publisher. Native Windows 98 SE
returns keyboard-layout handle 04090409 for the synthesized CF_LOCALE.
A Win32 reader receives separate copies after the Win16 writer closes
its clipboard. The child writes its completion footer before returning.
Win32 can free a copy, and CloseClipboard retires remaining copies. The earlier cases in the log describe raw Win32-to-Win32
clipboard calls as additional reference evidence.

Build clip-owner.c as CLIPOBJ.EXE with Open Watcom. The probe
publishes an application IDataObject with one ANSI text format.
It records the format enumeration, object identity, visible
reference counts, and delayed rendering before and after Flush.
