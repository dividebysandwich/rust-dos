#!/bin/sh
# Builds WINGPRB.EXE with Open Watcom, in this folder, then marks it for
# Windows 3.10. WATCOM has the compiler's folder.
ow=$(cygpath -u "$WATCOM")
WATCOM=$(cygpath -w "$ow")
PATH="$ow/binnt64:$PATH"
INCLUDE="$(cygpath -w "$ow/h");$(cygpath -w "$ow/h/win")"
export WATCOM PATH INCLUDE
rm -f ./wingprb.obj ./WINGPRB.EXE
wcl -q -bt=windows -ml -zW -l=windows -fe=WINGPRB.EXE wingprb.c || exit 1
wrc -q -31 -t WINGPRB.EXE || exit 1
ls -l WINGPRB.EXE
