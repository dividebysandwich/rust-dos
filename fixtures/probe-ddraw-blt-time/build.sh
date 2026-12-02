#!/bin/sh
# Builds DDBLT.EXE with Open Watcom, in this folder. WATCOM has the
# compiler's folder.
ow=$(cygpath -u "$WATCOM")
WATCOM=$(cygpath -w "$ow")
PATH="$ow/binnt64:$PATH"
INCLUDE="$(cygpath -w "$ow/h");$(cygpath -w "$ow/h/nt");$(cygpath -w "$ow/h/nt/directx")"
export WATCOM PATH INCLUDE
rm -f ./ddblt.obj ./DDBLT.EXE
wcl386 -q -bt=nt -l=nt_win -ox -fe=DDBLT.EXE ddblt.c winmm.lib || exit 1
ls -l DDBLT.EXE
