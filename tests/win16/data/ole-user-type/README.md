# Win16 OLE class names

Build the probe with the Open Watcom Win16 compiler.

    wcl -q -bt=windows -l=windows -ml -fe=REGTYPE.EXE reg-user-type.c shell.lib

Run REGTYPE.EXE on Windows 98 SE in 86Box 6.0 build 9001 using a copy
of the installed system disk. Read C:\REGTYPE.TXT after its final
done line.

The probe writes invented class keys and asks OleRegGetUserType for
the full, short, and application names. It also checks class and
aspect values for OleRegGetMiscStatus, including before OLE starts.
