#!/bin/sh
# Builds ABSRW.EXE with Open Watcom, in this folder, then marks it for
# Windows 3.10. WATCOM has the compiler's folder.
ow=$(cygpath -u "$WATCOM")
WATCOM=$(cygpath -w "$ow")
PATH="$ow/binnt64:$PATH"
INCLUDE="$(cygpath -w "$ow/h");$(cygpath -w "$ow/h/win")"
export WATCOM PATH INCLUDE
rm -f ./absrw.obj ./ABSRW.EXE
wcl -q -2 -bt=windows -ml -zW -l=windows -fe=ABSRW.EXE absrw.c || exit 1
wrc -q -31 -t ABSRW.EXE || exit 1
ls -l ABSRW.EXE
