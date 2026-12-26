#!/bin/sh
# Builds HNDPRB.EXE with Open Watcom, in this folder, then marks it for
# Windows 3.10. WATCOM has the compiler's folder.
ow=$(cygpath -u "$WATCOM")
WATCOM=$(cygpath -w "$ow")
PATH="$ow/binnt64:$PATH"
INCLUDE="$(cygpath -w "$ow/h");$(cygpath -w "$ow/h/win")"
export WATCOM PATH INCLUDE
rm -f ./hndprb.obj ./HNDPRB.EXE
wcl -q -bt=windows -ml -zW -l=windows -fe=HNDPRB.EXE hndprb.c || exit 1
wrc -q -31 -t HNDPRB.EXE || exit 1
ls -l HNDPRB.EXE
