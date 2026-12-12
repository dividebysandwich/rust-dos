#!/bin/sh
# Builds CVIDSIZE.EXE with Open Watcom 2.0, in this folder, as a Win32
# program for Windows 95 and later. WATCOM has the compiler's folder.
ow=$(cygpath -u "$WATCOM")
WATCOM=$(cygpath -w "$ow")
PATH="$ow/binnt64:$PATH"
INCLUDE="$(cygpath -w "$ow/h");$(cygpath -w "$ow/h/nt")"
export WATCOM PATH INCLUDE
rm -f ./cvidsize.obj ./CVIDSIZE.EXE
wcl386 -q -bt=nt -l=nt_win -fe=CVIDSIZE.EXE cvidsize.c vfw32.lib || exit 1
ls -l CVIDSIZE.EXE
