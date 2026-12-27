#!/bin/sh
# Builds OUTDBG.EXE with Open Watcom, in this folder. WATCOM has the
# compiler's folder.
ow=$(cygpath -u "$WATCOM")
WATCOM=$(cygpath -w "$ow")
PATH="$ow/binnt64:$PATH"
INCLUDE="$(cygpath -w "$ow/h");$(cygpath -w "$ow/h/nt")"
export WATCOM PATH INCLUDE
rm -f ./outdbg.obj ./OUTDBG.EXE
wcl386 -q -bt=nt -l=nt_win -fe=OUTDBG.EXE outdbg.c || exit 1
rm -f ./outdbg.obj
ls -l OUTDBG.EXE
