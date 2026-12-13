#!/bin/sh
# Builds DDDEV.EXE with Open Watcom, in this folder. WATCOM has the
# compiler's folder.
ow=$(cygpath -u "$WATCOM")
WATCOM=$(cygpath -w "$ow")
PATH="$ow/binnt64:$PATH"
INCLUDE="$(cygpath -w "$ow/h");$(cygpath -w "$ow/h/nt");$(cygpath -w "$ow/h/nt/directx")"
export WATCOM PATH INCLUDE
rm -f ./dddev.obj ./DDDEV.EXE
wcl386 -q -bt=nt -l=nt_win -ox -fe=DDDEV.EXE dddev.c ddraw.lib || exit 1
ls -l DDDEV.EXE
