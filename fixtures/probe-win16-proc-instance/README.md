# Win16 CallWindowProc data selectors

Beat the House passes its dialog callback through the installed
CTL3DV2 subclass. The callback is private and loads AX from DS in
its prologue. A different DS makes it read the subclass's data.

This probe makes two private procedures with that prologue and
calls them with a separate data selector. MakeProcInstance leaves
their prologues intact. An ordinary call through the instance thunk
still enters with the caller's DS. On Windows 3.1 and Windows 98 SE,
CallWindowProc passes the window's instance selector in AX, DS, and
ES. A null window supplies null DS and ES. The caller regains its
DS, and ES retains the selector left by the callback. A Throw from
the callback returns to the caller's Catch with value 7.

Build with Open Watcom 2.0 beta (2026-10-01). Set WATCOM to the
compiler's install directory and run `sh build.sh` in Git Bash.
Run PROCINST.EXE on an installed Windows 3.1 or Windows 98 SE disk
with `tools/guest_probe.py --kind windows`. Copy the executable to
C:\PRB\PROCINST.EXE and retrieve C:\PRB\PROCINST.TXT with
`--done done`. The selectors in the log vary with the installation.
