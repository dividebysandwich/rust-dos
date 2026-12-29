# Win16 CallWindowProc data selectors

Beat the House passes its dialog callback through the installed
CTL3DV2 subclass. The callback is private and loads AX from DS in
its prologue. A different DS makes it read the subclass's data.

This probe makes two private procedures with that prologue and
calls them with a separate data selector. MakeProcInstance leaves
their prologues intact. An ordinary call through the instance thunk
still enters with the caller's DS. On Windows 98 SE, CallWindowProc
passes the window's instance selector in AX, DS, and ES. A null
window supplies null DS and ES. The caller regains its DS, and ES
retains the selector left by the callback. A Throw from the
callback returns to the caller's Catch with value 7.

The expanded run clears ES inside the callback and observes null
ES on return. It also checks AX=0 at entry for a raw null-window
call and records the callback's register and carry-flag results.
Windows 98 SE can change the low word of ECX on return.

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
