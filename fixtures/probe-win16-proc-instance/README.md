# Win16 CallWindowProc data selectors

Beat the House passes its dialog callback through the installed
CTL3DV2 subclass. The callback is private and loads AX from DS in
its prologue. A different DS makes it read the subclass's data.

This probe makes two private procedures with that prologue and
calls them with a separate data selector. MakeProcInstance leaves
their prologues intact. An ordinary call through the instance thunk
still enters with the caller's DS. USER's CallWindowProc gives both
DS and ES the window's instance selector and restores the caller's
DS afterward. With a null window, the procedure sees null DS and
ES. The callback returns those selectors in DX:AX.

Build with Open Watcom 2.0 beta (2026-10-01). Set WATCOM to the
compiler's install directory and run `sh build.sh` in Git Bash.
Run PROCINST.EXE on an installed Windows 98 SE disk with
`tools/guest_probe.py --kind windows`. Copy the executable to
C:\PRB\PROCINST.EXE and retrieve C:\PRB\PROCINST.TXT with
`--done done`. The selectors in the log vary with the installation.
