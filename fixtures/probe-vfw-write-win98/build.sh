#!/bin/sh
# Builds VFWPRB.EXE with Open Watcom, in this folder. WATCOM has the
# compiler's folder.
set -e
WATCOM=$(cygpath -u "$WATCOM")
export PATH="$WATCOM/binnt64:$PATH" INCLUDE="$(cygpath -w "$WATCOM/h");$(cygpath -w "$WATCOM/h/nt")"
export WATCOM="$(cygpath -w "$WATCOM")"
wcc386 -bt=nt -zq -w3 -s -fo=vfwprb.obj vfwprb.c
wlink option quiet system nt_win name VFWPRB.EXE file vfwprb.obj library kernel32,user32,vfw32
ls -l VFWPRB.EXE
