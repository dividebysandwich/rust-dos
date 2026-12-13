#!/bin/sh
# Builds WINGDIB.EXE with Open Watcom, in this folder, for Windows 3.1.
# WATCOM has the compiler's folder. WinG's functions are imported from
# WING.DLL by ordinal (wing.lnk), as WinG's own WING.LIB has them.
ow=$(cygpath -u "$WATCOM")
WATCOM=$(cygpath -w "$ow")
PATH="$ow/binnt64:$PATH"
INCLUDE="$(cygpath -w "$ow/h");$(cygpath -w "$ow/h/win")"
export WATCOM PATH INCLUDE
rm -f ./wingdib.obj ./WINGDIB.EXE
wcc -q -bt=windows -ml -zW wingdib.c || exit 1
wlink option quiet system windows name WINGDIB.EXE file wingdib.obj @wing.lnk || exit 1
ls -l WINGDIB.EXE
