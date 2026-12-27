#!/bin/sh
# Builds DDCOOP.EXE with Open Watcom, in this folder. WATCOM has the
# compiler's folder.
ow=$(cygpath -u "$WATCOM")
WATCOM=$(cygpath -w "$ow")
PATH="$ow/binnt64:$PATH"
INCLUDE="$(cygpath -w "$ow/h");$(cygpath -w "$ow/h/nt");$(cygpath -w "$ow/h/nt/directx")"
export WATCOM PATH INCLUDE
rm -f ./ddcoop.obj ./DDCOOP.EXE
wcl386 -q -bt=nt -l=nt_win -ox -fe=DDCOOP.EXE ddcoop.c ddraw.lib || exit 1
ls -l DDCOOP.EXE
