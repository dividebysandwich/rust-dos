# Win16 CallWindowProc data selectors

Beat the House passes its dialog callback through the installed
CTL3DV2 subclass. The callback is private and loads AX from DS in
its prologue. A different DS makes it read the subclass's data.

This probe makes two private procedures with that prologue and
calls them with a separate data selector. Direct calls, including
through a MakeProcInstance result, observe the caller's DS. On
Windows 98 SE, CallWindowProc passes the window's instance selector
in AX, DS, and ES. A null window supplies null DS and ES. The
caller regains its DS, and ES retains the selector left by the
callback. A Throw returns to the caller's Catch with value 7.

The expanded run clears ES inside the callback and observes null
ES on return. It also checks AX=0 at entry for a raw null-window
call and records the callback's register and carry-flag results.
With a valid window, two callbacks set different ECX values.
Windows 98 SE returns their high words with the same low word,
0430h in this run. The two null-window calls return a different
ECX value. CX is scratch under the Win16 calling convention
(Microsoft Windows Programmer's Reference, Volume 1, chapter 12,
"32-Bit Memory Management Library", p. 301). The built-in wrapper
keeps the callback's CX, as the previous direct jump already did.

[Microsoft Windows Programmer's Reference, Volume 1](https://bitsavers.trailing-edge.com/pdf/microsoft/windows_3.1/Microsoft_Windows_3.1_SDK_1992/PC28915-0492_Programmers_Reference_Volume_1_199204.pdf#page=319)

Build with Open Watcom 2.0 beta (2026-10-01). Set WATCOM to the
compiler's install directory and run `sh build.sh` in Git Bash.
Run PROCINST.EXE on installed Windows 98 SE using
`tools/guest_probe.py --kind windows`. Copy the executable to
C:\PRB\PROCINST.EXE and retrieve C:\PRB\PROCINST.TXT with
`--done done`. The selectors in the log vary with the installation.

The initial Windows 98 SE transcript was recorded in 86Box. The
expanded reference used Microsoft's Windows 98 SE booted in
rust-dos b38f7938d with a new overlay and game fixes disabled.
Its boot configuration matches the one in
fixtures/probe-win16-read-class-stream/README.md. The log reported
"[BOOT] Booting from drive C: at startup". The program was run
from a private CD after creating C:\PRB. The FAT reader extracted
only the probe's output file from the overlay. Windows computes
these values from the probe's window and callback arguments.
